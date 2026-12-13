use super::*;

fn started(plan: bool) -> (Session, Json) {
    let mut session = Session::default();
    session.initialize();
    session.initialized = true;
    if plan {
        session.toggle_plan();
    }
    let requests = session.prompt(
        Path::new("workspace"),
        "Plan this".into(),
        "Plan this".into(),
        false,
    );
    assert_eq!(at(&requests[0], "method"), Some("thread/start"));
    assert!(!session.can_choose_plan());
    let reply = Json::parse(r#"{"id":2,"result":{"thread":{"id":"t"},"model":"fixture-model","reasoningEffort":"high","sandbox":{"type":"workspaceWrite"},"approvalPolicy":"on-request"}}"#).unwrap();
    let requests = session.receive(Path::new("workspace"), &reply).0;
    assert_eq!(at(&requests[0], "method"), Some("turn/start"));
    (session, requests[0].clone())
}

#[test]
fn plan_mode_uses_builtin_instructions_and_keeps_model_effort_and_permissions() {
    let (mut session, request) = started(true);
    let params = request.get("params").unwrap();
    let mode = params.get("collaborationMode").unwrap();
    assert_eq!(at(mode, "mode"), Some("plan"));
    let settings = mode.get("settings").unwrap();
    assert_eq!(at(settings, "model"), Some("fixture-model"));
    assert_eq!(at(settings, "reasoning_effort"), Some("high"));
    assert!(matches!(
        settings.get("developer_instructions"),
        Some(Json::Null)
    ));
    assert_eq!(at(params, "approvalPolicy"), Some("on-request"));
    assert_eq!(
        at(params.get("sandboxPolicy").unwrap(), "type"),
        Some("workspaceWrite")
    );
    assert_eq!(
        at(&params.get("input").unwrap().as_array().unwrap()[0], "text"),
        Some("Plan this")
    );
    session.toggle_plan();
    assert!(session.plan_mode, "the first send locks the selected mode");
    session.receive(
        Path::new("workspace"),
        &Json::parse(r#"{"id":3,"result":{"turn":{"id":"first"}}}"#).unwrap(),
    );
    session.receive(Path::new("workspace"), &Json::parse(r#"{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"first","status":"completed"}}}"#).unwrap());
    let next = session.prompt(
        Path::new("workspace"),
        "Refine it".into(),
        "Refine it".into(),
        false,
    );
    assert_eq!(
        at(
            next[0]
                .get("params")
                .unwrap()
                .get("collaborationMode")
                .unwrap(),
            "mode"
        ),
        Some("plan")
    );
}

#[test]
fn normal_mode_and_toggling_off_preserve_existing_requests() {
    let (_, normal) = started(false);
    assert!(
        normal
            .get("params")
            .unwrap()
            .get("collaborationMode")
            .is_none()
    );
    let mut session = Session::default();
    session.toggle_plan();
    session.toggle_plan();
    assert!(!session.plan_mode);
    assert!(session.can_choose_plan());
}

#[test]
fn cancellation_and_disconnect_never_unlock_a_submitted_chat() {
    let (mut session, _) = started(true);
    session.cancel_queued_prompt();
    session.disconnected();
    assert!(!session.can_choose_plan());
    session.toggle_plan();
    assert!(session.plan_mode);
    session.clear_conversation();
    assert!(session.can_choose_plan());
    assert!(!session.plan_mode);
}

#[test]
fn empty_resumed_chats_never_offer_mode_selection_and_restore_plan_mode() {
    for mode in ["plan", "default"] {
        let mut session = Session::default();
        let reply = Json::parse(&format!(r#"{{"thread":{{"id":"saved","cwd":"workspace","turns":[]}},"collaborationMode":{{"mode":"{mode}"}},"model":"fixture-model","sandbox":{{"type":"workspaceWrite"}},"approvalPolicy":"on-request"}}"#)).unwrap();
        session
            .resume(
                &reply,
                Path::new("workspace"),
                "saved",
                Permission::Workspace,
                SessionTitle::default(),
            )
            .unwrap();
        assert!(!session.can_choose_plan());
        assert_eq!(session.plan_mode, mode == "plan");
        session.disconnected();
        assert!(!session.can_choose_plan());
    }
}

#[test]
fn plan_without_a_model_never_falls_back_to_execution_mode() {
    let mut session = Session::default();
    session.toggle_plan();
    session.thread = Some("t".into());
    session.pending = Some(("Plan this".into(), "Plan this".into()));
    assert!(session.start_turn().is_none());
}

fn plan_event(session: &mut Session, value: &str) -> bool {
    session
        .receive(Path::new("workspace"), &Json::parse(value).unwrap())
        .1
}

#[test]
fn proposed_plan_streams_and_completion_keeps_the_full_text_once() {
    let mut session = Session::default();
    session.begin_test_turn_in("Plan this", "t");
    assert!(plan_event(
        &mut session,
        r#"{"method":"item/started","params":{"threadId":"t","turnId":"t","item":{"type":"plan","id":"p","text":""}}}"#
    ));
    assert_eq!(session.progress(), Some(Progress::Planning));
    for delta in ["# 接入方案\n", "\n复用现有界面。"] {
        let event = obj([
            ("method", s("item/plan/delta")),
            (
                "params",
                obj([
                    ("threadId", s("t")),
                    ("turnId", s("t")),
                    ("itemId", s("p")),
                    ("delta", s(delta)),
                ]),
            ),
        ]);
        assert!(session.receive(Path::new("workspace"), &event).1);
    }
    assert_eq!(
        session.history.back().unwrap().text,
        "# 接入方案\n\n复用现有界面。"
    );
    let done = r##"{"method":"item/completed","params":{"threadId":"t","turnId":"t","item":{"type":"plan","id":"p","text":"# 接入方案\n\n复用现有界面。\n验证审批和恢复。"}}}"##;
    assert!(plan_event(&mut session, done));
    plan_event(&mut session, done);
    assert!(plan_event(
        &mut session,
        r#"{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"t","status":"completed"}}}"#
    ));
    let replies = session
        .history
        .iter()
        .filter(|m| matches!(m.role, Role::Codex))
        .collect::<Vec<_>>();
    assert_eq!(replies.len(), 1);
    assert_eq!(
        replies[0].text,
        "# 接入方案\n\n复用现有界面。\n验证审批和恢复。"
    );
    assert!(!session.busy());
}

#[test]
fn proposed_plan_completed_without_deltas_is_visible() {
    let mut session = Session::default();
    session.begin_test_turn_in("Plan this", "t");
    assert!(plan_event(
        &mut session,
        r##"{"method":"item/completed","params":{"threadId":"t","turnId":"t","item":{"type":"plan","id":"p","text":"# 完整计划\n\n1. 检查\n2. 验证"}}}"##
    ));
    assert!(matches!(session.history.back().unwrap().role, Role::Codex));
    assert_eq!(
        session.history.back().unwrap().text,
        "# 完整计划\n\n1. 检查\n2. 验证"
    );
}

#[test]
fn proposed_plan_deltas_reject_other_threads_and_stale_turns() {
    let mut session = Session::default();
    session.begin_test_turn_in("Plan this", "t");
    for event in [
        r#"{"method":"item/plan/delta","params":{"threadId":"other","turnId":"t","itemId":"p","delta":"wrong thread"}}"#,
        r#"{"method":"item/plan/delta","params":{"threadId":"t","turnId":"old","itemId":"p","delta":"old turn"}}"#,
    ] {
        assert!(!plan_event(&mut session, event));
    }
    assert!(plan_event(
        &mut session,
        r#"{"method":"item/plan/delta","params":{"threadId":"t","turnId":"t","itemId":"p","delta":"Only this plan"}}"#
    ));
    assert_eq!(session.progress(), Some(Progress::Planning));
    assert_eq!(session.history.back().unwrap().text, "Only this plan");
}

#[test]
fn proposed_plan_is_restored_with_surrounding_messages() {
    let mut session = Session::default();
    session.replay_turn(&Json::parse(r##"{"id":"saved","items":[{"type":"agentMessage","id":"intro","text":"检查完毕。"},{"type":"plan","id":"p","text":"# 已保存计划\n\n复用原生协议。"}]}"##).unwrap());
    let replies = session
        .history
        .iter()
        .filter(|m| matches!(m.role, Role::Codex))
        .map(|m| m.text.as_str())
        .collect::<Vec<_>>();
    assert_eq!(replies, ["检查完毕。", "# 已保存计划\n\n复用原生协议。"]);
    assert!(!session.busy());
}

#[test]
fn proposed_plan_restores_from_resume_and_older_history() {
    let mut session = Session::default();
    let result = Json::parse(r#"{"sandbox":{"type":"workspaceWrite"},"approvalPolicy":"on-request","collaborationMode":{"mode":"plan"},"thread":{"id":"saved","cwd":"workspace"},"initialTurnsPage":{"nextCursor":"older","data":[{"id":"latest","items":[{"type":"plan","id":"p2","text":"Revised plan"}]}]}}"#).unwrap();
    session
        .resume(
            &result,
            Path::new("workspace"),
            "saved",
            Permission::Workspace,
            SessionTitle::default(),
        )
        .unwrap();
    assert!(session.plan_mode);
    assert!(session.history_request(false).is_some());
    assert!(plan_event(
        &mut session,
        r#"{"id":14,"result":{"nextCursor":null,"data":[{"id":"first","items":[{"type":"plan","id":"p1","text":"Original plan"}]}]}}"#
    ));
    let replies = session
        .history
        .iter()
        .filter(|m| matches!(m.role, Role::Codex))
        .map(|m| m.text.as_str())
        .collect::<Vec<_>>();
    assert_eq!(replies, ["Original plan", "Revised plan"]);
    assert!(!session.busy());
}
