//! Capture terminal context with its command-time directory and load missing history once.

use std::collections::BTreeMap;
use std::path::Path;

use ik_i18n::t;
use ik_pty::protocol::{Block, Line, Modes};

use super::tab::Selection;
use super::{App, Request, TermTab};
use crate::app::agent::surfaces::{CONTEXT_LIMIT, Context, Intent};

#[derive(Debug, Clone)]
pub(crate) struct CodexCapture {
    pub(super) id: u16,
    epoch: u64,
    selection: Option<Selection>,
    blocks: Vec<Block>,
    range: (u64, u64),
    command: bool,
    /// Command output belongs to this capture, independently of viewport cache eviction.
    history: Option<BTreeMap<u64, String>>,
}

impl App {
    pub(in crate::app) fn capture_codex_terminal(
        &self,
        id: u16,
        block: Option<u32>,
        root: &Path,
    ) -> Option<CodexCapture> {
        let tab = self
            .terminal
            .all_tabs()
            .flat_map(TermTab::panes)
            .find(|tab| tab.id == id)?;
        if tab.remote_target.is_some() || tab.modes.has(Modes::ALT_SCREEN) {
            return None;
        }
        let selection = tab.selection_range();
        let (range, blocks) = if let Some((from, to)) = selection {
            let end = to.line.checked_add(u64::from(to.col > 0))?;
            // Do not silently trim unavailable history or allocate an unbounded selection.
            if from.line < tab.history.0 || end.saturating_sub(from.line) > CONTEXT_LIMIT as u64 {
                return None;
            }
            let mut at = from.line;
            let mut blocks = Vec::new();
            while at < end {
                let block = tab.blocks.get(tab.block_at(at)?)?;
                at = tab.block_end(block).min(end);
                blocks.push(block.clone());
            }
            ((from.line, end), blocks)
        } else {
            let block = tab.blocks.iter().find(|b| Some(b.id) == block)?;
            let from = block.output?;
            let end = tab.block_end(block).min(from.saturating_add(200));
            if from < tab.history.0 || end <= from {
                return None;
            }
            ((from, end), vec![block.clone()])
        };
        for block in &blocks {
            if block.cwd.is_empty() {
                return None;
            }
            let cwd = super::blocks::path_from_bytes(&block.cwd);
            if !cwd.is_absolute()
                || ik_backend::is_remote(&cwd)
                || !cwd.starts_with(root)
                || cwd
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
            {
                return None;
            }
        }
        let mut capture = CodexCapture {
            id,
            epoch: tab.context_epoch,
            selection: tab.selection,
            blocks,
            range,
            command: selection.is_none(),
            history: Some(BTreeMap::new()),
        };
        if capture.command {
            for line in range.0..range.1 {
                if let Some(row) = tab.line(line) {
                    capture.store_history(id, line, std::slice::from_ref(row));
                }
            }
        }
        capture.history.as_ref()?;
        Some(capture)
    }

    pub(in crate::app) fn read_codex_terminal(
        &self,
        source: &CodexCapture,
    ) -> Result<Option<String>, (u64, u64)> {
        let Some(tab) = self
            .terminal
            .all_tabs()
            .flat_map(TermTab::panes)
            .find(|tab| tab.id == source.id)
        else {
            return Ok(None);
        };
        if tab.context_epoch != source.epoch
            || tab.remote_target.is_some()
            || tab.modes.has(Modes::ALT_SCREEN)
            || tab.selection != source.selection
            || source.range.0 < tab.history.0
            || source
                .blocks
                .iter()
                .any(|block| !tab.blocks.contains(block))
        {
            return Ok(None);
        }
        source.text(tab)
    }

    pub(in crate::app) fn request_codex_history(
        &mut self,
        intent: Intent,
        context: Context,
        range: (u64, u64),
    ) {
        let Some(source) = context.terminal.as_ref() else {
            return;
        };
        let id = source.id;
        if self.terminal.pending_codex.is_some() {
            return;
        }
        self.terminal.request(id, range, Request::Codex);
        if self.terminal.waiting(id, Request::Codex) {
            self.terminal.pending_codex = Some((intent, context));
            self.flash(t!("agent-context-loading"));
        } else {
            self.flash(t!("agent-context-unavailable"));
        }
    }

    pub(super) fn codex_history_loaded(&mut self, id: u16) {
        if self.terminal.waiting(id, Request::Codex) {
            return;
        }
        if !self
            .terminal
            .pending_codex
            .as_ref()
            .is_some_and(|(_, context)| {
                context
                    .terminal
                    .as_ref()
                    .is_some_and(|source| source.id == id)
            })
        {
            return;
        }
        let Some((intent, context)) = self.terminal.pending_codex.take() else {
            return;
        };
        let Some(source) = context.terminal.as_ref() else {
            return;
        };
        match self.read_codex_terminal(source) {
            Ok(Some(_)) => self.run_codex_intent(intent, Some(context)),
            _ => self.flash(t!("agent-context-unavailable")),
        }
    }

    pub(super) fn codex_history_received(&mut self, id: u16, start: u64, lines: Vec<Line>) {
        let t = &mut self.terminal;
        if let Some((_, context)) = t.pending_codex.as_mut()
            && let Some(source) = context.terminal.as_mut()
        {
            source.store_history(id, start, &lines);
        }
        if let Some(tab) = t.by_id(id) {
            tab.store_history(start, lines);
        }
        self.codex_history_loaded(id);
    }
}

impl CodexCapture {
    pub(super) fn store_history(&mut self, id: u16, start: u64, lines: &[Line]) {
        if self.id != id || !self.command {
            return;
        }
        let Some(history) = self.history.as_mut() else {
            return;
        };
        let mut bytes = history.values().map(String::len).sum::<usize>();
        for (offset, row) in lines.iter().enumerate() {
            let line = start + offset as u64;
            if !(self.range.0..self.range.1).contains(&line) {
                continue;
            }
            bytes = bytes - history.get(&line).map_or(0, String::len) + row.text.len();
            if bytes > CONTEXT_LIMIT {
                self.history = None;
                return;
            }
            history.insert(line, row.text.clone());
        }
    }

    fn line_text<'a>(&'a self, tab: &'a TermTab, line: u64) -> Option<&'a str> {
        self.history
            .as_ref()?
            .get(&line)
            .map(String::as_str)
            .or_else(|| tab.line(line).map(|row| row.text.as_str()))
    }

    fn text(&self, tab: &TermTab) -> Result<Option<String>, (u64, u64)> {
        if self.history.is_none() {
            return Ok(None);
        }
        let (from, end) = self.range;
        let mut missing = (from..end).filter(|&line| self.line_text(tab, line).is_none());
        if let Some(first) = missing.next() {
            return Err((first, missing.next_back().unwrap_or(first) + 1));
        }
        let text = if self.command {
            let block = &self.blocks[0];
            let mut text = format!("Command: {}\n", block.text);
            if end < tab.block_end(block) {
                text.push_str("Output excerpt (first 200 lines):\n");
            }
            for line in from..end {
                text.push_str(self.line_text(tab, line).unwrap());
                text.push('\n');
                if text.len() > CONTEXT_LIMIT {
                    return Ok(None);
                }
            }
            if let Some(exit) = block.exit {
                text.push_str(&format!("Exit code: {exit}\n"));
            }
            text
        } else {
            let Some(text) = tab.selected_text_limited(CONTEXT_LIMIT)? else {
                return Ok(None);
            };
            text
        };
        Ok((!text.trim().is_empty() && text.len() <= CONTEXT_LIMIT).then_some(text))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tab::{Point, Unit};
    use super::*;
    use crate::app::input::context_menu::{MenuCommand, MenuTarget};
    use crate::app::snapshot::{app_with, sample_folder};
    use ik_pty::protocol::{FromHelper, Line};

    fn fixture(name: &str) -> App {
        let root = sample_folder(name);
        let mut app = app_with(&root, false);
        app.config.agent_enabled = Some(true);
        app.open_codex();
        let mut tab = TermTab::new(71, app.terminal_size());
        tab.history = (0, 4);
        tab.blocks.push(Block {
            id: 8,
            prompt: 0,
            command: 0,
            output: Some(0),
            end: Some(3),
            text: "cargo check".into(),
            cwd: super::super::helper::os_bytes(root.as_os_str()),
            ..Block::default()
        });
        tab.selection = Some(Selection {
            anchor: Point { line: 0, col: 0 },
            head: Point { line: 2, col: 1 },
            unit: Unit::Char,
        });
        app.terminal.tabs.push(tab);
        app
    }

    #[test]
    fn codex_terminal_requires_every_selected_blocks_original_directory() {
        let mut app = fixture("codex-selection-origin");
        let root = app.editor.root().unwrap().to_owned();
        let other = sample_folder("codex-selection-other");
        let cwd = super::super::helper::os_bytes(other.as_os_str());
        app.terminal.tabs[0].blocks[0].end = Some(1);
        app.terminal.tabs[0].blocks.push(Block {
            id: 9,
            prompt: 1,
            command: 1,
            output: Some(1),
            end: Some(3),
            cwd,
            ..Block::default()
        });
        // The present working directory must not override either historical command's directory.
        app.terminal.tabs[0].cwd = super::super::helper::os_bytes(root.as_os_str());
        assert!(
            app.codex_context(&MenuTarget::Terminal(71, Some(8)))
                .is_none()
        );
        app.terminal.tabs[0].blocks[1].cwd = app.terminal.tabs[0].cwd.clone();
        assert!(
            app.codex_context(&MenuTarget::Terminal(71, Some(8)))
                .is_some()
        );
        app.terminal.tabs[0].blocks[0].cwd.clear();
        assert!(
            app.codex_context(&MenuTarget::Terminal(71, Some(8)))
                .is_none()
        );
    }

    #[test]
    fn codex_terminal_right_click_uses_selection_only_when_clicked_inside_it() {
        let mut app = fixture("codex-terminal-click-target");
        app.config.terminal_enabled = Some(true);
        app.terminal.primary.open = true;
        let tab = &mut app.terminal.tabs[0];
        tab.history = (0, 0);
        tab.rows.resize(24, Line::default());
        for (row, text) in [
            "selected command A",
            "output A",
            "clicked command B",
            "output B",
        ]
        .iter()
        .enumerate()
        {
            tab.rows[row].text = (*text).into();
        }
        tab.blocks[0].end = Some(2);
        let mut second = tab.blocks[0].clone();
        second.id = 9;
        second.prompt = 2;
        second.command = 2;
        second.output = Some(2);
        second.end = Some(4);
        second.text = "command B".into();
        tab.blocks.push(second);
        tab.selection = Some(Selection {
            anchor: Point { line: 0, col: 0 },
            head: Point { line: 0, col: 8 },
            unit: Unit::Char,
        });
        app.relayout();
        let grid = app.terminal_grid();
        let x = grid.x + app.metrics.terminal_cell * 0.5;
        let y = grid.y + app.fonts.terminal_line_height * 0.5;
        app.context_click(x, y);
        assert!(app.terminal.tabs[0].selection.is_some());
        app.run_menu_command(MenuCommand::Codex(Intent::Add));
        assert_eq!(app.agent.chat.context[0].1, "selected");
        app.agent.chat.context.clear();
        app.context_click(x, y + app.fonts.terminal_line_height * 2.0);
        assert!(app.terminal.tabs[0].selection.is_none());
        app.run_menu_command(MenuCommand::Codex(Intent::Add));
        let text = &app.agent.chat.context[0].1;
        assert!(text.contains("command B"));
        assert!(!text.contains("command A") && !text.contains("output A"));
    }

    #[test]
    fn codex_terminal_history_waits_for_all_chunks_and_rejects_stale_sources() {
        for change in 0..8 {
            let mut app = fixture(&format!("codex-history-{change}"));
            let context = app
                .codex_context(&MenuTarget::Terminal(71, Some(8)))
                .unwrap();
            assert!(
                context.terminal.is_some(),
                "uncached text remains an enabled context"
            );
            app.terminal.pending_codex = Some((Intent::Fix, context));
            app.terminal.requests.push((13, 71, Request::Codex));
            app.terminal_message(FromHelper::History {
                tab: 71,
                id: 13,
                start: 0,
                lines: vec![Line {
                    text: "first".into(),
                    ..Line::default()
                }],
                more: true,
            });
            assert!(app.agent.chat.context.is_empty());
            match change {
                1 => app.terminal.tabs[0].selection = None,
                2 => {
                    app.press_agent(crate::app::agent::Control::New);
                    app.run_menu_command(MenuCommand::AgentNewLocalChat);
                }
                3 => app.open_path(&sample_folder("codex-history-new-project")),
                4 => app.terminal.tabs.clear(),
                5 => app.terminal.tabs[0].context_epoch += 1,
                7 => {
                    let old = app.terminal.tabs.remove(0);
                    let mut focused = TermTab::new(72, old.size);
                    focused.split = Some(Box::new(super::super::TermSplit {
                        others: vec![old],
                        at: 0,
                    }));
                    app.terminal.tabs.push(focused);
                }
                _ => {}
            }
            let lines = if change == 6 {
                vec![]
            } else {
                vec![
                    Line {
                        text: "second".into(),
                        ..Line::default()
                    },
                    Line {
                        text: "third".into(),
                        ..Line::default()
                    },
                ]
            };
            app.terminal_message(FromHelper::History {
                tab: 71,
                id: 13,
                start: 1,
                lines,
                more: false,
            });
            if matches!(change, 0 | 7) {
                assert_eq!(app.agent.chat.context[0].1, "first\nsecond\nt");
                assert!(app.agent.chat.draft.text().contains(t!("agent-prompt-fix")));
            } else {
                assert!(app.agent.chat.context.is_empty(), "stale case {change}");
                assert!(app.agent.chat.draft.text().is_empty());
            }
            assert!(
                app.terminal.pending_codex.is_none(),
                "pending case {change}"
            );
            assert!(app.agent.chat.session.history.is_empty());
        }
    }

    #[test]
    fn codex_captures_an_inactive_split_pane() {
        let mut app = fixture("codex-inactive-pane");
        let source = app.terminal.tabs.remove(0);
        let mut foreground = TermTab::new(72, source.size);
        foreground.split = Some(Box::new(super::super::TermSplit {
            others: vec![source],
            at: 0,
        }));
        app.terminal.tabs.push(foreground);
        assert!(
            app.codex_context(&MenuTarget::Terminal(71, Some(8)))
                .is_some()
        );
    }

    #[test]
    fn codex_command_history_survives_pruning_away_from_the_viewport() {
        let mut app = fixture("codex-command-history-prune");
        let tab = &mut app.terminal.tabs[0];
        tab.selection = None;
        tab.history = (0, 500);
        tab.rows.resize(24, Line::default());
        tab.rows[0].text = "current screen".into();
        tab.blocks[0].end = Some(500);
        let context = app
            .codex_context(&MenuTarget::Terminal(71, Some(8)))
            .unwrap();
        app.terminal.pending_codex = Some((Intent::Add, context));
        app.terminal.requests.push((23, 71, Request::Codex));
        for chunk in 0..2 {
            app.terminal_message(FromHelper::History {
                tab: 71,
                id: 23,
                start: chunk * 100,
                lines: (0..100)
                    .map(|i| Line {
                        text: format!("output {}", chunk * 100 + i),
                        ..Line::default()
                    })
                    .collect(),
                more: chunk == 0,
            });
        }
        let text = &app.agent.chat.context[0].1;
        assert!(text.contains("output 0\n") && text.contains("output 199\n"));
        assert!(!text.contains("current screen"));
        assert!(app.terminal.pending_codex.is_none());
    }
}
