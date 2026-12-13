//! Agent 离屏交互回归测试。
use super::*;

#[test]
fn codex_progress_changes_the_transcript_not_the_composer() {
    let dir = sample_folder("codex-progress");
    let mut app = app_with(&dir.join("a.txt"), true);
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    app.set_focus(Focus::Editor);
    app.agent
        .chat
        .session
        .begin_test_turn("可以帮我看看项目入口吗？");
    paint(&mut app);

    let parts = app.agent_parts().unwrap();
    let history_before = pixels(&app, parts.history);
    let composer_before = pixels(&app, parts.composer);
    app.agent_message(0, &ik_config::Json::parse(r#"{"method":"item/started","params":{"threadId":"fixture","turnId":"fixture","item":{"id":"reasoning","type":"reasoning"}}}"#).unwrap());
    assert_eq!(app.agent.chat.session.progress(), Some(Progress::Thinking));
    app.config.ui_animations = Some(true);
    shoot_if_asked(&mut app, "codex-thinking-dark");
    assert!(app.agent.indicator_due.is_some());
    assert!(pixels(&app, parts.history) != history_before);
    assert!(pixels(&app, parts.composer) == composer_before);

    let active = pixels(&app, parts.history);
    let stride = ((parts.history.right() * SCALE) as usize) - (parts.history.x * SCALE) as usize;
    let changed_rows = active
        .chunks_exact(stride)
        .zip(history_before.chunks_exact(stride))
        .filter(|(after, before)| after != before)
        .count();
    // 切换状态只改一行文字墨迹，不绘制 28px 高的旧状态卡片。
    assert!((0.0..20.0 * SCALE).contains(&(changed_rows as f32)));
    app.agent_message(0, &ik_config::Json::parse(r#"{"method":"thread/tokenUsage/updated","params":{"threadId":"fixture","turnId":"fixture","tokenUsage":{"total":{"totalTokens":42},"last":{"totalTokens":42}}}}"#).unwrap());
    app.agent_message(0, &ik_config::Json::parse(r#"{"method":"turn/completed","params":{"threadId":"fixture","turn":{"id":"fixture","status":"completed","completedAt":1700000000}}}"#).unwrap());
    paint(&mut app);
    assert_eq!(app.agent.chat.session.progress(), None);
    assert!(app.agent.indicator_due.is_none());
    assert!(pixels(&app, parts.history) != active);
    let (_, _, _, h, m, s) = crate::system::local_time_at(1_700_000_000);
    app.agent.chat.transcript_text.select_all();
    let transcript = app.agent.chat.transcript_text.text().unwrap();
    assert!(transcript.contains(&format!("{h:02}:{m:02}:{s:02} · ")));
    assert!(transcript.contains(" · 42 tokens"));
}
#[test]
fn codex_waits_for_terminal_above_the_composer_until_all_commands_end() {
    use ik_config::Json;

    let dir = sample_folder("codex-terminal-wait");
    let mut app = app_with(&dir.join("a.txt"), true);
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    app.agent.chat.session.begin_test_turn("Build the project");
    paint(&mut app);
    let before = app.agent_parts().unwrap();
    let send = |app: &mut App, method: &str, turn: &str, item: &str| {
        let event = format!(
            r#"{{"method":"item/{method}","params":{{"threadId":"fixture","turnId":"{turn}","item":{item}}}}}"#
        );
        app.agent_message(0, &Json::parse(&event).unwrap());
        paint(app);
    };
    let build = r#"{"id":"build","type":"commandExecution","command":"cargo build"}"#;
    let check = r#"{"id":"check","type":"commandExecution","command":"cargo check"}"#;
    let reasoning = r#"{"id":"reasoning","type":"reasoning"}"#;

    send(&mut app, "started", "stale", build);
    assert_eq!(app.agent_parts().unwrap().history, before.history);
    send(&mut app, "started", "fixture", build);
    let active = app.agent_parts().unwrap();
    let row = active.terminal_status;
    assert!(row.h > 0.0 && row.h <= 24.0);
    assert!(active.history.bottom() < row.y);
    assert!(row.bottom() < active.composer.y);
    assert_eq!(active.composer, before.composer);
    let ink = pixels(&app, row);
    assert!(ink.iter().any(|pixel| *pixel != ink[0]));
    shoot_if_asked(&mut app, "codex-terminal-wait");

    send(&mut app, "started", "fixture", check);
    send(&mut app, "started", "fixture", reasoning);
    assert_eq!(app.agent.chat.session.progress(), Some(Progress::Thinking));
    assert_eq!(pixels(&app, row), ink);
    send(&mut app, "completed", "fixture", check);
    assert_eq!(pixels(&app, row), ink);
    send(&mut app, "completed", "stale", build);
    assert_eq!(app.agent_parts().unwrap().terminal_status, row);
    send(&mut app, "completed", "fixture", build);
    let done = app.agent_parts().unwrap();
    assert_eq!(done.history, before.history);
    assert_eq!(done.terminal_status, Rect::default());
    assert!(pixels(&app, row).iter().all(|pixel| *pixel == ink[0]));
}
#[test]
fn codex_failure_uses_text_only_and_history_scrolls_without_a_scrollbar() {
    use ik_config::Json;
    use winit::event::{MouseScrollDelta, TouchPhase};

    let dir = sample_folder("codex-flat-activity");
    let mut app = app_with(&dir.join("a.txt"), true);
    app.frame.renderer = Some(offscreen(&app, (880.0, 680.0), SCALE));
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    app.agent
        .chat
        .session
        .begin_test_turn("检查项目目录，再搜索 Rust 指南。");
    app.agent_message(0, &Json::parse(r#"{"method":"item/completed","params":{"threadId":"fixture","turnId":"fixture","item":{"id":"cmd","type":"commandExecution","command":"exit 3","exitCode":3,"status":"failed"}}}"#).unwrap());
    paint(&mut app);
    let history = app.agent_parts().unwrap().history;
    let (_, row) = app.agent.chat.transcript_controls[0];
    let (x, y) = center(row);
    let edge = Rect::new(
        row.right() - 5.0,
        history.y + row.y + 5.0,
        3.0,
        row.h - 10.0,
    );
    let flat = |app: &App, rect| {
        pixels(app, rect)
            .into_iter()
            .all(|px| near(px, app.palette.sidebar_bg))
    };
    assert!(flat(&app, edge));
    app.on_mouse_move(x, history.y + y);
    assert_eq!(app.pointer.hover, Hover::Agent(Control::Activity(0)));
    shoot_if_asked(&mut app, "codex-failure-flat-dark");
    assert!(flat(&app, edge));

    for i in 0..32 {
        app.agent
            .chat
            .session
            .add(Role::Codex, format!("History entry {i}"));
    }
    paint(&mut app);
    assert!(app.agent.chat.max_scroll > 0.0);
    assert_eq!(app.agent.chat.from_end, 0.0);
    let former_track = Rect::new(history.right() - 3.0, history.y + 4.0, 3.0, history.h - 8.0);
    assert!(flat(&app, former_track));
    let before_scroll = pixels(&app, history);
    app.on_wheel_event(MouseScrollDelta::LineDelta(0.0, 4.0), TouchPhase::Moved);
    paint(&mut app);
    assert!(app.agent.chat.from_end > 0.0);
    assert!(pixels(&app, history) != before_scroll);
    assert!(flat(&app, former_track));
}
#[test]
fn codex_web_activity_and_long_commands_fit_and_expand_in_a_narrow_dock() {
    use ik_config::Json;
    use winit::keyboard::{Key, NamedKey};

    let dir = sample_folder("codex-activity");
    let mut app = app_with(&dir.join("a.txt"), false);
    app.frame.renderer = Some(offscreen(&app, (880.0, 760.0), SCALE));
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    app.agent
        .chat
        .session
        .begin_test_turn("查一下 Rust Edition 指南，再读取项目里的文件。");
    let event = |app: &mut App, stage: &str, item: &str| {
        let event = format!(
            r#"{{"method":"item/{stage}","params":{{"threadId":"fixture","turnId":"fixture","item":{item}}}}}"#
        );
        app.agent_message(0, &Json::parse(&event).unwrap());
    };
    let command = concat!(
        "\"C:\\Program Files\\PowerShell\\7\\pwsh.exe\" -Command '",
        "Get-ChildItem -LiteralPath . -Force | Sort-Object Name | Format-Table -AutoSize'\n",
        "Get-Content -LiteralPath ./README.zh-CN.md -Encoding UTF8"
    );
    let command_json = Json::String(command.into()).compact();
    event(
        &mut app,
        "started",
        &format!(
            r#"{{"type":"commandExecution","id":"cmd","command":{command_json},"status":"inProgress"}}"#
        ),
    );
    event(
        &mut app,
        "started",
        r#"{"type":"webSearch","id":"web","query":"Rust Edition guide","action":null}"#,
    );
    shoot_if_asked(&mut app, "codex-activity-running");
    assert!(
        (244.0..=320.0).contains(&app.layout.agent.w),
        "{:?}",
        app.layout.agent
    );
    let rows = &app.agent.chat.transcript_controls;
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|(_, r)| r.h == 30.0));
    let running_command = app.agent.chat.session.history[1].activity.as_ref().unwrap();
    assert!(running_command.summary().contains(" · Get-ChildItem"));
    assert_eq!(
        app.agent.chat.session.history[2]
            .activity
            .as_ref()
            .unwrap()
            .state,
        ActivityState::Running
    );

    event(
        &mut app,
        "completed",
        r#"{"type":"webSearch","id":"web","query":"Rust Edition guide","action":{"type":"search","queries":["Rust Edition guide"]}}"#,
    );
    event(
        &mut app,
        "completed",
        r#"{"type":"commandExecution","id":"cmd","status":"failed","exitCode":1,"aggregatedOutput":"README.zh-CN.md was not found."}"#,
    );
    app.agent.chat.session.add(
        Role::Codex,
        "已找到 **Rust Edition 指南**。项目文档读取失败，可以展开命令查看原因。",
    );
    app.agent_message(0, &Json::parse(r#"{"method":"turn/completed","params":{"threadId":"fixture","turn":{"id":"fixture","status":"completed"}}}"#).unwrap());
    shoot_if_asked(&mut app, "codex-activity-completed");
    let controls = app
        .agent
        .chat
        .transcript_controls
        .iter()
        .map(|(c, _)| *c)
        .collect::<Vec<_>>();
    assert_eq!(controls, [Control::Activity(0), Control::Summary(1)]);

    // 命令留在原位置，网页操作从本轮摘要展开。
    app.agent_tab(true);
    assert!(matches!(app.agent.focus, Control::CopyBubble(_)));
    app.agent_tab(true);
    assert_eq!(app.agent.focus, Control::Summary(1));
    assert!(app.agent_key(&Key::Named(NamedKey::Enter)));
    paint(&mut app);
    app.agent_tab(true);
    assert_eq!(app.agent.focus, Control::Activity(0));
    assert!(app.agent_key(&Key::Named(NamedKey::Enter)));
    shoot_if_asked(&mut app, "codex-activity-expanded");
    let (_, row) = *app
        .agent
        .chat
        .transcript_controls
        .iter()
        .find(|(control, _)| *control == Control::CopyCommand(0))
        .unwrap();
    let parts = app.agent_parts().unwrap();
    let offset = parts.history.y - app.agent.chat.max_scroll + app.agent.chat.from_end;
    let (x, y) = center(row);
    click(&mut app, (x, y + offset));
    assert_eq!(app.clipboard.text().as_deref(), Some(command));
}
#[test]
fn codex_approval_is_inline_and_archived_without_live_actions() {
    use ik_config::Json;

    let dir = sample_folder("codex-inline-approval");
    let mut app = app_with(&dir, true);
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    app.agent.chat.session.begin_test_turn("请检查测试是否通过");
    let receive = |app: &mut App, event: &str| app.agent_message(0, &Json::parse(event).unwrap());
    receive(
        &mut app,
        r#"{"id":"allow-test","method":"item/commandExecution/requestApproval","params":{"threadId":"fixture","turnId":"fixture","command":"cargo test --locked -p ik-app","cwd":"E:\\Rust\\winc-src","reason":"需要运行本地测试。"}}"#,
    );
    shoot_if_asked(&mut app, "codex-approval-pending");
    let parts = app.agent_parts().unwrap();
    for (control, rect) in &app.agent.chat.transcript_controls {
        assert!(matches!(control, Control::Deny(0) | Control::Allow(0)));
        let screen = (
            rect.x + rect.w / 2.0,
            parts.history.y + rect.y + rect.h / 2.0 - app.agent.chat.max_scroll
                + app.agent.chat.from_end,
        );
        assert!(parts.history.contains(screen.0, screen.1));
        assert_eq!(app.agent_control_at(screen.0, screen.1), Some(*control));
        assert!(!parts.composer.contains(screen.0, screen.1));
    }
    assert_eq!(app.agent.chat.transcript_controls.len(), 2);
    app.agent_tab(true);
    assert_eq!(app.agent.focus, Control::Allow(0));
    receive(
        &mut app,
        r#"{"method":"serverRequest/resolved","params":{"threadId":"fixture","requestId":"allow-test"}}"#,
    );
    assert_eq!(app.focus, Focus::Agent);
    app.agent.chat.session.add(Role::Codex, "本次任务结束。");
    receive(
        &mut app,
        r#"{"method":"turn/completed","params":{"threadId":"fixture","turn":{"id":"fixture","status":"completed"}}}"#,
    );
    paint(&mut app);
    assert_eq!(app.agent.chat.transcript_controls.len(), 1);
    app.press_agent(Control::Summary(1));
    shoot_if_asked(&mut app, "codex-approval-archived");
    assert_eq!(
        app.agent.chat.transcript_controls[1].0,
        Control::Approval(0)
    );
    app.press_agent(Control::Approval(0));
    paint(&mut app);
    assert_eq!(app.agent.chat.transcript_controls.len(), 2);
    assert!(app.agent.chat.session.approval().is_none());
}
#[test]
fn codex_long_approval_reveals_the_command_before_its_actions() {
    use ik_config::Json;

    let dir = sample_folder("codex-long-approval");
    let mut app = app_with(&dir, true);
    app.frame.renderer = Some(offscreen(&app, (880.0, 460.0), SCALE));
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    app.agent.chat.session.begin_test_turn("Run a local check");
    let command = Json::String("echo check\n".repeat(40)).compact();
    let request = format!(
        r#"{{"id":12,"method":"item/commandExecution/requestApproval","params":{{"threadId":"fixture","turnId":"fixture","command":{command}}}}}"#
    );
    app.agent_message(0, &Json::parse(&request).unwrap());
    paint(&mut app);
    let history = app.agent_parts().unwrap().history;
    let (control, allow) = app.agent.chat.transcript_controls[1];
    assert_eq!(control, Control::Allow(0));
    let screen_y = |app: &App| {
        history.y + center(allow).1 - app.agent.chat.max_scroll + app.agent.chat.from_end
    };
    assert!(screen_y(&app) > history.bottom());
    app.agent_tab(true);
    paint(&mut app);
    assert!(history.contains(center(allow).0, screen_y(&app)));
    assert_eq!(
        app.agent_control_at(center(allow).0, screen_y(&app)),
        Some(control)
    );
}
#[test]
fn codex_questions_page_inline_and_archive_together() {
    use ik_config::Json;
    use winit::keyboard::{Key, NamedKey};

    let dir = sample_folder("codex-questions");
    let mut app = app_with(&dir, true);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    app.agent.chat.session.begin_test_turn("先问我三个问题。");
    let rpc = app.agent.capture_rpc();
    let event = Json::parse(r#"{"id":37,"method":"item/tool/requestUserInput","params":{"threadId":"fixture","turnId":"fixture","itemId":"call","isBlocking":false,"questions":[{"id":"mode","header":"模式","question":"想要哪种回答？","isOther":true,"options":[{"label":"快速","description":"只给关键结论。"},{"label":"详细","description":"说明原因和步骤。"}]},{"id":"note","header":"附加信息","question":"附上哪条备注？","options":null,"isSecret":true},{"id":"format","header":"格式","question":"用什么格式？","options":[{"label":"表格","description":""}]}]}}"#).unwrap();
    app.agent_message(0, &event);
    shoot_if_asked(&mut app, "codex-user-input-pending");
    let submit = Control::SubmitAnswers(0);
    let next = Control::ContinueAnswers(0, 1);
    assert!(app.overlays.form_dialog.is_none());
    assert_eq!(app.agent.chat.session.progress(), Some(Progress::UserInput));
    assert!(!app.agent_control_enabled(submit));
    assert!(!app.agent_control_enabled(next));
    assert!(!app.agent_control_enabled(Control::AnswerText(0, 1)));
    app.agent.chat.transcript_text.select_all();
    let selected = app.agent.chat.transcript_text.text().unwrap();
    assert!(selected.contains("1/3"));
    assert!(!selected.contains("附上哪条备注？"));
    let history = app.agent_parts().unwrap().history;
    let detail = Control::AnswerChoice(0, 0, 1);
    let (_, row) = app
        .agent
        .chat
        .transcript_controls
        .iter()
        .find(|(c, _)| *c == detail)
        .unwrap();
    let footer = app.agent.chat.transcript_controls.last().unwrap().1;
    let parts = app.agent_parts().unwrap();
    assert_eq!(app.agent.chat.max_scroll, 0.0);
    assert_eq!(parts.composer.y - (parts.history.y + footer.bottom()), 18.0);
    let (x, y) = center(*row);
    let screen = (
        x,
        y + history.y - app.agent.chat.max_scroll + app.agent.chat.from_end,
    );
    assert!(history.contains(screen.0, screen.1));
    click(&mut app, screen);
    assert_eq!(app.agent.focus, detail);
    app.agent_tab(false);
    assert_eq!(app.agent.focus, Control::AnswerText(0, 0));
    app.agent_tab(false);
    assert_eq!(app.agent.focus, next);
    assert!(app.agent_key(&Key::Named(NamedKey::Space)));
    paint(&mut app);
    assert_eq!(app.agent.focus, Control::AnswerText(0, 1));
    assert!(app.focused_field().unwrap().is_masked());
    app.edit_field(|field| field.insert("demo"));
    paint(&mut app);
    app.agent.chat.transcript_text.select_all();
    let selected = app.agent.chat.transcript_text.text().unwrap();
    assert!(selected.contains("2/3"));
    assert!(!selected.contains("demo"));
    assert!(app.agent_key(&Key::Named(NamedKey::Enter)));
    assert!(rpc.try_recv().is_err());
    assert!(app.agent.chat.draft.text().is_empty());
    app.press_agent(Control::AnswerPage(0, 0));
    paint(&mut app);
    assert_eq!(app.agent.focus, detail);
    assert!(app.agent_control_enabled(next));
    app.press_agent(next);
    paint(&mut app);
    assert_eq!(app.focused_field().unwrap().text(), "demo");
    app.agent_tab(false);
    assert_eq!(app.agent.focus, Control::ContinueAnswers(0, 2));
    assert!(app.agent_key(&Key::Named(NamedKey::Space)));
    paint(&mut app);
    assert!(!app.agent_control_enabled(submit));
    assert_eq!(app.agent.focus, Control::AnswerChoice(0, 2, 0));
    assert!(app.agent_key(&Key::Named(NamedKey::Space)));
    assert!(rpc.try_recv().is_err());
    app.agent_tab(false);
    assert_eq!(app.agent.focus, submit);
    shoot_if_asked(&mut app, "codex-user-input-ready");
    assert!(app.agent_key(&Key::Named(NamedKey::Space)));
    assert_eq!(
        rpc.try_recv().ok(),
        Json::parse(
            r#"{"id":37,"result":{"answers":{"mode":{"answers":["详细"]},"note":{"answers":["demo"]},"format":{"answers":["表格"]}}}}"#
        )
    );
    assert!(app.agent.chat.session.busy());
    assert_eq!(app.focus, Focus::Agent);
    assert!(!app.agent_control_enabled(submit));
    app.press_agent(submit);
    assert!(rpc.try_recv().is_err());
    shoot_if_asked(&mut app, "codex-user-input-answered");
    assert!(app.agent.chat.transcript_controls.is_empty());
    app.agent.chat.transcript_text.select_all();
    let transcript = app.agent.chat.transcript_text.text().unwrap();
    assert!(
        transcript.contains("想要哪种回答？") && transcript.contains("详细 – 说明原因和步骤。")
    );
    assert!(transcript.contains("附上哪条备注？") && transcript.contains("•••"));
    assert!(transcript.contains("用什么格式？") && transcript.contains("表格"));
    assert!(transcript.contains("3 个问题") || transcript.contains("3 questions"));
    assert!(!transcript.contains("demo"));
}
#[test]
fn codex_question_fields_are_invalidated_when_stopping_or_switching_projects() {
    use ik_config::Json;

    let mut app = app_with(&sample_folder("codex-stop-question"), true);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    app.agent.chat.session.begin_test_turn("Ask for a choice.");
    let rpc = app.agent.capture_rpc();
    let event = Json::parse(r#"{"id":0,"method":"item/tool/requestUserInput","params":{"threadId":"fixture","turnId":"fixture","itemId":"call","isBlocking":true,"questions":[{"id":"answer","header":"Answer","question":"What do you choose?"}]}}"#).unwrap();
    app.agent_message(0, &event);
    paint(&mut app);
    app.agent_tab(true);
    let text = Control::AnswerText(0, 0);
    assert_eq!(app.agent.focus, text);
    app.edit_field(|field| field.insert("not sent"));
    let submit = Control::SubmitAnswers(0);
    assert!(app.agent_control_enabled(submit));
    app.press_agent(Control::Send);
    assert_eq!(
        rpc.try_recv().unwrap().get("method").and_then(Json::as_str),
        Some("turn/interrupt")
    );
    assert!(!app.agent_control_enabled(text));
    assert!(!app.agent_control_enabled(submit));
    assert_eq!(app.agent.focus, Control::Input);
    assert!(app.agent.chat.draft.text().is_empty());
    app.agent_message(0, &Json::parse(r#"{"method":"turn/completed","params":{"threadId":"fixture","turn":{"id":"fixture","status":"interrupted"}}}"#).unwrap());
    assert!(!app.agent.chat.session.busy());
    assert!(
        !app.agent
            .chat
            .session
            .history
            .iter()
            .any(|m| matches!(m.role, Role::Answered))
    );
    app.agent.chat.session.begin_test_turn("Ask again.");
    app.agent_message(0, &event);
    assert!(app.agent.chat.session.user_input().is_some());
    app.open_path(&sample_folder("codex-question-other-project"));
    paint(&mut app);
    assert!(app.agent.chat.session.user_input().is_none());
    assert!(app.agent.chat.transcript_controls.is_empty());
}
#[test]
fn a_question_taller_than_the_history_can_be_answered_and_submitted_by_tab() {
    use ik_config::Json;
    use winit::keyboard::{Key, NamedKey};

    let mut app = app_with(&sample_folder("codex-tall-question"), false);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    app.agent
        .chat
        .session
        .begin_test_turn("Ask a long question.");
    let rpc = app.agent.capture_rpc();
    let lead = "Which kind of response do you prefer?\\n".repeat(60);
    let event = format!(
        r#"{{"id":"wide","method":"item/tool/requestUserInput","params":{{"threadId":"fixture","turnId":"fixture","itemId":"call","isBlocking":true,"questions":[{{"id":"answer","header":"Answer","question":"{lead}","options":[{{"label":"Detailed","description":"More steps."}}]}}]}}}}"#
    );
    app.agent_message(0, &Json::parse(&event).unwrap());
    paint(&mut app);
    let history = app.agent_parts().unwrap().history;
    assert!(
        app.agent.chat.from_end > 0.0,
        "a tall form should reveal its top"
    );
    app.agent_tab(true);
    assert_eq!(app.agent.focus, Control::AnswerChoice(0, 0, 0));
    app.agent_key(&Key::Named(NamedKey::Space));
    app.agent_tab(false);
    assert_eq!(app.agent.focus, Control::SubmitAnswers(0));
    paint(&mut app);
    let (_, submit) = app.agent.chat.transcript_controls.last().unwrap();
    assert!(submit.bottom() - app.agent.chat.max_scroll + app.agent.chat.from_end <= history.h);
    app.agent_key(&Key::Named(NamedKey::Enter));
    assert_eq!(
        rpc.try_recv().ok(),
        Json::parse(r#"{"id":"wide","result":{"answers":{"answer":{"answers":["Detailed"]}}}}"#)
    );
}
#[test]
fn codex_composer_uses_cascading_model_menu_checked_permissions_and_disabled_mic() {
    use crate::app::input::context_menu::{MenuTarget, PopupRow};
    use ik_config::Json;
    use winit::keyboard::{Key, NamedKey};

    let dir = sample_folder("codex-composer-menus");
    let mut app = app_with(&dir, false);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    app.agent.prime_rpc();
    app.agent_message(0, &Json::parse(r#"{"id":5,"result":{"data":[{"model":"fixture-model","displayName":"Fixture Model","defaultReasoningEffort":"low","supportedReasoningEfforts":[{"reasoningEffort":"low"},{"reasoningEffort":"high"}]}]}}"#).unwrap());
    paint(&mut app);
    let model = MenuCommand::AgentModel(Some(0));
    app.agent_tab(false);
    assert_eq!(app.agent.focus, Control::Quick);
    app.agent_tab(false);
    assert_eq!(app.agent.focus, Control::Model);
    assert!(app.agent_key(&Key::Named(NamedKey::Enter)));
    assert_eq!(
        app.overlays.context_menu.as_ref().unwrap().target,
        MenuTarget::AgentModel
    );
    assert_eq!(app.menu_check(MenuCommand::AgentModel(None)), Some(true));
    shoot_if_asked(&mut app, "codex-model-menu");
    assert!(app.popup_logical_key(&Key::Character("fixture".into())));
    assert_eq!(app.popup().unwrap().levels[0].rows.len(), 2);
    assert!(app.popup_logical_key(&Key::Named(NamedKey::ArrowRight)));
    assert_eq!(app.popup().unwrap().levels.len(), 2);
    shoot_if_asked(&mut app, "codex-model-effort-menu");
    assert!(app.popup_logical_key(&Key::Named(NamedKey::ArrowDown)));
    assert!(app.popup_logical_key(&Key::Named(NamedKey::Enter)));
    assert_eq!(app.menu_check(model), Some(true));
    assert_eq!(app.menu_check(MenuCommand::AgentEffort(0, 1)), Some(true));
    assert_eq!(
        app.agent.chat.session.preferences.model_label(),
        "Fixture Model"
    );
    assert_eq!(
        app.agent.chat.session.preferences.active_effort(),
        Some("high")
    );
    app.agent_tab(false);
    assert_eq!(app.agent.focus, Control::Plan);
    app.agent_tab(false);
    assert_eq!(app.agent.focus, Control::Permission);
    assert!(app.agent_key(&Key::Named(NamedKey::Enter)));
    assert_eq!(
        app.overlays.context_menu.as_ref().unwrap().target,
        MenuTarget::AgentPermission
    );
    assert_eq!(app.menu_check(MenuCommand::AgentWorkspace), Some(true));
    assert_eq!(app.popup().unwrap().levels[0].rows.len(), 4);
    assert!(app.popup().unwrap().levels[0].rows.iter().all(|row| {
        matches!(row, PopupRow::Item { label, icon: Some(_), .. } if label.subtitle.is_some())
    }));
    shoot_if_asked(&mut app, "codex-permission-menu");
    assert!(app.popup_logical_key(&Key::Named(NamedKey::ArrowDown)));
    assert!(app.popup_logical_key(&Key::Named(NamedKey::ArrowDown)));
    assert!(app.popup_logical_key(&Key::Named(NamedKey::Enter)));
    assert_eq!(app.menu_check(MenuCommand::AgentReadOnly), Some(true));
    let rpc = app.agent.capture_rpc();
    paint(&mut app);
    let voice = app
        .agent_parts()
        .unwrap()
        .controls
        .into_iter()
        .find(|(control, _)| *control == Control::Voice)
        .unwrap();
    assert_eq!(voice.0, Control::Voice);
    assert!(!app.agent_control_enabled(voice.0));
    click(&mut app, center(voice.1));
    assert_eq!(app.agent.focus, Control::Permission);
    assert!(rpc.try_recv().is_err());
    app.agent.chat.session.begin_test_turn("Continue");
    assert!(!app.agent_control_enabled(Control::Model));
    assert!(!app.agent_control_enabled(Control::Permission));
}
#[test]
fn composer_quick_actions_and_slash_commands_share_the_popup() {
    use crate::app::input::context_menu::{MenuTarget, PopupRow};
    use winit::keyboard::{Key, NamedKey};

    let mut app = app_with(&sample_folder("codex-quick-actions"), false);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    let resource_home = tempfile::tempdir().unwrap();
    app.refresh_agent_settings(Some(resource_home.path().to_owned()), None);
    let rpc = app.agent.capture_rpc();
    app.agent.chat.draft.set_text("Keep this draft");
    paint(&mut app);
    let parts = app.agent_parts().unwrap();
    let rect = |control| {
        parts
            .controls
            .iter()
            .find(|row| row.0 == control)
            .unwrap()
            .1
    };
    let quick = rect(Control::Quick);
    let model = rect(Control::Model);
    let footer = [
        Control::Quick,
        Control::Model,
        Control::Permission,
        Control::Usage,
        Control::Voice,
        Control::Send,
    ]
    .map(rect);
    assert_eq!(
        quick.x,
        parts.composer.x + 8.0,
        "quick actions start at the left edge"
    );
    assert_eq!(footer[2].w, footer[2].h, "permissions must be icon only");
    assert!(model.x - quick.right() <= 4.0);
    assert!(
        footer
            .iter()
            .all(|&button| button.w > 0.0 && button.intersect(parts.composer) == button)
    );
    assert!(footer.windows(2).all(|row| row[0].right() <= row[1].x));
    // At the default dock width the model and usage labels fit without shrinking.
    assert_eq!(
        [Control::Model, Control::Usage].map(|control| rect(control).w),
        app.agent.chat.footer_widths,
    );
    click(&mut app, center(quick));
    shoot_if_asked(&mut app, "codex-quick-actions");
    let popup = &app.popup().unwrap().levels[0];
    assert!(popup.rect.bottom() <= parts.composer.y);
    assert_eq!(popup.rows.len(), 6);
    assert!(
        matches!(&popup.rows[1], PopupRow::Item { key, enabled: false, .. } if key == "/compact")
    );
    let status = center(popup.row_rects[4]);
    click(&mut app, status);
    assert_eq!(app.agent.chat.draft.text(), "Keep this draft");
    assert!(app.agent_usage_popup().is_some());

    click(&mut app, center(parts.input));
    assert_eq!(app.focus, Focus::Agent);
    assert!(app.agent_usage_popup().is_none());
    let type_in = |app: &mut App, text| {
        app.edit_field(|field| {
            field.select_all();
            field.insert(text)
        })
    };
    type_in(&mut app, "/");
    assert_eq!(app.focus, Focus::Agent);
    assert_eq!(
        app.overlays.context_menu.as_ref().unwrap().target,
        MenuTarget::AgentSlash
    );
    shoot_if_asked(&mut app, "codex-slash-commands-wide");
    let list = &app.popup().unwrap().levels[0];
    assert_eq!(list.rect.x, parts.composer.x);
    assert_eq!(list.rect.w, parts.composer.w);
    assert!((0.0..=6.0).contains(&(parts.composer.y - list.rect.bottom())));
    assert_eq!(list.rows.len(), 6);
    assert!(
        list.rows
            .iter()
            .all(|row| !matches!(row, PopupRow::Submenu { .. }))
    );
    assert!(list.rows[..5].iter().all(|row| matches!(
        row,
        PopupRow::Item { label, icon: Some(_), .. } if label.subtitle.is_some()
    )));
    assert!(list.row_rects[..5].iter().all(|row| row.h == 24.0));
    assert!(!app.popup_logical_key(&Key::Character("st".into())));
    app.edit_field(|field| field.insert("st"));
    shoot_if_asked(&mut app, "codex-slash-filter");
    assert!(
        matches!(&app.popup().unwrap().levels[0].rows[..], [PopupRow::Item { key, enabled: true, .. }] if key == "/status")
    );
    assert!(app.popup_logical_key(&Key::Named(NamedKey::Enter)));
    assert!(app.agent_usage_popup().is_some());
    assert!(app.agent.chat.draft.text().is_empty());
    assert!(rpc.try_recv().is_err());

    click(&mut app, center(parts.input));
    type_in(&mut app, "/compact");
    assert!(app.popup_logical_key(&Key::Named(NamedKey::Enter)));
    assert_eq!(app.agent.chat.draft.text(), "/compact");
    assert!(app.popup_logical_key(&Key::Named(NamedKey::Escape)));
    assert!(app.agent.open && app.popup().is_none());
    assert_eq!(app.agent.chat.draft.text(), "/compact");
    type_in(&mut app, "/src/main.rs");
    assert!(app.popup().is_none());
    assert_eq!(app.agent.chat.draft.text(), "/src/main.rs");
    assert!(rpc.try_recv().is_err());

    app.agent.chat.session.begin_test_turn("First question");
    let completed = ik_config::Json::parse(
        r#"{"method":"turn/completed","params":{"threadId":"fixture","turn":{"id":"fixture","status":"completed"}}}"#,
    ).unwrap();
    app.agent_message(0, &completed);
    type_in(&mut app, "/compact");
    assert!(app.popup_logical_key(&Key::Named(NamedKey::Enter)));
    assert_eq!(
        app.agent.chat.session.progress(),
        Some(Progress::Compacting)
    );
    assert!(app.agent.chat.draft.text().is_empty());
    let compact = rpc.try_recv().unwrap();
    assert_eq!(
        compact.get("method").and_then(ik_config::Json::as_str),
        Some("thread/compact/start")
    );
    assert!(rpc.try_recv().is_err());
}
#[test]
fn composer_resource_list_fills_width_while_other_popovers_stay_compact() {
    use crate::app::agent::{USAGE_PAD, USAGE_ROW, USAGE_RULE};

    let mut app = app_with(&sample_folder("codex-popover-alignment"), true);
    app.frame.renderer = Some(offscreen(&app, (1600.0, 820.0), SCALE));
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    let resource_home = tempfile::tempdir().unwrap();
    app.refresh_agent_settings(Some(resource_home.path().to_owned()), None);
    let _rpc = app.agent.capture_rpc();
    assert_eq!(USAGE_PAD, crate::app::POPUP_PAD);
    assert_eq!(USAGE_ROW, crate::theme::POPUP_ROW);
    assert_eq!(USAGE_RULE, crate::theme::POPUP_SEPARATOR);

    for width in [320.0, 480.0, 720.0] {
        app.drag_agent_width(Some(width));
        for draft in ["/", "/\nsecond line\nthird line"] {
            app.agent.chat.draft.set_text(draft);
            paint(&mut app);
            let composer = app.agent_parts().unwrap().composer;
            let panel = app.layout.agent;
            let assert_aligned = |control, card: Rect| {
                if control == Control::Permission {
                    assert_eq!(card.right(), composer.right());
                } else {
                    assert_eq!(card.x, composer.x);
                }
                if control == Control::Quick {
                    assert_eq!(card.w, composer.w);
                } else {
                    assert!(card.w <= composer.w.min(420.0));
                }
                if control != Control::Quick && width >= 480.0 {
                    assert!(
                        card.w < composer.w,
                        "a wider dock must not stretch the popover"
                    );
                }
                assert_eq!(card.bottom(), composer.y - 6.0);
                assert_eq!(card.intersect(panel), card);
            };

            for control in [Control::Quick, Control::Permission, Control::Model] {
                let button = app
                    .agent_parts()
                    .unwrap()
                    .controls
                    .into_iter()
                    .find(|(candidate, _)| *candidate == control)
                    .unwrap()
                    .1;
                click(&mut app, center(button));
                paint(&mut app);
                let list = &app.popup().unwrap().levels[0];
                assert_aligned(control, list.rect);
                assert_eq!(list.row_rects[0].y - list.rect.y, USAGE_PAD);
                assert_eq!(
                    list.rect.bottom() - list.row_rects.last().unwrap().bottom(),
                    USAGE_PAD
                );
                if width == 720.0 && draft == "/" {
                    let name = match control {
                        Control::Quick => "codex-compact-quick-wide",
                        Control::Permission => "codex-compact-permission-wide",
                        _ => "codex-compact-model-wide",
                    };
                    shoot_if_asked(&mut app, name);
                }
                app.dismiss_popup();
            }

            let input = app.agent_parts().unwrap().input;
            click(&mut app, center(input));
            app.agent.chat.draft.set_text("/");
            app.sync_agent_slash();
            paint(&mut app);
            let composer = app.agent_parts().unwrap().composer;
            let slash = app.popup().unwrap().levels[0].rect;
            assert_eq!(slash.x, composer.x);
            assert_eq!(slash.w, composer.w);
            assert_eq!(slash.bottom(), composer.y - 6.0);
            app.dismiss_popup();

            let button = app
                .agent_parts()
                .unwrap()
                .controls
                .into_iter()
                .find(|(control, _)| *control == Control::Usage)
                .unwrap()
                .1;
            click(&mut app, center(button));
            let usage = app.agent_usage_popup().unwrap();
            assert_eq!(usage.right(), composer.right());
            assert_eq!(usage.w, composer.w.min(300.0));
            assert_eq!(usage.bottom(), slash.bottom());
            if width == 720.0 && draft == "/" {
                shoot_if_asked(&mut app, "codex-compact-usage-wide");
            }
            app.dismiss_agent_usage();
        }
    }

    // An already-open menu follows both width and input-height changes.
    app.press_agent(Control::Permission);
    paint(&mut app);
    let natural_width = app.popup().unwrap().levels[0].rect.w;
    app.drag_agent_width(Some(320.0));
    app.agent.chat.draft.set_text("first\nsecond\nthird");
    paint(&mut app);
    let expected = app
        .agent_composer_popup(Control::Permission, natural_width, 170.0)
        .unwrap();
    assert_eq!(app.popup().unwrap().levels[0].rect, expected);

    // In a short window it scrolls above the composer, never over the input.
    let height = 220.0 + crate::theme::TOP_BAR_END + crate::theme::STATUS_HEIGHT;
    app.frame.renderer = Some(offscreen(&app, (1000.0, height), SCALE));
    app.relayout();
    paint(&mut app);
    let list = &app.popup().unwrap().levels[0];
    assert!(list.rect.h < list.content);
    assert!(list.rect.y >= app.agent_parts().unwrap().history.y);
    assert!(app.popup_logical_key(&winit::keyboard::Key::Named(
        winit::keyboard::NamedKey::ArrowUp
    )));
    paint(&mut app);
    assert!(app.popup().unwrap().levels[0].scroll > 0.0);
    shoot_if_asked(&mut app, "codex-permission-menu-short");
}
#[test]
fn slash_list_follows_the_composer_and_reveals_rows_in_a_short_window() {
    use winit::keyboard::{Key, NamedKey};

    let mut app = app_with(&sample_folder("codex-slash-list-resize"), true);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    app.edit_field(|field| field.insert("/"));
    paint(&mut app);
    let wide = app.popup().unwrap().levels[0].rect;

    // Keep the agent dock visible while leaving less room than the list needs.
    let height = 220.0 + crate::theme::TOP_BAR_END + crate::theme::STATUS_HEIGHT;
    app.frame.renderer = Some(offscreen(&app, (1000.0, height), SCALE));
    app.relayout();
    app.drag_agent_width(Some(244.0));
    paint(&mut app);
    let parts = app.agent_parts().unwrap();
    let list = &app.popup().unwrap().levels[0];
    assert!(list.rect.w < wide.w);
    assert_eq!(
        (list.rect.x, list.rect.w),
        (parts.composer.x, parts.composer.w)
    );
    assert!((0.0..=6.0).contains(&(parts.composer.y - list.rect.bottom())));
    assert!(list.rect.y >= parts.history.y);
    assert!(list.rect.h < list.content);

    assert!(app.popup_logical_key(&Key::Named(NamedKey::ArrowUp)));
    shoot_if_asked(&mut app, "codex-slash-commands-narrow");
    let popup = app.popup().unwrap();
    let list = &popup.levels[0];
    assert!(list.scroll > 0.0);
    let last = list.rows.len() - 1;
    assert_eq!(list.hover, Some(last));
    let (x, y) = center(list.row_rects[last]);
    assert_eq!(popup.hit(x, y), Some((0, Some(last))));
    assert!(app.popup_logical_key(&Key::Named(NamedKey::Escape)));
    assert_eq!(app.agent.chat.draft.text(), "/");
    assert!(app.popup().is_none());
}
#[test]
fn context_usage_popover_tracks_rpc_and_dismisses_without_sending_messages() {
    use ik_config::Json;
    use winit::keyboard::{Key, NamedKey};

    let mut app = app_with(&sample_folder("codex-context-usage"), false);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    app.agent.chat.session.begin_test_turn("Inspect context");
    let rpc = app.agent.capture_rpc();
    let permission = app.agent.chat.session.preferences.permission;
    paint(&mut app);
    let parts = app.agent_parts().unwrap();
    let button = parts
        .controls
        .into_iter()
        .find(|(control, _)| *control == Control::Usage)
        .unwrap()
        .1;
    assert_eq!(button.w, button.h, "empty usage shows only the ring");
    click(&mut app, center(button));
    assert_eq!(app.agent.focus, Control::Usage);
    let card = app.agent_usage_popup().unwrap();
    assert!(card.bottom() < parts.composer.y);
    assert_eq!(card.intersect(app.layout.agent), card);
    assert!(app.agent.chat.session.context_usage.is_none());
    shoot_if_asked(&mut app, "codex-context-usage-empty");
    let empty = pixels(&app, card);

    app.agent_message(0, &Json::parse(
        r#"{"method":"thread/tokenUsage/updated","params":{"threadId":"fixture","turnId":"fixture","tokenUsage":{"last":{"totalTokens":17000,"inputTokens":16600,"outputTokens":400,"reasoningOutputTokens":0,"cachedInputTokens":15700},"total":{"totalTokens":38000,"inputTokens":33000,"outputTokens":5000,"reasoningOutputTokens":0,"cachedInputTokens":15800},"modelContextWindow":872000}}}"#
    ).unwrap());
    shoot_if_asked(&mut app, "codex-context-usage");
    assert_ne!(pixels(&app, card), empty);
    click(&mut app, center(card));
    assert_eq!(app.agent_usage_popup(), Some(card));
    assert!(app.agent_key(&Key::Named(NamedKey::Escape)));
    assert!(app.agent.open);
    assert!(app.agent_usage_popup().is_none());
    assert!(app.agent_key(&Key::Named(NamedKey::Enter)));
    assert!(app.agent_usage_popup().is_some());
    // Test the compact layout without launching a window.
    let dock = app.layout.agent;
    app.layout.agent = Rect::new(dock.x, dock.y, 244.0, 210.0);
    let compact = app.agent_usage_popup().unwrap();
    assert_eq!(compact.intersect(app.layout.agent), compact);
    app.layout.agent = dock;

    let outside = (parts.input.right() - 3.0, center(parts.input).1);
    assert!(!card.contains(outside.0, outside.1));
    click(&mut app, outside);
    assert_eq!(app.focus, Focus::Agent);
    assert!(app.agent_usage_popup().is_none());
    assert_eq!(app.agent.chat.session.preferences.permission, permission);
    assert!(rpc.try_recv().is_err());

    click(&mut app, center(button));
    app.agent_closed(0, None);
    assert!(app.agent_usage_popup().is_none());
    assert!(app.agent.chat.session.context_usage.is_none());
}
#[test]
fn context_usage_popover_breaks_down_tools_and_scrolls_independently() {
    use crate::app::agent::ToolKind;
    use ik_config::Json;
    use winit::dpi::PhysicalPosition;
    use winit::event::{MouseScrollDelta, TouchPhase};
    use winit::keyboard::{Key, NamedKey};

    let mut app = app_with(&sample_folder("codex-tool-usage"), false);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    app.agent.chat.session.begin_test_turn("Inspect usage");
    let rpc = app.agent.capture_rpc();
    for (method, item) in [
        (
            "started",
            r#"{"id":"m1","type":"mcpToolCall","server":"docs","tool":"lookup"}"#,
        ),
        (
            "completed",
            r#"{"id":"m1","type":"mcpToolCall","server":"docs","tool":"lookup","status":"completed"}"#,
        ),
        (
            "completed",
            r#"{"id":"m2","type":"mcpToolCall","server":"docs","tool":"lookup","status":"failed"}"#,
        ),
        (
            "completed",
            r#"{"id":"m3","type":"mcpToolCall","server":"docs","tool":"read","status":"completed"}"#,
        ),
        (
            "completed",
            r#"{"id":"c1","type":"commandExecution","command":"git status","exitCode":0,"status":"completed"}"#,
        ),
        (
            "completed",
            r#"{"id":"f1","type":"fileChange","changes":[],"status":"completed"}"#,
        ),
        (
            "completed",
            r#"{"id":"w1","type":"webSearch","query":"documentation"}"#,
        ),
        (
            "completed",
            r#"{"id":"d1","type":"dynamicToolCall","tool":"prompt","success":true,"status":"completed"}"#,
        ),
        (
            "completed",
            r#"{"id":"s1","type":"collabAgentToolCall","tool":"spawnAgent","status":"completed"}"#,
        ),
        (
            "completed",
            r#"{"id":"i1","type":"imageView","path":"fixture.png"}"#,
        ),
        (
            "completed",
            r#"{"id":"a1","type":"agentMessage","text":"Done."}"#,
        ),
    ] {
        let event = format!(
            r#"{{"method":"item/{method}","params":{{"threadId":"fixture","turnId":"fixture","item":{item}}}}}"#
        );
        app.agent_message(0, &Json::parse(&event).unwrap());
    }
    let usage = &app.agent.chat.session.tool_usage;
    assert_eq!(usage.counts.values().sum::<usize>(), 9);
    assert_eq!(usage.counts[&ToolKind::Mcp], 3);
    assert_eq!(usage.mcp[&("docs".into(), "lookup".into())], 2);
    for kind in [
        ToolKind::Terminal,
        ToolKind::FileChange,
        ToolKind::Web,
        ToolKind::Dynamic,
        ToolKind::Subagent,
        ToolKind::Image,
    ] {
        assert_eq!(usage.counts[&kind], 1);
    }
    app.agent_message(0, &Json::parse(
        r#"{"method":"thread/tokenUsage/updated","params":{"threadId":"fixture","turnId":"fixture","tokenUsage":{"last":{"totalTokens":135600,"inputTokens":117000,"cachedInputTokens":114100},"total":{"totalTokens":3100000,"inputTokens":2982000,"cachedInputTokens":2550000},"modelContextWindow":983000}}}"#
    ).unwrap());
    paint(&mut app);
    let parts = app.agent_parts().unwrap();
    let button = parts
        .controls
        .iter()
        .find(|(c, _)| *c == Control::Usage)
        .unwrap()
        .1;
    click(&mut app, center(button));
    shoot_if_asked(&mut app, "codex-tool-usage");
    let dock = app.layout.agent;
    app.layout.agent = Rect::new(dock.x, dock.y, 244.0, 260.0);
    let card = app.agent_usage_popup().unwrap();
    assert!(app.agent_usage_content_height() > card.h);
    assert_eq!(card.intersect(app.layout.agent), card);
    app.pointer.mouse = center(card);
    let transcript = app.agent.chat.from_end;
    let delta = MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, -40.0));
    app.on_wheel_event(delta, TouchPhase::Moved);
    let scrolled = app.agent_usage_scroll(card);
    assert!(scrolled > 0.0);
    // Touch scrolling uses the shared target instead of the mouse-event entry point.
    app.on_wheel(delta);
    assert!(app.agent_usage_scroll(card) > scrolled);
    assert_eq!(app.agent.chat.from_end, transcript);
    assert!(app.agent_key(&Key::Named(NamedKey::End)));
    assert_eq!(
        app.agent_usage_scroll(card),
        app.agent_usage_content_height() - card.h
    );
    assert!(app.agent_key(&Key::Named(NamedKey::Home)));
    assert_eq!(app.agent_usage_scroll(card), 0.0);
    assert!(app.agent_key(&Key::Named(NamedKey::PageDown)));
    assert!(app.agent_usage_scroll(card) > 0.0);
    assert!(app.agent_key(&Key::Named(NamedKey::Escape)));
    assert!(app.agent_key(&Key::Named(NamedKey::Enter)));
    assert_eq!(app.agent_usage_scroll(card), 0.0);
    assert!(rpc.try_recv().is_err());
}
