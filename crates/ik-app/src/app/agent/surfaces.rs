//! Context-aware Codex entry points shared by menus, toolbars and welcome pages.

use std::path::{Path, PathBuf};

use ik_core::Lines;
use ik_i18n::t;

use crate::app::input::context_menu::{MenuCommand, MenuEntry, MenuTarget};
use crate::app::{App, Focus};
use crate::layout::Setting;

use super::Control;

const CONTEXT_LIMIT: usize = 16 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Intent {
    Add,
    Explain,
    Review,
    Fix,
    Tests,
}

impl Intent {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Add => t!("agent-context-add"),
            Self::Explain => t!("agent-context-explain"),
            Self::Review => t!("agent-context-review"),
            Self::Fix => t!("agent-context-fix"),
            Self::Tests => t!("agent-context-tests"),
        }
    }

    fn prompt(self) -> Option<&'static str> {
        match self {
            Self::Explain => Some(t!("agent-prompt-explain")),
            Self::Review => Some(t!("agent-prompt-review")),
            Self::Fix => Some(t!("agent-prompt-fix")),
            Self::Tests => Some(t!("agent-prompt-tests")),
            _ => None,
        }
    }
}

/// A menu keeps its original source even if the active document changes while it is open.
#[derive(Debug, Clone)]
pub(crate) struct Context {
    root: PathBuf,
    project_epoch: u64,
    chat: u64,
    name: String,
    text: String,
}

impl App {
    pub(in crate::app) fn open_codex_settings(&mut self) {
        self.show_setting(Setting::AgentEnabled);
    }

    pub(in crate::app) fn open_codex(&mut self) {
        if !self.agent_enabled() {
            self.open_codex_settings();
            return;
        }
        if self.agent_root().is_none() {
            return;
        }
        if self.git.panel.full {
            self.toggle_git_panel_full();
        }
        if !self.agent.open {
            self.toggle_agent();
        }
        self.agent.sessions.open = false;
        self.focus_agent(Control::Input);
        self.request_redraw();
    }

    pub(in crate::app) fn codex_context(&self, target: &MenuTarget) -> Option<Context> {
        let root = self.agent_chat_root()?;
        let mut context = Context {
            root: root.to_owned(),
            project_epoch: self.agent.project_epoch,
            chat: self.agent.sessions.active_tab(),
            name: String::new(),
            text: String::new(),
        };
        let add_path = |text: &mut String, path: &Path| -> Option<()> {
            if !path.starts_with(root) || ik_backend::is_remote(path) {
                return None;
            }
            let name = path.strip_prefix(root).ok()?;
            let name = if name.as_os_str().is_empty() {
                Path::new(".")
            } else {
                name
            };
            text.push_str(&format!("Path: {}\n", name.display()));
            Some(())
        };
        match target {
            MenuTarget::Tree(selected) => {
                let ws = self.editor.workspace.as_ref()?;
                let paths = ws.selection();
                if paths.len() > 1 {
                    for selected in paths {
                        add_path(&mut context.text, &selected)?;
                        if context.text.len() > CONTEXT_LIMIT {
                            return None;
                        }
                    }
                } else {
                    add_path(
                        &mut context.text,
                        selected.as_deref().unwrap_or(self.editor.root()?),
                    )?;
                }
                context.name = t!("agent-context-files").to_owned();
            }
            MenuTarget::Diff(id, _) | MenuTarget::DiffGutter(id) => {
                let doc = self.editor.document(*id)?;
                let diff = doc.diff.as_ref()?;
                if let Some(file) = doc.path.as_deref() {
                    add_path(&mut context.text, file)?;
                }
                context.name = doc.name().into_owned();
                if diff.old.text.len_bytes() + diff.new.text.len_bytes() > CONTEXT_LIMIT {
                    return None;
                }
                context.text.push_str(&format!(
                    "Before ({}):\n{}\nAfter ({}):\n{}",
                    diff.old.title, diff.old.text, diff.new.title, diff.new.text
                ));
            }
            MenuTarget::Tab(id) | MenuTarget::Editor(id) => {
                let doc = self.editor.document(*id)?;
                if doc.terminal || doc.log.is_some() {
                    return None;
                }
                if doc.diff.is_some() {
                    return self.codex_context(&MenuTarget::Diff(*id, true));
                }
                if let Some(file) = doc.path.as_deref() {
                    add_path(&mut context.text, file)?;
                }
                context.name = doc.name().into_owned();
                if doc.edits_text() {
                    let selection = doc.selection;
                    if !selection.is_empty() {
                        if doc.text().byte_len(selection.from(), selection.to())
                            > CONTEXT_LIMIT as u64
                        {
                            return None;
                        }
                        context.text.push_str(&format!(
                            "Selected text (line {}):\n{}",
                            doc.text().line_of(selection.from()) + 1,
                            doc.text_range(selection.from(), selection.to())?
                        ));
                    } else if let Some(rope) = doc.text().rope() {
                        if rope.len_bytes() > CONTEXT_LIMIT {
                            // Never pass a stale disk version as if it were the current buffer.
                            if doc.history.has_changes() || doc.path.is_none() {
                                return None;
                            }
                        } else {
                            context.text.push_str("Current editor buffer:\n");
                            context.text.push_str(&rope.to_string());
                        }
                    }
                }
                if doc.path.is_none() && context.text.is_empty() {
                    return None;
                }
            }
            MenuTarget::MarkdownBlock(element, stamp) => {
                if crate::app::preview::markdown::drag::DocStamp::of(self) != Some(*stamp) {
                    return None;
                }
                let doc = self.editor.active()?;
                if let Some(file) = doc.path.as_deref() {
                    add_path(&mut context.text, file)?;
                }
                context.name = doc.name().into_owned();
                if doc.text().rope()?.len_bytes() > CONTEXT_LIMIT {
                    return None;
                }
                context.text.push_str("Markdown block:\n");
                context.text.push_str(&self.block_source(*element)?);
            }
            MenuTarget::Markdown(_) | MenuTarget::Picture => {
                return self.codex_context(&MenuTarget::Editor(self.editor.active()?.id));
            }
            MenuTarget::SearchResult(file, index) => {
                add_path(&mut context.text, file)?;
                context.name = file.file_name()?.to_string_lossy().into_owned();
                if let Some(index) = index {
                    let result = self
                        .panels
                        .global
                        .engine
                        .results
                        .iter()
                        .find(|r| &r.path == file)?;
                    let found = result.matches.get(*index)?;
                    context.text.push_str(&format!(
                        "Search match at line {} (preview):\n{}",
                        found.line + 1,
                        found.preview
                    ));
                }
            }
            MenuTarget::LogFile(index, file) => {
                add_path(&mut context.text, self.active_log_root()?)?;
                add_path(&mut context.text, file)?;
                let view = self.log_view()?;
                if let Some(compare) = &view.compare {
                    let (from, to) = match compare.spans.get(*index) {
                        Some((from, to)) => (from.as_deref().unwrap_or("empty tree"), to.as_str()),
                        None if compare.picked.is_empty() => {
                            (compare.from.as_str(), compare.to.as_str())
                        }
                        None => return None,
                    };
                    context.text.push_str(&format!(
                        "Git comparison: {} -> {}\nInspect this file's changes between these revisions.",
                        from, to
                    ));
                } else {
                    context.text.push_str(&format!(
                        "Git commit: {}\nInspect this file's changes in this commit.",
                        view.selected_oid()?
                    ));
                }
                context.name = file.file_name()?.to_string_lossy().into_owned();
            }
            MenuTarget::Repository(file) => {
                add_path(&mut context.text, file)?;
                context.name = file.file_name()?.to_string_lossy().into_owned();
            }
            MenuTarget::CommitMore => {
                add_path(&mut context.text, self.git.root.as_deref()?)?;
                context.name = t!("agent-context-project").to_owned();
                context
                    .text
                    .push_str("Inspect this repository's staged and unstaged changes.");
            }
            MenuTarget::LastCommit => {
                add_path(&mut context.text, self.git.root.as_deref()?)?;
                context.name = t!("agent-context-commit").to_owned();
                context.text.push_str(&format!(
                    "Git commit: {}\nInspect this commit and its changes.",
                    self.git.commit.last.as_ref()?.oid
                ));
            }
            MenuTarget::CommitFile(file) => {
                add_path(&mut context.text, file)?;
                context
                    .text
                    .push_str("Inspect this file's staged and unstaged changes.\n");
                context.name = file.file_name()?.to_string_lossy().into_owned();
            }
            MenuTarget::Terminal(id, _) | MenuTarget::TerminalTab(id) => {
                let tab = self.terminal.all_tabs().find(|tab| tab.id == *id)?;
                if tab.remote_target.is_some() {
                    return None;
                }
                context.name = t!("agent-context-terminal").to_owned();
                if tab.selection_range().is_some() {
                    context.text = tab.selected_text().ok()??;
                } else if let MenuTarget::Terminal(_, Some(block)) = target {
                    let block = tab.blocks.iter().find(|b| b.id == *block)?;
                    context.text = format!("Command: {}\n", block.text);
                    let from = block.output?;
                    let end = tab.block_end(block).min(from + 200);
                    if end < tab.block_end(block) {
                        context.text.push_str("Output excerpt (first 200 lines):\n");
                    }
                    for line in from..end {
                        let row = tab.line(line)?;
                        context.text.push_str(&row.text);
                        context.text.push('\n');
                        if context.text.len() > CONTEXT_LIMIT {
                            return None;
                        }
                    }
                    if let Some(exit) = block.exit {
                        context.text.push_str(&format!("Exit code: {exit}\n"));
                    }
                } else {
                    return None;
                }
            }
            MenuTarget::Project | MenuTarget::TreeTools | MenuTarget::NewTab => {
                context.name = t!("agent-context-project").to_owned();
                context.text = format!("Project: {}", root.display());
            }
            MenuTarget::LogCommit(oid) | MenuTarget::HistoryCommit(oid) => {
                let repository = if matches!(target, MenuTarget::LogCommit(_)) {
                    self.active_log_root()?
                } else {
                    self.git.root.as_deref()?
                };
                add_path(&mut context.text, repository)?;
                context.name = t!("agent-context-commit").to_owned();
                context.text.push_str(&format!(
                    "Git commit: {oid}\nInspect this commit and its changes."
                ));
            }
            MenuTarget::LogCommits(oids) if !oids.is_empty() => {
                add_path(&mut context.text, self.active_log_root()?)?;
                context.name = t!("agent-context-commit").to_owned();
                for oid in oids {
                    context.text.push_str(&format!("Git commit: {oid}\n"));
                    if context.text.len() > CONTEXT_LIMIT {
                        return None;
                    }
                }
                context
                    .text
                    .push_str("Inspect these selected commits and their changes.");
            }
            _ => return None,
        }
        (!context.text.trim().is_empty() && context.text.len() <= CONTEXT_LIMIT).then_some(context)
    }

    pub(in crate::app) fn codex_menu(&self, context: Option<&Context>) -> Vec<MenuEntry> {
        use Intent::*;
        let ready = self.agent_enabled() && self.can_stage_codex_context() && context.is_some();
        [Add, Explain, Review, Fix, Tests]
            .map(|intent| MenuEntry::Item(MenuCommand::Codex(intent), ready))
            .into()
    }

    fn can_stage_codex_context(&self) -> bool {
        self.agent_root().is_some()
            && !self.agent.chat.session.waiting()
            && !self.agent.sessions.blocks_chat()
            && self.agent.chat.subagent_parent.is_none()
            && self.agent.chat.worktree_prompt.is_none()
            && !(self.agent.chat.worktree_requested && self.agent.chat.worktree.is_none())
    }

    pub(in crate::app) fn run_codex_intent(&mut self, intent: Intent, context: Option<Context>) {
        let Some(context) = context else { return };
        if !self.agent_enabled()
            || !self.can_stage_codex_context()
            || self.agent.project_epoch != context.project_epoch
            || self.agent_chat_root() != Some(context.root.as_path())
            || self.agent.sessions.active_tab() != context.chat
        {
            return;
        }
        let attachment = match &self.agent.chat.context {
            Some((name, text)) if name == &context.name && text == &context.text => {
                (name.clone(), text.clone())
            }
            Some((name, text)) => (
                format!("{name}, {}", context.name),
                format!("{text}\n\n{}:\n{}", context.name, context.text),
            ),
            None => (context.name, context.text),
        };
        let draft = match intent.prompt() {
            Some(prompt) if self.agent.chat.draft.text().is_empty() => prompt.to_owned(),
            Some(prompt) => format!("{}\n\n{prompt}", self.agent.chat.draft.text()),
            None => self.agent.chat.draft.text().to_owned(),
        };
        if attachment.1.len() > CONTEXT_LIMIT || draft.len() > CONTEXT_LIMIT {
            self.notify_agent_error(t!("agent-selection-too-large"));
            return;
        }
        self.open_codex();
        self.agent.chat.context = Some(attachment);
        self.agent.chat.draft.set_text(&draft);
        self.agent.chat.draft.set_caret(draft.len(), false);
        self.focus_agent(Control::Input);
        self.set_focus(Focus::Agent);
        self.request_redraw();
    }
}
