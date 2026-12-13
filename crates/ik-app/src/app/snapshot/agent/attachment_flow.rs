//! Agent 离屏交互回归测试。
use super::*;

#[test]
fn codex_build_stays_visible_after_the_turn_finishes() {
    let dir = sample_folder("codex-visible-build");
    let mut app = app_with(&dir, false);
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    app.agent.chat.session.begin_test_turn("Build the project");
    let send = |app: &mut App, event| app.agent_message(0, &ik_config::Json::parse(event).unwrap());
    send(
        &mut app,
        r#"{"method":"item/started","params":{"threadId":"fixture","turnId":"fixture","item":{"id":"build","type":"commandExecution","command":"cargo build","status":"inProgress"}}}"#,
    );
    send(
        &mut app,
        r#"{"method":"item/commandExecution/outputDelta","params":{"threadId":"fixture","turnId":"fixture","itemId":"build","delta":"Compiling demo\n"}}"#,
    );
    paint(&mut app);
    assert!(transcript_text(&mut app).contains("Compiling demo"));
    send(
        &mut app,
        r#"{"method":"item/completed","params":{"threadId":"fixture","turnId":"fixture","item":{"id":"build","type":"commandExecution","status":"completed","exitCode":0}}}"#,
    );
    send(
        &mut app,
        r#"{"method":"turn/completed","params":{"threadId":"fixture","turn":{"id":"fixture","status":"completed"}}}"#,
    );
    paint(&mut app);
    assert!(
        app.agent
            .chat
            .transcript_controls
            .iter()
            .any(|(control, _)| *control == Control::Activity(0))
    );
}

const IDE_TERMINAL_BUILD: &str = r#"{
    "id": "ide-build",
    "method": "item/tool/call",
    "params": {
        "threadId": "fixture", "turnId": "fixture", "callId": "build",
        "tool": "run_in_ide_terminal",
        "arguments": { "argv": ["cargo", "build", "--offline"] }
    }
}"#;
#[test]
fn codex_ide_terminal_refuses_restricted_and_stale_turns() {
    use crate::app::agent::Permission;
    use ik_config::Json;

    let mut app = app_with(&sample_folder("agent-terminal-policy"), false);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    let rpc = app.agent.capture_rpc();
    app.agent
        .chat
        .session
        .begin_test_turn("Build this workspace");
    for permission in [
        Permission::Workspace,
        Permission::ReadOnly,
        Permission::UnattendedWorkspace,
    ] {
        app.agent.chat.session.preferences.permission = permission;
        app.agent_message(0, &Json::parse(IDE_TERMINAL_BUILD).unwrap());
        let response = rpc.try_recv().unwrap();
        assert_eq!(
            response
                .get("result")
                .unwrap()
                .get("success")
                .and_then(Json::as_bool),
            Some(false)
        );
    }
    app.agent.chat.session.preferences.permission = Permission::FullAccess;
    let stale = IDE_TERMINAL_BUILD.replace(r#""turnId": "fixture""#, r#""turnId": "old""#);
    app.agent_message(0, &Json::parse(&stale).unwrap());
    let response = rpc.try_recv().unwrap();
    assert_eq!(
        response
            .get("result")
            .unwrap()
            .get("success")
            .and_then(Json::as_bool),
        Some(false)
    );
    assert_eq!(app.terminal.tab_count(), 0);
    assert!(
        app.agent
            .chat
            .session
            .history
            .iter()
            .all(|message| message.activity.is_none())
    );
}
#[test]
#[ignore = "requires cargo on PATH and a built ik-ide-pty beside the development executable"]
fn codex_ide_terminal_builds_through_the_real_helper_and_returns_output() {
    use crate::app::agent::Permission;
    use ik_config::Json;

    let dir = sample_folder("agent-terminal-build");
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"agent-terminal-fixture\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    let mut app = app_with(&dir, false);
    app.config.agent_enabled = Some(true);
    app.config.terminal_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    let rpc = app.agent.capture_rpc();
    app.agent.chat.session.preferences.permission = Permission::FullAccess;
    app.agent
        .chat
        .session
        .begin_test_turn("Build this workspace");
    let exe = std::env::current_exe().unwrap();
    let helper = exe
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join(format!("ik-ide-pty{}", std::env::consts::EXE_SUFFIX));
    app.attach_test_terminal_helper(&helper);
    app.agent_message(0, &Json::parse(IDE_TERMINAL_BUILD).unwrap());
    assert!(app.agent_parts().unwrap().terminal_status.h > 0.0);
    assert!(app.agent.chat.session.history.iter().any(|message| {
        message.activity.as_ref().is_some_and(|activity| {
            activity.details == "cargo build --offline" && activity.state == ActivityState::Running
        })
    }));
    let wait = |app: &mut App| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            app.poll_terminal();
            app.sync_terminal();
            paint(app);
            if let Ok(response) = rpc.try_recv() {
                break response;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "IDE terminal did not report completion"
            );
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
    };
    let result = wait(&mut app);
    assert_eq!(app.agent_parts().unwrap().terminal_status, Rect::default());
    assert_eq!(
        result
            .get("result")
            .unwrap()
            .get("success")
            .and_then(Json::as_bool),
        Some(true),
        "{}",
        result.compact()
    );
    let binary = dir.join("target/debug").join(format!(
        "agent-terminal-fixture{}",
        std::env::consts::EXE_SUFFIX
    ));
    assert!(binary.is_file());
    let activity = app
        .agent
        .chat
        .session
        .history
        .iter()
        .find_map(|m| m.activity.as_ref())
        .unwrap();
    assert_eq!(activity.exit, Some(0));
    assert_eq!(activity.state, ActivityState::Completed);
    assert!(
        activity.output.contains("agent-terminal-fixture"),
        "{:?}",
        activity.output
    );
    assert!(
        app.terminal
            .tabs
            .iter()
            .any(|tab| tab.name == "cargo build --offline")
    );

    std::fs::write(
        dir.join("src/main.rs"),
        "compile_error!(\"IDE failure fixture\");\nfn main() {}\n",
    )
    .unwrap();
    let failed_call = IDE_TERMINAL_BUILD
        .replace("\"ide-build\"", "\"ide-build-failed\"")
        .replace(r#""callId": "build""#, r#""callId": "failed-build""#);
    app.agent_message(0, &Json::parse(&failed_call).unwrap());
    assert!(app.agent_parts().unwrap().terminal_status.h > 0.0);
    let result = wait(&mut app);
    assert_eq!(app.agent_parts().unwrap().terminal_status, Rect::default());
    assert_eq!(
        result
            .get("result")
            .unwrap()
            .get("success")
            .and_then(Json::as_bool),
        Some(false)
    );
    let failed = app
        .agent
        .chat
        .session
        .history
        .iter()
        .rev()
        .find_map(|m| m.activity.as_ref())
        .unwrap();
    assert_eq!(failed.exit, Some(101));
    assert_eq!(failed.state, ActivityState::Failed);
    assert!(
        failed.output.contains("IDE failure fixture"),
        "{:?}",
        failed.output
    );
}
#[test]
fn codex_stream_keeps_reading_position_and_follows_at_bottom() {
    let dir = sample_folder("codex-stream-anchor");
    let mut app = app_with(&dir.join("a.txt"), true);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    app.agent.chat.session.begin_test_turn("Explain");
    let stream = |app: &mut App| {
        let delta = "paragraph about code and layout.\\n\\n".repeat(50);
        let msg = format!(
            r#"{{"method":"item/agentMessage/delta","params":{{"threadId":"fixture","turnId":"fixture","itemId":"answer","delta":"{delta}"}}}}"#
        );
        app.agent_message(0, &ik_config::Json::parse(&msg).unwrap());
        paint(app);
    };
    stream(&mut app);
    assert!(app.agent.chat.max_scroll > 300.0);
    let (x, y) = center(app.agent_parts().unwrap().history);
    assert!(app.scroll_agent(x, y, -240.0));
    paint(&mut app);
    let top = app.agent.chat.max_scroll - app.agent.chat.from_end;
    assert!(app.agent.chat.from_end > 0.0);
    stream(&mut app);
    assert_eq!(app.agent.chat.max_scroll - app.agent.chat.from_end, top);
    app.scroll_agent(x, y, 100000.0);
    stream(&mut app);
    assert_eq!(app.agent.chat.from_end, 0.0);
}
#[test]
fn codex_reply_previews_local_images_below_markdown_and_opens_full_size() {
    let dir = sample_folder("codex-reply-image");
    let image = dir.join("result blue.png");
    std::fs::write(
        &image,
        ik_editor::paste::encode_png(48, 32, &[68, 115, 210, 255].repeat(48 * 32)).unwrap(),
    )
    .unwrap();
    let mut app = app_with(&dir.join("a.txt"), true);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    let answer = "## Result\n\n**Preview**\n\n![blue](result%20blue.png)\n\n`![sample](code.png)`\n\n![url](https://example.invalid/remote.png)";
    app.agent.chat.session.add(Role::Codex, answer);
    shoot_if_asked(&mut app, "codex-reply-image");
    assert_eq!(app.agent.chat.history_images.len(), 1);
    assert_eq!(app.agent.chat.history_images[0].path, image);
    assert_eq!(app.agent.chat.session.history.back().unwrap().text, answer);
    let text = transcript_text(&mut app);
    assert!(text.contains("Preview") && text.contains("code.png") && !text.contains("result%20"));
    let mut tile = app
        .agent
        .chat
        .transcript_controls
        .iter()
        .find(|(c, _)| *c == Control::HistoryImage(0))
        .unwrap()
        .1;
    assert!(tile.y > app.agent.chat.bubbles[0].1.y + 45.0);
    tile.y += app.agent_parts().unwrap().history.y - app.agent.chat.max_scroll;
    assert!(
        pixels(&app, tile)
            .iter()
            .any(|&pixel| near(pixel, Color::hex(0x4473d2)))
    );
    click_transcript(&mut app, Control::HistoryImage(0));
    assert_eq!(
        app.editor.active().unwrap().path.as_deref(),
        Some(image.as_path())
    );
}
#[test]
fn codex_image_events_drive_status_and_saved_previews() {
    let dir = sample_folder("codex-view-image");
    let mut app = app_with(&dir.join("a.txt"), true);
    app.config.agent_enabled = Some(true);
    app.config.ui_animations = Some(true);
    app.run_action(Action::ToggleAgent);
    app.agent.chat.session.begin_test_turn("Review this");
    let event = |app: &mut App, method: &str, item: &str| {
        let msg = format!(
            r#"{{"method":"item/{method}","params":{{"threadId":"fixture","turnId":"fixture","item":{item}}}}}"#
        );
        app.agent_message(0, &ik_config::Json::parse(&msg).unwrap());
        paint(app);
    };
    let view = r#"{"id":"see","type":"imageView","path":"sample/input.png"}"#;
    event(&mut app, "started", view);
    assert_eq!(
        app.agent.chat.session.progress(),
        Some(Progress::ViewingImage)
    );
    assert!(app.agent.indicator_due.is_some());
    assert!(transcript_text(&mut app).contains("input.png"));
    shoot_if_asked(&mut app, "codex-viewing-image");
    app.config.ui_animations = Some(false);
    paint(&mut app);
    assert!(app.agent.indicator_due.is_none());
    event(&mut app, "completed", view);
    assert_eq!(app.agent.chat.session.progress(), Some(Progress::Working));
    let image = dir.join("generated #1.png");
    std::fs::write(
        &image,
        ik_editor::paste::encode_png(1, 1, &[0, 222, 100, 255]).unwrap(),
    )
    .unwrap();
    let path = ik_config::Json::String(image.to_string_lossy().into_owned()).compact();
    event(
        &mut app,
        "started",
        r#"{"id":"gen","type":"imageGeneration","status":"inProgress"}"#,
    );
    assert_eq!(
        app.agent.chat.session.progress(),
        Some(Progress::GeneratingImage)
    );
    let done = format!(
        r#"{{"id":"gen","type":"imageGeneration","status":"completed","savedPath":{path}}}"#
    );
    event(&mut app, "completed", &done);
    event(&mut app, "completed", &done);
    assert_eq!(app.agent.chat.history_images.len(), 1);
    assert_eq!(app.agent.chat.history_images[0].path, image);
    assert_eq!(
        app.agent
            .chat
            .transcript_controls
            .iter()
            .filter(|(c, _)| *c == Control::HistoryImage(0))
            .count(),
        1
    );
    click_transcript(&mut app, Control::HistoryImage(0));
    assert_eq!(
        app.editor.active().unwrap().path.as_deref(),
        Some(image.as_path())
    );
}
