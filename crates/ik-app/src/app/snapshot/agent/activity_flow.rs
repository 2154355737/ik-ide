//! Agent 离屏交互回归测试。
use super::*;

#[test]
fn clicking_a_command_does_not_draw_keyboard_focus() {
    use ik_config::Json;
    use winit::keyboard::{Key, NamedKey};

    let mut app = app_with(&sample_folder("codex-pointer-focus"), true);
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    app.agent.chat.session.begin_test_turn("Read a file");
    app.agent_message(0, &Json::parse(
        r#"{"method":"item/completed","params":{"threadId":"fixture","turnId":"fixture","item":{"id":"command","type":"commandExecution","command":"Get-Content missing.txt","status":"failed","exitCode":1}}}"#
    ).unwrap());
    let row = |app: &App| {
        let history = app.agent_parts().unwrap().history;
        let mut rect = app
            .agent
            .chat
            .transcript_controls
            .iter()
            .find(|(c, _)| *c == Control::Activity(0))
            .unwrap()
            .1;
        rect.y += history.y - app.agent.chat.max_scroll + app.agent.chat.from_end;
        rect
    };
    let shows_accent = |app: &App| {
        let r = row(app).inset(0.0, -1.0);
        let color = app.palette.accent;
        let byte = |channel: f32| (channel * 255.0).round() as u8;
        let rgb = u32::from_be_bytes([0, byte(color.r), byte(color.g), byte(color.b)]);
        pixels(app, r)
            .iter()
            .any(|pixel| pixel & 0x00ff_ffff == rgb)
    };
    paint(&mut app);
    assert!(!shows_accent(&app));
    let hit = row(&app);
    click(&mut app, (hit.x + 9.0, center(hit).1));
    assert!(app.agent.chat.expanded.contains(&Control::Activity(0)));
    assert_eq!(app.agent.focus, Control::Activity(0));
    shoot_if_asked(&mut app, "codex-command-pointer-focus");
    assert!(
        !shows_accent(&app),
        "pointer activation should not draw a focus stripe"
    );
    assert!(app.agent_key(&Key::Named(NamedKey::Enter)));
    assert!(!app.agent.chat.expanded.contains(&Control::Activity(0)));
    shoot_if_asked(&mut app, "codex-command-keyboard-focus");
    assert!(shows_accent(&app), "keyboard activation should show focus");
}
#[test]
fn codex_summarizes_each_turn_once_even_with_interleaved_replies() {
    use ik_config::Json;

    let dir = sample_folder("codex-multiple-summaries");
    let mut app = app_with(&dir, false);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    let done = Json::parse(r#"{"method":"turn/completed","params":{"threadId":"fixture","turn":{"id":"fixture","status":"completed"}}}"#).unwrap();
    let op = |app: &mut App, id: &str| {
        let event = format!(
            r#"{{"method":"item/completed","params":{{"threadId":"fixture","turnId":"fixture","item":{{"id":"{id}","type":"webSearch","query":"Rust Book"}}}}}}"#
        );
        app.agent_message(0, &Json::parse(&event).unwrap());
    };
    let controls = |app: &App| {
        app.agent
            .chat
            .transcript_controls
            .iter()
            .map(|(control, _)| *control)
            .collect::<Vec<_>>()
    };
    app.agent.chat.session.begin_test_turn("First");
    op(&mut app, "one");
    app.agent.chat.session.add(Role::Codex, "First update");
    op(&mut app, "two");
    app.agent.chat.session.add(Role::Codex, "First answer");
    paint(&mut app);
    app.agent_tab(true);
    assert!(matches!(app.agent.focus, Control::CopyBubble(_)));
    app.agent_tab(true);
    assert_eq!(app.agent.focus, Control::Activity(1));
    app.agent_message(0, &done);
    paint(&mut app);
    assert_eq!(app.agent.focus, Control::Summary(1));
    assert_eq!(controls(&app), [Control::Summary(1)]);
    assert_eq!(
        app.agent
            .chat
            .session
            .history
            .iter()
            .filter(|m| matches!(m.role, Role::Codex))
            .count(),
        2
    );

    app.agent.chat.session.begin_test_turn("Second");
    app.agent
        .chat
        .session
        .add(Role::Codex, "No operations needed");
    app.agent_message(0, &done);
    app.agent.chat.session.begin_test_turn("Third");
    op(&mut app, "one");
    paint(&mut app);
    assert_eq!(controls(&app), [Control::Summary(1), Control::Activity(2)]);
    app.agent_message(0, &done);
    paint(&mut app);
    assert_eq!(controls(&app), [Control::Summary(1), Control::Summary(3)]);
}
#[test]
fn codex_divider_resizes_without_moving_the_editor_document() {
    use winit::keyboard::{Key, NamedKey};

    let dir = sample_folder("codex-divider");
    let mut app = app_with(&dir.join("a.txt"), false);
    app.frame.renderer = Some(offscreen(&app, (1040.0, 720.0), SCALE));
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    paint(&mut app);
    let before = app.layout.agent;
    let document = app.editor.active().unwrap().id;
    let (x, y) = center(app.agent_divider());
    app.on_mouse_move(x, y);
    assert_eq!(app.pointer.hover, Hover::Agent(Control::Divider));
    app.on_mouse_down(MouseButton::Left);
    app.on_mouse_move(x - 80.0, y);
    app.on_mouse_up(MouseButton::Left);
    paint(&mut app);
    assert_eq!(app.layout.agent.w, before.w + 80.0);
    assert_eq!(app.layout.agent.right(), before.right());
    assert_eq!(app.editor.active().unwrap().id, document);
    assert!(app.agent_key(&Key::Named(NamedKey::ArrowRight)));
    assert_eq!(app.layout.agent.w, before.w + 56.0);
    app.press_agent(Control::Divider);
    assert_eq!(app.layout.agent, before);
    let (x, y) = center(app.agent_divider());
    app.pointer.last_click = None;
    app.on_mouse_move(x, y);
    app.on_mouse_down(MouseButton::Left);
    app.on_mouse_move(0.0, y);
    app.on_mouse_up(MouseButton::Left);
    assert!(app.layout.editor.w >= 230.0);
}
#[test]
fn codex_key_activities_stay_visible_while_the_reply_streams() {
    use ik_config::Json;

    let dir = sample_folder("codex-visible-activity");
    let mut app = app_with(&dir, false);
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    app.agent
        .chat
        .session
        .begin_test_turn("Read the project and find a guide.");
    let send = |app: &mut App, event: &str| {
        app.agent_message(0, &Json::parse(event).unwrap());
    };
    send(
        &mut app,
        r#"{"method":"item/started","params":{"threadId":"fixture","turnId":"fixture","item":{"type":"mcpToolCall","id":"tool","server":"docs","tool":"lookup","status":"inProgress"}}}"#,
    );
    send(
        &mut app,
        r#"{"method":"item/mcpToolCall/progress","params":{"threadId":"fixture","turnId":"fixture","itemId":"tool","message":"Fetching the reference"}}"#,
    );
    for item in [
        r#"{"type":"mcpToolCall","id":"tool","server":"docs","tool":"lookup","status":"completed"}"#,
        r#"{"type":"commandExecution","id":"command","command":"git status --short","status":"completed","exitCode":0}"#,
        r#"{"type":"commandExecution","id":"read","command":"Get-Content README.md","commandActions":[{"type":"read","name":"README.md","path":"README.md"}],"status":"completed","exitCode":0}"#,
        r#"{"type":"webSearch","id":"web","query":"","action":{"type":"openPage","url":"https://example.org/guide"}}"#,
    ] {
        send(
            &mut app,
            &format!(
                r#"{{"method":"item/completed","params":{{"threadId":"fixture","turnId":"fixture","item":{item}}}}}"#
            ),
        );
    }
    send(
        &mut app,
        r#"{"method":"item/agentMessage/delta","params":{"threadId":"fixture","turnId":"fixture","itemId":"answer","delta":"Here is what I found."}}"#,
    );
    shoot_if_asked(&mut app, "codex-visible-activity");
    let controls: Vec<_> = app
        .agent
        .chat
        .transcript_controls
        .iter()
        .map(|(c, _)| *c)
        .collect();
    assert_eq!(
        controls,
        [
            Control::Activity(0),
            Control::Activity(1),
            Control::Activity(2),
            Control::Activity(3)
        ]
    );
}
#[test]
fn codex_completed_local_activity_groups_do_not_hide_web_activity() {
    let dir = sample_folder("codex-activity-group");
    let mut app = app_with(&dir, false);
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    app.agent
        .chat
        .session
        .begin_test_turn("列文件并搜索 Rust 手册。");
    for item in [
        r#"{"type":"commandExecution","id":"list","command":"ls","commandActions":[{"type":"listFiles","command":"ls","path":null}],"status":"completed","exitCode":0}"#,
        r#"{"type":"fileChange","id":"edit","status":"completed","changes":[{"path":"a.txt"}]}"#,
        r#"{"type":"webSearch","id":"web","query":"Rust Book"}"#,
    ] {
        let event = format!(
            r#"{{"method":"item/completed","params":{{"threadId":"fixture","turnId":"fixture","item":{item}}}}}"#
        );
        app.agent_message(0, &ik_config::Json::parse(&event).unwrap());
    }
    paint(&mut app);
    let controls = |app: &App| {
        app.agent
            .chat
            .transcript_controls
            .iter()
            .map(|(c, _)| *c)
            .collect::<Vec<_>>()
    };
    assert_eq!(controls(&app), [Control::Group(0), Control::Activity(2)]);
    let (x, y) = center(app.agent.chat.transcript_controls[0].1);
    let top = app.agent_parts().unwrap().history.y;
    click(&mut app, (x, y + top));
    paint(&mut app);
    let edit_key = app
        .agent
        .chat
        .session
        .history
        .iter()
        .find(|m| m.activity.as_ref().is_some_and(|a| !a.edits.is_empty()))
        .unwrap()
        .key;
    assert_eq!(
        controls(&app),
        [
            Control::Group(0),
            Control::Activity(0),
            Control::FilePreview(edit_key, 0),
            Control::Activity(2)
        ]
    );
}
#[test]
fn codex_terminal_command_groups_preserve_boundaries_and_individual_output() {
    use ik_config::Json;
    use winit::keyboard::{Key, NamedKey};

    let dir = sample_folder("codex-terminal-command-groups");
    let mut app = app_with(&dir.join("a.txt"), false);
    app.frame.renderer = Some(offscreen(&app, (880.0, 760.0), SCALE));
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    app.agent
        .chat
        .session
        .begin_test_turn("Run the project checks.");
    let send = |app: &mut App, suffix: &str, params: &str| {
        let event = format!(
            r#"{{"method":"{suffix}","params":{{"threadId":"fixture","turnId":"fixture",{params}}}}}"#
        );
        app.agent_message(0, &Json::parse(&event).unwrap());
    };
    for item in [
        r#""item":{"type":"commandExecution","id":"status","command":"git status --short","status":"completed","exitCode":0,"aggregatedOutput":" M README.md\n?? pending.txt\n"}"#,
        r#""item":{"type":"commandExecution","id":"fmt","command":"cargo fmt --check; git diff --check","status":"failed","exitCode":1,"aggregatedOutput":"Formatting differs"}"#,
        r#""item":{"type":"webSearch","id":"web","query":"Rust style guide"}"#,
        r#""item":{"type":"commandExecution","id":"cargo","command":"cargo --version","status":"completed","exitCode":0}"#,
        r#""item":{"type":"commandExecution","id":"rust","command":"rustc --version","status":"completed","exitCode":0}"#,
    ] {
        send(&mut app, "item/completed", item);
    }
    send(
        &mut app,
        "item/started",
        r#""item":{"type":"commandExecution","id":"test","command":"cargo test","status":"inProgress"}"#,
    );
    send(
        &mut app,
        "item/commandExecution/outputDelta",
        r#""itemId":"test","delta":"Earlier output\nCompiling demo\n""#,
    );
    app.agent
        .chat
        .session
        .add(Role::Codex, "The checks are running.");
    send(
        &mut app,
        "item/completed",
        r#""item":{"type":"commandExecution","id":"log","command":"git log -1","status":"completed","exitCode":0}"#,
    );
    let controls = |app: &App| {
        app.agent
            .chat
            .transcript_controls
            .iter()
            .map(|(c, _)| *c)
            .collect::<Vec<_>>()
    };
    let transcript = |app: &mut App| {
        app.agent.chat.transcript_text.select_all();
        let text = app.agent.chat.transcript_text.text().unwrap();
        app.agent.chat.transcript_text.clear();
        text
    };
    shoot_if_asked(&mut app, "codex-terminal-commands-collapsed");
    assert_eq!(
        controls(&app),
        [
            Control::Group(0),
            Control::Activity(2),
            Control::Group(3),
            Control::Activity(5),
            Control::Activity(6)
        ]
    );
    let text = transcript(&mut app);
    assert!(text.contains(&ik_i18n::t!(
        "agent-command-group-incomplete",
        count = 2,
        incomplete = 1
    )));
    assert!(text.contains("Compiling demo"));
    for hidden in ["Earlier output", "git status --short", "Formatting differs"] {
        assert!(!text.contains(hidden), "{text}");
    }
    let (_, group) = app.agent.chat.transcript_controls[0];
    let history = app.agent_parts().unwrap().history;
    let offset = history.y - app.agent.chat.max_scroll + app.agent.chat.from_end;
    let icon = Rect::new(group.x + 21.0, group.y + offset + 6.0, 14.0, 18.0);
    assert!(
        pixels(&app, icon)
            .into_iter()
            .any(|px| near(px, app.palette.warning))
    );
    click(&mut app, (group.x + 28.0, center(group).1 + offset));
    paint(&mut app);
    assert_eq!(
        &controls(&app)[..4],
        &[
            Control::Group(0),
            Control::Activity(0),
            Control::Activity(1),
            Control::Activity(2)
        ]
    );
    assert!(app.agent.chat.transcript_controls[1].1.x > group.x);
    assert!(!transcript(&mut app).contains("Formatting differs"));
    app.agent_tab(false);
    app.agent_tab(false);
    assert_eq!(app.agent.focus, Control::Activity(1));
    assert!(app.agent_key(&Key::Named(NamedKey::Enter)));
    shoot_if_asked(&mut app, "codex-terminal-commands-expanded");
    let text = transcript(&mut app);
    assert!(text.contains("cargo fmt --check; git diff --check"));
    assert!(text.contains("Formatting differs"));
    assert!(text.contains(&ik_i18n::t!("agent-exit-code", code = 1)));
    assert!(!text.contains("pending.txt"));
    app.press_agent(Control::CopyCommand(1));
    assert_eq!(
        app.clipboard.text().as_deref(),
        Some("cargo fmt --check; git diff --check")
    );

    app.agent_tab(true);
    app.agent_tab(true);
    assert_eq!(app.agent.focus, Control::Group(0));
    assert!(app.agent_key(&Key::Named(NamedKey::Enter)));
    send(
        &mut app,
        "item/completed",
        r#""item":{"type":"commandExecution","id":"test","status":"completed","exitCode":0}"#,
    );
    send(
        &mut app,
        "turn/completed",
        r#""turn":{"id":"fixture","status":"completed"}"#,
    );
    paint(&mut app);
    assert_eq!(
        controls(&app),
        [
            Control::Group(0),
            Control::Summary(1),
            Control::Group(3),
            Control::Activity(6)
        ]
    );
    assert!(!transcript(&mut app).contains("Compiling demo"));
}
#[test]
fn codex_file_change_shows_only_a_short_preview() {
    let dir = sample_folder("codex-file-preview");
    let mut app = app_with(&dir, false);
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    app.agent.chat.session.begin_test_turn("Edit src/main.rs.");
    let event = ik_config::Json::parse(
        r#"{"method":"item/completed","params":{"threadId":"fixture","turnId":"fixture","item":{"id":"edit","type":"fileChange","status":"completed","changes":[{"path":"src/main.rs","kind":{"type":"update"},"diff":"@@ -8 +8,5 @@\n-old()\n+first()\n+second()\n+third()\n+fourth()\n+last()\n"}]}}}"#,
    )
    .unwrap();
    app.agent_message(0, &event);
    paint(&mut app);
    assert!(!transcript_text(&mut app).contains("+first()"));
    let heading = app.agent.chat.transcript_controls[0].0;
    assert!(matches!(heading, Control::FilePreview(_, 0)));
    click_transcript(&mut app, heading);
    shoot_if_asked(&mut app, "codex-file-preview");
    let text = transcript_text(&mut app);
    assert!(
        text.contains("-old()") && text.contains("+first()"),
        "{text}"
    );
    assert!(!text.contains("+last()"), "{text}");
    let (control, row) = *app
        .agent
        .chat
        .transcript_controls
        .iter()
        .find(|(c, _)| matches!(c, Control::FileDiff(..)))
        .unwrap();
    let history = app.agent_parts().unwrap().history;
    let at = (
        row.x + 15.0,
        history.y + row.y + 12.0 - app.agent.chat.max_scroll + app.agent.chat.from_end,
    );
    assert_eq!(app.agent_control_at(at.0, at.1), Some(control));
    click(&mut app, at);
    let document = app.editor.active().unwrap();
    assert!(document.readonly && document.path.is_none());
    let view = document.diff.as_deref().expect("must use the IDE diff tab");
    assert_eq!(view.stats(), (5, 1));
    assert_eq!(view.old.line_number(0), 8);
    assert_eq!(view.new.line_number(4), 12);
    assert!(view.new.text.to_string().contains("last()"));
    assert!(view.disk_path().is_none() && view.repo_path.is_none());
    assert!(document.title.as_deref().unwrap().contains("AI"));
    shoot_if_asked(&mut app, "codex-native-ai-diff");
    click_transcript(&mut app, heading);
    assert!(!transcript_text(&mut app).contains("+first()"));
    assert!(
        !app.agent
            .chat
            .transcript_controls
            .iter()
            .any(|(c, _)| *c == control)
    );
}
#[test]
fn codex_repeated_edits_open_the_complete_turn_diff() {
    use ik_config::Json;

    let dir = sample_folder("codex-repeated-edits");
    let path = dir.join("tracked.rs");
    std::fs::write(&path, "before\n").unwrap();
    let mut app = app_with(&dir, false);
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    app.agent
        .chat
        .session
        .begin_test_turn("Edit tracked.rs twice.");
    let send = |app: &mut App, event: &str| {
        let event = Json::parse(event).unwrap();
        app.agent_message(0, &event);
    };
    send(
        &mut app,
        r#"{"method":"turn/started","params":{"threadId":"fixture","turn":{"id":"fixture"}}}"#,
    );
    for (id, old, new) in [("first", "before", "middle"), ("second", "middle", "after")] {
        std::fs::write(&path, format!("{new}\n")).unwrap();
        send(
            &mut app,
            &format!(
                r#"{{"method":"item/completed","params":{{"threadId":"fixture","turnId":"fixture","item":{{"id":"{id}","type":"fileChange","status":"completed","changes":[{{"path":"tracked.rs","kind":{{"type":"update"}},"diff":"@@ -1 +1 @@\n-{old}\n+{new}\n"}}]}}}}}}"#
            ),
        );
    }
    send(
        &mut app,
        r#"{"method":"turn/diff/updated","params":{"threadId":"fixture","turnId":"fixture","diff":"diff --git a/tracked.rs b/tracked.rs\n--- a/tracked.rs\n+++ b/tracked.rs\n@@ -1 +1 @@\n-before\n+after\n"}}"#,
    );
    send(
        &mut app,
        r#"{"method":"turn/completed","params":{"threadId":"fixture","turn":{"id":"fixture","status":"completed"}}}"#,
    );
    paint(&mut app);
    let key = app.agent.chat.session.history.back().unwrap().key;
    let summary = Control::Changes(key);
    let file = Control::FilePreview(key, 0);
    let diff = Control::FileDiff(key, 0);
    let has = |app: &App, control| {
        app.agent
            .chat
            .transcript_controls
            .iter()
            .any(|(c, _)| *c == control)
    };
    assert!(!has(&app, file), "workspace summary starts collapsed");
    click_transcript(&mut app, summary);
    assert!(has(&app, file));
    assert!(!has(&app, diff), "opening the summary shows only filenames");
    click_transcript(&mut app, file);
    assert!(transcript_text(&mut app).contains("+after"));
    click_transcript(&mut app, summary);
    click_transcript(&mut app, summary);
    assert!(
        !has(&app, diff),
        "reopening the summary starts with filenames"
    );
    click_transcript(&mut app, file);
    click_transcript(&mut app, diff);
    let view = app.editor.active().unwrap().diff.as_deref().unwrap();
    assert_eq!(view.old.text.to_string(), "before\n");
    assert_eq!(view.new.text.to_string(), "after\n");
}
#[test]
fn codex_each_activity_file_has_its_own_click_target() {
    let mut app = app_with(&sample_folder("codex-file-row-targets"), false);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    app.agent.chat.session.begin_test_turn("Edit two files.");
    let event = ik_config::Json::parse(
        r#"{"method":"item/completed","params":{"threadId":"fixture","turnId":"fixture","item":{"id":"edit","type":"fileChange","status":"completed","changes":[
            {"path":"a.rs","kind":{"type":"update"},"diff":"@@ -1 +1 @@\n-a()\n+first()\n"},
            {"path":"b.rs","kind":{"type":"update"},"diff":"@@ -1 +1 @@\n-b()\n+second()\n"},
            {"path":"c.rs","kind":{"type":"update"},"diff":"@@ -1 +1 @@\n-c()\n+third()\n"},
            {"path":"empty.rs","kind":{"type":"add"},"diff":""}
        ]}}}"#,
    ).unwrap();
    app.agent_message(0, &event);
    paint(&mut app);
    let targets = app
        .agent
        .chat
        .transcript_controls
        .iter()
        .map(|row| row.0)
        .collect::<Vec<_>>();
    assert!(matches!(
        targets.as_slice(),
        [
            Control::FilePreview(_, 0),
            Control::FilePreview(_, 1),
            Control::FilePreview(_, 2),
            Control::FilePreview(_, 3)
        ]
    ));
    assert!(!transcript_text(&mut app).contains("+second()"));
    click_transcript(&mut app, targets[1]);
    let text = transcript_text(&mut app);
    assert!(text.contains("+second()"));
    assert!(!text.contains("+first()"), "sibling previews stay closed");
    click_transcript(&mut app, targets[0]);
    assert!(transcript_text(&mut app).contains("+first()"));
    click_transcript(&mut app, targets[1]);
    let text = transcript_text(&mut app);
    assert!(text.contains("+first()"));
    assert!(!text.contains("+second()"));
    let Control::FilePreview(key, index) = targets[3] else {
        unreachable!()
    };
    click_transcript(&mut app, targets[3]);
    click_transcript(&mut app, Control::FileDiff(key, index));
    let view = app.editor.active().unwrap().diff.as_deref().unwrap();
    assert_eq!(
        view.stats(),
        (0, 0),
        "empty file creation still opens a native diff"
    );
}
#[test]
fn codex_summary_without_a_text_diff_explains_instead_of_ignoring_clicks() {
    let dir = sample_folder("codex-unavailable-diff");
    let mut app = app_with(&dir, false);
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    app.agent.chat.session.begin_test_turn("Update image.png.");
    for json in [
        r#"{"method":"turn/diff/updated","params":{"threadId":"fixture","turnId":"fixture","diff":"diff --git a/image.png b/image.png\nBinary files a/image.png and b/image.png differ\n"}}"#,
        r#"{"method":"turn/completed","params":{"threadId":"fixture","turn":{"id":"fixture","status":"completed"}}}"#,
    ] {
        app.agent_message(0, &ik_config::Json::parse(json).unwrap());
    }
    paint(&mut app);
    let key = app.agent.chat.session.history.back().unwrap().key;
    click_transcript(&mut app, Control::Changes(key));
    let count = app.editor.documents.len();
    let notices = app.notices.history().len();
    click_transcript(&mut app, Control::FilePreview(key, 0));
    assert_eq!(app.editor.documents.len(), count);
    assert_eq!(app.notices.history().len(), notices);
    let expected = ik_i18n::t!("agent-file-diff-unavailable", name = "image.png");
    assert!(transcript_text(&mut app).contains(&expected));
}
#[test]
fn codex_development_turn_shows_the_plan_file_activity_and_disabled_review() {
    use ik_config::Json;

    let dir = sample_folder("codex-development");
    let mut app = app_with(&dir, false);
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    app.agent
        .chat
        .session
        .begin_test_turn("Add template prefill.");
    let send = |app: &mut App, event: &str| {
        app.agent_message(0, &Json::parse(event).unwrap());
    };
    let plan = |status| {
        format!(
            r#"{{"method":"turn/plan/updated","params":{{"threadId":"fixture","turnId":"fixture","plan":[{{"step":"Inspect the existing query helpers","status":"completed"}},{{"step":"Implement template prefill","status":"{status}"}},{{"step":"Add tests and run verification","status":"{status}"}}]}}}}"#
        )
    };
    send(&mut app, &plan("inProgress"));
    send(
        &mut app,
        r#"{"method":"item/completed","params":{"threadId":"fixture","turnId":"fixture","item":{"id":"read","type":"commandExecution","command":"Get-Content lib/query.dart","commandActions":[{"type":"read","path":"lib/query.dart","name":"query.dart"}],"status":"completed","exitCode":0}}}"#,
    );
    send(
        &mut app,
        r#"{"method":"item/completed","params":{"threadId":"fixture","turnId":"fixture","item":{"id":"edit","type":"fileChange","status":"completed","changes":[{"path":"lib/pages/template_prefill_page.dart","kind":{"type":"add"},"diff":"line one\nline two\n"},{"path":"lib/pages/tools.dart","kind":{"type":"update"},"diff":"@@ -1 +1,2 @@\n-old\n+new\n+more\n"}]}}}"#,
    );
    send(&mut app, &plan("completed"));
    paint(&mut app);
    assert!(
        !app.agent
            .chat
            .transcript_controls
            .iter()
            .any(|(c, _)| matches!(c, Control::Changes(_)))
    );
    send(
        &mut app,
        r#"{"method":"turn/completed","params":{"threadId":"fixture","turn":{"id":"fixture","status":"completed"}}}"#,
    );
    paint(&mut app);
    let text = transcript_text(&mut app);
    assert_eq!(text.matches("Implement template prefill").count(), 1);
    assert!(text.contains("query.dart"));
    assert_eq!(text.matches("tools.dart").count(), 1);
    assert!(!text.contains("+line one"));

    let (control, row) = *app
        .agent
        .chat
        .transcript_controls
        .iter()
        .find(|(c, _)| matches!(c, Control::Changes(_)))
        .unwrap();
    let history = app.agent_parts().unwrap().history;
    let Control::Changes(key) = control else {
        unreachable!()
    };
    let y = row.y + history.y - app.agent.chat.max_scroll + app.agent.chat.from_end + row.h / 2.0;
    assert_eq!(app.agent_control_at(history.right() - 20.0, y), None);
    assert_eq!(app.agent_control_at(row.x + 10.0, y), Some(control));
    click(&mut app, (row.x + 10.0, y));
    shoot_if_asked(&mut app, "codex-development-turn");
    app.agent.chat.transcript_text.select_all();
    for index in [0, 1] {
        let (text, _) = app
            .agent
            .chat
            .transcript_text
            .selected(crate::app::agent::TextKey::Message(key, index))
            .unwrap();
        assert!(text.origin.0 + text.hits[0].area.x >= history.x + 32.0);
    }
    assert_eq!(transcript_text(&mut app).matches("tools.dart").count(), 2);
    assert_eq!(app.agent.focus, control);
    assert!(app.agent_key(&winit::keyboard::Key::Named(
        winit::keyboard::NamedKey::Enter
    )));
    paint(&mut app);
    assert_eq!(transcript_text(&mut app).matches("tools.dart").count(), 1);
    assert!(app.agent_key(&winit::keyboard::Key::Named(
        winit::keyboard::NamedKey::Enter
    )));
    paint(&mut app);
    let (file, file_row) = *app
        .agent
        .chat
        .transcript_controls
        .iter()
        .rfind(|(c, _)| matches!(c, Control::FilePreview(owner, _) if *owner == key))
        .unwrap();
    assert!(file_row.y > row.y);
    app.agent_tab(false);
    assert_eq!(app.agent.focus, Control::FilePreview(key, 0));
    app.agent_tab(false);
    assert_eq!(app.agent.focus, file);
    assert!(app.agent_key(&winit::keyboard::Key::Named(
        winit::keyboard::NamedKey::Enter
    )));
    paint(&mut app);
    app.agent_tab(false);
    assert_eq!(app.agent.focus, Control::FileDiff(key, 1));
    assert!(app.agent_key(&winit::keyboard::Key::Named(
        winit::keyboard::NamedKey::Enter
    )));
    let document = app.editor.active().unwrap();
    assert!(document.readonly);
    let view = document.diff.as_deref().unwrap();
    assert_eq!(view.new.text.to_string(), "new\nmore\n");
}
#[test]
fn codex_confirmed_file_changes_keep_counts_and_native_diff() {
    use crate::app::agent::{EditKind, LineCounts};
    use ik_config::Json;

    let dir = sample_folder("codex-confirmed-file-changes");
    let mut app = app_with(&dir, false);
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    app.agent.chat.session.begin_test_turn("Edit files.");
    for event in [
        r#"{"method":"turn/diff/updated","params":{"threadId":"fixture","turnId":"fixture","diff":"diff --git a/edit.rs b/edit.rs\n--- a/edit.rs\n+++ b/edit.rs\n@@ -2 +2,2 @@\n-old\n+new\n+extra\ndiff --git a/output.rs b/output.rs\n--- /dev/null\n+++ b/output.rs\n@@ -0,0 +1 @@\n+fn main() {}\ndiff --git a/remove.rs b/remove.rs\n--- a/remove.rs\n+++ /dev/null\n@@ -1 +0,0 @@\n-remove me\n"}}"#,
        r#"{"method":"turn/completed","params":{"threadId":"fixture","turn":{"id":"fixture","status":"completed"}}}"#,
    ] {
        app.agent_message(0, &Json::parse(event).unwrap());
    }
    paint(&mut app);
    let message = app.agent.chat.session.history.back().unwrap();
    let key = message.key;
    let Some(crate::app::agent::Development::Changes(changes)) = &message.development else {
        panic!("missing workspace changes");
    };
    let counts = |added, removed| Some(LineCounts { added, removed });
    assert_eq!(
        changes.files().collect::<Vec<_>>(),
        [
            ("edit.rs", counts(2, 1)),
            ("output.rs", counts(1, 0)),
            ("remove.rs", counts(0, 1)),
        ]
    );
    assert!(changes.kind("output.rs") == Some(EditKind::Add));
    assert!(changes.kind("edit.rs") == Some(EditKind::Update));
    assert!(changes.kind("remove.rs") == Some(EditKind::Delete));
    std::fs::write(dir.join("edit.rs"), "not part of this turn").unwrap();
    click_transcript(&mut app, Control::Changes(key));
    let text = transcript_text(&mut app);
    assert!(
        text.contains("output.rs") && !text.contains("+fn main() {}"),
        "{text}"
    );
    click_transcript(&mut app, Control::FilePreview(key, 1));
    let text = transcript_text(&mut app);
    assert!(
        text.contains("+fn main() {}") && !text.contains("-old"),
        "{text}"
    );
    shoot_if_asked(&mut app, "codex-confirmed-file-changes");
    click_transcript(&mut app, Control::FilePreview(key, 0));
    assert!(transcript_text(&mut app).contains("-old"));
    click_transcript(&mut app, Control::FileDiff(key, 0));
    let view = app.editor.active().unwrap().diff.as_deref().unwrap();
    assert_eq!(view.old.text.to_string(), "old\n");
    assert_eq!(view.new.text.to_string(), "new\nextra\n");
    assert_eq!(view.old.line_number(0), 2);
    assert_eq!(view.new.line_number(1), 3);
}
#[test]
fn codex_does_not_claim_external_deletions_during_a_read_command() {
    use ik_config::Json;

    let dir = sample_folder("codex-external-deletion");
    let mut app = app_with(&dir, true);
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    std::fs::write(dir.join("manual.txt"), "user data\n").unwrap();
    app.agent.chat.session.begin_test_turn("Read project files");
    let send = |app: &mut App, event: &str| {
        let event = Json::parse(event).unwrap();
        app.agent_message(0, &event);
    };
    send(
        &mut app,
        r#"{"method":"turn/started","params":{"threadId":"fixture","turn":{"id":"fixture"}}}"#,
    );
    send(
        &mut app,
        r#"{"method":"item/started","params":{"threadId":"fixture","turnId":"fixture","item":{"id":"read","type":"commandExecution","command":"Get-Content src/main.rs","status":"inProgress"}}}"#,
    );
    std::fs::remove_file(dir.join("manual.txt")).unwrap();
    send(
        &mut app,
        r#"{"method":"item/completed","params":{"threadId":"fixture","turnId":"fixture","item":{"id":"read","type":"commandExecution","command":"Get-Content src/main.rs","status":"completed","exitCode":0}}}"#,
    );
    send(
        &mut app,
        r#"{"method":"turn/completed","params":{"threadId":"fixture","turn":{"id":"fixture","status":"completed"}}}"#,
    );
    paint(&mut app);
    assert!(
        !app.agent
            .chat
            .transcript_controls
            .iter()
            .any(|(c, _)| matches!(c, Control::Changes(_)))
    );
}
#[test]
fn agent_composer_accepts_clipboard_images_without_editing_the_document() {
    use ik_config::Json;

    let dir = sample_folder("agent-image-paste");
    let mut app = app_with(&dir.join("src/main.rs"), true);
    let before = app
        .editor
        .active()
        .unwrap()
        .text()
        .rope()
        .unwrap()
        .to_string();
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    app.clipboard.copied_image =
        Some(ik_editor::paste::encode_png(1, 1, &[255, 0, 0, 255]).unwrap());
    app.paste();
    assert!(
        app.agent.chat.draft.text().is_empty(),
        "clipboard images must be previews, not path text in the composer"
    );
    assert_eq!(app.agent.chat.images.len(), 1);
    assert!(app.agent.chat.session.history.is_empty());
    assert_eq!(
        app.editor
            .active()
            .unwrap()
            .text()
            .rope()
            .unwrap()
            .to_string(),
        before
    );

    app.agent.chat.session.begin_test_turn("Previous turn");
    let rpc = app.agent.capture_rpc();
    app.agent_message(0, &Json::parse(r#"{"method":"turn/completed","params":{"threadId":"fixture","turn":{"id":"fixture","status":"completed"}}}"#).unwrap());
    app.press_agent(Control::Send);
    let message = rpc.try_recv().unwrap();
    assert_eq!(
        message.get("method").and_then(Json::as_str),
        Some("turn/start")
    );
    let Json::Array(input) = message.get("params").unwrap().get("input").unwrap() else {
        panic!("missing input")
    };
    assert_eq!(input.len(), 2);
    assert_eq!(
        input[1].get("type").and_then(Json::as_str),
        Some("localImage")
    );
    let path = input[1].get("path").and_then(Json::as_str).unwrap();
    assert_eq!(
        std::fs::read(path).unwrap(),
        app.clipboard.copied_image.clone().unwrap()
    );
    app.agent_message(
        0,
        &Json::parse(&format!(
            r#"{{"id":{},"result":{{"turn":{{"id":"image-turn"}}}}}}"#,
            message.get("id").unwrap().compact()
        ))
        .unwrap(),
    );
    assert!(app.agent.chat.draft.text().is_empty());
    assert!(app.agent.chat.images.is_empty());
}
#[test]
fn agent_images_can_be_pasted_as_files_dropped_and_deleted() {
    let dir = sample_folder("agent-image-files");
    let image = dir.join("screen shot (1).png");
    std::fs::write(
        &image,
        ik_editor::paste::encode_png(1, 1, &[0, 255, 0, 255]).unwrap(),
    )
    .unwrap();
    let mut app = app_with(&dir.join("src/main.rs"), true);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    let document = app.editor.active().unwrap().id;
    app.clipboard.copied_files = vec![image.clone()];
    app.paste();
    assert!(app.agent.chat.draft.text().is_empty());
    assert_eq!(app.agent.chat.images.len(), 1);
    app.press_agent(Control::RemoveImage(0));
    assert!(app.agent.chat.images.is_empty());
    let (x, y) = center(app.agent_parts().unwrap().input);
    app.drop_file_at(&image, x, y);
    assert!(app.agent.chat.draft.text().is_empty());
    assert_eq!(app.agent.chat.images.len(), 1);
    assert_eq!(app.editor.active().unwrap().id, document);

    // 切换新对话后，旧对话尚未完成的图片保存不能写入新草稿。
    let old = app.agent.sessions.active_tab();
    new_local_chat(&mut app);
    app.agent_image_saved(0, old, Ok(image));
    assert!(app.agent.chat.draft.text().is_empty());
    assert!(app.agent.chat.images.is_empty());
}
#[test]
fn agent_rich_text_keeps_text_paste_when_the_clipboard_also_has_an_image() {
    let mut app = app_with(&sample_folder("agent-image-rich-text"), true);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    app.clipboard.copied = Some("Keep the text".into());
    app.clipboard.copied_image = Some(vec![1, 2, 3]);
    app.paste();
    assert_eq!(app.agent.chat.draft.text(), "Keep the text");
}
#[test]
fn agent_image_previews_render_remove_and_restore_without_path_text() {
    let dir = sample_folder("agent-image-preview");
    let path = dir.join("preview.png");
    let rgba: Vec<u8> = (0..200)
        .flat_map(|y| {
            (0..320).flat_map(move |x| {
                if (40..280).contains(&x) && (40..160).contains(&y) {
                    [68, 115, 210, 255]
                } else {
                    [238, 243, 250, 255]
                }
            })
        })
        .collect();
    std::fs::write(
        &path,
        ik_editor::paste::encode_png(320, 200, &rgba).unwrap(),
    )
    .unwrap();
    let mut app = app_with(&dir.join("src/main.rs"), true);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    app.agent.chat.draft.set_text("这张图里有什么？");
    assert!(app.attach_agent_image(&path));
    shoot_if_asked(&mut app, "agent-image-preview");
    assert_eq!(app.agent.chat.draft.text(), "这张图里有什么？");
    assert!(matches!(app.agent.chat.images[0].preview, Some(Ok(_))));
    let parts = app.agent_parts().unwrap();
    assert!(parts.images.h > 0.0);
    assert!(parts.images.bottom() <= parts.input.y);
    let tile = app.agent_image_tiles(parts.images)[0].1;
    let painted = pixels(&app, tile.inset(10.0, 24.0));
    assert!(
        painted
            .iter()
            .any(|&pixel| near(pixel, Color::hex(0x4473d2)))
    );
    let remove = parts
        .controls
        .iter()
        .find(|(c, _)| *c == Control::RemoveImage(0))
        .unwrap()
        .1;
    assert_eq!(
        app.agent_control_at(center(tile).0, center(tile).1),
        Some(Control::Image(0))
    );
    assert_eq!(
        app.agent_control_at(remove.x + 1.0, remove.y + 1.0),
        Some(Control::Image(0))
    );
    assert_eq!(
        app.agent_control_at(tile.x + 20.0, tile.y + 16.0),
        Some(Control::Image(0))
    );
    assert_eq!(
        app.agent_control_at(center(remove).0, center(remove).1),
        Some(Control::RemoveImage(0))
    );
    let message = app.agent_draft_message();
    app.agent.chat.session.begin_test_turn(&message);
    shoot_if_asked(&mut app, "agent-bubble-image-preview");
    let mut bubble = app.agent.chat.bubbles.last().unwrap().1;
    let history = app.agent_parts().unwrap().history;
    bubble.y += history.y - app.agent.chat.max_scroll + app.agent.chat.from_end;
    assert!(
        pixels(&app, bubble)
            .iter()
            .any(|&pixel| near(pixel, Color::hex(0x4473d2))),
        "sent user bubble must render the attached image"
    );
    let mut image_hit = app
        .agent
        .chat
        .transcript_controls
        .iter()
        .find(|(control, _)| matches!(control, Control::HistoryImage(_)))
        .unwrap()
        .1;
    image_hit.y += history.y - app.agent.chat.max_scroll + app.agent.chat.from_end;
    assert_eq!(
        app.agent_control_at(center(image_hit).0, center(image_hit).1),
        Some(Control::HistoryImage(0))
    );
    click(&mut app, center(image_hit));
    assert_eq!(
        app.editor.active().unwrap().path.as_deref(),
        Some(path.as_path())
    );
    click(&mut app, center(remove));
    assert!(app.agent.chat.images.is_empty());
    assert_eq!(app.agent.chat.draft.text(), "这张图里有什么？");
    app.restore_agent_draft(&message);
    assert_eq!(app.agent.chat.draft.text(), "这张图里有什么？");
    assert_eq!(app.agent.chat.images.len(), 1);
    paint(&mut app);
    let tile = app.agent_image_tiles(app.agent_parts().unwrap().images)[0].1;
    click(&mut app, (tile.x + 6.0, tile.bottom() - 6.0));
    assert_eq!(
        app.editor.active().unwrap().path.as_deref(),
        Some(path.as_path())
    );
}
#[test]
fn agent_image_tray_scrolls_by_keyboard_and_does_not_leak_into_new_chats() {
    let dir = sample_folder("agent-image-many");
    let mut app = app_with(&dir.join("src/main.rs"), true);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    for i in 0..10 {
        let path = dir.join(format!("{i}.png"));
        std::fs::write(
            &path,
            ik_editor::paste::encode_png(1, 1, &[1, 2, 3, 255]).unwrap(),
        )
        .unwrap();
        assert!(app.attach_agent_image(&path));
    }
    paint(&mut app);
    let input = app.agent_parts().unwrap().input;
    for _ in 0..40 {
        if app.agent.focus == Control::Image(9) {
            break;
        }
        app.agent_tab(false);
    }
    assert_eq!(app.agent.focus, Control::Image(9));
    let parts = app.agent_parts().unwrap();
    let tile = parts
        .controls
        .iter()
        .find(|(c, _)| *c == Control::Image(9))
        .unwrap()
        .1;
    assert_eq!(tile.h, 56.0);
    assert_eq!(parts.input, input);
    assert!(parts.history.h > 0.0);
    app.agent
        .chat
        .session
        .begin_test_turn("Earlier conversation");
    app.agent_message(0, &ik_config::Json::parse(r#"{"method":"turn/completed","params":{"threadId":"fixture","turn":{"id":"fixture","status":"completed"}}}"#).unwrap());
    new_local_chat(&mut app);
    assert!(app.agent.chat.images.is_empty());
}
