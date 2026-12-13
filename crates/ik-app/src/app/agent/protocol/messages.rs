//! 服务器通知与交互请求。
use super::*;

impl Session {
    pub(super) fn notification(&mut self, method: &str, params: &Json) -> bool {
        if self
            .thread
            .as_deref()
            .is_none_or(|id| at(params, "threadId") != Some(id))
        {
            return false;
        }
        if method == "turn/started"
            && let Some(id) = params.get("turn").and_then(|v| at(v, "id"))
        {
            if self.started_turns.iter().any(|started| started == id) {
                return false;
            }
            self.begin_turn(id);
            return true;
        }
        if method == "turn/completed" {
            let Some(turn) = params.get("turn") else {
                return false;
            };
            if self.turn.is_none() || self.turn.as_deref() != at(turn, "id") {
                return false;
            }
            match at(turn, "status") {
                Some("failed") => {
                    self.pause_queue();
                    let detail = turn.get("error").and_then(turn_error);
                    // A terminal error can arrive first as an `error` notification,
                    // and again in the failed turn's completion payload.
                    if self.reported_turn_error.is_none()
                        || detail
                            .as_ref()
                            .is_some_and(|detail| self.reported_turn_error.as_ref() != Some(detail))
                    {
                        self.report_error(
                            detail.unwrap_or_else(|| t!("agent-turn-failed").to_owned()),
                            true,
                        );
                    }
                }
                Some("interrupted") => {
                    self.pause_queue();
                    self.finish_activities(ActivityState::Interrupted);
                    self.add(Role::Activity, t!("agent-stopped"));
                }
                Some("completed") if self.compacting && !self.context_compacted => {
                    // Older servers may not emit a contextCompaction item.
                    let usage = self.context_usage;
                    self.record_compaction();
                    if self.turn_total_tokens.is_some() {
                        self.context_usage = usage;
                    }
                }
                _ => {}
            }
            self.finish_turn(uint(turn, "completedAt").map(|seconds| seconds as i64));
            return true;
        }
        if method == "thread/tokenUsage/updated" {
            return self.update_token_usage(params);
        }
        if method == "serverRequest/resolved" {
            if let Some(id) = params.get("requestId") {
                let before = self.user_inputs.len();
                self.user_inputs.retain(|(queued, _)| queued != id);
                if self.user_inputs.len() != before {
                    return true;
                }
            }
            if let Some(i) = params
                .get("requestId")
                .and_then(|id| self.approvals.iter().position(|(queued, _)| queued == id))
                && let Some((_, mut approval)) = self.approvals.remove(i)
            {
                approval.state = ApprovalState::Expired;
                self.record_approval(approval);
                return true;
            }
            return false;
        }
        if self
            .turn
            .as_deref()
            .is_none_or(|id| at(params, "turnId") != Some(id))
        {
            return false;
        }
        match method {
            "error" => {
                let detail = params
                    .get("error")
                    .and_then(turn_error)
                    .unwrap_or_else(|| t!("agent-turn-failed").to_owned());
                let terminal = params.get("willRetry").and_then(Json::as_bool) == Some(false);
                if terminal {
                    if self.reported_turn_error.as_ref() == Some(&detail) {
                        return false;
                    }
                    self.reported_turn_error = Some(detail.clone());
                }
                self.report_error(detail, terminal);
                terminal
            }
            "turn/plan/updated" => self.update_plan(params),
            "turn/diff/updated" => {
                // Attribute edits from protocol events, not unrelated workspace writes.
                if let Some(diff) = at(params, "diff").and_then(ChangeSet::from_diff) {
                    self.turn_diff = Some(diff);
                }
                // Only exposed in the transcript after the turn finishes.
                false
            }
            "item/commandExecution/outputDelta" | "item/mcpToolCall/progress" => {
                self.activity_progress(method, params)
            }
            "item/reasoning/summaryTextDelta"
            | "item/reasoning/summaryPartAdded"
            | "item/reasoning/textDelta" => {
                at(params, "itemId").is_some_and(|id| self.start_item(id, Progress::Thinking))
            }
            "item/agentMessage/delta" | "item/plan/delta" => {
                let (Some(id), Some(delta)) = (at(params, "itemId"), at(params, "delta")) else {
                    return false;
                };
                self.start_item(
                    id,
                    if method == "item/plan/delta" {
                        Progress::Planning
                    } else {
                        Progress::Replying
                    },
                );
                if let Some(message) = self
                    .history
                    .iter_mut()
                    .rev()
                    .find(|m| matches!(m.role, Role::Codex) && m.item_id.as_deref() == Some(id))
                {
                    message.text.push_str(delta);
                } else {
                    self.push(Role::Codex, delta.to_owned(), Some(id.to_owned()));
                }
                true
            }
            "item/started" | "item/completed" => {
                let Some(item) = params.get("item") else {
                    return false;
                };
                let completed = method == "item/completed";
                let mut changed = false;
                if let Some(id) = at(item, "id") {
                    if super::super::terminal::is_tool_item(item) {
                        // The client owns this execution; the PTY delivers its live output.
                        return self.tool_usage.record(id, item);
                    }
                    if completed {
                        let before = self.active.len();
                        self.active.retain(|(active, _)| active != id);
                        changed = self.active.len() != before;
                    } else if let Some(progress) = Progress::item(item) {
                        changed = self.start_item(id, progress);
                    }
                    changed |= self.tool_usage.record(id, item);
                    if completed && at(item, "type") == Some("contextCompaction") {
                        changed |= self.record_compaction();
                    }
                    let recorded = self.record_activity(id, item, completed);
                    // Command failures already have an activity row with output and an exit code.
                    if completed && recorded && at(item, "type") != Some("commandExecution") {
                        let detail = item.get("error").and_then(turn_error).or_else(|| {
                            let activity = self.history.iter().rev().find_map(|message| {
                                (message.item_id.as_deref() == Some(id))
                                    .then_some(message.activity.as_ref())
                                    .flatten()
                            })?;
                            (activity.state == ActivityState::Failed).then(|| {
                                let mut detail = activity.summary();
                                if let Some(code) = activity.exit {
                                    detail.push('\n');
                                    detail.push_str(&t!("agent-exit-code", code = code));
                                }
                                detail
                            })
                        });
                        if let Some(detail) = detail {
                            self.report_error(detail, false);
                        }
                    }
                    changed |= recorded;
                }
                match (method, at(item, "type"), at(item, "id")) {
                    ("item/completed", Some(kind @ ("agentMessage" | "plan")), Some(id)) => {
                        if let Some(text) = at(item, "text") {
                            if let Some(message) = self.history.iter_mut().find(|message| {
                                matches!(message.role, Role::Codex)
                                    && message.item_id.as_deref() == Some(id)
                            }) {
                                // The completed plan is authoritative even if a stream
                                // delta was missed. Keep its existing transcript row.
                                if kind == "plan" && message.text != text {
                                    message.text = text.to_owned();
                                    changed = true;
                                }
                            } else {
                                self.push(Role::Codex, text.to_owned(), Some(id.to_owned()));
                                return true;
                            }
                        }
                    }
                    ("item/started" | "item/completed", Some("fileChange"), Some(id)) => {
                        let changes = item.get("changes").and_then(Json::as_array).unwrap_or(&[]);
                        let paths = changes
                            .iter()
                            .take(30)
                            .filter_map(|v| at(v, "path"))
                            .collect::<Vec<_>>()
                            .join("\n");
                        if completed {
                            self.files.remove(id);
                        } else if !paths.is_empty() && self.files.len() < 32 && changes.len() <= 30
                        {
                            self.files.insert(id.to_owned(), paths);
                        }
                    }
                    _ => {}
                }
                changed
            }
            _ => false,
        }
    }

    pub(super) fn server_request(
        &mut self,
        method: &str,
        id: &Json,
        params: &Json,
    ) -> (Vec<Json>, bool) {
        if method == "item/tool/requestUserInput" {
            return self.request_user_input(id, params);
        }
        let known = matches!(
            method,
            "item/commandExecution/requestApproval" | "item/fileChange/requestApproval"
        );
        if !known {
            return (
                vec![obj([
                    ("id", id.clone()),
                    (
                        "error",
                        obj([
                            ("code", Json::Number(-32601.0)),
                            ("message", s("Unsupported request")),
                        ]),
                    ),
                ])],
                false,
            );
        }
        if self.approvals.iter().any(|(queued, _)| queued == id) {
            return (Vec::new(), false);
        }
        if self
            .thread
            .as_deref()
            .is_none_or(|thread| at(params, "threadId") != Some(thread))
            || self
                .turn
                .as_deref()
                .is_none_or(|turn| at(params, "turnId") != Some(turn))
            || self.stopping
            || self.preferences.permission != Permission::Workspace
            || self.approvals.len() >= 8
        {
            return (vec![decision(id.clone(), "decline")], false);
        }
        let (kind, info, cwd) = if method == "item/commandExecution/requestApproval" {
            let host = params
                .get("networkApprovalContext")
                .and_then(|network| at(network, "host"));
            (
                if host.is_some() {
                    ApprovalKind::Network
                } else {
                    ApprovalKind::Command
                },
                host.or_else(|| at(params, "command")),
                at(params, "cwd"),
            )
        } else {
            (
                ApprovalKind::Files,
                at(params, "itemId")
                    .and_then(|item| self.files.get(item))
                    .map(String::as_str),
                at(params, "grantRoot"),
            )
        };
        // 不显示不完整的审批请求，也不在用户只看到理由或部分命令时允许执行。
        let Some(info) = info.filter(|s| {
            !s.is_empty()
                && s.len() <= MAX_TEXT
                && s.chars()
                    .all(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        }) else {
            self.report_error(t!("agent-approval-unavailable"), true);
            return (vec![decision(id.clone(), "decline")], true);
        };
        let extra = |extra: Option<&str>| extra.filter(|s| !s.is_empty()).map(str::to_owned);
        let approval = Approval {
            key: self.next_activity,
            state: ApprovalState::Pending,
            kind,
            target: info.to_owned(),
            location: extra(cwd),
            reason: extra(at(params, "reason")),
        };
        if approval.bytes() > MAX_TEXT {
            self.report_error(t!("agent-approval-unavailable"), true);
            return (vec![decision(id.clone(), "decline")], true);
        }
        self.next_activity += 1;
        self.approvals.push_back((id.clone(), approval));
        (Vec::new(), true)
    }

    pub(in crate::app::agent) fn can_run_terminal(&self, params: &Json) -> bool {
        self.preferences.permission == Permission::FullAccess
            && !self.stopping
            && !self.compacting
            && self
                .thread
                .as_deref()
                .is_some_and(|id| at(params, "threadId") == Some(id))
            && self
                .turn
                .as_deref()
                .is_some_and(|id| at(params, "turnId") == Some(id))
    }

    pub(in crate::app::agent) fn remember_terminal_call(&mut self, call: &str) -> bool {
        if self.terminal_calls.len() >= 64 || self.terminal_calls.iter().any(|id| id == call) {
            return false;
        }
        self.terminal_calls.push(call.to_owned());
        true
    }

    pub(in crate::app::agent) fn terminal_activity(
        &mut self,
        id: &str,
        item: &Json,
        completed: bool,
    ) {
        if completed {
            self.active.retain(|(active, _)| active != id);
        } else {
            self.start_item(id, Progress::Command);
        }
        self.record_activity(id, item, completed);
    }

    pub(in crate::app::agent) fn terminal_preview(&mut self, id: &str, output: &str) -> bool {
        let Some(activity) = self.history.iter_mut().rev().find_map(|message| {
            (message.item_id.as_deref() == Some(id))
                .then_some(message.activity.as_mut())
                .flatten()
        }) else {
            return false;
        };
        if activity.state != ActivityState::Running || !activity.show_tool_progress(output) {
            return false;
        }
        true
    }

    pub(super) fn request_user_input(&mut self, id: &Json, params: &Json) -> (Vec<Json>, bool) {
        if !self.stopping
            && self
                .thread
                .as_deref()
                .is_some_and(|thread| at(params, "threadId") == Some(thread))
            && self
                .turn
                .as_deref()
                .is_some_and(|turn| at(params, "turnId") == Some(turn))
        {
            if self.seen_user_inputs.contains(id) {
                return (Vec::new(), false);
            }
            if self.user_inputs.len() < 8
                && self.seen_user_inputs.len() < 64
                && matches!(id, Json::Number(_) | Json::String(_))
                && let Some(form) = UserInput::parse(self.next_activity, params)
            {
                self.next_activity += 1;
                self.seen_user_inputs.push(id.clone());
                self.user_inputs.push_back((id.clone(), form));
                return (Vec::new(), true);
            }
            self.report_error(t!("agent-user-input-unavailable"), false);
        }
        (
            vec![obj([
                ("id", id.clone()),
                (
                    "error",
                    obj([
                        ("code", Json::Number(-32602.0)),
                        ("message", s("Invalid or inactive user input request")),
                    ]),
                ),
            ])],
            false,
        )
    }
}
