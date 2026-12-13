//! Codex entry points retain the source context and never submit a turn on their own.

use super::*;
use crate::app::agent::surfaces::Intent;
use crate::app::input::context_menu::{MenuCommand, MenuEntry};

fn invoke(app: &mut App, target: MenuTarget, intent: Intent) {
    app.open_context_menu(target, (40.0, 80.0));
    let menu = app.overlays.context_menu.as_ref().unwrap();
    fn offers(entries: &[MenuEntry], command: MenuCommand) -> bool {
        entries.iter().any(|entry| match entry {
            MenuEntry::Item(item, enabled) => *item == command && *enabled,
            MenuEntry::Submenu(_, children) => offers(children, command),
            _ => false,
        })
    }
    assert!(offers(&menu.entries, MenuCommand::Codex(intent)));
    app.run_menu_command(MenuCommand::Codex(intent));
}

#[test]
fn codex_command_opens_setup_when_disabled_and_focuses_an_existing_chat() {
    let dir = sample_folder("codex-command-entry");
    let mut app = app_with(&dir, false);
    assert!(app.run_action(Action::OpenAgent));
    assert!(app.settings.open);
    assert_eq!(app.settings.selected, Setting::AgentEnabled);
    assert!(!app.agent.open);

    let mut app = app_with(&dir, true);
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::OpenAgent));
    app.agent.chat.draft.set_text("Keep this draft");
    let tab = app.agent.sessions.active_tab();
    paint(&mut app);
    assert!(app.run_action(Action::OpenAgent));
    assert!(app.agent.open);
    assert_eq!(app.agent.sessions.active_tab(), tab);
    assert_eq!(app.agent.chat.draft.text(), "Keep this draft");
    assert_eq!(app.focus, Focus::Agent);
    shoot_if_asked(&mut app, "codex-command-entry");
}

#[test]
fn codex_entry_keeps_focus_visible_in_narrow_windows() {
    let dir = sample_folder("codex-narrow-entry");
    let mut app = app_with(&dir.join("a.txt"), false);
    app.config.agent_enabled = Some(true);
    for width in [640.0, 200.0] {
        app.frame.renderer = Some(offscreen(&app, (width, 480.0), SCALE));
        app.relayout();
        app.open_codex();
        assert!(app.focus != Focus::Agent || app.agent_parts().is_some());
        if width == 640.0 {
            assert!(app.agent_parts().is_some());
            assert_eq!(app.focus, Focus::Agent);
        }
        let context = app.codex_context(&MenuTarget::Editor(app.editor.active().unwrap().id));
        app.run_codex_intent(Intent::Add, context);
        assert!(app.focus != Focus::Agent || app.agent_parts().is_some());
    }
}

#[test]
fn codex_setup_continue_is_visible_and_clickable_at_480_pixels() {
    let mut app = blank_app(false);
    app.state.setup_pending = true;
    app.config.ui_animations = Some(false);
    app.frame.renderer = Some(offscreen(&app, (640.0, 480.0), SCALE));
    app.relayout();
    paint(&mut app);
    let button = app
        .hits
        .start
        .iter()
        .find(|(_, a)| *a == StartAction::SetupNext)
        .unwrap()
        .0;
    assert!(button.y >= app.layout.editor.y);
    assert!(
        button.bottom() <= app.layout.editor.bottom(),
        "{button:?} outside {:?}",
        app.layout.editor
    );
    click(&mut app, center(button));
    paint(&mut app);
    assert!(
        app.hits
            .start
            .iter()
            .any(|(_, a)| *a == StartAction::FinishSetup)
    );
}

#[test]
fn codex_onboarding_and_welcome_expose_the_real_entry_points() {
    let mut app = blank_app(false);
    app.state.setup_pending = true;
    app.config.ui_animations = Some(false);
    paint(&mut app);
    let toggle = app
        .hits
        .start
        .iter()
        .find(|(_, action)| *action == StartAction::Module(crate::keymap::Module::Agent))
        .unwrap()
        .0;
    click(&mut app, center(toggle));
    assert!(app.agent_enabled());
    shoot_if_asked(&mut app, "codex-onboarding");

    app.state.setup_pending = false;
    app.config.agent_enabled = Some(false);
    paint(&mut app);
    assert!(
        app.hits
            .start
            .iter()
            .any(|(_, action)| { *action == StartAction::Command(Action::OpenAgent) })
    );
    app.config.agent_enabled = Some(true);
    app.open_path(&sample_folder("codex-welcome-entry"));
    paint(&mut app);
    let entry = app
        .hits
        .start
        .iter()
        .find(|(_, action)| *action == StartAction::Command(Action::OpenAgent))
        .unwrap()
        .0;
    click(&mut app, center(entry));
    assert!(app.agent.open);
    assert_eq!(app.focus, Focus::Agent);
}

#[test]
fn codex_menu_captures_the_target_selection_and_preserves_the_existing_draft() {
    let dir = sample_folder("codex-menu-selection");
    let mut app = app_with(&dir.join("a.txt"), false);
    app.config.agent_enabled = Some(true);
    app.editor.active_mut().unwrap().selection = ik_core::Selection::new(0, 2);
    let doc = app.editor.active().unwrap().id;
    app.agent.chat.draft.set_text("Existing request");
    app.open_context_menu(MenuTarget::Editor(doc), (40.0, 80.0));
    app.editor.active_mut().unwrap().selection = ik_core::Selection::new(3, 7);
    app.open_path(&dir.join("Cargo.toml"));
    let rpc = app.agent.capture_rpc();
    app.run_menu_command(MenuCommand::Codex(Intent::Explain));
    let (name, context) = app.agent.chat.context.first().unwrap();
    assert_eq!(name, "a.txt");
    assert!(context.ends_with("\nfn"));
    assert!(
        app.agent
            .chat
            .draft
            .text()
            .starts_with("Existing request\n\n")
    );
    assert!(
        app.agent
            .chat
            .draft
            .text()
            .contains(ik_i18n::t!("agent-prompt-explain"))
    );
    assert!(
        rpc.try_recv().is_err(),
        "preparing a draft must not submit a turn"
    );
    assert!(app.agent.chat.session.history.is_empty());
    assert!(app.agent.chat.draft.selected_text().is_empty());
    shoot_if_asked(&mut app, "codex-context-draft");
}

#[test]
fn codex_menu_attaches_the_clicked_file_and_multiselected_paths() {
    let dir = sample_folder("codex-file-menu");
    let mut app = app_with(&dir.join("a.txt"), true);
    app.config.agent_enabled = Some(true);
    let first = app.editor.active().unwrap().id;
    app.open_path(&dir.join("src/main.rs"));
    invoke(&mut app, MenuTarget::Tab(first), Intent::Add);
    assert_eq!(app.agent.chat.context.first().unwrap().0, "a.txt");
    app.editor
        .workspace
        .as_mut()
        .unwrap()
        .select_paths(&[dir.join("a.txt"), dir.join("src")]);
    invoke(
        &mut app,
        MenuTarget::Tree(Some(dir.join("src"))),
        Intent::Review,
    );
    let mut added = app.agent.chat.context[1..].to_vec();
    added.sort();
    assert_eq!(
        &added,
        &[
            ("a.txt".to_owned(), "Path: a.txt\n".to_owned()),
            ("src".to_owned(), "Path: src\n".to_owned()),
        ]
    );
    assert!(
        app.agent
            .chat
            .context
            .iter()
            .any(|(_, text)| text.contains("Path: a.txt"))
    );
    assert!(
        app.agent
            .chat
            .context
            .iter()
            .any(|(_, text)| text.contains("Path: src"))
    );
    assert!(
        app.agent
            .chat
            .draft
            .text()
            .contains(ik_i18n::t!("agent-prompt-review"))
    );
    shoot_if_asked(&mut app, "codex-file-context");
}

#[test]
fn codex_context_cannot_leak_into_another_chat_or_project() {
    let dir = sample_folder("codex-stale-context");
    let mut app = app_with(&dir.join("a.txt"), false);
    app.config.agent_enabled = Some(true);
    app.open_codex();
    let target = MenuTarget::Editor(app.editor.active().unwrap().id);
    let context = app.codex_context(&target);
    new_local_chat(&mut app);
    app.run_codex_intent(Intent::Fix, context);
    assert!(app.agent.chat.context.is_empty());
    assert!(app.agent.chat.draft.text().is_empty());

    let context = app.codex_context(&target);
    app.open_path(&sample_folder("codex-stale-other-project"));
    app.run_codex_intent(Intent::Fix, context);
    assert!(app.agent.chat.context.is_empty());
    assert!(app.agent.chat.draft.text().is_empty());
}

#[test]
fn codex_context_expires_even_when_the_same_project_and_tab_are_reopened() {
    let dir = sample_folder("codex-project-epoch");
    let mut app = app_with(&dir.join("a.txt"), false);
    app.config.agent_enabled = Some(true);
    app.open_codex();
    let tab = app.agent.sessions.active_tab();
    let context = app.codex_context(&MenuTarget::Editor(app.editor.active().unwrap().id));
    app.open_path(&sample_folder("codex-project-detour"));
    app.open_path(&dir);
    assert_eq!(app.agent.sessions.active_tab(), tab);
    app.run_codex_intent(Intent::Fix, context);
    assert!(app.agent.chat.context.is_empty());
    assert!(app.agent.chat.draft.text().is_empty());
}

#[test]
fn codex_git_menus_capture_revisions_and_repository_instead_of_the_current_file() {
    use ik_editor::git::log::{Compare, LogView};

    let dir = sample_folder("codex-git-context");
    let mut app = app_with(&dir.join("a.txt"), false);
    app.config.agent_enabled = Some(true);
    app.git.root = Some(dir.clone());
    let mut log = LogView::default();
    log.root = Some(dir.clone());
    log.compare = Some(Compare {
        from: "before-revision".into(),
        to: "after-revision".into(),
        ..Compare::default()
    });
    app.editor.active_mut().unwrap().log = Some(Box::new(log));
    app.git.panel.docked = false;
    app.open_context_menu(MenuTarget::LogFile(0, dir.join("a.txt")), (40.0, 80.0));
    app.log_view_mut().unwrap().compare.as_mut().unwrap().to = "changed-later".into();
    app.run_menu_command(MenuCommand::Codex(Intent::Review));
    let context = &app.agent.chat.context.first().unwrap().1;
    assert!(context.contains("before-revision -> after-revision"));
    assert!(!context.contains("changed-later"));

    app.agent.chat.context.clear();
    invoke(
        &mut app,
        MenuTarget::LogCommits(vec!["first-commit".into(), "second-commit".into()]),
        Intent::Explain,
    );
    let context = &app.agent.chat.context.first().unwrap().1;
    assert!(context.contains("first-commit") && context.contains("second-commit"));

    app.agent.chat.context.clear();
    invoke(&mut app, MenuTarget::CommitMore, Intent::Review);
    assert!(
        app.agent
            .chat
            .context
            .first()
            .unwrap()
            .1
            .contains("staged and unstaged")
    );
}

#[test]
fn codex_context_respects_unsaved_buffers_limits_and_remote_paths() {
    let dir = sample_folder("codex-buffer-context");
    let mut app = app_with(&dir, false);
    app.config.agent_enabled = Some(true);
    app.new_file();
    app.run(ik_editor::Command::Insert("Unsaved buffer content".into()));
    let doc = app.editor.active().unwrap().id;
    invoke(&mut app, MenuTarget::Editor(doc), Intent::Add);
    assert!(
        app.agent
            .chat
            .context
            .first()
            .unwrap()
            .1
            .contains("Unsaved buffer content")
    );
    assert!(
        app.codex_context(&MenuTarget::Tree(Some(dir.parent().unwrap().to_owned())))
            .is_none()
    );
    assert!(
        app.codex_context(&MenuTarget::Tree(Some(std::path::PathBuf::from(
            "ssh://host/project/file"
        ))))
        .is_none()
    );
    let existing = app.agent.chat.context.clone();
    app.agent.chat.draft.set_text(&"界".repeat(6000));
    let context = app.codex_context(&MenuTarget::Editor(doc));
    app.run_codex_intent(Intent::Explain, context);
    assert_eq!(app.agent.chat.context, existing);
    assert_eq!(app.agent.chat.draft.text(), "界".repeat(6000));
}

#[test]
fn codex_requires_a_local_folder_and_closes_when_the_folder_is_closed() {
    let mut app = blank_app(true);
    app.config.agent_enabled = Some(true);
    app.open_codex();
    app.toggle_agent();
    assert!(!app.run_action(Action::OpenAgent));
    assert!(!app.run_action(Action::ToggleAgent));
    paint(&mut app);
    assert!(!app.agent.open);
    assert!(app.agent_parts().is_none());
    shoot_if_asked(&mut app, "codex-no-folder");

    app.open_path(&sample_folder("codex-close-folder"));
    app.open_codex();
    paint(&mut app);
    assert!(app.agent.open);
    assert!(app.agent_parts().is_some());
    app.close_folder_now();
    paint(&mut app);
    assert!(!app.agent.open);
    assert!(app.agent_parts().is_none());
    assert_eq!(app.focus, Focus::Editor);
}

#[test]
fn codex_terminal_context_uses_the_clicked_command_and_rejects_remote_terminals() {
    use crate::app::terminal::TermTab;
    use ik_pty::protocol::{Block, Line};

    let mut app = app_with(&sample_folder("codex-terminal-context"), false);
    app.config.agent_enabled = Some(true);
    app.config.terminal_enabled = Some(true);
    let mut tab = TermTab::new(71, app.terminal_size());
    tab.rows[0] = Line {
        text: "error: expected semicolon".into(),
        ..Line::default()
    };
    tab.blocks.push(Block {
        id: 8,
        text: "cargo check".into(),
        output: Some(0),
        end: Some(1),
        exit: Some(101),
        cwd: app
            .editor
            .root()
            .unwrap()
            .to_string_lossy()
            .as_bytes()
            .to_vec(),
        ..Block::default()
    });
    app.terminal.tabs.push(tab);
    invoke(&mut app, MenuTarget::Terminal(71, Some(8)), Intent::Fix);
    let context = &app.agent.chat.context.first().unwrap().1;
    assert!(context.contains("cargo check"));
    assert!(context.contains("expected semicolon"));
    assert!(context.contains("Exit code: 101"));
    app.terminal.tabs[0].remote_target = ik_backend::Target::new("remote-test");
    assert!(
        app.codex_context(&MenuTarget::Terminal(71, Some(8)))
            .is_none()
    );
}

#[test]
fn codex_diff_rejects_either_sides_foreign_source() {
    use ik_editor::diff_view::{BlameSource, DiffSide, DiffView};
    let dir = sample_folder("codex-diff-origin");
    let outside = sample_folder("codex-diff-foreign");
    let mut app = app_with(&dir, false);
    app.config.agent_enabled = Some(true);
    let language = ik_syntax::detect("a.txt");
    for side in 0..2 {
        for kind in 0..3 {
            let mut old = DiffSide::new("Before", "old", None, language);
            let mut new = DiffSide::new("After", "new", None, language);
            let foreign = if side == 0 { &mut old } else { &mut new };
            match kind {
                0 => foreign.path = Some(outside.join("a.txt")),
                1 => foreign.origin = Some(outside.join("a.txt")),
                _ => {
                    foreign.blame = Some(BlameSource {
                        root: outside.clone(),
                        path: outside.join("a.txt"),
                        rev: None,
                    })
                }
            }
            let index = app.editor.show_diff("Compare", DiffView::new(old, new));
            let id = app.editor.documents[index].id;
            assert!(app.editor.documents[index].path.is_none());
            assert!(app.codex_context(&MenuTarget::Diff(id, true)).is_none());
        }
    }
}

#[test]
fn codex_diff_accepts_project_files_from_an_ancestor_repository() {
    use ik_editor::diff_view::{BlameSource, DiffSide, DiffView};
    let repository = sample_folder("codex-nested-project");
    let root = repository.join("src");
    let mut app = app_with(&root, false);
    app.config.agent_enabled = Some(true);
    let path = root.join("main.rs");
    let language = ik_syntax::detect("main.rs");
    let side = |title, text| {
        DiffSide::new(title, text, None, language).with_blame(BlameSource {
            root: repository.clone(),
            path: path.clone(),
            rev: None,
        })
    };
    let index = app.editor.show_diff(
        "nested",
        DiffView::new(side("before", "old"), side("after", "new")),
    );
    let id = app.editor.documents[index].id;
    assert!(app.codex_context(&MenuTarget::Diff(id, true)).is_some());
}

#[test]
fn codex_short_markdown_block_in_large_document_keeps_only_the_block() {
    use crate::app::preview::markdown::drag::{DocStamp, Element};
    let dir = sample_folder("codex-large-markdown");
    let file = dir.join("large.md");
    std::fs::write(
        &file,
        format!("{}\n\n短的目标段落。\n", "long ".repeat(5000)),
    )
    .unwrap();
    let mut app = app_with(&file, false);
    app.config.agent_enabled = Some(true);
    app.set_preview_mode(ik_editor::PreviewMode::Preview);
    for _ in 0..4 {
        app.wait_for_markdown();
        paint(&mut app);
    }
    let stamp = DocStamp::of(&app).unwrap();
    let context = app.codex_context(&MenuTarget::MarkdownBlock(Element::Block(1), stamp));
    app.run_codex_intent(Intent::Add, context);
    assert_eq!(app.agent.chat.context.len(), 1);
    assert!(app.agent.chat.context[0].1.ends_with("短的目标段落。\n"));
    assert!(!app.agent.chat.context[0].1.contains("long"));
    assert!(
        app.codex_context(&MenuTarget::MarkdownBlock(Element::Block(0), stamp))
            .is_none()
    );
}

#[test]
fn codex_attachments_share_height_and_leave_history_and_input_visible() {
    use crate::app::agent::images::Attachment;
    let mut app = app_with(&sample_folder("codex-attachment-height"), false);
    app.config.agent_enabled = Some(true);
    app.frame.renderer = Some(offscreen(&app, (640.0, 322.0), SCALE));
    app.relayout();
    app.open_codex();
    app.agent.chat.images = (0..9)
        .map(|i| Attachment {
            path: format!("image-{i}.png").into(),
            preview: None,
        })
        .collect();
    app.agent.chat.context = (0..9)
        .map(|i| (format!("context-file-{i}.rs"), "contents".into()))
        .collect();
    app.agent.chat.input_lines = 6;
    paint(&mut app);
    let parts = app.agent_parts().unwrap();
    assert!(parts.images.h >= 56.0, "{:?}", parts.images);
    assert!(parts.contexts.h >= 32.0);
    assert!(parts.history.h >= crate::theme::AREA_LINE);
    assert!(parts.composer.y >= parts.history.bottom());
    assert!(parts.images.y >= parts.chat_row.bottom());
    assert!(parts.images.bottom() <= parts.contexts.y);
    assert!(parts.contexts.bottom() <= parts.input.y);
    assert!(parts.input.bottom() <= app.layout.agent.bottom());
    shoot_if_asked(&mut app, "codex-attachment-height");
}

#[test]
fn codex_diff_context_keeps_both_versions() {
    use ik_editor::diff_view::{DiffSide, DiffView};

    let dir = sample_folder("codex-diff-context");
    let mut app = app_with(&dir.join("a.txt"), false);
    app.config.agent_enabled = Some(true);
    let language = ik_syntax::detect("a.txt");
    let before = DiffSide::new("Before", "old line\n", None, language);
    let after = DiffSide::new("After", "new line\n", None, language);
    app.editor.active_mut().unwrap().diff = Some(Box::new(DiffView::new(before, after)));
    let id = app.editor.active().unwrap().id;
    let context = app.codex_context(&MenuTarget::Diff(id, false));
    app.run_codex_intent(Intent::Review, context);
    let text = &app.agent.chat.context.first().unwrap().1;
    assert!(text.contains("old line"));
    assert!(text.contains("new line"));
    assert!(text.contains("Before") && text.contains("After"));
}

#[test]
fn codex_markdown_block_and_selection_toolbar_keep_their_source() {
    use crate::app::preview::markdown::drag::{DocStamp, Element};
    use crate::app::preview::markdown::toolbar::Tool;

    let dir = sample_folder("codex-markdown-context");
    let file = dir.join("context.md");
    std::fs::write(&file, "First paragraph.\n\nSecond paragraph.\n").unwrap();
    let mut app = app_with(&file, false);
    app.config.agent_enabled = Some(true);
    app.set_preview_mode(ik_editor::PreviewMode::Preview);
    for _ in 0..4 {
        app.wait_for_markdown();
        paint(&mut app);
    }
    let stamp = DocStamp::of(&app).unwrap();
    let context = app.codex_context(&MenuTarget::MarkdownBlock(Element::Block(1), stamp));
    app.run_codex_intent(Intent::Explain, context);
    let text = &app.agent.chat.context.first().unwrap().1;
    assert!(text.contains("Second paragraph."));
    assert!(!text.contains("First paragraph."));
    app.agent.chat.context.clear();
    app.editor.active_mut().unwrap().selection = ik_core::Selection::new(0, 5);
    app.offer_selection_toolbar();
    paint(&mut app);
    let button = app
        .hits
        .selection_tools
        .iter()
        .find(|(_, tool)| *tool == Tool::Codex)
        .unwrap()
        .0;
    click(&mut app, center(button));
    assert!(
        app.agent
            .chat
            .context
            .first()
            .unwrap()
            .1
            .ends_with("\nFirst"),
        "context: {:?}; selection: {:?}",
        app.agent.chat.context,
        app.editor.active().unwrap().selection
    );
}
