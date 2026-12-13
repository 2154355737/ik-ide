//! Codex App Server 的会话协议。窗口线程只处理已经读到的消息，不访问管道。

use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::time::{Duration, Instant};

use ik_config::Json;
use ik_i18n::t;

mod activity;
mod development;
mod history;
mod messages;
#[cfg(test)]
mod plan_tests;
mod preferences;
mod queue;
mod sessions;
pub(crate) mod subagents;
mod tool_usage;
mod user_input;
pub(crate) use activity::{Activity, ActivityState};
pub(crate) use development::{ChangeSet, EditKind, FilePatch, LineCounts, Step, StepState};
pub(super) use history::HISTORY_PAGE;
pub(crate) use preferences::effort_label;
pub(crate) use preferences::{Model, ModelCatalog, Permission, Preferences};
pub(crate) use queue::QueuedPrompt;
pub(super) use sessions::{
    SessionEntry, SessionPage, SessionTitle, archive_request, list_request, unsubscribe,
};
pub(crate) use tool_usage::{ToolKind, ToolUsage};
pub(crate) use user_input::{AnsweredQuestion, UserInput};

pub(super) const INITIALIZE: u32 = 1;
const THREAD_START: u32 = 2;
const TURN_START: u32 = 3;
const TURN_INTERRUPT: u32 = 4;
pub(super) const MODEL_LIST: u32 = 5;
const THREAD_COMPACT: u32 = 6;
const THREAD_UNSUBSCRIBE: u32 = 7;
const MAX_TEXT: usize = 24 * 1024;
const MAX_RECENT_TURN_IDS: usize = 80;

#[derive(Clone, Copy)]
pub(crate) enum Role {
    User,
    Codex,
    Command,
    Activity,
    Error,
    Answered,
    Timing {
        elapsed: Duration,
        clock: (i32, i32, i32),
        tokens: Option<u64>,
    },
}

/// 只从 App Server 的事件推导进度，不分析命令字符串或展示推理内容。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Progress {
    Starting,
    Sending,
    Working,
    Thinking,
    ViewingImage,
    GeneratingImage,
    Replying,
    Reading,
    Listing,
    Searching,
    Writing,
    Command,
    Tool,
    WebSearch,
    OpenWebPage,
    FindInPage,
    Planning,
    Compacting,
    Approval,
    UserInput,
    Stopping,
}

impl Progress {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Starting => t!("agent-starting"),
            Self::Sending => t!("agent-sending"),
            Self::Working => t!("agent-working"),
            Self::Thinking => t!("agent-thinking"),
            Self::ViewingImage => t!("agent-viewing-image"),
            Self::GeneratingImage => t!("agent-generating-image"),
            Self::Replying => t!("agent-replying"),
            Self::Reading => t!("agent-reading"),
            Self::Listing => t!("agent-listing"),
            Self::Searching => t!("agent-searching"),
            Self::Writing => t!("agent-writing"),
            Self::Command => t!("agent-running-command"),
            Self::Tool => t!("agent-running-tool"),
            Self::WebSearch => t!("agent-web-search"),
            Self::OpenWebPage => t!("agent-web-open"),
            Self::FindInPage => t!("agent-web-find"),
            Self::Planning => t!("agent-planning"),
            Self::Compacting => t!("agent-compacting"),
            Self::Approval => t!("agent-awaiting-approval"),
            Self::UserInput => t!("agent-awaiting-input"),
            Self::Stopping => t!("agent-stopping"),
        }
    }

    fn item(item: &Json) -> Option<Self> {
        Some(match at(item, "type")? {
            "agentMessage" => Self::Replying,
            "reasoning" => Self::Thinking,
            "imageView" => Self::ViewingImage,
            "imageGeneration" => Self::GeneratingImage,
            "plan" => Self::Planning,
            "contextCompaction" => Self::Compacting,
            "fileChange" => Self::Writing,
            "webSearch" => match item.get("action").and_then(|a| at(a, "type")) {
                Some("openPage") => Self::OpenWebPage,
                Some("findInPage") => Self::FindInPage,
                _ => Self::WebSearch,
            },
            "mcpToolCall" | "dynamicToolCall" | "collabAgentToolCall" | "subAgentActivity" => {
                Self::Tool
            }
            "commandExecution" => {
                let actions = item
                    .get("commandActions")
                    .and_then(Json::as_array)
                    .unwrap_or(&[]);
                let kind = actions.first().and_then(|action| at(action, "type"));
                match kind.filter(|kind| actions.iter().all(|a| at(a, "type") == Some(*kind))) {
                    Some("read") => Self::Reading,
                    Some("listFiles") => Self::Listing,
                    Some("search") => Self::Searching,
                    _ => Self::Command,
                }
            }
            _ => return None,
        })
    }
}

pub(crate) struct Message {
    pub(crate) key: u64,
    pub(crate) role: Role,
    pub(crate) text: String,
    pub(crate) activity: Option<Activity>,
    pub(crate) approval: Option<Approval>,
    pub(crate) answers: Vec<AnsweredQuestion>,
    pub(crate) development: Option<Development>,
    pub(crate) turn_key: Option<u64>,
    item_id: Option<String>,
}

pub(crate) enum Development {
    Plan(Vec<Step>),
    Changes(ChangeSet),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ApprovalState {
    Pending,
    Allowed,
    Denied,
    Expired,
}

#[derive(Clone, Copy)]
enum ApprovalKind {
    Command,
    Files,
    Network,
}

pub(crate) struct Approval {
    pub(crate) key: u64,
    pub(crate) state: ApprovalState,
    kind: ApprovalKind,
    pub(crate) target: String,
    pub(crate) location: Option<String>,
    pub(crate) reason: Option<String>,
}

impl Approval {
    pub(crate) fn title(&self) -> &'static str {
        match (self.kind, self.state == ApprovalState::Pending) {
            (ApprovalKind::Command, true) => t!("agent-approve-command"),
            (ApprovalKind::Files, true) => t!("agent-approve-files"),
            (ApprovalKind::Network, true) => t!("agent-approve-network"),
            (ApprovalKind::Command, false) => t!("agent-approval-command"),
            (ApprovalKind::Files, false) => t!("agent-approval-files"),
            (ApprovalKind::Network, false) => t!("agent-approval-network"),
        }
    }

    pub(crate) fn status(&self) -> &'static str {
        match self.state {
            ApprovalState::Pending => t!("agent-awaiting-approval"),
            ApprovalState::Allowed => t!("agent-approval-allowed"),
            ApprovalState::Denied => t!("agent-activity-declined"),
            ApprovalState::Expired => t!("agent-approval-expired"),
        }
    }

    fn bytes(&self) -> usize {
        self.target.len()
            + self.location.as_ref().map_or(0, String::len)
            + self.reason.as_ref().map_or(0, String::len)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ContextUsage {
    pub(crate) used: Option<u64>,
    pub(crate) total: u64,
    pub(crate) window: Option<u64>,
    pub(crate) last_cache: Option<(u64, u64)>,
    pub(crate) thread_cache: Option<(u64, u64)>,
}

impl ContextUsage {
    fn from_notification(usage: &Json, total: &Json) -> Option<Self> {
        let last = usage.get("last");
        // Like Codex's status view, use the latest call, not the thread's cumulative total.
        Some(Self {
            used: last.and_then(|last| uint(last, "totalTokens")),
            total: uint(total, "totalTokens")?,
            window: uint(usage, "modelContextWindow").filter(|&window| window > 0),
            last_cache: last.and_then(cache_hits),
            thread_cache: cache_hits(total),
        })
    }

    pub(crate) fn fraction(self) -> Option<f32> {
        self.window
            .zip(self.used)
            .map(|(window, used)| (used.min(window) as f64 / window as f64) as f32)
    }
}

fn cache_hits(breakdown: &Json) -> Option<(u64, u64)> {
    let input = uint(breakdown, "inputTokens")?;
    let cached = uint(breakdown, "cachedInputTokens")?;
    (input > 0 && cached <= input).then_some((cached, input))
}

#[derive(Default)]
pub(crate) struct Session {
    pub(crate) history: VecDeque<Message>,
    history_pages: history::HistoryPages,
    approvals: VecDeque<(Json, Approval)>,
    user_inputs: VecDeque<(Json, UserInput)>,
    seen_user_inputs: Vec<Json>,
    pub(crate) preferences: Preferences,
    pub(crate) plan_mode: bool,
    /// Mode selection belongs to the unsent new chat, never to a resumed thread.
    mode_locked: bool,
    initialized: bool,
    thread: Option<String>,
    pub(super) title: SessionTitle,
    turn: Option<String>,
    started_turns: VecDeque<String>,
    /// 提交成功之前原文仍留在输入框；收到 turn id 才移入聊天记录。
    pending: Option<(String, String)>,
    pub(crate) queue: VecDeque<QueuedPrompt>,
    queue_seq: u64,
    queue_flight: Option<(u64, bool)>,
    queue_paused: bool,
    queue_steer_turn: Option<String>,
    stopping: bool,
    compacting: bool,
    /// At most one automatic request for a given cumulative usage snapshot.
    auto_compact_attempt: Option<u64>,
    /// A failed or ineffective compaction must not loop before the next user turn.
    auto_compact_blocked: bool,
    context_compacted: bool,
    error_notice: Option<String>,
    reported_turn_error: Option<String>,
    files: BTreeMap<String, String>,
    reported_edits: ChangeSet,
    turn_diff: Option<ChangeSet>,
    active: Vec<(String, Progress)>,
    terminal_calls: Vec<String>,
    next_activity: u64,
    turn_seq: u64,
    message_seq: u64,
    turn_started: Option<Instant>,
    turn_total_tokens: Option<u64>,
    previous_usage: Option<FinishedUsage>,
    pub(crate) context_usage: Option<ContextUsage>,
    pub(crate) tool_usage: ToolUsage,
}

struct FinishedUsage {
    id: String,
    key: u64,
    baseline: Option<u64>,
    total: Option<u64>,
}

impl Session {
    pub(crate) fn can_choose_plan(&self) -> bool {
        !self.mode_locked && self.thread.is_none() && self.history.is_empty() && !self.busy()
    }

    pub(super) fn toggle_plan(&mut self) {
        if self.can_choose_plan() {
            self.plan_mode = !self.plan_mode;
        }
    }

    pub(super) fn prompt(
        &mut self,
        root: &Path,
        text: String,
        prompt: String,
        initialize: bool,
    ) -> Vec<Json> {
        if self.queue.is_empty() {
            self.queue_paused = false;
        }
        self.mode_locked = true;
        self.pending = Some((text, prompt));
        self.turn_started = Some(Instant::now());
        if initialize {
            vec![self.initialize()]
        } else if let Some(message) = self.start_turn() {
            vec![message]
        } else if self.initialized {
            vec![self.start_thread(root)]
        } else {
            // 模型选择器已经启动了初始化；等待其响应再提交草稿。
            Vec::new()
        }
    }

    pub(in crate::app) fn initialize(&mut self) -> Json {
        self.preferences.catalog = ModelCatalog::Loading;
        request(
            INITIALIZE,
            "initialize",
            obj([
                (
                    "clientInfo",
                    obj([
                        ("name", s("ik-ide")),
                        ("title", s("Ik")),
                        ("version", s(ik_version::VERSION)),
                    ]),
                ),
                ("capabilities", obj([("experimentalApi", Json::Bool(true))])),
            ]),
        )
    }

    pub(super) fn retry_models(&mut self) -> Option<Json> {
        if !self.initialized || !matches!(self.preferences.catalog, ModelCatalog::Unavailable) {
            return None;
        }
        self.preferences.catalog = ModelCatalog::Loading;
        Some(preferences::model_request(None))
    }

    pub(crate) fn busy(&self) -> bool {
        self.waiting() || self.started() || self.compacting
    }

    pub(in crate::app) fn can_compact(&self) -> bool {
        self.connected() && !self.busy()
    }

    fn auto_compact(&mut self) -> Option<Json> {
        let usage = self.context_usage?;
        let (used, window) = (usage.used?, usage.window?);
        // Leave room for the next prompt. Never inject a second turn while
        // Codex is working; its own in-turn compaction remains authoritative.
        if window == 0
            || u128::from(used) * 10 < u128::from(window) * 9
            || self.auto_compact_attempt == Some(usage.total)
            || self.auto_compact_blocked
            || !self.can_compact()
        {
            return None;
        }
        let message = self.compact()?;
        self.auto_compact_attempt = Some(usage.total);
        Some(message)
    }

    pub(in crate::app) fn has_conversation(&self) -> bool {
        self.turn_seq > 0
    }

    pub(super) fn compact(&mut self) -> Option<Json> {
        if !self.can_compact() {
            return None;
        }
        let thread = self.thread.as_deref()?;
        self.compacting = true;
        self.auto_compact_blocked = true;
        self.turn_started = Some(Instant::now());
        Some(request(
            THREAD_COMPACT,
            "thread/compact/start",
            obj([("threadId", s(thread))]),
        ))
    }

    pub(super) fn awaiting_compaction(&self) -> bool {
        self.compacting && !self.started()
    }

    pub(crate) fn waiting(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn started(&self) -> bool {
        self.turn.is_some()
    }

    pub(super) fn connected(&self) -> bool {
        self.thread.is_some()
    }

    pub(super) fn reusable(&self) -> bool {
        self.initialized || matches!(self.preferences.catalog, ModelCatalog::Loading)
    }

    pub(super) fn initialized(&self) -> bool {
        self.initialized
    }

    pub(super) fn sync_connection(&mut self, connection: &Self) {
        self.initialized = connection.initialized;
        self.preferences.catalog = connection.preferences.catalog;
        self.preferences.models = connection.preferences.models.clone();
    }

    pub(super) fn queued_prompt(&self, root: &Path) -> Option<Json> {
        (self.initialized && self.waiting())
            .then(|| self.start_turn().unwrap_or_else(|| self.start_thread(root)))
    }

    pub(super) fn cancel_queued_prompt(&mut self) {
        self.pause_queue();
        self.pending = None;
        self.finish_turn(None);
    }

    pub(super) fn thread_id(&self) -> Option<&str> {
        self.thread.as_deref()
    }

    pub(crate) fn active_turn(&self) -> Option<u64> {
        self.started().then_some(self.turn_seq)
    }

    pub(super) fn sent_text(&self) -> Option<&str> {
        self.history
            .back()
            .and_then(|m| matches!(m.role, Role::User).then_some(m.text.as_str()))
    }

    pub(super) fn title_seed(&self) -> Option<(&str, &str)> {
        if self.active_turn() != Some(1) || self.title.name().is_some() {
            return None;
        }
        Some((self.thread_id()?, self.sent_text()?))
    }

    pub(crate) fn progress(&self) -> Option<Progress> {
        if self.stopping {
            Some(Progress::Stopping)
        } else if self.approval().is_some() {
            Some(Progress::Approval)
        } else if self.user_input().is_some() {
            Some(Progress::UserInput)
        } else if self.compacting
            || self
                .active
                .iter()
                .any(|(_, progress)| *progress == Progress::Compacting)
        {
            Some(Progress::Compacting)
        } else if self.waiting() {
            Some(if self.connected() {
                Progress::Sending
            } else {
                Progress::Starting
            })
        } else if self.started() {
            Some(
                self.active
                    .last()
                    .map_or(Progress::Working, |(_, progress)| *progress),
            )
        } else {
            None
        }
    }

    pub(super) fn waiting_for_terminal(&self) -> bool {
        self.started()
            && !self.stopping
            && self.approval().is_none()
            && self.user_input().is_none()
            && self.active.iter().any(|(_, progress)| {
                matches!(
                    progress,
                    Progress::Command | Progress::Reading | Progress::Listing | Progress::Searching
                )
            })
    }

    pub(crate) fn transcript_progress(&self) -> Option<Progress> {
        match self.progress()? {
            Progress::Replying
                if self.active.last().is_some_and(|(id, _)| {
                    self.history.iter().rev().any(|message| {
                        matches!(message.role, Role::Codex)
                            && message.item_id.as_deref() == Some(id.as_str())
                            && !message.text.trim().is_empty()
                    })
                }) =>
            {
                None
            }
            Progress::Approval
            | Progress::UserInput
            | Progress::ViewingImage
            | Progress::Reading
            | Progress::Listing
            | Progress::Searching
            | Progress::Writing
            | Progress::Command
            | Progress::Tool
            | Progress::WebSearch
            | Progress::OpenWebPage
            | Progress::FindInPage => None,
            Progress::Working
                if self
                    .history
                    .back()
                    .is_some_and(|m| matches!(m.role, Role::Codex)) =>
            {
                None
            }
            progress => Some(progress),
        }
    }

    fn start_item(&mut self, id: &str, progress: Progress) -> bool {
        if self.active.iter().any(|(active, _)| active == id) {
            return false;
        }
        if self.active.len() == 32 {
            self.active.remove(0);
        }
        self.active.push((id.to_owned(), progress));
        true
    }

    pub(crate) fn approval(&self) -> Option<&Approval> {
        self.approvals.front().map(|(_, approval)| approval)
    }

    pub(crate) fn user_input(&self) -> Option<&UserInput> {
        self.user_inputs.front().map(|(_, form)| form)
    }

    pub(crate) fn user_input_mut(&mut self) -> Option<&mut UserInput> {
        self.user_inputs.front_mut().map(|(_, form)| form)
    }

    pub(super) fn answer_user_input(&mut self, key: u64) -> Option<(Json, Vec<AnsweredQuestion>)> {
        let (id, form) = self.user_inputs.front()?;
        if self.stopping || form.key != key {
            return None;
        }
        let submission = form.submission(id.clone())?;
        self.user_inputs.pop_front();
        Some(submission)
    }

    pub(super) fn record_answers(&mut self, answers: Vec<AnsweredQuestion>) {
        let key = self.next_message();
        self.history.push_back(Message {
            key,
            role: Role::Answered,
            text: String::new(),
            activity: None,
            approval: None,
            answers,
            development: None,
            turn_key: self.active_turn(),
            item_id: None,
        });
    }

    pub(super) fn resolve(&mut self, key: u64, allow: bool) -> Option<Json> {
        if self.stopping || self.approval()?.key != key {
            return None;
        }
        let (id, mut approval) = self.approvals.pop_front()?;
        approval.state = if allow {
            ApprovalState::Allowed
        } else {
            ApprovalState::Denied
        };
        self.record_approval(approval);
        Some(decision(id, if allow { "accept" } else { "decline" }))
    }

    fn record_approval(&mut self, approval: Approval) {
        let key = self.next_message();
        self.history.push_back(Message {
            key,
            role: Role::Activity,
            text: String::new(),
            activity: None,
            approval: Some(approval),
            answers: Vec::new(),
            development: None,
            turn_key: self.active_turn(),
            item_id: None,
        });
    }

    pub(super) fn interrupt(&mut self) -> Option<Json> {
        if self.stopping {
            return None;
        }
        let (thread, turn) = (self.thread.as_ref()?, self.turn.as_ref()?);
        self.stopping = true;
        self.user_inputs.clear();
        Some(request(
            TURN_INTERRUPT,
            "turn/interrupt",
            obj([("threadId", s(thread)), ("turnId", s(turn))]),
        ))
    }

    pub(super) fn disconnected(&mut self) {
        self.disconnect_history();
        self.pause_queue();
        self.thread = None;
        self.initialized = false;
        self.preferences.disconnect();
        self.pending = None;
        self.finish_turn(None);
        self.previous_usage = None;
        self.context_usage = None;
        self.auto_compact_attempt = None;
        self.auto_compact_blocked = false;
    }

    fn finish_turn(&mut self, completed_at: Option<i64>) {
        self.tool_usage.finish_turn();
        self.reported_turn_error = None;
        self.user_inputs.clear();
        self.seen_user_inputs.clear();
        self.finish_activities(ActivityState::Unknown);
        while let Some((_, mut approval)) = self.approvals.pop_front() {
            approval.state = ApprovalState::Expired;
            self.record_approval(approval);
        }
        let started = self.turn_started.take();
        let total = self.turn_total_tokens.take();
        if let Some(id) = self.turn.clone() {
            let baseline = self.usage_baseline();
            if let Some(started) = started {
                let (_, _, _, h, m, s) = completed_at
                    .map_or_else(crate::system::local_time, crate::system::local_time_at);
                self.add(
                    Role::Timing {
                        elapsed: started.elapsed(),
                        clock: (h, m, s),
                        tokens: turn_tokens(total, baseline),
                    },
                    "",
                );
            }
            self.previous_usage = Some(FinishedUsage {
                id,
                key: self.turn_seq,
                baseline,
                total,
            });
            let edits = std::mem::take(&mut self.reported_edits);
            let changes = self.turn_diff.take().unwrap_or(edits);
            if !changes.is_empty() {
                self.push_development(Development::Changes(changes));
            }
        }
        for message in self
            .history
            .iter_mut()
            .rev()
            .take_while(|message| message.turn_key == Some(self.turn_seq))
        {
            message.item_id = None;
        }
        self.turn = None;
        self.stopping = false;
        self.compacting = false;
        self.context_compacted = false;
        self.files.clear();
        self.active.clear();
    }

    fn usage_baseline(&self) -> Option<u64> {
        // Ik starts a new thread, never resumes one. A turn with no snapshot
        // leaves the next turn's baseline unknown, not zero.
        self.previous_usage
            .as_ref()
            .map_or(Some(0), |usage| usage.total)
    }

    fn update_token_usage(&mut self, params: &Json) -> bool {
        let Some(id) = at(params, "turnId") else {
            return false;
        };
        let Some(snapshot) = params.get("tokenUsage") else {
            return false;
        };
        let Some(breakdown) = snapshot.get("total") else {
            return false;
        };
        let Some(total) = uint(breakdown, "totalTokens") else {
            return false;
        };
        let context = ContextUsage::from_notification(snapshot, breakdown);
        // total is cumulative across the thread; last is just the latest model
        // call and can repeat in multiple notifications.
        if self.turn.as_deref() == Some(id) {
            if total
                >= self
                    .turn_total_tokens
                    .or(self.usage_baseline())
                    .unwrap_or(0)
            {
                self.turn_total_tokens = Some(total);
                return self.update_context_usage(context);
            }
            return false;
        }
        let Some(usage) = &mut self.previous_usage else {
            return false;
        };
        if usage.id != id
            || total < usage.total.or(usage.baseline).unwrap_or(0)
            || self.turn_total_tokens.is_some_and(|next| total > next)
        {
            return false;
        }
        usage.total = Some(total);
        let tokens = turn_tokens(usage.total, usage.baseline);
        let timing_changed = self
            .history
            .iter_mut()
            .rev()
            .find(|m| m.turn_key == Some(usage.key) && matches!(m.role, Role::Timing { .. }))
            .is_some_and(|message| {
                if let Role::Timing { tokens: shown, .. } = &mut message.role
                    && *shown != tokens
                {
                    *shown = tokens;
                    true
                } else {
                    false
                }
            });
        // A late notification may update the earlier turn's timing, but cannot
        // replace an already reported context snapshot from the newer turn.
        let context_changed =
            self.turn_total_tokens.is_none() && self.update_context_usage(context);
        timing_changed || context_changed
    }

    fn update_context_usage(&mut self, context: Option<ContextUsage>) -> bool {
        let Some(mut next) = context else {
            return false;
        };
        if let Some(previous) = self.context_usage {
            if next.total < previous.total {
                return false;
            }
            if next.total == previous.total
                && (previous.used.is_some() || self.auto_compact_attempt == Some(next.total))
            {
                // A repeated cumulative snapshot is not a new model call.
                next.used = previous.used;
                next.last_cache = previous.last_cache;
            }
            // Notifications may omit fields. Keep the last known value instead
            // of making the panel blink/reset when a new turn begins.
            next.used = next.used.or(previous.used);
            next.window = next.window.or(previous.window);
            next.last_cache = next.last_cache.or(previous.last_cache);
            next.thread_cache = next.thread_cache.or(previous.thread_cache);
        }
        if self.context_usage == Some(next) {
            return false;
        }
        self.context_usage = Some(next);
        true
    }

    fn record_compaction(&mut self) -> bool {
        if self.context_compacted {
            return false;
        }
        self.context_compacted = true;
        self.auto_compact_blocked = true;
        self.add(Role::Activity, t!("agent-compacted"));
        if let Some(usage) = &mut self.context_usage {
            // A completed compaction invalidates occupancy, not lifetime usage.
            // Wait for a newer token snapshot rather than showing a made-up 0%.
            usage.used = None;
            usage.last_cache = None;
            self.auto_compact_attempt = Some(usage.total);
        }
        true
    }

    fn finish_activities(&mut self, state: ActivityState) {
        for activity in self
            .history
            .iter_mut()
            .filter_map(|message| message.activity.as_mut())
        {
            if activity.state == ActivityState::Running {
                activity.state = state;
            }
        }
    }

    fn record_activity(&mut self, id: &str, item: &Json, completed: bool) -> bool {
        // 实时事件和历史回放共用入口。只展示已落盘的图片，不将内联数据写入消息。
        if completed
            && at(item, "type") == Some("imageGeneration")
            && at(item, "status") == Some("completed")
            && let Some(path) = at(item, "savedPath")
            && Path::new(path).is_absolute()
            && !path.chars().any(char::is_control)
            && !self
                .history
                .iter()
                .any(|m| m.item_id.as_deref() == Some(id))
        {
            let path = path
                .replace('\\', "/")
                .replace('%', "%25")
                .replace('#', "%23")
                .replace('?', "%3F")
                .replace('<', "%3C")
                .replace('>', "%3E");
            self.push(
                Role::Codex,
                format!("![image](<{path}>)"),
                Some(id.to_owned()),
            );
            return true;
        }
        let Some(activity) = Activity::from_item(self.next_activity, item, completed) else {
            return false;
        };
        let activity = if let Some(previous) = self.history.iter_mut().rev().find_map(|message| {
            (message.item_id.as_deref() == Some(id))
                .then_some(message.activity.as_mut())
                .flatten()
        }) {
            if !completed || previous.state != ActivityState::Running {
                return false;
            }
            previous.update(activity);
            previous
        } else {
            self.next_activity += 1;
            let key = self.next_message();
            self.history.push_back(Message {
                key,
                role: Role::Activity,
                text: String::new(),
                item_id: Some(id.to_owned()),
                activity: Some(activity),
                approval: None,
                answers: Vec::new(),
                development: None,
                turn_key: self.active_turn(),
            });
            self.history.back_mut().unwrap().activity.as_mut().unwrap()
        };
        if activity.state == ActivityState::Completed {
            self.reported_edits
                .record(&activity.edits, activity.edits_omitted);
        }
        true
    }

    fn activity_progress(&mut self, method: &str, params: &Json) -> bool {
        let tool = method == "item/mcpToolCall/progress";
        let field = if tool { "message" } else { "delta" };
        let (Some(id), Some(text)) = (at(params, "itemId"), at(params, field)) else {
            return false;
        };
        let Some(activity) = self.history.iter_mut().rev().find_map(|message| {
            (message.item_id.as_deref() == Some(id))
                .then_some(message.activity.as_mut())
                .flatten()
        }) else {
            return false;
        };
        if activity.state != ActivityState::Running {
            return false;
        }
        match activity.kind {
            Progress::Tool if tool => activity.show_tool_progress(text),
            Progress::Command | Progress::Reading | Progress::Listing | Progress::Searching
                if !tool =>
            {
                activity.append_command_output(text)
            }
            _ => false,
        }
    }

    pub(in crate::app) fn add(&mut self, role: Role, text: impl Into<String>) {
        self.push(role, text.into(), None);
    }

    fn push(&mut self, role: Role, text: String, item_id: Option<String>) {
        let key = self.next_message();
        self.history.push_back(Message {
            key,
            role,
            text,
            item_id,
            activity: None,
            approval: None,
            answers: Vec::new(),
            development: None,
            turn_key: self.active_turn(),
        });
    }

    fn push_development(&mut self, development: Development) {
        let key = self.next_message();
        self.history.push_back(Message {
            key,
            role: Role::Activity,
            text: String::new(),
            activity: None,
            approval: None,
            answers: Vec::new(),
            development: Some(development),
            turn_key: self.active_turn(),
            item_id: None,
        });
    }

    fn update_plan(&mut self, params: &Json) -> bool {
        let Some(steps) = development::plan(params) else {
            return false;
        };
        let turn = self.active_turn();
        if let Some(index) = self.history.iter().rposition(|m| {
            m.turn_key == turn && matches!(m.development, Some(Development::Plan(_)))
        }) {
            let message = &mut self.history[index];
            if matches!(&message.development, Some(Development::Plan(previous)) if *previous == steps)
            {
                return false;
            }
            if steps.is_empty() {
                self.history.remove(index);
            } else {
                message.development = Some(Development::Plan(steps));
            }
        } else if !steps.is_empty() {
            self.push_development(Development::Plan(steps));
        } else {
            return false;
        }
        true
    }

    fn next_message(&mut self) -> u64 {
        self.message_seq += 1;
        self.message_seq
    }

    fn report_error(&mut self, text: impl Into<String>, in_transcript: bool) {
        let text = text.into();
        if in_transcript {
            self.add(Role::Error, text.clone());
        }
        self.error_notice = Some(text);
    }

    /// 返回协议应答、是否有界面状态变化，以及需要交给 IDE 通知系统的错误。
    pub(super) fn receive(
        &mut self,
        root: &Path,
        value: &Json,
    ) -> (Vec<Json>, bool, Option<String>) {
        self.receive_message(Some(root), value)
    }

    pub(super) fn receive_connection(&mut self, value: &Json) -> (Vec<Json>, bool, Option<String>) {
        self.receive_message(None, value)
    }

    fn receive_message(
        &mut self,
        root: Option<&Path>,
        value: &Json,
    ) -> (Vec<Json>, bool, Option<String>) {
        if value.get("id").and_then(Json::as_number) == Some(f64::from(HISTORY_PAGE)) {
            let (messages, changed) = self.receive_history(value);
            return (messages, changed, self.error_notice.take());
        }
        let (mut messages, changed) = self.handle_message(root, value);
        if self.error_notice.is_some() && !self.busy() {
            self.pause_queue();
        }
        let eligible = match at(value, "method") {
            Some("thread/tokenUsage/updated") => true,
            Some("turn/completed") => {
                value
                    .get("params")
                    .and_then(|params| params.get("turn"))
                    .and_then(|turn| at(turn, "status"))
                    == Some("completed")
            }
            _ => value.get("id").and_then(Json::as_number) == Some(f64::from(queue::TURN_STEER)),
        };
        if root.is_some()
            && changed
            && eligible
            && value.get("params").and_then(|p| at(p, "threadId")) == self.thread.as_deref()
            && let Some(message) = self.auto_compact()
        {
            messages.push(message);
        }
        if changed
            && self.error_notice.is_none()
            && eligible
            && let Some(root) = root
            && let Some(message) = self.advance_queue(root)
        {
            messages.push(message);
        }
        (messages, changed, self.error_notice.take())
    }

    fn handle_message(&mut self, root: Option<&Path>, value: &Json) -> (Vec<Json>, bool) {
        if let Some(method) = at(value, "method") {
            let Some(params) = value.get("params") else {
                return (Vec::new(), false);
            };
            return match value.get("id") {
                Some(id) => self.server_request(method, id, params),
                None => (Vec::new(), self.notification(method, params)),
            };
        }
        let Some(id) = value.get("id").and_then(Json::as_number) else {
            return (Vec::new(), false);
        };
        if id == f64::from(THREAD_UNSUBSCRIBE) {
            if let Some(error) = value.get("error") {
                self.report_error(
                    error_message(error).unwrap_or(t!("agent-protocol-error")),
                    false,
                );
            }
            return (Vec::new(), false);
        }
        if id == f64::from(MODEL_LIST) && matches!(self.preferences.catalog, ModelCatalog::Loading)
        {
            let next = self.preferences.receive_models(value);
            if matches!(self.preferences.catalog, ModelCatalog::Unavailable) {
                let detail = value
                    .get("error")
                    .and_then(error_message)
                    .unwrap_or(t!("agent-protocol-error"));
                self.report_error(detail, false);
            }
            return (next.into_iter().collect(), true);
        }
        if id != f64::from(INITIALIZE)
            && id != f64::from(THREAD_START)
            && id != f64::from(TURN_START)
            && id != f64::from(TURN_INTERRUPT)
            && id != f64::from(THREAD_COMPACT)
            && id != f64::from(queue::TURN_STEER)
        {
            return (Vec::new(), false);
        }
        let id = id as u32;
        if id == queue::TURN_STEER {
            return self.receive_steer(value);
        }
        if id == THREAD_COMPACT && !self.compacting {
            return (Vec::new(), false);
        }
        if value.get("error").is_some() || !matches!(value.get("result"), Some(Json::Object(_))) {
            let detail = value
                .get("error")
                .and_then(error_message)
                .unwrap_or(t!("agent-protocol-error"));
            if id == INITIALIZE {
                let waiting = self.waiting();
                self.disconnected();
                self.report_error(detail, waiting);
                return (Vec::new(), true);
            }
            self.report_error(detail, true);
            if id == TURN_INTERRUPT {
                self.stopping = false;
            } else {
                self.pause_queue();
                self.pending = None;
                self.finish_turn(None);
            }
            return (Vec::new(), true);
        }
        let Some(result) = value.get("result") else {
            return (Vec::new(), false);
        };
        match id {
            INITIALIZE
                if !self.initialized
                    && matches!(self.preferences.catalog, ModelCatalog::Loading) =>
            {
                self.initialized = true;
                let mut messages = vec![obj([("method", s("initialized"))])];
                if self.waiting()
                    && let Some(root) = root
                {
                    messages.push(self.start_thread(root));
                }
                messages.push(preferences::model_request(None));
                (messages, false)
            }
            THREAD_START if self.waiting() => {
                if !self.preferences.permission.accepts(result) {
                    self.pending = None;
                    self.report_error(t!("agent-policy-error"), true);
                    return (Vec::new(), true);
                }
                if result
                    .get("thread")
                    .and_then(|thread| at(thread, "cwd"))
                    .is_some_and(|cwd| Some(Path::new(cwd)) != root)
                {
                    self.cancel_queued_prompt();
                    self.report_error(t!("agent-protocol-error"), true);
                    return (Vec::new(), true);
                }
                if let Some(thread) = result.get("thread") {
                    self.thread = at(thread, "id").map(str::to_owned);
                    if self.thread.is_some() {
                        self.title.update_from_thread(thread);
                    }
                }
                self.preferences.default_model = at(result, "model")
                    .filter(|m| !m.is_empty())
                    .map(str::to_owned);
                self.preferences.configured_effort = at(result, "reasoningEffort")
                    .filter(|effort| preferences::valid_effort(effort))
                    .map(str::to_owned);
                if let Some(message) = self.start_turn() {
                    return (vec![message], false);
                }
                self.pending = None;
                self.report_error(t!("agent-protocol-error"), true);
                (Vec::new(), true)
            }
            TURN_START if self.waiting() => {
                let started = result.get("turn").and_then(|turn| at(turn, "id"));
                if let Some(id) = started {
                    if self.started_turns.iter().any(|started| started == id) {
                        return (Vec::new(), false);
                    }
                    self.begin_turn(id);
                } else {
                    self.pending = None;
                    self.report_error(t!("agent-protocol-error"), true);
                }
                (Vec::new(), true)
            }
            _ => (Vec::new(), false),
        }
    }

    fn start_thread(&self, root: &Path) -> Json {
        let permission = self.preferences.permission;
        request(
            THREAD_START,
            "thread/start",
            obj([
                ("cwd", s(&root.to_string_lossy())),
                ("sandbox", s(permission.thread_sandbox())),
                ("approvalPolicy", s(permission.approval_policy())),
                ("approvalsReviewer", s("user")),
                (
                    "dynamicTools",
                    Json::Array(vec![super::terminal::tool_spec()]),
                ),
            ]),
        )
    }

    fn start_turn(&self) -> Option<Json> {
        let (text, prompt) = self.pending.as_ref()?;
        let permission = self.preferences.permission;
        let mut params = obj([
            ("threadId", s(self.thread.as_ref()?)),
            ("model", self.preferences.turn_model()),
            ("effort", self.preferences.turn_effort()),
            ("sandboxPolicy", permission.sandbox_policy()),
            ("approvalPolicy", s(permission.approval_policy())),
            ("approvalsReviewer", s("user")),
            ("input", super::images::input(prompt, text)),
        ]);
        if self.plan_mode {
            // Use the server's built-in Plan instructions, with the actual selected model.
            // A missing model must fail closed rather than silently send a normal turn.
            let mode = obj([
                ("mode", s("plan")),
                (
                    "settings",
                    obj([
                        ("model", s(self.preferences.model_id()?)),
                        ("reasoning_effort", self.preferences.turn_effort()),
                        ("developer_instructions", Json::Null),
                    ]),
                ),
            ]);
            if let Json::Object(ref mut fields) = params {
                fields.insert("collaborationMode".into(), mode);
            }
        }
        Some(request(TURN_START, "turn/start", params))
    }

    fn begin_turn(&mut self, id: &str) {
        if self.pending.is_some() || self.awaiting_compaction() {
            self.started_turns.push_back(id.to_owned());
            self.history_pages.loaded.insert(id.to_owned());
            if self.started_turns.len() > MAX_RECENT_TURN_IDS {
                self.started_turns.pop_front();
            }
        }
        if let Some((text, _)) = self.pending.take() {
            self.accept_queued_start();
            self.auto_compact_blocked = false;
            self.terminal_calls.clear();
            self.turn_seq += 1;
            self.turn = Some(id.to_owned());
            self.add(Role::User, text);
        } else if self.awaiting_compaction() {
            // The compact RPC acknowledges queuing with {}, not a turn ID.
            self.turn_seq += 1;
            self.turn = Some(id.to_owned());
        }
    }

    #[cfg(test)]
    pub(in crate::app) fn begin_test_turn(&mut self, text: &str) {
        self.begin_test_turn_in(text, "fixture");
    }

    #[cfg(test)]
    pub(in crate::app) fn begin_test_turn_in(&mut self, text: &str, thread: &str) {
        self.thread = Some(thread.into());
        self.prompt(Path::new("."), text.into(), text.into(), false);
        self.begin_turn(thread);
    }

    #[cfg(test)]
    pub(in crate::app) fn set_test_title(&mut self, title: &str) {
        self.title.set_name(Some(title));
    }
}

pub(super) fn s(text: &str) -> Json {
    Json::String(text.to_owned())
}

fn utf8_end(text: &str, limit: usize) -> usize {
    let mut end = limit.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    end
}

pub(super) fn at<'a>(json: &'a Json, name: &str) -> Option<&'a str> {
    json.get(name).and_then(Json::as_str)
}

pub(super) fn error_message(error: &Json) -> Option<&str> {
    at(error, "message").filter(|text| !text.trim().is_empty())
}

fn turn_error(error: &Json) -> Option<String> {
    let message = error_message(error)?;
    Some(
        match at(error, "additionalDetails").filter(|detail| !detail.trim().is_empty()) {
            Some(detail) => format!("{message}\n{detail}"),
            None => message.to_owned(),
        },
    )
}

fn uint(json: &Json, name: &str) -> Option<u64> {
    let value = json.get(name)?.as_number()?;
    // JSON numbers in Ik are f64; only accept exactly representable integers.
    ((0.0..9_007_199_254_740_992.0).contains(&value) && value.fract() == 0.0)
        .then_some(value as u64)
}

fn turn_tokens(total: Option<u64>, baseline: Option<u64>) -> Option<u64> {
    total?.checked_sub(baseline?)
}

pub(super) fn obj<const N: usize>(properties: [(&str, Json); N]) -> Json {
    Json::object(properties)
}

pub(super) fn request(id: u32, method: &str, params: Json) -> Json {
    obj([
        ("id", Json::Number(f64::from(id))),
        ("method", s(method)),
        ("params", params),
    ])
}

fn decision(id: Json, result: &str) -> Json {
    obj([("id", id), ("result", obj([("decision", s(result))]))])
}

#[cfg(test)]
mod tests;
