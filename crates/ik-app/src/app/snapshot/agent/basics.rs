//! Agent 离屏交互回归测试。
use super::*;

#[test]
fn codex_welcome_is_only_visible_in_an_idle_empty_chat() {
    let mut app = app_with(&sample_folder("codex-welcome"), true);
    app.config.agent_enabled = Some(true);
    app.config.ui_animations = Some(false);
    assert!(app.run_action(Action::ToggleAgent));
    let _rpc = app.agent.capture_rpc();
    let first = app.agent.sessions.active_tab();
    shoot_if_asked(&mut app, "codex-welcome");
    let history = app.agent_parts().unwrap().history;
    let middle = history.y + history.h * 0.45;
    let brand = Rect::new(center(history).0 - 42.0, middle - 55.0, 84.0, 76.0);
    let heading = Rect::new(history.x + 16.0, middle + 21.0, history.w - 32.0, 38.0);
    let painted = |app: &App, area| {
        pixels(app, area)
            .iter()
            .any(|&pixel| !near(pixel, app.palette.sidebar_bg))
    };
    let has_welcome = |app: &App| painted(app, brand) || painted(app, heading);
    assert!(
        pixels(&app, brand)
            .iter()
            .any(|&pixel| near(pixel, app.palette.text)),
        "the welcome paints a brand mark above the title"
    );
    assert!(painted(&app, heading), "the welcome title has its own row");
    assert!(has_welcome(&app), "an empty chat paints a welcome heading");
    app.agent.chat.transcript_text.select_all();
    assert!(app.agent.chat.transcript_text.text().is_none());
    assert_eq!(app.agent.chat.max_scroll, 0.0);

    app.press_agent(Control::Sessions);
    paint(&mut app);
    assert!(app.agent_session_parts().is_some());
    assert!(!has_welcome(&app));
    app.press_agent(Control::Sessions);

    app.agent.chat.draft.set_text("First question");
    paint(&mut app);
    assert!(has_welcome(&app), "drafting does not hide the welcome");
    app.press_agent(Control::Send);
    assert!(app.agent.chat.session.waiting());
    paint(&mut app);
    assert!(
        !has_welcome(&app),
        "sending hides it before the first message"
    );

    app.agent.chat.session.begin_test_turn("First question");
    let done = ik_config::Json::parse(r#"{"method":"turn/completed","params":{"threadId":"fixture","turn":{"id":"fixture","status":"completed"}}}"#).unwrap();
    app.agent_message(0, &done);
    paint(&mut app);
    assert!(!has_welcome(&app), "a completed chat does not show it");
    assert!(transcript_text(&mut app).contains("First question"));
    new_local_chat(&mut app);
    paint(&mut app);
    assert!(has_welcome(&app));
    app.press_agent(Control::ChatTab(first));
    paint(&mut app);
    assert!(!has_welcome(&app));
}
#[test]
fn codex_welcome_animates_the_mark_once_and_respects_reduced_motion() {
    use std::time::Duration;

    let mut app = app_with(&sample_folder("codex-welcome-motion"), false);
    app.config.agent_enabled = Some(true);
    app.config.ui_animations = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    let tab = app.agent.sessions.active_tab();
    app.agent.welcome_motion = Some((tab, crate::app::Clock::new(Duration::from_secs(60))));
    paint(&mut app);
    let area = app.agent_parts().unwrap().history;
    let (cx, _) = center(area);
    let cy = area.y + area.h * 0.45;
    let mark = Rect::new(cx - 48.0, cy - 58.0, 96.0, 85.0);
    let heading = Rect::new(area.x, cy + 27.0, area.w, 32.0);
    let entered = pixels(&app, mark);
    let title = pixels(&app, heading);
    assert!(app.agent.indicator_due.is_some());

    app.agent.welcome_motion = Some((tab, crate::app::Clock::new(Duration::from_nanos(1))));
    paint(&mut app);
    let settled = pixels(&app, mark);
    assert_ne!(settled, entered, "the mark visibly changes during entry");
    assert_eq!(pixels(&app, heading), title, "the title stays still");
    assert!(app.agent.indicator_due.is_none(), "the animation stops");
    paint(&mut app);
    assert_eq!(pixels(&app, mark), settled, "redraw does not replay it");

    new_local_chat(&mut app);
    paint(&mut app);
    assert_eq!(
        app.agent.welcome_motion.unwrap().0,
        app.agent.sessions.active_tab()
    );
    assert!(app.agent.indicator_due.is_some());
    app.config.ui_animations = Some(false);
    paint(&mut app);
    assert_eq!(
        pixels(&app, mark),
        settled,
        "reduced motion shows the final mark"
    );
    assert!(app.agent.welcome_motion.is_none());
    assert!(app.agent.indicator_due.is_none());
}
#[test]
fn codex_status_opens_a_right_dock_without_replacing_the_active_document() {
    let dir = sample_folder("codex");
    let mut app = app_with(&dir.join("src/main.rs"), false);
    let before = app.layout.editor;
    let document = app.editor.active().unwrap().id;
    assert!(!app.run_action(Action::ToggleAgent));
    assert_eq!(app.layout.agent.w, 0.0);
    let (config, problems) = Config::parse(r#"{"agent":{"enabled":true}}"#);
    assert!(problems.is_empty());
    assert_eq!(Config::parse(&config.to_json()).0.agent_enabled, Some(true));

    app.config.agent_enabled = config.agent_enabled;
    app.window.controls = true;
    paint(&mut app);
    let toggle = app
        .hits
        .status
        .iter()
        .find(|(_, item)| *item == StatusItem::Agent)
        .unwrap()
        .0;
    let idle = pixels(&app, toggle);
    click(&mut app, center(toggle));
    app.on_mouse_move(20.0, 220.0);
    paint(&mut app);
    assert_eq!(app.focus, Focus::Agent);
    assert!(app.layout.agent.w >= 244.0);
    assert!(app.layout.editor.right() <= app.layout.agent.x);
    assert_eq!(app.layout.agent.right(), before.right());
    let parts = app.agent_parts().unwrap();
    let controls = app.layout.controls;
    assert!(controls.y >= app.layout.agent.y && controls.bottom() <= parts.chat_row.y);
    assert_eq!(app.window_control_rects().count(), 3);
    assert_eq!(pixels(&app, toggle), idle);
    assert_eq!(app.editor.active().unwrap().id, document);

    let header = Rect::new(
        app.layout.agent.x + 8.0,
        app.layout.agent.y + 4.0,
        controls.x - app.layout.agent.x - 16.0,
        parts.chat_row.y - app.layout.agent.y - 8.0,
    );
    let logo = Rect::new(header.x, header.y + 4.0, 24.0, 24.0);
    let ink = pixels(&app, logo);
    let stride = (logo.w * SCALE) as usize;
    let marked = || (0..ink.len()).filter(|&i| ink[i] != ink[0]);
    let left = marked().map(|i| i % stride).min().expect("logo pixels");
    let top = marked().next().unwrap() / stride;
    assert!(
        left.abs_diff(top) <= SCALE as usize,
        "the Codex logo has matching left and top insets (left={left}, top={top})"
    );
    let title = Rect::new(logo.right() + 2.0, logo.y, 40.0, logo.h);
    assert!(
        pixels(&app, title)
            .windows(2)
            .any(|pair| pair[0] != pair[1]),
        "the Codex label sits to the right of the logo"
    );
    let tab = parts
        .controls
        .iter()
        .find(|(control, _)| matches!(control, Control::ChatTab(_)))
        .unwrap()
        .1;
    let tab_edge = Rect::new(tab.x + 3.0, center(tab).1 - 2.0, 3.0, 4.0);
    let background = Rect::new(app.layout.agent.x + 8.0, tab_edge.y, tab_edge.w, tab_edge.h);
    let window_bar = pixels(&app, header);
    click(&mut app, center(tab));
    app.on_mouse_move(20.0, 220.0);
    app.agent.chat.draft.set_text("Explain this function.");
    paint(&mut app);
    assert_eq!(
        pixels(&app, header),
        window_bar,
        "the panel logo and title are independent of the active chat"
    );
    assert_eq!(
        pixels(&app, tab_edge),
        pixels(&app, background),
        "no persistent selection fill after clicking a tab"
    );

    app.agent
        .chat
        .session
        .add(Role::User, "What does this project do?");
    app.agent.chat.session.add(
        Role::Command,
        "Get-ChildItem -LiteralPath . -Name\nGet-Content -LiteralPath src/main.rs",
    );
    let answer = "**入口文件**是 `src/main.rs`。\n\n- 查看项目说明\n- 运行测试\n\n```rust\nfn main() {}\n```\n\n![不加载](https://example.invalid/icon.png)";
    app.agent.chat.session.add(Role::Codex, answer);
    shoot_if_asked(&mut app, "codex-agent-light");
    let items = app.agent.chat.markdown.items(answer);
    use ik_typeset::Item;
    assert!(items.iter().any(|item| matches!(item, Item::Text { text, font, .. } if &**text == "入口文件" && *font == cpui_render::Font::ui(app.fonts.ui).bold())));
    assert!(items.iter().any(|item| matches!(item, Item::Text { text, font, .. } if &**text == "src/main.rs" && font.kind == cpui_render::FontKind::Mono)));
    assert!(items.iter().any(|item| matches!(item, Item::Code { .. })));
    assert!(items.iter().all(|item| !matches!(item, Item::Image { .. })));
    let input = app.agent_parts().unwrap().input;
    click(&mut app, center(input));
    assert_eq!(app.focus, Focus::Agent);
    app.agent_tab(false);
    assert_eq!(app.focus, Focus::AgentPanel);
    assert_eq!(app.agent.focus, Control::Quick);
    app.agent_tab(false);
    assert_eq!(app.agent.focus, Control::Model);
    app.agent_tab(false);
    assert_eq!(app.agent.focus, Control::Permission);
    app.agent_tab(false);
    assert_eq!(app.agent.focus, Control::Usage);
    app.agent_tab(false);
    assert_eq!(app.agent.focus, Control::Send);
    click(&mut app, center(toggle));
    assert_eq!(app.focus, Focus::Editor);
    assert_eq!(app.layout.editor, before);
    assert_eq!(app.agent.chat.draft.text(), "Explain this function.");
    assert_eq!(app.editor.active().unwrap().id, document);

    app.run_action(Action::ToggleAgent);
    app.config.agent_enabled = Some(false);
    paint(&mut app);
    assert!(!app.agent.open);
    assert_eq!(app.focus, Focus::Editor);
    assert!(app.agent.chat.session.history.is_empty());
}
#[test]
fn selection_is_explicit_and_does_not_follow_a_different_project() {
    let dir = sample_folder("codex-context");
    let mut app = app_with(&dir.join("a.txt"), true);
    app.config.agent_enabled = Some(true);
    app.editor.active_mut().unwrap().selection = ik_core::Selection::new(0, 2);
    assert!(app.run_action(Action::ToggleAgent));
    assert!(app.agent.chat.context.is_empty());
    assert!(app.run_action(Action::AttachToAgent));
    assert_eq!(app.agent.chat.context.first().unwrap().1, "fn");
    app.agent
        .chat
        .session
        .add(Role::User, "可以读工作区里的文件吗？");
    app.agent.chat.session.add(
        Role::Codex,
        "可以。**选区**已添加到当前消息。入口文件也可以用 `src/main.rs` 引用。",
    );
    shoot_if_asked(&mut app, "codex-agent-selection-dark");
    app.open_path(&sample_folder("codex-other-project"));
    paint(&mut app);
    assert!(app.agent.chat.context.is_empty());
    assert!(app.agent.chat.draft.text().is_empty());
    assert!(app.agent.chat.session.history.is_empty());
}
#[test]
fn chat_icons_keep_their_click_and_focus_targets() {
    let dir = sample_folder("codex-icons");
    let mut app = app_with(&dir, true);
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    paint(&mut app);
    let rect = |app: &App, wanted| {
        app.agent_parts()
            .unwrap()
            .controls
            .iter()
            .copied()
            .find(|(control, _)| *control == wanted)
            .unwrap()
            .1
    };
    app.agent.chat.session.add(Role::Codex, "Earlier reply");
    let new_at = center(rect(&app, Control::New));
    app.on_mouse_move(new_at.0, new_at.1);
    assert_eq!(app.pointer.hover, Hover::Agent(Control::New));
    assert!(app.pointer.hover.has_tooltip());
    click(&mut app, new_at);
    app.run_menu_command(crate::app::MenuCommand::AgentNewLocalChat);
    assert!(app.agent.chat.session.history.is_empty());
    assert_eq!(app.focus, Focus::Agent);
    let sessions = center(rect(&app, Control::Sessions));
    app.agent.chat.draft.set_text("Keep this draft");
    click(&mut app, sessions);
    assert!(app.agent_session_parts().is_some());
    assert!(app.agent.open);
    assert_eq!(app.agent.focus, Control::Sessions);
    app.agent_key(&winit::keyboard::Key::Named(
        winit::keyboard::NamedKey::Escape,
    ));
    assert!(app.agent_session_parts().is_none());
    assert_eq!(app.agent.chat.draft.text(), "Keep this draft");
    app.run_action(Action::ToggleAgent);
    assert!(!app.agent.open);
    assert_eq!(app.focus, Focus::Editor);
}
#[test]
fn codex_sessions_resume_archive_restore_and_keep_drafts_separate() {
    use ik_config::Json;
    use winit::keyboard::{Key, NamedKey};

    let mut app = app_with(&sample_folder("codex-sessions"), true);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    paint(&mut app);
    let cwd = Json::String(app.agent_root().unwrap().to_string_lossy().into_owned()).compact();
    let rpc = app.agent.capture_rpc();
    app.agent.prime_rpc();
    let emit = |app: &mut App, json: &str| app.agent_message(0, &Json::parse(json).unwrap());
    let receive = |method| {
        let msg = rpc.try_recv().unwrap();
        assert_eq!(msg.get("method").and_then(Json::as_str), Some(method));
        msg
    };
    let respond = |app: &mut App, request: &Json, result: &str| {
        let id = request.get("id").unwrap().compact();
        emit(app, &format!(r#"{{"id":{id},"result":{result}}}"#));
    };
    let get_id = |msg: &Json| {
        msg.get("params")
            .unwrap()
            .get("threadId")
            .unwrap()
            .compact()
    };
    let header = app
        .agent_parts()
        .unwrap()
        .controls
        .into_iter()
        .find(|(c, _)| *c == Control::Sessions)
        .unwrap()
        .1;
    app.agent.chat.draft.set_text("Unsaved new chat draft");
    let image_path = app.agent_root().unwrap().join("draft-image.png");
    std::fs::write(
        &image_path,
        ik_editor::paste::encode_png(1, 1, &[42, 84, 126, 255]).unwrap(),
    )
    .unwrap();
    assert!(app.attach_agent_image(&image_path));
    click(&mut app, center(header));
    assert!(rpc.try_recv().is_err());
    emit(&mut app, r#"{"id":1,"result":{}}"#);
    receive("initialized");
    receive("model/list");
    let list = receive("thread/list");
    assert_eq!(
        list.get("params").unwrap().get("cwd").unwrap().compact(),
        cwd
    );
    let preview = Json::String(format!(
        "First chat\n![image](<{}>)",
        image_path.to_string_lossy().replace('\\', "/")
    ))
    .compact();
    let entries = format!(
        r#"{{"data":[{{"id":"one","name":"First chat","preview":{preview},"cwd":{cwd}}},{{"id":"other","preview":"Foreign chat","cwd":"other"}}],"nextCursor":"older"}}"#
    );
    respond(&mut app, &list, &entries);
    assert_eq!(app.agent.sessions.entries.len(), 1);
    assert_eq!(app.agent.sessions.entries[0].title(), "First chat");
    emit(
        &mut app,
        r#"{"method":"thread/name/updated","params":{"threadId":"one","threadName":" Codex  title "}}"#,
    );
    assert_eq!(app.agent.sessions.entries[0].title(), "Codex title");
    emit(
        &mut app,
        r#"{"method":"thread/name/updated","params":{"threadId":"one","threadName":null}}"#,
    );
    assert_eq!(
        app.agent.sessions.entries[0].title(),
        ik_i18n::t!("agent-session-untitled")
    );
    shoot_if_asked(&mut app, "codex-session-manager");

    let slots = app.agent_session_parts().unwrap();
    assert_eq!(slots.tabs[0].h, 28.0);
    assert!(slots.tabs[1].right() < slots.list.right());
    assert_eq!(slots.row(0).0.h, 28.0);
    assert_eq!(slots.row(0).1.w, 32.0);
    click(&mut app, center(slots.footer(1)));
    let next = receive("thread/list");
    assert_eq!(
        next.get("params")
            .unwrap()
            .get("cursor")
            .and_then(Json::as_str),
        Some("older")
    );
    respond(&mut app, &next, r#"{"data":[],"nextCursor":null}"#);
    let slots = app.agent_session_parts().unwrap();
    click(&mut app, center(slots.row(0).0));
    let resume = receive("thread/resume");
    assert_eq!(get_id(&resume), r#""one""#);
    let id = resume.get("id").unwrap().compact();
    emit(
        &mut app,
        &format!(r#"{{"id":{id},"error":{{"message":"Could not load session"}}}}"#),
    );
    assert!(app.agent.sessions.failed());
    assert!(app.notices.history().iter().any(|entry| {
        entry.kind == crate::app::NoticeKind::Error && entry.text == "Could not load session"
    }));
    assert_eq!(app.agent.chat.draft.text(), "Unsaved new chat draft");

    let slots = app.agent_session_parts().unwrap();
    click(&mut app, center(slots.row(0).0));
    let resume = receive("thread/resume");
    let id = resume.get("id").unwrap().compact();
    let conflict = "thread one already has an active writer";
    emit(
        &mut app,
        &format!(r#"{{"id":{id},"error":{{"code":-32600,"message":"{conflict}"}}}}"#),
    );
    let notice = app.notices.history().front().unwrap();
    assert_eq!(notice.kind, crate::app::NoticeKind::Error);
    assert_eq!(
        notice.text,
        format!(
            "{}\n{conflict}",
            ik_i18n::t!("agent-session-writer-conflict")
        )
    );
    assert!(app.agent.sessions.failed());
    assert_eq!(app.agent.chat.draft.text(), "Unsaved new chat draft");
    let slots = app.agent_session_parts().unwrap();
    click(&mut app, center(slots.row(0).0));
    let resume = receive("thread/resume");
    let resumed = format!(
        r#"{{"sandbox":{{"type":"workspaceWrite"}},"approvalPolicy":"on-request",
        "thread":{{"id":"one","cwd":{cwd},"name":"Resumed title"}},
        "initialTurnsPage":{{"data":[
            {{"id":"two","items":[{{"type":"agentMessage","text":"Second reply"}}]}},
            {{"id":"first","items":[{{"type":"userMessage","content":[{{"type":"text","text":"First question"}}]}},{{"type":"agentMessage","text":"First reply"}}]}}
        ]}}}}"#
    );
    respond(&mut app, &resume, &resumed);
    assert_eq!(
        app.agent_chat_title(app.agent.sessions.active_tab()),
        "Resumed title"
    );
    assert!(app.agent_session_parts().is_none());
    assert!(app.agent.chat.draft.text().is_empty());
    assert!(app.agent.chat.images.is_empty());
    assert_eq!(
        app.agent
            .chat
            .session
            .history
            .iter()
            .map(|m| m.text.as_str())
            .collect::<Vec<_>>(),
        ["First question", "First reply", "Second reply"]
    );
    app.agent.chat.draft.set_text("Draft for the first chat");
    click(&mut app, center(header));
    respond(&mut app, &receive("thread/list"), &entries);
    let slots = app.agent_session_parts().unwrap();
    let archive_at = center(slots.row(0).1);
    app.on_mouse_move(archive_at.0, archive_at.1);
    assert_eq!(app.pointer.hover, Hover::Agent(Control::SessionArchive(0)));
    assert!(app.pointer.hover.has_tooltip());
    click(&mut app, archive_at);
    let archive = receive("thread/archive");
    assert_eq!(get_id(&archive), r#""one""#);
    assert_eq!(app.agent.sessions.entries.len(), 1);
    respond(&mut app, &archive, "{}");
    assert_eq!(get_id(&receive("thread/unsubscribe")), r#""one""#);
    assert!(app.agent.sessions.entries.is_empty());
    assert!(app.agent.chat.session.history.is_empty());
    assert_eq!(app.agent.chat.draft.text(), "Unsaved new chat draft");
    assert_eq!(app.agent.chat.images.len(), 1);
    assert_eq!(app.agent.chat.images[0].path, image_path);

    app.agent_tab(false);
    assert_eq!(app.agent.focus, Control::SessionTab(true));
    assert!(app.agent_key(&Key::Named(NamedKey::Enter)));
    let archived = receive("thread/list");
    assert_eq!(
        archived
            .get("params")
            .unwrap()
            .get("archived")
            .and_then(Json::as_bool),
        Some(true)
    );
    respond(&mut app, &archived, &entries);
    shoot_if_asked(&mut app, "codex-session-manager-archived");
    let slots = app.agent_session_parts().unwrap();
    assert!(
        app.agent_control_at(center(slots.row(0).0).0, center(slots.row(0).0).1)
            .is_none()
    );
    app.agent_tab(false);
    assert_eq!(app.agent.focus, Control::SessionArchive(0));
    assert!(app.agent_key(&Key::Named(NamedKey::Enter)));
    let restore = receive("thread/unarchive");
    assert_eq!(get_id(&restore), r#""one""#);
    respond(&mut app, &restore, "{}");
    assert!(app.agent.sessions.entries.is_empty());
    let slots = app.agent_session_parts().unwrap();
    click(&mut app, center(slots.tabs[0]));
    respond(&mut app, &receive("thread/list"), &entries);
    let slots = app.agent_session_parts().unwrap();
    click(&mut app, center(slots.row(0).0));
    respond(&mut app, &receive("thread/resume"), &resumed);
    assert_eq!(app.agent.chat.draft.text(), "Draft for the first chat");
    app.press_agent(Control::Input);
    assert_eq!(get_id(&receive("turn/start")), r#""one""#);

    // The list remains usable at the minimum dock size, without covering the header.
    app.layout.agent = Rect::new(10.0, 20.0, 244.0, 210.0);
    app.press_agent(Control::Sessions);
    let response = (0..12)
        .map(|index| format!(r#"{{"id":"{index}","preview":"Session {index}","cwd":{cwd}}}"#))
        .collect::<Vec<_>>()
        .join(",");
    respond(
        &mut app,
        &receive("thread/list"),
        &format!(r#"{{"data":[{response}]}}"#),
    );
    let slots = app.agent_session_parts().unwrap();
    let (x, y) = center(slots.list);
    assert!(app.scroll_agent(x, y, 1000.0));
    let slots = app.agent_session_parts().unwrap();
    assert!(slots.row(0).0.bottom() < slots.list.y);
    assert_eq!(slots.row(11).0.bottom(), slots.list.bottom());
    // An unrelated pending turn does not lock the session manager.
    assert!(app.agent_control_enabled(Control::SessionArchive(11)));
}
#[test]
fn codex_switches_open_chats_without_resuming_or_leaving_the_app_server() {
    use ik_config::Json;

    let mut app = app_with(&sample_folder("codex-new-chat-reuse"), true);
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    let rpc = app.agent.capture_rpc();
    app.agent.prime_rpc();
    let emit = |app: &mut App, json: &str| app.agent_message(0, &Json::parse(json).unwrap());
    let receive = |method| {
        let request = rpc.try_recv().expect("same App Server connection");
        assert_eq!(request.get("method").and_then(Json::as_str), Some(method));
        request
    };
    let respond = |app: &mut App, request: &Json, result: &str| {
        let id = request.get("id").unwrap().compact();
        emit(app, &format!(r#"{{"id":{id},"result":{result}}}"#));
    };
    let cwd = Json::String(app.agent_root().unwrap().to_string_lossy().into_owned()).compact();
    emit(&mut app, r#"{"id":1,"result":{}}"#);
    receive("initialized");
    receive("model/list");
    let open = |app: &mut App, resume: bool| {
        app.press_agent(Control::Sessions);
        respond(
            app,
            &receive("thread/list"),
            &format!(r#"{{"data":[{{"id":"one","name":"First chat","cwd":{cwd}}}]}}"#),
        );
        app.press_agent(Control::SessionOpen(0));
        if !resume {
            assert!(rpc.try_recv().is_err());
            return;
        }
        respond(
            app,
            &receive("thread/resume"),
            &format!(
                r#"{{"sandbox":{{"type":"workspaceWrite"}},"approvalPolicy":"on-request","thread":{{"id":"one","cwd":{cwd}}}}}"#
            ),
        );
        respond(
            app,
            &receive("thread/turns/list"),
            r#"{"data":[],"nextCursor":null}"#,
        );
    };
    open(&mut app, true);
    app.agent.chat.draft.set_text("First chat draft");
    new_local_chat(&mut app);
    assert!(
        rpc.try_recv().is_err(),
        "switching must keep the other subscription"
    );
    assert!(app.agent.chat.draft.text().is_empty());
    assert!(app.agent.chat.session.history.is_empty());
    open(&mut app, false);
    assert_eq!(app.agent.chat.draft.text(), "First chat draft");
    app.press_agent(Control::Input);
    receive("turn/start");
}
#[test]
fn codex_startup_exit_keeps_the_draft_and_allows_retry() {
    use ik_config::Json;

    for kind in [None, Some(std::io::ErrorKind::BrokenPipe)] {
        let mut app = app_with(&sample_folder("codex-startup-exit"), true);
        app.config.agent_enabled = Some(true);
        assert!(app.run_action(Action::ToggleAgent));
        let rpc = app.agent.capture_rpc();
        app.agent.chat.draft.set_text("Keep this draft");
        app.press_agent(Control::Input);
        assert_eq!(
            rpc.try_recv().unwrap().get("method").and_then(Json::as_str),
            Some("initialize")
        );

        app.agent_closed(0, kind);
        assert_eq!(
            app.notices.history().back().unwrap().text,
            ik_i18n::t!("agent-startup-exited")
        );
        assert_eq!(app.agent.chat.draft.text(), "Keep this draft");
        assert!(!app.agent.chat.session.busy());

        let retry = app.agent.capture_rpc();
        app.press_agent(Control::Input);
        let request = retry.try_recv().unwrap();
        assert_eq!(
            request.get("method").and_then(Json::as_str),
            Some("initialize")
        );
    }
}

#[test]
fn codex_startup_timeout_releases_the_chat_and_ignores_the_old_connection() {
    use ik_config::Json;
    use std::sync::mpsc::TryRecvError;
    use std::time::Instant;

    let mut app = app_with(&sample_folder("codex-startup-timeout"), true);
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    let rpc = app.agent.capture_rpc();
    app.agent.chat.draft.set_text("Keep this draft");
    app.press_agent(Control::Input);
    rpc.try_recv().unwrap();
    let deadline = app.agent_startup_tick(Instant::now()).unwrap();
    assert!(app.agent.chat.session.busy());
    assert!(app.agent_startup_tick(deadline).is_none());
    assert_eq!(rpc.try_recv().unwrap_err(), TryRecvError::Disconnected);
    assert_eq!(
        app.notices.history().back().unwrap().text,
        ik_i18n::t!("agent-startup-timeout")
    );
    assert_eq!(app.agent.chat.draft.text(), "Keep this draft");
    assert!(!app.agent.chat.session.busy());

    let retry = app.agent.capture_rpc();
    app.press_agent(Control::Input);
    retry.try_recv().unwrap();
    let result = Json::parse(r#"{"id":1,"result":{}}"#).unwrap();
    app.agent_message(0, &result);
    app.agent_closed(0, None);
    assert_eq!(retry.try_recv().unwrap_err(), TryRecvError::Empty);

    let retry_deadline = app.agent_startup_tick(Instant::now()).unwrap();
    app.agent_message(1, &result);
    for method in ["initialized", "model/list", "thread/start"] {
        let request = retry.try_recv().unwrap();
        assert_eq!(request.get("method").and_then(Json::as_str), Some(method));
    }
    assert!(app.agent_startup_tick(retry_deadline).is_none());
    assert!(app.agent_server_running());
    assert!(app.agent.chat.session.busy());
}

#[test]
fn codex_startup_timeout_does_not_replay_a_session_resume() {
    use ik_config::Json;
    use std::sync::mpsc::TryRecvError;
    use std::time::Instant;

    let mut app = app_with(&sample_folder("codex-resume-timeout"), true);
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    let existing_tab = app.agent.sessions.active_tab();
    let _old_connection = app.agent.capture_rpc();
    app.agent.chat.session.begin_test_turn("Previous question");
    app.agent.chat.draft.set_text("Keep the existing draft");
    new_local_chat(&mut app);
    app.agent_closed(0, None);

    let stalled = app.agent.capture_rpc();
    app.agent.chat.draft.set_text("Start the connection");
    app.press_agent(Control::Input);
    let initialize = stalled.try_recv().unwrap();
    assert_eq!(
        initialize.get("method").and_then(Json::as_str),
        Some("initialize")
    );
    app.press_agent(Control::ChatTab(existing_tab));
    app.press_agent(Control::Sessions);
    assert!(app.agent_session_parts().is_some());
    let deadline = app.agent_startup_tick(Instant::now()).unwrap();
    assert!(app.agent_startup_tick(deadline).is_none());
    app.press_agent(Control::Sessions);
    assert_eq!(app.agent.chat.draft.text(), "Keep the existing draft");

    let retry = app.agent.capture_rpc();
    app.agent.prime_rpc();
    app.agent_message(1, &Json::parse(r#"{"id":1,"result":{}}"#).unwrap());
    for method in ["initialized", "model/list"] {
        let request = retry.try_recv().unwrap();
        assert_eq!(request.get("method").and_then(Json::as_str), Some(method));
    }
    assert!(
        matches!(retry.try_recv(), Err(TryRecvError::Empty)),
        "reconnecting should not resume a chat or refresh the list until asked"
    );

    app.press_agent(Control::Input);
    let request = retry.try_recv().expect("sending can retry the resume");
    assert_eq!(
        request.get("method").and_then(Json::as_str),
        Some("thread/resume")
    );
}

#[test]
fn codex_errors_enter_ide_notification_history() {
    use crate::app::NoticeKind;
    use ik_config::Json;

    let mut app = app_with(&sample_folder("codex-errors"), true);
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    let emit = |app: &mut App, json: &str| app.agent_message(0, &Json::parse(json).unwrap());
    let count = |app: &App, message: &str| {
        app.notices
            .history()
            .iter()
            .filter(|entry| entry.kind == NoticeKind::Error && entry.text == message)
            .count()
    };

    let rpc = app.agent.capture_rpc();
    app.agent.prime_rpc();
    app.press_agent(Control::Sessions);
    emit(
        &mut app,
        r#"{"id":1,"error":{"message":"Could not initialize Codex"}}"#,
    );
    assert_eq!(count(&app, "Could not initialize Codex"), 1);
    assert!(app.agent.sessions.failed());
    assert!(!app.agent.sessions.loading());
    app.agent_closed(0, None);
    assert_eq!(app.notices.history().len(), 1);
    app.press_agent(Control::Sessions);
    drop(rpc);

    let rpc = app.agent.capture_rpc();
    app.agent.prime_rpc();
    emit(&mut app, r#"{"id":1,"result":{}}"#);
    emit(
        &mut app,
        r#"{"id":5,"error":{"message":"Could not list models"}}"#,
    );
    assert_eq!(count(&app, "Could not list models"), 1);

    app.agent
        .chat
        .session
        .begin_test_turn("Fail the current turn");
    emit(
        &mut app,
        r#"{"method":"error","params":{"threadId":"other","turnId":"fixture","willRetry":false,"error":{"message":"Other thread failure"}}}"#,
    );
    assert_eq!(count(&app, "Other thread failure"), 0);
    emit(
        &mut app,
        r#"{"method":"error","params":{"threadId":"fixture","turnId":"fixture","willRetry":true,"error":{"message":"Retrying provider connection"}}}"#,
    );
    assert_eq!(count(&app, "Retrying provider connection"), 1);
    assert!(
        !app.agent
            .chat
            .session
            .history
            .iter()
            .any(|m| matches!(m.role, Role::Error))
    );
    emit(
        &mut app,
        r#"{"method":"item/completed","params":{"threadId":"fixture","turnId":"fixture","item":{"id":"tool","type":"mcpToolCall","status":"failed","error":{"message":"MCP tool failed"}}}}"#,
    );
    assert_eq!(count(&app, "MCP tool failed"), 1);
    let before = app.notices.history().len();
    emit(
        &mut app,
        r#"{"method":"item/completed","params":{"threadId":"fixture","turnId":"fixture","item":{"id":"command","type":"commandExecution","command":"Get-Content missing.txt","status":"failed","exitCode":1,"aggregatedOutput":"Cannot find path missing.txt"}}}"#,
    );
    let activity = app
        .agent
        .chat
        .session
        .history
        .back()
        .unwrap()
        .activity
        .as_ref()
        .unwrap();
    assert_eq!(activity.state, ActivityState::Failed);
    assert_eq!(activity.exit, Some(1));
    assert_eq!(activity.output, "Cannot find path missing.txt");
    assert_eq!(
        app.notices.history().len(),
        before,
        "a command exit is not an IDE error"
    );
    emit(
        &mut app,
        r#"{"method":"error","params":{"threadId":"fixture","turnId":"fixture","willRetry":false,"error":{"message":"Provider rejected the request"}}}"#,
    );
    assert_eq!(count(&app, "Provider rejected the request"), 1);
    emit(
        &mut app,
        r#"{"method":"turn/completed","params":{"threadId":"fixture","turn":{"id":"fixture","status":"failed","error":{"message":"Provider rejected the request"}}}}"#,
    );
    assert_eq!(count(&app, "Provider rejected the request"), 1);
    assert_eq!(
        app.agent
            .chat
            .session
            .history
            .iter()
            .filter(|m| matches!(m.role, Role::Error) && m.text == "Provider rejected the request")
            .count(),
        1
    );

    let n = app.notices.history().len();
    app.agent_closed(0, Some(std::io::ErrorKind::BrokenPipe));
    app.agent_closed(0, None);
    assert_eq!(app.notices.history().len(), n + 1);
    drop(rpc);

    app.agent.chat.draft.set_text(&"x".repeat(16 * 1024 + 1));
    app.press_agent(Control::Input);
    assert_eq!(count(&app, ik_i18n::t!("agent-prompt-too-large")), 1);
}
#[test]
fn composer_keeps_controls_and_transcript_separate_at_the_minimum_size() {
    let dir = sample_folder("codex-compact");
    let mut app = app_with(&dir.join("a.txt"), true);
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    app.agent.chat.context = vec![("a.txt".into(), "fn".into())];
    app.layout.agent = Rect::new(10.0, 20.0, 244.0, 210.0 + crate::theme::TOP_BAR);
    let parts = app.agent_parts().unwrap();
    assert!(parts.history.h >= 24.0);
    assert!(parts.history.bottom() < parts.composer.y);
    assert!(parts.composer.bottom() < app.layout.agent.bottom());
    let footer = [
        Control::Quick,
        Control::Model,
        Control::Permission,
        Control::Usage,
        Control::Voice,
        Control::Send,
    ]
    .map(|wanted| {
        parts
            .controls
            .iter()
            .find(|(control, _)| *control == wanted)
            .unwrap()
            .1
    });
    assert_eq!(footer[0].w, footer[0].h, "quick action must be square");
    for button in [footer[2], footer[3], footer[4], footer[5]] {
        assert_eq!(button.w, button.h, "compact icon controls must be square");
    }
    for (i, pair) in footer.windows(2).enumerate() {
        let gap = pair[1].x - pair[0].right();
        if i == 1 {
            assert!(gap >= 4.0, "spacer between the two button groups");
        } else {
            assert_eq!(gap, 4.0);
        }
        assert_eq!((pair[0].y, pair[0].h), (pair[1].y, pair[1].h));
    }
    for (i, (control, rect)) in parts.controls.iter().enumerate() {
        if rect.w == 0.0 || matches!(control, Control::ChatClose(_)) {
            continue;
        }
        for (_, other) in &parts.controls[..i] {
            let overlap = rect.intersect(*other);
            assert!(overlap.w == 0.0 || overlap.h == 0.0);
        }
        if !matches!(
            control,
            Control::Maximize | Control::New | Control::Sessions | Control::ChatTab(_)
        ) {
            assert_eq!(parts.composer.intersect(*rect), *rect);
        }
    }
}
#[test]
fn codex_chat_cards_fit_their_titles_and_leave_room_for_close() {
    let mut app = app_with(&sample_folder("codex-chat-card-width"), true);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    let short = app.agent.sessions.active_tab();
    let rect = |parts: &crate::app::agent::Parts, wanted| {
        parts.controls.iter().find(|(c, _)| *c == wanted).unwrap().1
    };
    app.agent.chat.session.set_test_title("Hi");
    let parts = app.agent_parts().unwrap();
    let small = rect(&parts, Control::ChatTab(short));
    assert!(
        small.w < 100.0,
        "short titles should not fill a fixed-width card"
    );
    let close = rect(&parts, Control::ChatClose(short));
    assert_eq!(close.intersect(small), close);
    let (x, y) = center(close);
    assert_eq!(app.agent_control_at(x, y), Some(Control::ChatClose(short)));

    new_local_chat(&mut app);
    let long = app.agent.sessions.active_tab();
    app.agent
        .chat
        .session
        .set_test_title(&"Long conversation title ".repeat(8));
    app.agent.chat.draft.set_text("Unsent follow-up");
    paint(&mut app);
    let parts = app.agent_parts().unwrap();
    assert_eq!(rect(&parts, Control::ChatTab(short)).w, small.w);
    let wide = rect(&parts, Control::ChatTab(long));
    assert!(small.w < wide.w && wide.w < parts.chat_row.w);
    assert!(wide.right() <= parts.chat_row.right() + 0.01);
    let long_close = rect(&parts, Control::ChatClose(long));
    assert_eq!(long_close.intersect(wide).w, close.w);
    assert!(
        pixels(&app, long_close.inset(5.0, 5.0))
            .windows(2)
            .any(|pair| pair[0] != pair[1]),
        "the rendered close icon must match the hit box while editing a draft"
    );
}
#[test]
fn closing_the_only_codex_chat_opens_a_fresh_chat_and_focuses_input() {
    use ik_config::Json;
    use winit::keyboard::{Key, NamedKey};

    let mut app = app_with(&sample_folder("codex-chat-close-last"), true);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    let old = app.agent.sessions.active_tab();
    app.agent
        .chat
        .session
        .begin_test_turn("Earlier conversation");
    app.agent_message(0, &Json::parse(r#"{"method":"turn/completed","params":{"threadId":"fixture","turn":{"id":"fixture","status":"completed"}}}"#).unwrap());
    app.agent.chat.draft.set_text("Old draft");

    app.focus_agent_divider();
    app.agent_tab(false);
    assert_eq!(app.agent.focus, Control::ChatTab(old));
    app.agent_tab(false);
    assert_eq!(app.agent.focus, Control::ChatClose(old));
    assert!(app.agent_key(&Key::Named(NamedKey::Enter)));

    let fresh = app.agent.sessions.active_tab();
    assert_ne!(fresh, old);
    let parts = app.agent_parts().unwrap();
    let tabs: Vec<_> = parts
        .controls
        .iter()
        .filter_map(|(c, _)| match c {
            Control::ChatTab(key) => Some(*key),
            _ => None,
        })
        .collect();
    assert_eq!(tabs, [fresh]);
    assert!(app.agent.open);
    assert_eq!(app.focus, Focus::Agent);
    assert_eq!(app.agent.focus, Control::Input);
    assert!(app.agent.chat.session.history.is_empty());
    assert!(app.agent.chat.draft.text().is_empty());
    assert_eq!(app.agent_chat_title(fresh), ik_i18n::t!("agent-new"));
}
#[test]
fn codex_chat_tabs_keep_unsent_drafts_and_support_narrow_overflow() {
    let mut app = app_with(&sample_folder("codex-chat-tabs"), true);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    let tab = |app: &App| app.agent.sessions.active_tab();
    let first = tab(&app);
    app.agent.chat.draft.set_text("First unsent question");
    new_local_chat(&mut app);
    let second = tab(&app);
    assert_ne!(first, second);
    app.agent.chat.draft.set_text("Second unsent question");
    new_local_chat(&mut app);
    let third = tab(&app);
    let new_chat = ik_i18n::t!("agent-new");
    assert_eq!(app.agent_chat_title(first), new_chat);
    assert_eq!(app.agent_chat_title(second), new_chat);
    shoot_if_asked(&mut app, "codex-chat-tabs");
    app.layout.agent.w = 244.0;
    let parts = app.agent_parts().unwrap();
    assert!(parts.controls.iter().any(|(c, _)| *c == Control::ChatMore));
    assert!(
        parts
            .controls
            .iter()
            .any(|(c, _)| *c == Control::ChatTab(third))
    );
    app.press_agent(Control::ChatMore);
    let parts = app.agent_parts().unwrap();
    let first_tab = parts
        .controls
        .iter()
        .find(|(c, _)| *c == Control::ChatTab(first))
        .unwrap()
        .1;
    let first_close = parts
        .controls
        .iter()
        .find(|(c, _)| *c == Control::ChatClose(first))
        .unwrap()
        .1;
    assert_eq!(
        app.agent_control_at(center(first_close).0, center(first_close).1),
        Some(Control::ChatClose(first))
    );
    app.click_agent(first_tab.x + 8.0, center(first_tab).1);
    assert_eq!(tab(&app), first);
    assert_eq!(app.agent.chat.draft.text(), "First unsent question");
    app.press_agent(Control::ChatTab(second));
    assert_eq!(tab(&app), second);
    assert_eq!(app.agent.chat.draft.text(), "Second unsent question");
    app.press_agent(Control::ChatClose(second));
    assert_eq!(tab(&app), third);
    assert!(app.agent.chat.draft.text().is_empty());
}
#[test]
fn codex_full_access_requires_confirmation_and_does_not_follow_new_chats() {
    use winit::keyboard::{Key, NamedKey};
    let mut app = app_with(&sample_folder("codex-full-access"), true);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    let rpc = app.agent.capture_rpc();
    let original = app.agent.sessions.active_tab();
    let select = |app: &mut App, command| {
        app.press_agent(Control::Permission);
        app.run_menu_command(command);
    };
    select(&mut app, MenuCommand::AgentUnattendedWorkspace);
    assert_eq!(
        app.menu_check(MenuCommand::AgentUnattendedWorkspace),
        Some(true)
    );
    select(&mut app, MenuCommand::AgentFullAccess);
    assert!(app.overlays.alert.is_some());
    assert_eq!(app.menu_check(MenuCommand::AgentFullAccess), Some(false));
    assert!(app.alert_key(&Key::Named(NamedKey::Escape), false));
    assert_eq!(
        app.menu_check(MenuCommand::AgentUnattendedWorkspace),
        Some(true)
    );
    select(&mut app, MenuCommand::AgentFullAccess);
    assert!(app.alert_key(&Key::Character("a".into()), true));
    assert_eq!(app.menu_check(MenuCommand::AgentFullAccess), Some(true));
    new_local_chat(&mut app);
    assert_eq!(app.menu_check(MenuCommand::AgentWorkspace), Some(true));
    app.press_agent(Control::ChatTab(original));
    assert_eq!(app.menu_check(MenuCommand::AgentFullAccess), Some(true));
    assert!(rpc.try_recv().is_err());
}
#[test]
fn codex_composer_grows_to_six_visual_lines_and_shrinks_again() {
    let mut app = app_with(&sample_folder("codex-compose-grow"), false);
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    paint(&mut app);
    let empty = app.agent_parts().unwrap();
    assert_eq!(empty.input.h, crate::view::AREA_LINE);
    app.agent.chat.draft.set_text("A short draft.");
    paint(&mut app);
    assert_eq!(app.agent_parts().unwrap().input, empty.input);

    app.agent.chat.draft.set_text(&"视觉折行 ".repeat(18));
    paint(&mut app);
    let wrapped = app.agent_parts().unwrap();
    assert!(wrapped.input.h > empty.input.h);
    assert!(wrapped.history.h < empty.history.h);
    let send = |parts: &crate::app::agent::Parts| {
        parts
            .controls
            .iter()
            .copied()
            .find(|(c, _)| *c == Control::Send)
    };
    assert_eq!(send(&wrapped), send(&empty));

    app.agent.chat.draft.set_text(&"One line\n".repeat(15));
    shoot_if_asked(&mut app, "codex-composer-expanded");
    let capped = app.agent_parts().unwrap();
    assert_eq!(capped.input.h, 6.0 * crate::view::AREA_LINE);
    let (x, y) = center(capped.input);
    assert!(app.agent.chat.draft.view.scroll > 0.0);
    assert!(app.scroll_agent(x, y, -1000.0));
    paint(&mut app);
    assert_eq!(app.agent.chat.draft.view.scroll, 0.0);
    assert_eq!(app.agent.chat.from_end, 0.0);

    app.agent.chat.draft.set_text("");
    paint(&mut app);
    assert_eq!(app.agent_parts().unwrap().input, empty.input);
}
#[test]
fn codex_drag_copies_across_a_user_bubble_and_rendered_markdown() {
    let mut app = app_with(&sample_folder("codex-select-text"), false);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    app.agent.chat.session.add(Role::User, "拖选这句话");
    app.agent
        .chat
        .session
        .add(Role::Codex, "**入口**是 `main.rs`。");
    paint(&mut app);
    let offset =
        app.agent_parts().unwrap().history.y - app.agent.chat.max_scroll + app.agent.chat.from_end;
    let a = app.agent.chat.bubbles[0].1;
    let b = app.agent.chat.bubbles[1].1;
    // Press inside the left edge of the user text. Drag past the Markdown line.
    let text_x = (a.right().floor() as i32 - 100..a.right().floor() as i32)
        .map(|x| x as f32)
        .find(|&x| app.agent_text_at(x, a.y + offset + 18.0))
        .unwrap();
    app.on_mouse_move(text_x, a.y + offset + 18.0);
    app.on_mouse_down(MouseButton::Left);
    app.on_mouse_move(b.right() - 2.0, b.bottom() + offset - 26.0);
    app.on_mouse_up(MouseButton::Left);
    assert_eq!(app.focus, Focus::AgentPanel);
    assert_eq!(app.agent.focus, Control::Transcript);
    assert!(app.run_action(Action::Copy));
    assert_eq!(
        app.clipboard.text().as_deref(),
        Some("拖选这句话\n\n入口是 main.rs。")
    );
    shoot_if_asked(&mut app, "codex-transcript-selection");
}
#[test]
fn codex_bubble_actions_are_discoverable_and_restore_without_an_rpc() {
    let mut app = app_with(&sample_folder("codex-bubble-actions"), false);
    app.config.agent_enabled = Some(true);
    app.run_action(Action::ToggleAgent);
    let rpc = app.agent.capture_rpc();
    app.agent.chat.session.add(Role::User, "Keep my prompt");
    app.agent
        .chat
        .session
        .add(Role::Codex, "**Original Markdown**");
    paint(&mut app);
    let offset =
        app.agent_parts().unwrap().history.y - app.agent.chat.max_scroll + app.agent.chat.from_end;
    let reply = app.agent.chat.bubbles[1];
    let (copy, mut button) = app.agent.chat.bubble_actions[2];
    assert_eq!(copy, Control::CopyBubble(reply.0));
    button.y += offset;
    assert_eq!(
        app.agent_control_at(center(button).0, center(button).1),
        Some(Control::Bubble(reply.0))
    );
    app.on_mouse_move(reply.1.x + 8.0, reply.1.y + offset + 8.0);
    shoot_if_asked(&mut app, "codex-bubble-actions");
    app.on_mouse_move(center(button).0, center(button).1);
    assert!(app.pointer.hover.has_tooltip());
    paint(&mut app);
    // Leave the icon ink untouched; there should be no button fill around it.
    let margin = Rect::new(button.x + 2.0, button.y + 7.0, 2.0, 8.0);
    assert!(
        pixels(&app, margin)
            .into_iter()
            .all(|px| near(px, app.palette.sidebar_bg))
    );
    click(&mut app, center(button));
    assert_eq!(
        app.clipboard.text().as_deref(),
        Some("**Original Markdown**")
    );
    app.agent_tab(true);
    let restore = Control::RestoreDraft(app.agent.chat.bubbles[0].0);
    assert_eq!(app.agent.focus, restore);
    app.agent.chat.draft.set_text("Existing draft");
    app.press_agent(restore);
    assert_eq!(app.agent.chat.draft.text(), "Existing draft");
    app.agent.chat.draft.set_text("");
    app.press_agent(restore);
    assert_eq!(app.focus, Focus::Agent);
    assert_eq!(app.agent.chat.draft.text(), "Keep my prompt");
    assert_eq!(app.agent.chat.session.history.len(), 2);
    assert!(rpc.try_recv().is_err());
}
