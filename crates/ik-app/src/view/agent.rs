//! 右侧 Codex 面板。输入框、按钮、卡片样式和配色与编辑器其他区域共用。

use super::*;
use crate::app::Focus;
use crate::app::agent::{
    CHAT_TAB_LABEL_END, CHAT_TAB_LABEL_START, ChatActivity, Control, LineCounts, Progress, Role,
    StepState, TextBlock, TextKey, effort_label,
};

mod activities;
mod approval;
mod attachments;
mod indicator;
mod markdown;
mod outline;
mod rows;
mod selectable;
mod sessions;
mod transcript;
mod usage;
mod user_input;
mod welcome;
use transcript::draw_transcript;

use crate::app::agent::cache::AgentMarkdown;

const CHANGE_INSET: f32 = 16.0;
const CHANGE_BOTTOM: f32 = 7.0;

pub(super) fn tip(app: &App, frame: &mut Frame<'_>, control: Control) -> Option<(Rect, String)> {
    let mut parts = || app.agent_parts_with(|font, text| frame.measure(font, text));
    let label = match control {
        Control::OutlinePin => {
            let (_, rect) = app
                .agent
                .chat
                .outline
                .hits
                .iter()
                .find(|(c, _)| *c == control)?;
            let label = if app.config.agent_outline_pinned == Some(true) {
                t!("preview-markdown-toc-unpin")
            } else {
                t!("preview-markdown-toc-pin")
            };
            return Some((*rect, label.into()));
        }
        Control::Maximize if app.agent.maximized => t!("agent-restore-panel"),
        Control::Maximize => t!("agent-maximize-panel"),
        Control::New => t!("agent-new"),
        Control::Close => t!("agent-close"),
        Control::Sessions if app.agent.sessions.open => t!("agent-session-back"),
        Control::Sessions => t!("agent-chat-history"),
        Control::ChatMore => t!("agent-chat-more-tabs"),
        Control::ChatTab(key) => {
            let rect = parts()?
                .controls
                .into_iter()
                .find(|(c, _)| *c == control)?
                .1;
            let mut title = app.agent_chat_title(key).into_owned();
            match app.agent_chat_activity(key) {
                ChatActivity::Idle => {}
                ChatActivity::Running => title.push_str(&format!("\n{}", t!("agent-chat-running"))),
                ChatActivity::Waiting => {
                    title.push_str(&format!("\n{}", t!("agent-chat-needs-input")))
                }
            }
            if let Some(path) = app.agent_worktree_path(key) {
                title.push('\n');
                title.push_str(&path.to_string_lossy());
            }
            return Some((rect, title));
        }
        Control::ChatClose(_) => t!("agent-chat-close-tab"),
        Control::SessionArchive(index) => return sessions::action_tip(app, index),
        Control::Quick => t!("agent-quick"),
        Control::Plan if app.agent.chat.session.plan_mode => t!("agent-plan-disable"),
        Control::Plan => t!("agent-plan-enable"),
        Control::HistoryImage(index) => {
            let image = app.agent.chat.history_images.get(index)?;
            let history = parts()?.history;
            let mut rect = app
                .agent
                .chat
                .transcript_controls
                .iter()
                .find(|(c, _)| *c == control)?
                .1;
            rect.y += history.y - app.agent.chat.max_scroll + app.agent.chat.from_end;
            return Some((
                rect.intersect(history),
                image.path.file_name()?.to_string_lossy().into_owned(),
            ));
        }
        Control::ActivityImage(key) => {
            let path = app.agent_activity_image(key)?;
            let history = parts()?.history;
            let mut rect = app
                .agent
                .chat
                .transcript_controls
                .iter()
                .find(|(c, _)| *c == control)?
                .1;
            rect.y += history.y - app.agent.chat.max_scroll + app.agent.chat.from_end;
            return Some((rect.intersect(history), path.to_string_lossy().into_owned()));
        }
        Control::Image(index) | Control::RemoveImage(index) => {
            let image = app.agent.chat.images.get(index)?;
            let parts = parts()?;
            let rect = parts.controls.iter().find(|(c, _)| *c == control)?.1;
            let name = image.path.file_name().unwrap_or_default().to_string_lossy();
            let label = if matches!(control, Control::RemoveImage(_)) {
                t!("agent-remove-image", file = name.as_ref())
            } else if let Some(Err(error)) = &image.preview {
                format!("{name}: {error}")
            } else {
                name.into_owned()
            };
            return Some((rect, label));
        }
        Control::Queued(_) => t!("agent-queue-steer"),
        Control::RemoveQueued(_) => t!("agent-queue-remove"),
        Control::Enqueue => t!("agent-queue-add"),
        Control::Send if app.agent.chat.session.progress() == Some(Progress::Stopping) => {
            t!("agent-stopping")
        }
        Control::Send if app.agent.chat.session.busy() => t!("agent-stop"),
        Control::Send => t!("agent-send"),
        Control::Voice => t!("agent-voice-unavailable"),
        Control::Usage => {
            if app.agent_usage_popup().is_some() {
                return None;
            }
            let (_, rect) = parts()?
                .controls
                .into_iter()
                .find(|(c, r)| *c == control && r.w > 0.0)?;
            return Some((
                rect,
                app.agent
                    .chat
                    .session
                    .context_usage
                    .and_then(|usage| usage.fraction())
                    .map_or_else(
                        || t!("agent-usage-title").to_owned(),
                        |fraction| {
                            t!(
                                "agent-usage-tooltip",
                                percent = usage::percent(fraction, false)
                            )
                        },
                    ),
            ));
        }
        Control::Model => {
            return parts()?
                .controls
                .into_iter()
                .find(|(c, _)| *c == control)
                .map(|(_, rect)| {
                    let preferences = &app.agent.chat.session.preferences;
                    let model = preferences.model_label();
                    let label = preferences.active_effort().map_or_else(
                        || model.to_owned(),
                        |effort| format!("{model} · {}", effort_label(effort)),
                    );
                    (rect, t!("agent-model-tooltip", model = label))
                });
        }
        Control::Permission => {
            return parts()?
                .controls
                .into_iter()
                .find(|(c, _)| *c == control)
                .map(|(_, rect)| {
                    (
                        rect,
                        t!(
                            "agent-permission-tooltip",
                            mode = app.agent.chat.session.preferences.permission.label()
                        ),
                    )
                });
        }
        Control::CopyBubble(_) | Control::RestoreDraft(_) => {
            let history = parts()?.history;
            let (_, mut rect) = *app
                .agent
                .chat
                .bubble_actions
                .iter()
                .find(|(c, _)| *c == control)?;
            rect.y += history.y - app.agent.chat.max_scroll + app.agent.chat.from_end;
            let label = match control {
                Control::CopyBubble(_) => t!("agent-copy-message"),
                _ => t!("agent-restore-draft"),
            };
            return (rect.y >= history.y
                && rect.bottom() <= history.bottom()
                && app.agent_control_enabled(control))
            .then(|| (rect, label.to_owned()));
        }
        Control::FileDiff(..) => {
            let history = parts()?.history;
            let (_, mut rect) = *app
                .agent
                .chat
                .transcript_controls
                .iter()
                .find(|(c, _)| *c == control)?;
            rect.y += history.y - app.agent.chat.max_scroll + app.agent.chat.from_end;
            let visible = rect.intersect(history);
            return (visible.h > 0.0).then(|| (visible, t!("agent-open-file-diff").to_owned()));
        }
        Control::Link(..) => {
            if !app.agent_control_enabled(control) {
                return None;
            }
            let history = parts()?.history;
            let (x, y) = app.mouse_position();
            let offset = history.y - app.agent.chat.max_scroll + app.agent.chat.from_end;
            let (_, mut rect) = *app
                .agent
                .chat
                .transcript_controls
                .iter()
                .find(|(c, rect)| {
                    *c == control && rect.contains(x, y - offset) && history.contains(x, y)
                })?;
            rect.y += offset;
            let url = app.agent.chat.transcript_links.get(&control)?;
            return Some((rect.intersect(history), url.to_string()));
        }
        Control::AnswerPage(key, page) => {
            let form = app
                .agent
                .chat
                .session
                .user_input()
                .filter(|form| form.key == key)?;
            let history = parts()?.history;
            let (_, mut rect) = *app
                .agent
                .chat
                .transcript_controls
                .iter()
                .find(|(c, _)| *c == control)?;
            rect.y += history.y - app.agent.chat.max_scroll + app.agent.chat.from_end;
            return (rect.y >= history.y
                && rect.bottom() <= history.bottom()
                && form.can_visit(page))
            .then(|| {
                (
                    rect,
                    if page < form.page {
                        t!("agent-answer-previous")
                    } else {
                        t!("agent-answer-next")
                    }
                    .to_owned(),
                )
            });
        }
        _ => return None,
    };
    let (_, rect) = parts()?
        .controls
        .into_iter()
        .find(|(c, r)| *c == control && r.w > 0.0)?;
    Some((rect, label.to_owned()))
}

pub(super) fn draw(app: &mut App, frame: &mut Frame<'_>) {
    app.agent.indicator_due = None;
    let Some(mut parts) = app.agent_parts() else {
        app.agent.welcome_motion = None;
        return;
    };
    app.advance_agent_images();
    let card = app.layout.agent;
    let p = std::sync::Arc::clone(&app.palette);
    let manager = app.agent_session_parts();
    let local = parts.input.w > 0.0;
    let focused = app.focus == Focus::Agent && app.agent.focus == Control::Input;
    let chooser_font = Font::ui(app.fonts.ui_small);
    let preferences = &app.agent.chat.session.preferences;
    let model = frame.measure(chooser_font, preferences.model_label()) + 12.0;
    let effort = preferences
        .active_effort()
        .map_or(0.0, |e| frame.measure(chooser_font, effort_label(e)) + 6.0);
    let usage = app
        .agent
        .chat
        .session
        .context_usage
        .and_then(|usage| usage.fraction());
    app.agent.chat.footer_widths = [
        (model + effort).ceil().clamp(36.0, 226.0),
        usage::entry_width(frame, chooser_font, usage),
    ];
    let wrapped = local.then(|| {
        let tokens = app.agent_draft_tokens();
        let mut draft = std::mem::take(&mut app.agent.chat.draft);
        let wrapped =
            wrap_area_field(app, frame, parts.input.w, &mut draft, focused).with_tokens(tokens);
        app.agent.chat.draft = draft;
        wrapped
    });
    app.agent.chat.input_lines = wrapped.as_ref().map_or(1, AreaWrap::lines);
    parts = app
        .agent_parts_with(|font, text| frame.measure(font, text))
        .expect("visible Codex panel");
    let progress = app.agent.chat.session.progress();
    frame.surface(card, p.sidebar_bg);
    let inner = card.inset(14.0, 0.0);
    let controls = app.layout.controls;
    let header_end = if controls.w > 0.0 {
        inner.right().min(controls.x - TAB_GAP)
    } else {
        inner.right()
    };
    let header = Rect::new(card.x, card.y, header_end - card.x, TOP_BAR);
    let logo = (header.x + header.h / 2.0, center(header).1);
    let logo_size = 13.0 * 1.05;
    if let Some(progress) = progress {
        indicator::draw(app, frame, progress, logo, header);
        if app.animations_on() {
            app.agent.indicator_due =
                Some(std::time::Instant::now() + std::time::Duration::from_millis(50));
        }
    } else {
        icons::gpt(frame, logo, logo_size, p.text, header);
    }
    ui_text(
        frame,
        app,
        logo.0 + logo_size / 2.0 + 6.0,
        header,
        "Codex",
        p.text,
        header,
    );
    let status_x = logo.0 + logo_size / 2.0 + 18.0 + frame.measure(Font::ui(app.fonts.ui), "Codex");
    let status_row = Rect::new(
        status_x,
        header.y,
        (header.right() - status_x - 8.0).max(0.0),
        header.h,
    );
    let status_label = ellipsize(
        frame,
        progress.map_or(t!("agent-ready"), Progress::label),
        chooser_font.size,
        status_row.w,
    );
    if progress.is_some() && app.animations_on() {
        indicator::label(
            app,
            frame,
            chooser_font,
            status_row,
            &status_label,
            p.text_muted,
            status_row,
        );
    } else {
        frame.text(
            chooser_font,
            (status_x, ui_baseline(app, status_row, chooser_font.size)),
            &status_label,
            p.text_muted,
            status_row,
        );
    }
    if manager.is_some() {
        let row = parts.chat_row;
        let title = ellipsize(frame, t!("agent-chat-history"), app.fonts.ui, row.w);
        ui_text(frame, app, row.x, row, &title, p.text, row);
    }
    frame.rect(
        Rect::new(inner.x, parts.chat_row.bottom(), inner.w, 1.0),
        p.border,
    );
    let status = parts.terminal_status;
    if status.h > 0.0 {
        icons::terminal(
            frame,
            (status.x + 12.0, center(status).1),
            p.text_muted,
            status,
        );
        let x = status.x + 24.0;
        let label = ellipsize(
            frame,
            t!("agent-waiting-for-terminal"),
            chooser_font.size,
            status.right() - x,
        );
        frame.text(
            chooser_font,
            (x, ui_baseline(app, status, chooser_font.size)),
            &label,
            p.text_muted,
            status,
        );
    }
    if let Some(wrapped) = wrapped {
        field_box(app, frame, parts.composer, p.sidebar_bg, focused, false);
        let area = parts.input;
        let mut draft = std::mem::take(&mut app.agent.chat.draft);
        let caret = draw_area_field(
            app,
            frame,
            area,
            &mut draft,
            wrapped,
            t!("agent-placeholder"),
            focused,
        );
        app.agent.chat.draft = draft;
        if focused {
            app.ime.cursor = caret;
        }
    }
    attachments::draw(app, frame, parts.images);
    if let Some(parts) = manager {
        app.agent.welcome_motion = None;
        sessions::draw(app, frame, &parts);
    } else {
        draw_transcript(
            app,
            frame,
            parts.history,
            app.agent.chat.session.transcript_progress(),
        );
        outline::draw(app, frame, &parts);
    }

    for (control, rect) in parts.controls.into_iter().filter(|(_, rect)| rect.w > 0.0) {
        if let Control::ChatTab(key) = control {
            let selected = app.agent.sessions.active_tab() == key;
            let enabled = app.agent_control_enabled(control);
            let hovered = matches!(app.pointer.hover, Hover::Agent(Control::ChatTab(k) | Control::ChatClose(k)) if k == key);
            draw_button(frame, &p, rect, card, hovered && enabled, false);
            let ink = if selected || hovered && enabled {
                p.text
            } else {
                p.text_muted
            };
            let title = app.agent_chat_title(key);
            let font = Font::ui(app.fonts.ui_small);
            let left = rect.x + CHAT_TAB_LABEL_START;
            let right = rect.right() - CHAT_TAB_LABEL_END;
            let label = truncate_end(frame, &title, font.size, right - left);
            frame.text(
                font,
                (left, ui_baseline(app, rect, font.size)),
                &label,
                ink,
                rect,
            );
            let status = match app.agent_chat_activity(key) {
                ChatActivity::Running => Some(p.accent),
                ChatActivity::Waiting => Some(p.warning),
                ChatActivity::Idle => None,
            };
            if let Some(color) = status {
                frame.rect_clipped(
                    Rect::new(rect.right() - 15.0, rect.y + (rect.h - 6.0) / 2.0, 6.0, 6.0),
                    3.0,
                    color,
                    rect,
                );
            }
            card_focus(app, frame, control, rect, card);
            continue;
        }
        if let Control::Queued(key) = control {
            let Some(entry) = app
                .agent
                .chat
                .session
                .queue
                .iter()
                .find(|entry| entry.key == key)
            else {
                continue;
            };
            let enabled = app.agent_control_enabled(control);
            draw_button(
                frame,
                &p,
                rect,
                card,
                enabled && app.pointer.hover == Hover::Agent(control),
                false,
            );
            let font = Font::ui(app.fonts.ui_small);
            let text = entry.text.replace(['\n', '\r'], " ");
            let label = ellipsize(frame, &text, font.size, (rect.w - 90.0).max(0.0));
            frame.text(
                font,
                (rect.x + 8.0, ui_baseline(app, rect, font.size)),
                &label,
                p.text_muted,
                rect,
            );
            let action = if app.agent.chat.session.queued_in_flight(key) {
                t!("agent-sending")
            } else {
                t!("agent-queue-steer")
            };
            frame.text(
                font,
                (rect.right() - 64.0, ui_baseline(app, rect, font.size)),
                action,
                if enabled { p.accent } else { p.text_muted },
                rect,
            );
            card_focus(app, frame, control, rect, card);
            continue;
        }
        let (label, icon, active, role) = match control {
            Control::Maximize => (
                Cow::Borrowed(""),
                Some(if app.agent.maximized {
                    icons::Icon::Shrink
                } else {
                    icons::Icon::Expand
                }),
                true,
                None,
            ),
            Control::New => (
                Cow::Borrowed(""),
                Some(icons::Icon::Plus),
                app.agent_control_enabled(control),
                None,
            ),
            Control::RemoveQueued(_) | Control::Close => {
                (Cow::Borrowed(""), Some(icons::Icon::Close), true, None)
            }
            Control::ChatMore => (Cow::Borrowed(""), Some(icons::Icon::More), true, None),
            Control::ChatClose(key) if app.agent_chat_activity(key) != ChatActivity::Idle => {
                continue;
            }
            Control::ChatClose(_) => (
                Cow::Borrowed(""),
                Some(icons::Icon::Close),
                app.agent_control_enabled(control),
                None,
            ),
            Control::Sessions => (
                Cow::Borrowed(""),
                Some(if app.agent.sessions.open {
                    icons::Icon::ArrowLeft
                } else {
                    icons::Icon::History
                }),
                true,
                None,
            ),
            Control::Quick => (
                Cow::Borrowed(""),
                Some(icons::Icon::Plus),
                app.agent_control_enabled(control),
                None,
            ),
            Control::Enqueue => (
                Cow::Borrowed(""),
                Some(icons::Icon::ArrowUp),
                app.agent_control_enabled(control),
                Some(ButtonRole::Primary),
            ),
            Control::Voice => (Cow::Borrowed(""), Some(icons::Icon::Mic), false, None),
            Control::Plan => (
                Cow::Borrowed(""),
                Some(icons::Icon::ListOrdered),
                app.agent_control_enabled(control),
                None,
            ),
            Control::Usage => (Cow::Borrowed(""), None, true, None),
            Control::Context => {
                let Some((name, _)) = &app.agent.chat.context else {
                    continue;
                };
                (
                    Cow::Owned(t!("agent-remove-selection", file = name.as_str())),
                    None,
                    !app.agent.chat.session.waiting(),
                    None,
                )
            }
            Control::Input => continue,
            Control::Send if progress.is_some() => (
                Cow::Borrowed(""),
                Some(icons::Icon::Stop),
                progress != Some(Progress::Stopping) && app.agent_control_enabled(control),
                Some(ButtonRole::Normal),
            ),
            Control::Send => (
                Cow::Borrowed(""),
                Some(icons::Icon::ArrowUp),
                local
                    && app.agent_control_enabled(control)
                    && (!app.agent.chat.draft.text().trim().is_empty()
                        || !app.agent.chat.images.is_empty()),
                Some(ButtonRole::Primary),
            ),
            Control::Model => (
                Cow::Borrowed(app.agent.chat.session.preferences.model_label()),
                None,
                app.agent_control_enabled(control),
                None,
            ),
            Control::Permission => (
                Cow::Borrowed(""),
                Some(icons::agent_permission(
                    app.agent.chat.session.preferences.permission,
                )),
                app.agent_control_enabled(control),
                None,
            ),
            Control::Queued(_)
            | Control::Divider
            | Control::HistoryImage(_)
            | Control::ActivityImage(_)
            | Control::Image(_)
            | Control::RemoveImage(_)
            | Control::Group(_)
            | Control::Activity(_)
            | Control::CopyCommand(_)
            | Control::SubagentOpen(..)
            | Control::SubagentAction(..)
            | Control::SubagentParent
            | Control::SubagentRefresh
            | Control::Allow(_)
            | Control::Deny(_)
            | Control::Approval(_)
            | Control::Summary(_)
            | Control::Changes(_)
            | Control::FilePreview(..)
            | Control::FileDiff(..)
            | Control::Link(..)
            | Control::Transcript
            | Control::Outline
            | Control::OutlineEntry(_)
            | Control::OutlinePin
            | Control::Bubble(_)
            | Control::CopyBubble(_)
            | Control::RestoreDraft(_)
            | Control::AnswerChoice(..)
            | Control::AnswerText(..)
            | Control::AnswerPage(..)
            | Control::ContinueAnswers(..)
            | Control::SubmitAnswers(_)
            | Control::SessionTab(_)
            | Control::ChatTab(_)
            | Control::SessionOpen(_)
            | Control::SessionArchive(_)
            | Control::SessionMore => continue,
        };
        let focused = app.agent_focus_visible(control);
        let hovered = app.pointer.hover == Hover::Agent(control);
        let chooser = control == Control::Model;
        let label_size = if chooser {
            app.fonts.ui_small
        } else {
            app.fonts.ui
        };
        let font = Font::ui(label_size);
        let label_room = rect.w - 12.0;
        let effort = (control == Control::Model)
            .then(|| {
                app.agent
                    .chat
                    .session
                    .preferences
                    .active_effort()
                    .map(effort_label)
            })
            .flatten()
            .map(|label| (label, frame.measure(font, label) + 6.0))
            .filter(|(_, width)| label_room >= frame.measure(font, &label) + width);
        let text = ellipsize(
            frame,
            &label,
            label_size,
            label_room - effort.map_or(0.0, |(_, w)| w),
        );
        if control == Control::Usage {
            usage::draw_entry(app, frame, card, rect, hovered, focused);
        } else if let Some(role) = role {
            draw_action_button(app, frame, rect, &text, role, active, hovered);
            if let Some(icon) = icon {
                let color = if !active {
                    p.text_dim
                } else if role == ButtonRole::Primary {
                    p.text_on_accent
                } else {
                    p.text
                };
                icons::stroke(frame, icon, center(rect), color, rect);
            }
        } else {
            let chip = control == Control::Context;
            let selected = control == Control::Plan && app.agent.chat.session.plan_mode;
            draw_button(frame, &p, rect, card, active && hovered, chip || selected);
            let x = if chip || chooser {
                rect.x + 8.0
            } else {
                rect.x + (rect.w - frame.measure(Font::ui(app.fonts.ui), &text)) / 2.0
            };
            let color = if active && selected {
                p.accent
            } else if active && (hovered || focused || chip) {
                p.text
            } else if active {
                p.text_muted
            } else {
                p.text_dim
            };
            if chooser {
                frame.text(
                    font,
                    (x, ui_baseline(app, rect, label_size)),
                    &text,
                    color,
                    rect,
                );
                if let Some((effort, _)) = effort {
                    let effort_x = x + frame.measure(font, &text) + 6.0;
                    frame.text(
                        font,
                        (effort_x, ui_baseline(app, rect, label_size)),
                        effort,
                        if active { p.text_muted } else { p.text_dim },
                        rect,
                    );
                }
            } else if let Some(icon) = icon {
                icons::stroke(frame, icon, center(rect), color, rect);
            } else {
                ui_text(frame, app, x, rect, &text, color, rect);
            }
        }
        card_focus(app, frame, control, rect, card);
    }
    round_island(app, frame, card);
    let divider = app.agent_divider();
    if divider.w > 0.0 {
        let hot = app.agent_divider_hot();
        let h = if hot { divider.h - 16.0 } else { 24.0 };
        frame.rect(
            Rect::new(divider.x + 2.0, divider.y + (divider.h - h) / 2.0, 2.0, h),
            if hot { p.accent } else { p.border },
        );
    }
    if let Some(card) = app.agent_usage_popup() {
        usage::draw(app, frame, card);
    }
}

fn draw_marker(
    app: &App,
    frame: &mut Frame<'_>,
    marker: activities::Marker<'_>,
    at: (f32, f32),
    color: Color,
    clip: Rect,
) {
    let p = &*app.palette;
    match marker {
        activities::Marker::Progress(progress) => indicator::draw(app, frame, progress, at, clip),
        activities::Marker::Step(StepState::Completed) => {
            icons::done(frame, at, p.text_muted, clip)
        }
        activities::Marker::Step(state) => {
            let fraction = if state == StepState::InProgress {
                0.5
            } else {
                0.0
            };
            icons::progress_ring(frame, at, fraction, p.accent, p.text_dim, clip);
        }
        activities::Marker::File(name) => {
            let (glyph, color) = p.file_icon(name);
            // The file glyph takes the top-left of its 12 × 15 slot.
            icons::file(frame, (at.0 - 6.0, at.1 - 7.5), glyph, color, clip);
        }
        activities::Marker::Terminal => icons::terminal(frame, at, color, clip),
        activities::Marker::Image => icons::stroke(frame, icons::Icon::Image, at, color, clip),
    }
}

fn stat_labels(counts: LineCounts) -> [String; 2] {
    [format!("+{}", counts.added), format!("−{}", counts.removed)]
}

fn stat_width(frame: &mut Frame<'_>, font: Font, counts: LineCounts) -> f32 {
    stat_labels(counts)
        .iter()
        .map(|s| frame.measure(font, s) + 4.0)
        .sum()
}

fn changes_card(item: &activities::Row<'_>) -> bool {
    item.card.is_some() && !matches!(item.marker, Some(activities::Marker::Step(_)))
}

fn activity_inset(item: &activities::Row<'_>) -> f32 {
    if changes_card(item) {
        CHANGE_INSET
    } else {
        10.0
    }
}

fn draw_activity_tail(
    app: &App,
    frame: &mut Frame<'_>,
    item: &activities::Row<'_>,
    row: Rect,
    clip: Rect,
    review_width: f32,
) -> f32 {
    let p = &*app.palette;
    let inset = activity_inset(item);
    let mut x = row.right() - inset;
    if item.review {
        x -= review_width;
        let button = Rect::new(x, center(row).1 - 13.0, review_width, 26.0);
        if button.y >= clip.y && button.bottom() <= clip.bottom() {
            draw_action_button(
                app,
                frame,
                button,
                t!("agent-review"),
                ButtonRole::Normal,
                false,
                false,
            );
        }
        if item.disclosure == Some(true) {
            frame.rect_clipped(
                Rect::new(row.x + inset, row.bottom() - 1.0, row.w - 2.0 * inset, 1.0),
                0.0,
                p.border,
                clip,
            );
        }
        x -= 8.0;
    }
    if let Some(counts) = item.counts {
        let size = app.fonts.ui_small;
        let font = Font::ui(size);
        let baseline = ui_baseline(app, row, size);
        let [added, removed] = stat_labels(counts);
        for (text, color) in [(removed, p.git_deleted), (added, p.git_added)] {
            x -= frame.measure(font, &text);
            frame.text(font, (x, baseline), &text, color, clip);
            x -= 4.0;
        }
    }
    x
}

fn transcript_line(
    block: Rect,
    (pad_x, pad_y, pad_right, line_h): (f32, f32, f32, f32),
    i: usize,
) -> Rect {
    Rect::new(
        block.x + pad_x,
        block.y + pad_y + i as f32 * line_h,
        block.w - pad_x - pad_right,
        line_h,
    )
}

fn bubble_actions(
    area: Rect,
    block: Rect,
    key: u64,
    user: bool,
    actions: &mut Vec<(Control, Rect)>,
) -> Rect {
    let controls = [Control::CopyBubble(key), Control::RestoreDraft(key)];
    let count = if user { 2 } else { 1 };
    let gap = (count - 1) as f32 * 2.0;
    let width = ((area.w - gap) / count as f32).clamp(0.0, 22.0);
    let span = width * count as f32 + gap;
    let mut x = if user { block.right() - span } else { block.x };
    let row = Rect::new(x, block.bottom() + 2.0, span, 22.0);
    for control in controls.into_iter().take(count) {
        actions.push((control, Rect::new(x, row.y, width, row.h)));
        x += width + 2.0;
    }
    row
}

fn draw_bubble_actions(app: &App, frame: &mut Frame<'_>, area: Rect, offset: f32) {
    let p = &*app.palette;
    for &(control, mut rect) in &app.agent.chat.bubble_actions {
        if !app
            .agent
            .bubble_revealed(control.bubble_key().unwrap(), app.focus, app.pointer.hover)
            || !app.agent_control_enabled(control)
        {
            continue;
        }
        rect.y += offset;
        if rect.y < area.y || rect.bottom() > area.bottom() {
            continue;
        }
        let active = app.pointer.hover == Hover::Agent(control)
            || (app.focus == Focus::AgentPanel && app.agent.focus == control);
        let color = if active { p.text } else { p.text_muted };
        let center = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        let clip = area.intersect(rect);
        match control {
            Control::CopyBubble(_) => icons::copy(frame, center, color, clip),
            Control::RestoreDraft(_) => {
                icons::stroke(frame, icons::Icon::Edit, center, color, clip)
            }
            _ => {}
        }
        card_focus(app, frame, control, rect, area);
    }
}

fn card_surface(
    frame: &mut Frame<'_>,
    bounds: Rect,
    clip: Rect,
    fill: Color,
    accent: Option<Color>,
) {
    frame.rect_clipped(bounds, RADIUS_ROW, fill, clip);
    if let Some(accent) = accent {
        frame.rect_clipped(
            Rect::new(bounds.x, bounds.y + 8.0, 2.0, bounds.h - 16.0),
            1.0,
            accent,
            clip,
        );
    }
}

fn card_focus(app: &App, frame: &mut Frame<'_>, control: Control, rect: Rect, clip: Rect) {
    if app.agent_focus_visible(control) && rect.w > 2.0 && rect.h > 2.0 {
        focus_outline(
            frame,
            rect.inset(1.0, 1.0),
            RADIUS_ROW,
            app.palette.accent,
            clip,
        );
    }
}
