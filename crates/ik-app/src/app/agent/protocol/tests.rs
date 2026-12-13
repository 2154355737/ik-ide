//! 会话协议回归测试。
use super::*;

const SAFE_THREAD: &str = r#"{"id":2,"result":{"thread":{"id":"t"},"model":"default-model","sandbox":{"type":"workspaceWrite"},"approvalPolicy":"on-request","approvalsReviewer":"user"}}"#;

fn receive(session: &mut Session, json: &str) -> Vec<Json> {
    session
        .receive(Path::new("workspace"), &Json::parse(json).unwrap())
        .0
}

#[test]
fn turn_plans_replace_in_place_and_do_not_take_updates_from_other_turns() {
    let mut session = Session::default();
    session.begin_test_turn("Implement");
    let update = |session: &mut Session, turn: &str, status: &str| {
        receive(
            session,
            &format!(
                r#"{{"method":"turn/plan/updated","params":{{"threadId":"fixture","turnId":"{turn}","plan":[{{"step":"Check the files","status":"{status}"}}]}}}}"#
            ),
        );
    };
    update(&mut session, "fixture", "inProgress");
    let key = session.history.back().unwrap().key;
    session.add(Role::Codex, "Working");
    update(&mut session, "fixture", "completed");
    update(&mut session, "stale", "pending");
    assert_eq!(session.history.len(), 3);
    let message = &session.history[1];
    assert_eq!(message.key, key);
    let Some(Development::Plan(steps)) = &message.development else {
        panic!("missing plan")
    };
    assert_eq!(steps[0].state, StepState::Completed);
    receive(
        &mut session,
        r#"{"method":"turn/plan/updated","params":{"threadId":"fixture","turnId":"fixture","plan":[]}}"#,
    );
    assert_eq!(session.history.len(), 2);
}

#[test]
fn finished_changes_use_the_last_turn_diff_and_do_not_leak_to_the_next_turn() {
    let mut session = Session::default();
    session.begin_test_turn("Implement");
    let update = |session: &mut Session, diff: &str| {
        session.notification(
            "turn/diff/updated",
            &obj([
                ("threadId", s("fixture")),
                ("turnId", s("fixture")),
                ("diff", s(diff)),
            ]),
        );
    };
    let done = r#"{"method":"turn/completed","params":{"threadId":"fixture","turn":{"id":"fixture","status":"completed"}}}"#;
    update(&mut session, "diff --git a/old b/old\nindex 01..02\n");
    update(&mut session, "diff --git a/new b/new\nindex 01..02\n");
    assert!(session.history.iter().all(|m| m.development.is_none()));
    receive(&mut session, done);
    let Some(Development::Changes(changes)) = &session.history.back().unwrap().development else {
        panic!("missing changes")
    };
    assert_eq!(
        changes.files().map(|(path, _)| path).collect::<Vec<_>>(),
        ["new"]
    );
    session.begin_test_turn("No changes");
    receive(&mut session, done);
    assert!(session.history.back().unwrap().development.is_none());
}

#[test]
fn reports_only_successful_edits_when_no_cumulative_diff_is_available() {
    let mut session = Session::default();
    session.begin_test_turn("Implement");
    for (id, path, state) in [
        ("ok", "new.txt", "completed"),
        ("ok", "new.txt", "completed"),
        ("bad", "denied.txt", "declined"),
    ] {
        receive(
            &mut session,
            &format!(
                r#"{{"method":"item/completed","params":{{"threadId":"fixture","turnId":"fixture","item":{{"type":"fileChange","id":"{id}","status":"{state}","changes":[{{"path":"{path}","kind":{{"type":"add"}},"diff":"one\ntwo\n"}}]}}}}}}"#
            ),
        );
    }
    receive(
        &mut session,
        r#"{"method":"turn/completed","params":{"threadId":"fixture","turn":{"id":"fixture","status":"interrupted"}}}"#,
    );
    let Some(Development::Changes(changes)) = &session.history.back().unwrap().development else {
        panic!("missing changes")
    };
    assert_eq!(changes.files().len(), 1);
    assert_eq!(changes.files().next().unwrap().0, "new.txt");
    assert_eq!(
        changes.totals(),
        Some(LineCounts {
            added: 2,
            removed: 0
        })
    );
}

#[test]
fn automatic_compaction_does_not_loop_when_the_context_remains_large() {
    let mut session = running();
    receive(
        &mut session,
        r#"{"method":"thread/tokenUsage/updated","params":{"threadId":"t","turnId":"a","tokenUsage":{"total":{"totalTokens":900},"last":{"totalTokens":90},"modelContextWindow":100}}}"#,
    );
    let done = Json::parse(r#"{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"a","status":"completed"}}}"#).unwrap();
    assert_eq!(session.receive(Path::new("workspace"), &done).0.len(), 1);
    receive(
        &mut session,
        r#"{"method":"turn/started","params":{"threadId":"t","turn":{"id":"compact"}}}"#,
    );
    receive(
        &mut session,
        r#"{"method":"item/completed","params":{"threadId":"t","turnId":"compact","item":{"id":"compact-item","type":"contextCompaction"}}}"#,
    );
    receive(
        &mut session,
        r#"{"method":"thread/tokenUsage/updated","params":{"threadId":"t","turnId":"compact","tokenUsage":{"total":{"totalTokens":1000},"last":{"totalTokens":95},"modelContextWindow":100}}}"#,
    );
    let compact_done = Json::parse(r#"{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"compact","status":"completed"}}}"#).unwrap();
    assert!(
        session
            .receive(Path::new("workspace"), &compact_done)
            .0
            .is_empty()
    );
    let late = Json::parse(r#"{"method":"thread/tokenUsage/updated","params":{"threadId":"t","turnId":"compact","tokenUsage":{"total":{"totalTokens":1010},"last":{"totalTokens":96},"modelContextWindow":100}}}"#).unwrap();
    assert!(session.receive(Path::new("workspace"), &late).0.is_empty());
    assert!(!session.busy());
    session.prompt(Path::new("workspace"), "Next".into(), "Next".into(), false);
    session.begin_turn("b");
    let next_done = Json::parse(r#"{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"b","status":"completed"}}}"#).unwrap();
    assert_eq!(
        session.receive(Path::new("workspace"), &next_done).0.len(),
        1
    );
}

#[test]
fn automatic_compaction_requires_known_capacity_and_reaches_the_exact_threshold() {
    for (window, used, expected) in [
        ("null", 232560, false),
        ("0", 232560, false),
        ("258400", 232274, false),
        ("258400", 232560, true),
        ("258400", 258400, true),
    ] {
        let mut session = running();
        receive(
            &mut session,
            r#"{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"a","status":"completed"}}}"#,
        );
        let usage = Json::parse(&format!(r#"{{"method":"thread/tokenUsage/updated","params":{{"threadId":"t","turnId":"a","tokenUsage":{{"total":{{"totalTokens":300000}},"last":{{"totalTokens":{used}}},"modelContextWindow":{window}}}}}}}"#)).unwrap();
        let messages = session.receive(Path::new("workspace"), &usage).0;
        assert_eq!(
            messages.len(),
            usize::from(expected),
            "window={window} used={used}"
        );
    }
}

#[test]
fn native_compaction_does_not_reuse_a_pre_compaction_snapshot() {
    let mut session = running();
    let usage = r#"{"method":"thread/tokenUsage/updated","params":{"threadId":"t","turnId":"a","tokenUsage":{"total":{"totalTokens":900},"last":{"totalTokens":90},"modelContextWindow":100}}}"#;
    receive(&mut session, usage);
    receive(
        &mut session,
        r#"{"method":"item/completed","params":{"threadId":"t","turnId":"a","item":{"id":"compact","type":"contextCompaction"}}}"#,
    );
    receive(
        &mut session,
        r#"{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"a","status":"completed"}}}"#,
    );
    let messages = session
        .receive(Path::new("workspace"), &Json::parse(usage).unwrap())
        .0;
    assert!(messages.is_empty());
    assert_eq!(session.context_usage.unwrap().used, None);
    assert!(!session.busy());
}

#[test]
fn automatic_compaction_waits_for_idle_and_does_not_retry_a_failed_snapshot() {
    let mut session = running();
    let usage = Json::parse(r#"{"method":"thread/tokenUsage/updated","params":{"threadId":"t","turnId":"a","tokenUsage":{"total":{"totalTokens":900},"last":{"totalTokens":90},"modelContextWindow":100}}}"#).unwrap();
    assert!(session.receive(Path::new("workspace"), &usage).0.is_empty());
    assert_eq!(session.progress(), Some(Progress::Working));
    let done = Json::parse(r#"{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"a","status":"completed"}}}"#).unwrap();
    let messages = session.receive(Path::new("workspace"), &done).0;
    assert_eq!(messages.len(), 1);
    assert_eq!(at(&messages[0], "method"), Some("thread/compact/start"));
    assert_eq!(session.progress(), Some(Progress::Compacting));
    assert!(session.receive(Path::new("workspace"), &usage).0.is_empty());
    receive(
        &mut session,
        r#"{"id":6,"error":{"message":"Compaction unavailable"}}"#,
    );
    assert!(!session.busy());
    assert!(session.receive(Path::new("workspace"), &usage).0.is_empty());
    assert!(
        session.compact().is_some(),
        "manual retry remains available"
    );
}

#[test]
fn native_compaction_updates_progress_without_ending_the_development_turn() {
    let mut session = running();
    receive(
        &mut session,
        r#"{"method":"thread/tokenUsage/updated","params":{"threadId":"t","turnId":"a","tokenUsage":{"total":{"totalTokens":900},"last":{"totalTokens":90},"modelContextWindow":100}}}"#,
    );
    let start = r#"{"method":"item/started","params":{"threadId":"t","turnId":"a","item":{"id":"compact","type":"contextCompaction"}}}"#;
    receive(&mut session, start);
    assert_eq!(session.progress(), Some(Progress::Compacting));
    assert!(!session.awaiting_compaction());
    let done = r#"{"method":"item/completed","params":{"threadId":"t","turnId":"a","item":{"id":"compact","type":"contextCompaction"}}}"#;
    receive(&mut session, done);
    receive(&mut session, done);
    assert!(session.started());
    assert_eq!(session.progress(), Some(Progress::Working));
    assert_eq!(session.context_usage.unwrap().used, None);
    assert_eq!(
        session
            .history
            .iter()
            .filter(|m| m.text == t!("agent-compacted"))
            .count(),
        1
    );
    receive(
        &mut session,
        r#"{"method":"thread/tokenUsage/updated","params":{"threadId":"t","turnId":"a","tokenUsage":{"total":{"totalTokens":950},"last":{"totalTokens":20},"modelContextWindow":100}}}"#,
    );
    let turn_done = Json::parse(r#"{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"a","status":"completed"}}}"#).unwrap();
    assert!(
        session
            .receive(Path::new("workspace"), &turn_done)
            .0
            .is_empty()
    );
    assert_eq!(session.context_usage.unwrap().used, Some(20));
    assert!(!session.busy());
}

#[test]
fn compaction_is_a_separate_rpc_and_turn_without_a_user_message() {
    let mut session = Session {
        thread: Some("t".to_owned()),
        ..Session::default()
    };
    assert_eq!(session.history.len(), 0);
    let request = session.compact().unwrap();
    assert_eq!(at(&request, "method"), Some("thread/compact/start"));
    assert_eq!(at(request.get("params").unwrap(), "threadId"), Some("t"));
    assert_eq!(session.progress(), Some(Progress::Compacting));
    assert!(session.busy() && session.awaiting_compaction());
    assert!(session.compact().is_none());
    assert!(session.interrupt().is_none());
    receive(&mut session, r#"{"id":6,"result":{}}"#);
    assert!(session.awaiting_compaction());
    receive(
        &mut session,
        r#"{"method":"turn/started","params":{"threadId":"other","turn":{"id":"wrong"}}}"#,
    );
    assert!(session.awaiting_compaction());
    receive(
        &mut session,
        r#"{"method":"turn/started","params":{"threadId":"t","turn":{"id":"compact"}}}"#,
    );
    assert!(session.started() && !session.awaiting_compaction());
    receive(
        &mut session,
        r#"{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"compact","status":"completed"}}}"#,
    );
    assert!(!session.busy());
    assert!(!session.history.iter().any(|m| matches!(m.role, Role::User)));
    assert!(
        session
            .history
            .iter()
            .any(|m| m.text == t!("agent-compacted"))
    );
    session.compact().unwrap();
    receive(
        &mut session,
        r#"{"id":6,"error":{"message":"Rejected compaction"}}"#,
    );
    assert!(!session.busy());
    assert!(
        session
            .history
            .iter()
            .any(|m| matches!(m.role, Role::Error) && m.text == "Rejected compaction")
    );
    session.compact().unwrap();
    session.disconnected();
    assert!(!session.busy() && !session.can_compact());
}

#[test]
fn each_finished_turn_records_its_duration_once() {
    let mut session = Session::default();
    session.begin_test_turn("First question");
    session.turn_started = Some(Instant::now() - Duration::from_secs(15));
    session.add(Role::Codex, "First answer");
    let done = r#"{"method":"turn/completed","params":{"threadId":"fixture","turn":{"id":"fixture","status":"completed"}}}"#;
    receive(&mut session, done);
    receive(&mut session, done);
    let first = session.history.back().unwrap();
    assert!(
        matches!(first.role, Role::Timing { elapsed, .. } if elapsed >= Duration::from_secs(15))
    );
    assert_eq!(first.turn_key, Some(1));

    session.begin_test_turn("Second question");
    session.turn_started = Some(Instant::now() - Duration::from_secs(8));
    receive(
        &mut session,
        r#"{"method":"turn/completed","params":{"threadId":"fixture","turn":{"id":"fixture","status":"interrupted"}}}"#,
    );
    let second = session.history.back().unwrap();
    assert!(
        matches!(second.role, Role::Timing { elapsed, .. } if elapsed >= Duration::from_secs(8))
    );
    assert_eq!(second.turn_key, Some(2));
    assert_eq!(
        session
            .history
            .iter()
            .filter(|m| matches!(m.role, Role::Timing { .. }))
            .count(),
        2
    );
}

#[test]
fn context_window_uses_the_latest_call_and_ignores_stale_snapshots() {
    let mut session = running();
    let update = |session: &mut Session, thread, turn, total, last, window| {
        let event = Json::parse(&format!(
                r#"{{"method":"thread/tokenUsage/updated","params":{{"threadId":"{thread}","turnId":"{turn}","tokenUsage":{{"last":{{"totalTokens":{last},"inputTokens":30,"cachedInputTokens":20}},"total":{{"totalTokens":{total},"inputTokens":55,"cachedInputTokens":25}},"modelContextWindow":{window}}}}}}}"#
            )).unwrap();
        session.receive(Path::new("workspace"), &event).1
    };
    assert!(session.context_usage.is_none());
    assert!(!update(&mut session, "other", "a", 90, 40, "80"));
    assert!(update(&mut session, "t", "a", 90, 40, "80"));
    let usage = session.context_usage.unwrap();
    assert_eq!(usage.used, Some(40));
    assert_eq!(usage.fraction(), Some(0.5));
    assert_eq!(usage.last_cache, Some((20, 30)));
    assert_eq!(usage.thread_cache, Some((25, 55)));
    assert!(!update(&mut session, "t", "a", 90, 40, "80"));
    assert!(!update(&mut session, "t", "a", 80, 79, "80"));
    assert_eq!(session.context_usage, Some(usage));

    receive(
        &mut session,
        r#"{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"a","status":"completed"}}}"#,
    );
    assert!(update(&mut session, "t", "a", 95, 45, "80"));
    assert_eq!(session.context_usage.unwrap().used, Some(45));
    session.prompt(Path::new("workspace"), "Next".into(), "Next".into(), false);
    session.begin_turn("b");
    assert!(update(&mut session, "t", "b", 150, 48, "null"));
    assert!(update(&mut session, "t", "a", 100, 49, "80"));
    let usage = session.context_usage.unwrap();
    assert_eq!(usage.used, Some(48));
    assert_eq!(usage.fraction(), Some(0.6));
    assert!(update(&mut session, "t", "b", 155, 95, "80"));
    assert_eq!(session.context_usage.unwrap().fraction(), Some(1.0));
    assert!(update(&mut session, "t", "b", 160, 30, "0"));
    assert_eq!(session.context_usage.unwrap().fraction(), Some(0.375));
    session.disconnected();
    assert!(session.context_usage.is_none());
    assert!(!update(&mut session, "t", "b", 180, 55, "80"));
}

#[test]
fn cumulative_usage_can_arrive_before_context_occupancy() {
    let mut session = running();
    receive(
        &mut session,
        r#"{"method":"thread/tokenUsage/updated","params":{"threadId":"t","turnId":"a","tokenUsage":{"total":{"totalTokens":100000,"inputTokens":90000,"cachedInputTokens":80000}}}}"#,
    );
    let usage = session.context_usage.unwrap();
    assert_eq!(usage.total, 100000);
    assert_eq!(usage.used, None);
    assert_eq!(usage.fraction(), None);
    assert_eq!(usage.thread_cache, Some((80000, 90000)));
}

#[test]
fn context_usage_keeps_known_values_across_partial_updates_and_new_turns() {
    let mut session = running();
    let update = |session: &mut Session, turn: &str, payload: &str| {
        receive(
            session,
            &format!(
                r#"{{"method":"thread/tokenUsage/updated","params":{{"threadId":"t","turnId":"{turn}","tokenUsage":{payload}}}}}"#
            ),
        );
    };
    update(
        &mut session,
        "a",
        r#"{"last":{"totalTokens":64060,"inputTokens":63860,"cachedInputTokens":62720},"total":{"totalTokens":100000,"inputTokens":90000,"cachedInputTokens":80000},"modelContextWindow":258400}"#,
    );
    let before = session.context_usage.unwrap();
    update(
        &mut session,
        "a",
        r#"{"last":{"totalTokens":0},"total":{"totalTokens":100000},"modelContextWindow":null}"#,
    );
    assert_eq!(session.context_usage, Some(before));
    receive(
        &mut session,
        r#"{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"a","status":"completed"}}}"#,
    );
    session.prompt(Path::new("workspace"), "Next".into(), "Next".into(), false);
    session.begin_turn("b");
    assert_eq!(session.context_usage, Some(before));
    update(
        &mut session,
        "b",
        r#"{"last":{"totalTokens":65000},"total":{"totalTokens":110000},"modelContextWindow":null}"#,
    );
    let after = session.context_usage.unwrap();
    assert_eq!(
        after.window,
        Some(258400),
        "partial update must not erase the known context limit"
    );
    assert_eq!(after.last_cache, before.last_cache);
    assert_eq!(after.thread_cache, before.thread_cache);
    assert_eq!(after.used, Some(65000));
    assert_eq!(after.total, 110000);
    update(&mut session, "b", r#"{"total":{"totalTokens":120000}}"#);
    let total_only = session.context_usage.unwrap();
    assert_eq!(total_only.total, 120000);
    assert_eq!(total_only.used, Some(65000));
    update(
        &mut session,
        "b",
        r#"{"last":{"totalTokens":1},"total":{"totalTokens":115000}}"#,
    );
    assert_eq!(session.context_usage, Some(total_only));
    receive(
        &mut session,
        r#"{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"b","status":"completed"}}}"#,
    );
    session.compact().unwrap();
    receive(
        &mut session,
        r#"{"method":"turn/started","params":{"threadId":"t","turn":{"id":"compact"}}}"#,
    );
    receive(
        &mut session,
        r#"{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"compact","status":"completed"}}}"#,
    );
    let compacted = session.context_usage.unwrap();
    assert_eq!(compacted.total, 120000);
    assert_eq!(compacted.thread_cache, total_only.thread_cache);
    assert_eq!(compacted.used, None);
    assert_eq!(compacted.fraction(), None);
}

#[test]
fn finished_turn_uses_its_own_token_delta_and_completion_clock() {
    let mut session = running();
    let usage = |thread, turn, total| {
        format!(
            r#"{{"method":"thread/tokenUsage/updated","params":{{"threadId":"{thread}","turnId":"{turn}","tokenUsage":{{"total":{{"totalTokens":{total}}},"last":{{"totalTokens":10}}}}}}}}"#
        )
    };
    let done = |turn| {
        format!(
            r#"{{"method":"turn/completed","params":{{"threadId":"t","turn":{{"id":"{turn}","status":"completed","completedAt":1700000000}}}}}}"#
        )
    };
    let tokens = |session: &Session, turn| {
        session
            .history
            .iter()
            .find_map(|message| match message.role {
                Role::Timing { tokens, .. } if message.turn_key == Some(turn) => Some(tokens),
                _ => None,
            })
            .unwrap()
    };
    let start = |session: &mut Session, turn| {
        session.prompt(Path::new("workspace"), "Next".into(), "Next".into(), false);
        session.begin_turn(turn);
    };
    receive(&mut session, &usage("t", "a", 30));
    receive(&mut session, &usage("t", "a", 70));
    receive(&mut session, &usage("other", "a", 1000));
    receive(&mut session, &done("a"));
    assert_eq!(tokens(&session, 1), Some(70));
    let (_, _, _, h, m, s) = crate::system::local_time_at(1_700_000_000);
    assert!(matches!(
        session.history.back().unwrap().role,
        Role::Timing { clock, .. } if clock == (h, m, s)
    ));

    start(&mut session, "b");
    receive(&mut session, &usage("t", "b", 100));
    receive(&mut session, &usage("t", "a", 80));
    receive(&mut session, &usage("t", "b", 120));
    receive(&mut session, &done("b"));
    assert_eq!(tokens(&session, 1), Some(80));
    assert_eq!(tokens(&session, 2), Some(40));

    start(&mut session, "c");
    receive(&mut session, &done("c"));
    start(&mut session, "d");
    receive(&mut session, &usage("t", "d", 200));
    receive(&mut session, &done("d"));
    assert_eq!(tokens(&session, 3), None);
    assert_eq!(tokens(&session, 4), None);
}

#[test]
fn image_references_are_sent_as_visual_inputs_and_removed_with_the_draft() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("screen shot.png");
    std::fs::write(
        &path,
        ik_editor::paste::encode_png(1, 1, &[255, 0, 0, 255]).unwrap(),
    )
    .unwrap();
    let path = path.to_string_lossy().replace('\\', "/");
    let reference = format!("![image](<{path}>)");
    let draft = format!("Explain this\n{reference}\n{reference}");
    let mut session = running();
    let messages = session.prompt(Path::new("."), draft.clone(), draft.clone(), false);
    let Json::Array(input) = messages[0].get("params").unwrap().get("input").unwrap() else {
        panic!("missing input")
    };
    assert_eq!(
        input.len(),
        2,
        "repeated references must not duplicate the attachment"
    );
    assert_eq!(at(&input[0], "text"), Some(draft.as_str()));
    assert_eq!(at(&input[1], "type"), Some("localImage"));
    assert_eq!(at(&input[1], "path"), Some(path.as_str()));
    for draft in [
        "Only text".to_owned(),
        format!("```markdown\n{reference}\n```"),
        format!("[link](<{path}>)"),
    ] {
        let messages = session.prompt(Path::new("."), draft.clone(), draft, false);
        let Json::Array(input) = messages[0].get("params").unwrap().get("input").unwrap() else {
            panic!("missing input")
        };
        assert_eq!(input.len(), 1);
    }
}

#[test]
fn selected_context_does_not_silently_attach_images() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("context.png");
    std::fs::write(&path, b"image").unwrap();
    let prompt = format!(
        "Selected text:\n![image](<{}>)",
        path.to_string_lossy().replace('\\', "/")
    );
    let mut session = running();
    let messages = session.prompt(Path::new("."), "Explain selection".into(), prompt, false);
    let Json::Array(input) = messages[0].get("params").unwrap().get("input").unwrap() else {
        panic!("missing input")
    };
    assert_eq!(input.len(), 1);
}

fn running() -> Session {
    let mut session = Session::default();
    let init = session.prompt(
        Path::new("workspace"),
        "修改这里".into(),
        "修改这里\n\nSelected text:\nfn f() {}".into(),
        true,
    );
    assert_eq!(at(&init[0], "method"), Some("initialize"));
    assert_eq!(
        init[0]
            .get("params")
            .and_then(|p| p.get("capabilities"))
            .and_then(|c| c.get("experimentalApi"))
            .and_then(Json::as_bool),
        Some(true),
    );
    let start = receive(&mut session, r#"{"id":1,"result":{"userAgent":"codex"}}"#);
    assert_eq!(at(&start[0], "method"), Some("initialized"));
    assert_eq!(at(&start[1], "method"), Some("thread/start"));
    let params = start[1].get("params").unwrap();
    assert_eq!(at(params, "cwd"), Some("workspace"));
    assert_eq!(at(params, "sandbox"), Some("workspace-write"));
    assert_eq!(at(params, "approvalPolicy"), Some("on-request"));
    assert_eq!(at(params, "approvalsReviewer"), Some("user"));
    let turn = receive(&mut session, SAFE_THREAD);
    assert_eq!(at(&turn[0], "method"), Some("turn/start"));
    assert!(turn[0].compact().contains("Selected text:"));
    assert!(session.history.is_empty());
    receive(&mut session, r#"{"id":3,"result":{"turn":{"id":"a"}}}"#);
    assert!(session.started());
    assert_eq!(session.sent_text(), Some("修改这里"));
    session
}

#[test]
fn structured_questions_reply_once_on_the_original_rpc_in_read_only() {
    let mut session = running();
    session.preferences.permission = Permission::ReadOnly;
    let incoming = r#"{"id":"q:7","method":"item/tool/requestUserInput","params":{"threadId":"t","turnId":"a","itemId":"call","isBlocking":true,"questions":[{"id":"mode","header":"Mode","question":"Choose","options":[{"label":"Quick","description":"Short"},{"label":"Detailed","description":"Full"}]},{"id":"note","header":"Note","question":"Add a note","options":null,"isSecret":true},{"id":"choice","header":"Choice","question":"Private choice","isSecret":true,"options":[{"label":"Private value","description":"Hidden"}]}]}}"#;
    assert!(receive(&mut session, incoming).is_empty());
    let turn = session.active_turn();
    let key = session.user_input().unwrap().key;
    assert!(session.answer_user_input(key).is_none());
    let form = session.user_input_mut().unwrap();
    form.questions[0].select(1);
    form.questions[1].field.as_mut().unwrap().set_text("custom");
    form.questions[2].select(0);
    let (response, transcript) = session.answer_user_input(key).unwrap();
    assert_eq!(
        Some(response),
        Json::parse(
            r#"{"id":"q:7","result":{"answers":{"mode":{"answers":["Detailed"]},"note":{"answers":["custom"]},"choice":{"answers":["Private value"]}}}}"#
        ),
    );
    assert_eq!(transcript.len(), 3);
    assert_eq!(transcript[0].prompt, "Choose");
    assert_eq!(transcript[0].answer, "Detailed – Full");
    assert_eq!(transcript[1].prompt, "Add a note");
    assert_eq!(transcript[2].prompt, "Private choice");
    assert_eq!(transcript[1].answer, "•••");
    assert_eq!(transcript[2].answer, "•••");
    assert!(session.answer_user_input(key).is_none());
    assert!(receive(&mut session, incoming).is_empty());
    assert!(session.user_input().is_none());
    assert_eq!(session.active_turn(), turn);
    assert_eq!(session.preferences.permission, Permission::ReadOnly);
    assert_eq!(session.history.len(), 1);
}

#[test]
fn structured_questions_clear_on_resolution_stop_completion_and_disconnect() {
    let request = |id, thread, turn| {
        format!(
            r#"{{"id":{id},"method":"item/tool/requestUserInput","params":{{"threadId":"{thread}","turnId":"{turn}","itemId":"call","isBlocking":false,"questions":[{{"id":"choice","header":"Mode","question":"Choose","isOther":true,"options":[{{"label":"Quick","description":"Short"}}]}}]}}}}"#
        )
    };
    let mut session = running();
    receive(
        &mut session,
        r#"{"method":"item/agentMessage/delta","params":{"threadId":"t","turnId":"a","itemId":"chat","delta":"Choose one: Quick or Detailed"}}"#,
    );
    assert!(session.user_input().is_none());
    for incoming in [request(7, "other", "a"), request(7, "t", "old")] {
        assert!(receive(&mut session, &incoming)[0].get("error").is_some());
        assert!(session.user_input().is_none());
    }
    assert!(receive(&mut session, &request(7, "t", "a")).is_empty());
    let old = session.user_input().unwrap().key;
    assert!(receive(&mut session, &request(8, "t", "a")).is_empty());
    receive(
        &mut session,
        r#"{"method":"serverRequest/resolved","params":{"threadId":"other","requestId":7}}"#,
    );
    assert_eq!(session.user_input().unwrap().key, old);
    receive(
        &mut session,
        r#"{"method":"serverRequest/resolved","params":{"threadId":"t","requestId":7}}"#,
    );
    assert_ne!(session.user_input().unwrap().key, old);
    assert!(session.answer_user_input(old).is_none());
    assert_eq!(
        at(&session.interrupt().unwrap(), "method"),
        Some("turn/interrupt")
    );
    assert!(session.user_input().is_none());
    assert!(
        receive(&mut session, &request(9, "t", "a"))[0]
            .get("error")
            .is_some()
    );
    receive(
        &mut session,
        r#"{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"a","status":"interrupted"}}}"#,
    );
    assert!(!session.busy());

    let mut session = running();
    receive(&mut session, &request(7, "t", "a"));
    receive(
        &mut session,
        r#"{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"a","status":"completed"}}}"#,
    );
    assert!(session.user_input().is_none());

    let mut session = running();
    receive(&mut session, &request(7, "t", "a"));
    session.disconnected();
    assert!(session.user_input().is_none());
}

#[test]
fn streams_the_active_turn_and_reuses_the_thread() {
    let mut session = running();
    let delta = |turn: &str, delta| {
        obj([
            ("method", s("item/agentMessage/delta")),
            (
                "params",
                obj([
                    ("threadId", s("t")),
                    ("turnId", s(turn)),
                    ("itemId", s("answer")),
                    ("delta", s(delta)),
                ]),
            ),
        ])
        .compact()
    };
    receive(&mut session, &delta("old-turn", "ignored"));
    receive(&mut session, &delta("a", "已"));
    receive(&mut session, &delta("a", "修改"));
    receive(
        &mut session,
        r#"{"method":"item/completed","params":{"threadId":"t","turnId":"a","item":{"type":"agentMessage","id":"answer","text":"已修改"}}}"#,
    );
    assert_eq!(session.history.len(), 2);
    assert_eq!(session.history.back().unwrap().text, "已修改");
    receive(
        &mut session,
        r#"{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"a","status":"completed"}}}"#,
    );
    assert!(!session.busy());
    let next = session.prompt(
        Path::new("workspace"),
        "接着做".into(),
        "接着做".into(),
        false,
    );
    assert_eq!(at(&next[0], "method"), Some("turn/start"));
    assert_eq!(at(next[0].get("params").unwrap(), "threadId"), Some("t"));
}

#[test]
fn command_activity_retains_the_full_command() {
    let mut session = running();
    let event = r#"{"method":"item/started","params":{"threadId":"t","turnId":"a","item":{"type":"commandExecution","id":"command","command":"git status --short\ngit diff --stat"}}}"#;
    assert!(receive(&mut session, event).is_empty());
    let message = session.history.back().unwrap();
    let activity = message.activity.as_ref().unwrap();
    assert_eq!(activity.details, "git status --short\ngit diff --stat");
    assert!(activity.has_full_command);
    assert_eq!(session.progress(), Some(Progress::Command));
}

#[test]
fn progress_uses_item_events_and_clears_on_completion() {
    let mut session = running();
    assert_eq!(session.progress(), Some(Progress::Working));
    let event = |session: &mut Session, method: &str, item: &str, turn: &str| {
        let message = format!(
            r#"{{"method":"{method}","params":{{"threadId":"t","turnId":"{turn}","item":{item}}}}}"#
        );
        receive(session, &message);
    };
    let reasoning = r#"{"type":"reasoning","id":"r","content":["unused"]}"#;
    event(&mut session, "item/started", reasoning, "old");
    assert_eq!(session.progress(), Some(Progress::Working));
    event(&mut session, "item/started", reasoning, "a");
    assert_eq!(session.progress(), Some(Progress::Thinking));
    let read = r#"{"type":"commandExecution","id":"read","command":"tool","commandActions":[{"type":"read","path":"a.txt"}]}"#;
    event(&mut session, "item/started", read, "a");
    assert_eq!(session.progress(), Some(Progress::Reading));
    event(&mut session, "item/completed", read, "a");
    assert_eq!(session.progress(), Some(Progress::Thinking));
    event(&mut session, "item/completed", reasoning, "a");
    assert_eq!(session.progress(), Some(Progress::Working));

    let write = r#"{"type":"fileChange","id":"write","status":"completed","changes":[{"path":"src/lib.rs"}]}"#;
    event(&mut session, "item/started", write, "a");
    assert_eq!(session.progress(), Some(Progress::Writing));
    event(&mut session, "item/completed", write, "a");
    let activity = session.history.back().unwrap().activity.as_ref().unwrap();
    assert_eq!(activity.details, "src/lib.rs");
    assert_eq!(activity.state, ActivityState::Completed);
    assert_eq!(session.progress(), Some(Progress::Working));
    let reply = r#"{"type":"agentMessage","id":"reply","text":"ok"}"#;
    event(&mut session, "item/started", reply, "a");
    assert_eq!(session.progress(), Some(Progress::Replying));
    assert_eq!(session.transcript_progress(), Some(Progress::Replying));
    session.interrupt();
    assert_eq!(session.progress(), Some(Progress::Stopping));
    session.disconnected();
    assert_eq!(session.progress(), None);
    assert!(session.history.iter().all(|m| !m.text.contains("unused")));
}

#[test]
fn web_activity_updates_in_place_alongside_running_tools() {
    let mut session = running();
    let send = |session: &mut Session, method: &str, turn: &str, item: &str| {
        receive(
            session,
            &format!(
                r#"{{"method":"item/{method}","params":{{"threadId":"t","turnId":"{turn}","item":{item}}}}}"#
            ),
        );
    };
    let search = r#"{"type":"webSearch","id":"web","query":"","action":null}"#;
    send(&mut session, "started", "old", search);
    assert_eq!(session.history.len(), 1);
    send(&mut session, "started", "a", search);
    let key = session.history[1].activity.as_ref().unwrap().key;
    assert_eq!(
        session.history[1].activity.as_ref().unwrap().state,
        ActivityState::Running
    );
    assert_eq!(session.progress(), Some(Progress::WebSearch));
    assert_eq!(session.transcript_progress(), None);

    let mcp =
        r#"{"type":"mcpToolCall","id":"mcp","server":"docs","tool":"read","status":"inProgress"}"#;
    send(&mut session, "started", "a", mcp);
    send(
        &mut session,
        "completed",
        "a",
        r#"{"type":"webSearch","id":"web","query":"","action":{"type":"search","query":"Rust edition","queries":["Rust edition","Rust release notes"]}}"#,
    );
    send(&mut session, "completed", "a", search);
    assert_eq!(session.history.len(), 3);
    let web = session.history[1].activity.as_ref().unwrap();
    assert_eq!(web.key, key);
    assert_eq!(web.state, ActivityState::Completed);
    assert_eq!(web.details, "Rust edition\nRust release notes");
    let tool = session.history[2].activity.as_ref().unwrap();
    assert_eq!(tool.state, ActivityState::Running);
    assert!(tool.summary().contains("docs/read"));

    send(
        &mut session,
        "completed",
        "a",
        r#"{"type":"webSearch","id":"page","query":"","action":{"type":"openPage","url":"https://example.org/"}}"#,
    );
    let page = session.history[3].activity.as_ref().unwrap();
    assert_eq!(page.kind, Progress::OpenWebPage);
    assert_eq!(page.details, "https://example.org/");
    receive(
        &mut session,
        r#"{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"a","status":"interrupted"}}}"#,
    );
    assert_eq!(
        session.history[2].activity.as_ref().unwrap().state,
        ActivityState::Interrupted
    );
    assert_eq!(
        session.history[1].activity.as_ref().unwrap().state,
        ActivityState::Completed
    );
}

#[test]
fn command_failure_keeps_command_and_preserves_its_position() {
    let mut session = running();
    receive(
        &mut session,
        r#"{"method":"item/started","params":{"threadId":"t","turnId":"a","item":{"type":"commandExecution","id":"cmd","command":"Get-ChildItem\nGet-Content README.md"}}}"#,
    );
    receive(
        &mut session,
        r#"{"method":"item/agentMessage/delta","params":{"threadId":"t","turnId":"a","itemId":"reply","delta":"Checking the project."}}"#,
    );
    assert_eq!(session.transcript_progress(), None);
    receive(
        &mut session,
        r#"{"method":"item/completed","params":{"threadId":"t","turnId":"a","item":{"type":"commandExecution","id":"cmd","status":"completed","exitCode":1,"aggregatedOutput":"File not found"}}}"#,
    );
    assert_eq!(session.history.len(), 3);
    let activity = session.history[1].activity.as_ref().unwrap();
    assert_eq!(activity.state, ActivityState::Failed);
    assert_eq!(activity.exit, Some(1));
    assert_eq!(activity.output, "File not found");
    assert_eq!(activity.details, "Get-ChildItem\nGet-Content README.md");
    assert!(activity.has_full_command);
}

#[test]
fn command_and_tool_updates_are_available_before_completion() {
    let mut session = running();
    let activity = |session: &Session, index: usize| {
        let a = session.history[index].activity.as_ref().unwrap();
        (a.summary(), a.output.clone(), a.state)
    };

    for event in [
        r#"{"method":"item/started","params":{"threadId":"t","turnId":"a","item":{"type":"commandExecution","id":"cmd","command":"pwsh.exe -NoProfile -NonInteractive -Command 'git status --short'"}}}"#,
        r#"{"method":"item/commandExecution/outputDelta","params":{"threadId":"t","turnId":"old","itemId":"cmd","delta":"stale"}}"#,
        r#"{"method":"item/commandExecution/outputDelta","params":{"threadId":"t","turnId":"a","itemId":"cmd","delta":" M "}}"#,
        r#"{"method":"item/commandExecution/outputDelta","params":{"threadId":"t","turnId":"a","itemId":"cmd","delta":"README.md\n"}}"#,
        r#"{"method":"item/started","params":{"threadId":"t","turnId":"a","item":{"type":"mcpToolCall","id":"tool","server":"docs","tool":"lookup","status":"inProgress"}}}"#,
        r#"{"method":"item/mcpToolCall/progress","params":{"threadId":"t","turnId":"a","itemId":"tool","message":"Searching the index"}}"#,
        r#"{"method":"item/mcpToolCall/progress","params":{"threadId":"t","turnId":"a","itemId":"tool","message":"Fetching the document"}}"#,
    ] {
        receive(&mut session, event);
    }
    let (command, output, state) = activity(&session, 1);
    assert_eq!(output, " M README.md\n");
    assert!(command.contains(" · git status --short"));
    assert_eq!(state, ActivityState::Running);
    let (tool, progress, state) = activity(&session, 2);
    assert!(tool.contains("docs/lookup"));
    assert_eq!(progress, "Fetching the document");
    assert_eq!(state, ActivityState::Running);

    for event in [
        r#"{"method":"item/completed","params":{"threadId":"t","turnId":"a","item":{"type":"commandExecution","id":"cmd","status":"completed","exitCode":0,"aggregatedOutput":" M README.md\n?? new.txt\n"}}}"#,
        r#"{"method":"item/completed","params":{"threadId":"t","turnId":"a","item":{"type":"mcpToolCall","id":"tool","server":"docs","tool":"lookup","status":"completed"}}}"#,
        r#"{"method":"item/mcpToolCall/progress","params":{"threadId":"t","turnId":"a","itemId":"tool","message":"Late update"}}"#,
    ] {
        receive(&mut session, event);
    }
    assert_eq!(activity(&session, 1).1, " M README.md\n?? new.txt\n");
    assert_eq!(activity(&session, 2).1, "Fetching the document");
    assert_eq!(activity(&session, 2).2, ActivityState::Completed);
    assert_eq!(session.history.len(), 3);
}

#[test]
fn terminal_status_yields_to_approval_or_stop() {
    let mut session = running();
    receive(
        &mut session,
        r#"{"method":"item/started","params":{"threadId":"t","turnId":"a","item":{"type":"commandExecution","id":"build","command":"cargo build"}}}"#,
    );
    assert!(session.waiting_for_terminal());
    receive(
        &mut session,
        r#"{"id":"approval","method":"item/commandExecution/requestApproval","params":{"threadId":"t","turnId":"a","command":"cargo build"}}"#,
    );
    assert_eq!(session.progress(), Some(Progress::Approval));
    assert!(!session.waiting_for_terminal());
    let key = session.approval().unwrap().key;
    assert!(session.resolve(key, true).is_some());
    assert!(session.waiting_for_terminal());
    assert!(session.interrupt().is_some());
    assert!(!session.waiting_for_terminal());
    session.disconnected();
    assert!(!session.waiting_for_terminal());
}

#[test]
fn approvals_require_a_visible_matched_request_and_do_not_persist() {
    let mut session = running();
    let ask = |id: &str, turn: &str| {
        format!(
            r#"{{"id":"{id}","method":"item/commandExecution/requestApproval","params":{{"threadId":"t","turnId":"{turn}","command":"cargo test","cwd":"workspace"}}}}"#
        )
    };
    let other = receive(&mut session, &ask("old", "other"));
    assert_eq!(other, [decision(s("old"), "decline")]);
    assert!(session.approval().is_none());
    assert!(receive(&mut session, &ask("first", "a")).is_empty());
    assert!(receive(&mut session, &ask("second", "a")).is_empty());
    assert_eq!(session.progress(), Some(Progress::Approval));
    let first = session.approval().unwrap();
    assert_eq!(first.target, "cargo test");
    assert_eq!(first.location.as_deref(), Some("workspace"));
    let first = first.key;
    assert_eq!(
        session.resolve(first, true),
        Some(decision(s("first"), "accept"))
    );
    assert_eq!(session.resolve(first, true), None);
    let second = session.approval().unwrap().key;
    assert_eq!(
        session.resolve(second, false),
        Some(decision(s("second"), "decline"))
    );
    assert_eq!(
        session.history[1].approval.as_ref().unwrap().state,
        ApprovalState::Allowed
    );
    assert_eq!(
        session.history[2].approval.as_ref().unwrap().state,
        ApprovalState::Denied
    );
    let interrupt = session.interrupt().unwrap();
    assert_eq!(at(&interrupt, "method"), Some("turn/interrupt"));
    assert!(session.interrupt().is_none());
    assert_eq!(
        receive(&mut session, &ask("late", "a")),
        [decision(s("late"), "decline")]
    );
    receive(
        &mut session,
        r#"{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"a","status":"interrupted"}}}"#,
    );
    assert!(!session.busy());
}

#[test]
fn does_not_submit_if_the_server_broadens_the_policy() {
    let mut session = Session::default();
    session.prompt(Path::new("workspace"), "hello".into(), "hello".into(), true);
    let broad = SAFE_THREAD.replace("workspaceWrite", "dangerFullAccess");
    assert!(receive(&mut session, &broad).is_empty());
    assert!(!session.busy());
    assert!(!session.connected());
    assert!(matches!(session.history.back().unwrap().role, Role::Error));
}

#[test]
fn model_discovery_and_effort_selection_restore_the_configured_defaults() {
    let mut session = Session::default();
    assert_eq!(at(&session.initialize(), "method"), Some("initialize"));
    let discovery = receive(&mut session, r#"{"id":1,"result":{}}"#);
    assert_eq!(discovery.len(), 2);
    assert_eq!(at(&discovery[1], "method"), Some("model/list"));
    let next = receive(
        &mut session,
        r#"{"id":5,"result":{"data":[{"id":"opaque","model":"chosen-model","displayName":"Chosen","defaultReasoningEffort":"medium","supportedReasoningEfforts":[{"reasoningEffort":"medium"},{"reasoningEffort":"high"},{"reasoningEffort":"high"},{"reasoningEffort":""}]},{"model":"hidden","hidden":true}],"nextCursor":"page-2"}}"#,
    );
    assert_eq!(at(next[0].get("params").unwrap(), "cursor"), Some("page-2"));
    receive(
        &mut session,
        r#"{"id":5,"result":{"data":[{"model":"chosen-model"},{"model":"default-model","displayName":"Configured","defaultReasoningEffort":"medium"}]}}"#,
    );
    assert!(matches!(session.preferences.catalog, ModelCatalog::Ready));
    assert_eq!(session.preferences.models.len(), 2);
    assert!(!session.connected());
    assert_eq!(session.preferences.models[0].efforts, ["medium", "high"]);
    session.preferences.select_effort(0, 1);
    session.preferences.select_effort(0, 99);
    assert!(session.preferences.effort_checked(0, 1));
    assert_eq!(session.preferences.model_label(), "Chosen");
    let root = Path::new("workspace");
    let first = session.prompt(root, "first".into(), "first".into(), false);
    assert_eq!(at(&first[0], "method"), Some("thread/start"));
    let configured = SAFE_THREAD.replace(
        r#""model":"default-model""#,
        r#""model":"default-model","reasoningEffort":"low""#,
    );
    let turn = receive(&mut session, &configured);
    let params = turn[0].get("params").unwrap();
    assert_eq!(at(params, "model"), Some("chosen-model"));
    assert_eq!(at(params, "effort"), Some("high"));
    receive(&mut session, r#"{"id":3,"result":{"turn":{"id":"first"}}}"#);
    receive(
        &mut session,
        r#"{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"first","status":"completed"}}}"#,
    );
    session.preferences.select_model(None);
    assert_eq!(session.preferences.model_label(), "Configured");
    let turn = session.prompt(root, "second".into(), "second".into(), false);
    let params = turn[0].get("params").unwrap();
    assert_eq!(at(params, "threadId"), Some("t"));
    assert_eq!(at(params, "model"), Some("default-model"));
    assert_eq!(at(params, "effort"), Some("low"));
}

#[test]
fn model_list_failure_can_retry_without_affecting_a_pending_prompt() {
    let mut session = Session::default();
    session.initialize();
    assert!(
        session
            .prompt(
                Path::new("workspace"),
                "prompt".into(),
                "prompt".into(),
                false
            )
            .is_empty()
    );
    let start = receive(&mut session, r#"{"id":1,"result":{}}"#);
    assert_eq!(at(&start[1], "method"), Some("thread/start"));
    receive(
        &mut session,
        r#"{"id":5,"error":{"message":"unavailable"}}"#,
    );
    assert!(session.waiting());
    assert!(matches!(
        session.preferences.catalog,
        ModelCatalog::Unavailable
    ));
    let retry = session.retry_models().unwrap();
    assert_eq!(at(&retry, "method"), Some("model/list"));
    assert_eq!(
        at(&receive(&mut session, SAFE_THREAD)[0], "method"),
        Some("turn/start")
    );
}

#[test]
fn permission_switch_is_applied_to_the_next_turn_and_read_only_declines_escalation() {
    let mut session = running();
    receive(
        &mut session,
        r#"{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"a","status":"completed"}}}"#,
    );
    session.preferences.permission = Permission::ReadOnly;
    let root = Path::new("workspace");
    let next = session.prompt(root, "read".into(), "read".into(), false);
    let params = next[0].get("params").unwrap();
    assert_eq!(at(params, "approvalPolicy"), Some("never"));
    assert_eq!(at(params, "approvalsReviewer"), Some("user"));
    let sandbox = params.get("sandboxPolicy").unwrap();
    assert_eq!(at(sandbox, "type"), Some("readOnly"));
    assert_eq!(
        sandbox.get("networkAccess").and_then(Json::as_bool),
        Some(false)
    );
    receive(&mut session, r#"{"id":3,"result":{"turn":{"id":"b"}}}"#);
    let request = r#"{"id":30,"method":"item/commandExecution/requestApproval","params":{"threadId":"t","turnId":"b","command":"echo text"}}"#;
    assert_eq!(
        receive(&mut session, request),
        [decision(Json::Number(30.), "decline")]
    );
    assert!(session.approval().is_none());
    receive(
        &mut session,
        r#"{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"b","status":"completed"}}}"#,
    );
    session.preferences.permission = Permission::Workspace;
    let next = session.prompt(root, "write".into(), "write".into(), false);
    let params = next[0].get("params").unwrap();
    assert_eq!(at(params, "approvalPolicy"), Some("on-request"));
    assert_eq!(
        at(params.get("sandboxPolicy").unwrap(), "type"),
        Some("workspaceWrite")
    );
}

#[test]
fn unattended_and_full_access_use_distinct_cli_sandboxes() {
    let root = Path::new("workspace");
    for (permission, thread_mode, turn_mode, network) in [
        (
            Permission::UnattendedWorkspace,
            "workspace-write",
            "workspaceWrite",
            Some(false),
        ),
        (
            Permission::FullAccess,
            "danger-full-access",
            "dangerFullAccess",
            None,
        ),
    ] {
        let mut session = Session::default();
        session.preferences.permission = permission;
        session.prompt(root, "fixture".into(), "fixture".into(), true);
        let messages = receive(&mut session, r#"{"id":1,"result":{}}"#);
        let thread = messages
            .iter()
            .find(|m| at(m, "method") == Some("thread/start"))
            .unwrap();
        let resume = Session::resume_request(100, root, "t", permission);
        for request in [thread, &resume] {
            let params = request.get("params").unwrap();
            assert_eq!(at(params, "sandbox"), Some(thread_mode));
            assert_eq!(at(params, "approvalPolicy"), Some("never"));
        }
        let turn = receive(
            &mut session,
            &format!(
                r#"{{"id":2,"result":{{"thread":{{"id":"t"}},"sandbox":{{"type":"{turn_mode}"}},"approvalPolicy":"never"}}}}"#
            ),
        );
        let params = turn[0].get("params").unwrap();
        let sandbox = params.get("sandboxPolicy").unwrap();
        assert_eq!(at(params, "approvalPolicy"), Some("never"));
        assert_eq!(at(sandbox, "type"), Some(turn_mode));
        assert_eq!(
            sandbox.get("networkAccess").and_then(Json::as_bool),
            network
        );
        receive(&mut session, r#"{"id":3,"result":{"turn":{"id":"b"}}}"#);
        let unexpected = r#"{"id":30,"method":"item/commandExecution/requestApproval","params":{"threadId":"t","turnId":"b","command":"echo fixture"}}"#;
        assert_eq!(
            receive(&mut session, unexpected),
            [decision(Json::Number(30.), "decline")]
        );
    }
    assert_eq!(Permission::default(), Permission::Workspace);
}

#[test]
fn file_approvals_require_the_paths_reported_by_the_current_turn() {
    let mut session = running();
    let request = r#"{"id":31,"method":"item/fileChange/requestApproval","params":{"threadId":"t","turnId":"a","itemId":"change"}}"#;
    assert_eq!(
        receive(&mut session, request),
        [decision(Json::Number(31.), "decline")]
    );
    receive(
        &mut session,
        r#"{"method":"item/started","params":{"threadId":"t","turnId":"a","item":{"type":"fileChange","id":"change","changes":[{"path":"src/lib.rs"}]}}}"#,
    );
    assert!(receive(&mut session, request).is_empty());
    assert_eq!(session.approval().unwrap().target, "src/lib.rs");
    session.disconnected();
    assert!(session.approval().is_none());
    assert!(!session.busy());
    assert_eq!(
        session
            .history
            .iter()
            .rev()
            .find_map(|m| m.approval.as_ref())
            .unwrap()
            .state,
        ApprovalState::Expired
    );
}
