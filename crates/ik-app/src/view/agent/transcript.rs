//! 会话记录的绘制。
use super::*;

pub(super) fn draw_transcript(
    app: &mut App,
    frame: &mut Frame<'_>,
    area: Rect,
    progress: Option<Progress>,
) {
    let body_width = area.w;
    let environment = AgentMarkdown::prepare(app, body_width, frame.scale());
    let mut row_cache = std::mem::take(&mut app.agent.chat.rows);
    row_cache.prepare(environment);
    let mut transcript = activities::transcript(
        &app.agent.chat.session.history,
        &app.agent.chat.message_images,
        &app.agent.chat.expanded,
        (app.focus == Focus::AgentPanel).then_some(app.agent.focus),
        app.agent.chat.session.active_turn(),
    );
    if app.agent.chat.subagent_parent.is_some() {
        transcript.insert(
            0,
            activities::Row {
                compact: true,
                control: Some(Control::SubagentParent),
                ..activities::Row::text(Role::Activity, t!("agent-subagent-parent"))
            },
        );
        transcript.insert(
            1,
            activities::Row {
                compact: true,
                control: Some(Control::SubagentRefresh),
                ..activities::Row::text(Role::Activity, t!("agent-subagent-refresh"))
            },
        );
    }
    let approval = app
        .agent
        .chat
        .session
        .approval()
        .map(|a| activities::approval_row(a, &app.agent.chat.expanded));
    let local_only = app.agent_root().is_none().then(|| activities::Row {
        key: Some(TextKey::Status(false)),
        ..activities::Row::text(Role::Activity, t!("agent-local-only"))
    });
    transcript.extend(approval);
    transcript.extend(local_only);
    transcript.extend(progress.map(|progress| activities::Row {
        compact: true,
        key: Some(TextKey::Status(true)),
        marker: Some(activities::Marker::Progress(progress)),
        ..activities::Row::text(Role::Activity, progress.label())
    }));
    let show_welcome = transcript.is_empty()
        && !app.agent.chat.session.loading_history()
        && app.agent_chat_activity(app.agent.sessions.active_tab()) == ChatActivity::Idle;
    let p = &*app.palette;
    let cache = &mut app.agent.chat.markdown;
    let mut height = 14.0;
    let mut text_blocks = Vec::new();
    let mut bubbles = Vec::new();
    let mut actions = Vec::new();
    let mut link_controls = Vec::new();
    let mut links = std::collections::HashMap::new();
    let mut outline_entries = Vec::new();
    let blocks = transcript
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let role = item.role;
            let body = item.body.as_ref();
            let compact = item.compact;
            let approval = item.approval.map(|(request, expanded)| {
                approval::Card::layout(
                    frame,
                    request,
                    expanded,
                    Rect::new(area.x, height, body_width, area.h),
                    app.fonts.ui,
                    app.fonts.ui_small,
                    p,
                )
            });
            let answers = (!item.answers.is_empty()).then(|| {
                user_input::Record::layout(
                    frame,
                    item.answers,
                    Rect::new(area.x, height, body_width, area.h),
                    app.fonts.ui,
                    app.fonts.ui_small,
                    p,
                )
            });
            let change_card = changes_card(item);
            let (line_h, pad_x, pad_y, gap) = match role {
                _ if compact => (
                    20.0,
                    if change_card {
                        if item.marker.is_some() || item.disclosure.is_some() {
                            CHANGE_INSET + 18.0
                        } else {
                            CHANGE_INSET
                        }
                    } else if item.marker.is_some() && item.disclosure.is_some() {
                        40.0
                    } else if item.marker.is_some() || item.disclosure.is_some() {
                        22.0
                    } else if item.control.is_some() || item.card.is_some() {
                        10.0
                    } else {
                        0.0
                    },
                    if item.review { 10.0 } else { 5.0 },
                    4.0,
                ),
                Role::User => (22.0, 12.0, 8.0, 6.0),
                Role::Codex | Role::Answered => (22.0, 0.0, 0.0, 8.0),
                Role::Command if item.preview => (17.0, 10.0, 5.0, 6.0),
                Role::Command => (18.0, 10.0, 7.0, 12.0),
                Role::Timing { .. } => (20.0, 0.0, 5.0, 4.0),
                Role::Activity | Role::Error => (18.0, 0.0, 3.0, 8.0),
            };
            let pad_right = if compact { activity_inset(item) } else { pad_x };
            let (font, color, fill) = match role {
                Role::Command if compact => (Font::mono(app.fonts.ui_small), p.text_muted, None),
                _ if compact => (
                    Font::ui(app.fonts.ui_small),
                    if matches!(role, Role::Error) {
                        p.warning
                    } else if matches!(
                        item.marker,
                        Some(activities::Marker::Step(StepState::InProgress))
                    ) {
                        p.text
                    } else {
                        p.text_muted
                    },
                    None,
                ),
                Role::User => (Font::ui(app.fonts.ui), p.text, Some(p.group_bg)),
                Role::Codex | Role::Answered => (Font::ui(app.fonts.ui), p.text, None),
                Role::Command => (
                    Font::mono(app.fonts.ui_small),
                    p.text_muted,
                    Some(
                        if item.preview && app.pointer.hover != Hover::Agent(item.control.unwrap())
                        {
                            if change_card {
                                p.sidebar_bg
                            } else {
                                p.group_bg
                            }
                        } else {
                            p.hover
                        },
                    ),
                ),
                Role::Activity | Role::Timing { .. } => {
                    (Font::ui(app.fonts.ui_small), p.text_muted, None)
                }
                Role::Error => (Font::ui(app.fonts.ui), p.warning, None),
            };
            let user = matches!(role, Role::User);
            let preview_inset = if item.preview { CHANGE_INSET } else { 0.0 };
            let nesting_inset = if item.nested { 18.0 } else { 0.0 };
            let max_w = if user {
                body_width * 0.88
            } else {
                (body_width - 2.0 * preview_inset - nesting_inset).max(0.0)
            };
            let markdown = matches!(role, Role::Codex)
                .then(|| cache.layout(frame, body, max_w, app.fonts.ui, p))
                .filter(|layout| layout.height > 0.0);
            let review_width = if item.review {
                frame.measure(Font::ui(app.fonts.ui), t!("agent-review")) + 20.0
            } else {
                0.0
            };
            let tail = review_width
                + item
                    .counts
                    .map_or(0.0, |counts| stat_width(frame, font, counts))
                + if item.review { 8.0 } else { 0.0 }
                + if item.counts.is_some() || item.review {
                    4.0
                } else {
                    0.0
                };
            let room = (max_w - pad_x - pad_right - tail).max(0.0);
            let wrap_compact =
                item.review || matches!(item.marker, Some(activities::Marker::Step(_)));
            let signature = ik_typeset::memo_key(|h| {
                use std::hash::Hash;
                body.hash(h);
                item.breakdown.hash(h);
                for value in [room, max_w, font.size, pad_x, pad_y, pad_right, line_h] {
                    value.to_bits().hash(h);
                }
                (
                    user,
                    compact,
                    wrap_compact,
                    item.preview,
                    matches!(role, Role::Command),
                    markdown.is_some(),
                    approval.is_some(),
                    answers.is_some(),
                    item.images.len(),
                    matches!(item.control, Some(Control::CopyCommand(_))),
                )
                    .hash(h);
            });
            let plain = row_cache.layout(item.key, signature, || {
                let lines: Vec<Cow<'_, str>> = if body.is_empty() && !item.images.is_empty() {
                    Vec::new()
                } else if wrap_compact {
                    crate::layout::wrap_text(body, room, |s| frame.measure(font, s))
                        .into_iter()
                        .map(Cow::Borrowed)
                        .collect()
                } else if item.preview || (compact && matches!(role, Role::Command)) {
                    body.lines()
                        .map(|line| fit_with(frame, line, font.size, Font::mono, room, false))
                        .collect()
                } else if compact {
                    let mut lines = vec![truncate_end(frame, body, app.fonts.ui_small, room)];
                    if let Some(breakdown) = &item.breakdown {
                        lines.extend(
                            crate::layout::wrap_text(breakdown, room, |s| frame.measure(font, s))
                                .into_iter()
                                .map(Cow::Borrowed),
                        );
                    }
                    lines
                } else if markdown.is_some() || approval.is_some() || answers.is_some() {
                    Vec::new()
                } else {
                    body.split('\n')
                        .flat_map(|line| {
                            crate::layout::wrap_text(line, max_w - 2.0 * pad_x, |text| {
                                frame.measure(font, text)
                            })
                        })
                        .map(Cow::Borrowed)
                        .collect()
                };
                let width = if user {
                    let longest = lines
                        .iter()
                        .map(|line| frame.measure(font, line.as_ref()))
                        .fold(0.0, f32::max);
                    let images_width = (item.images.len() as f32 * 120.0 - 8.0).max(0.0);
                    (longest.max(images_width) + 2.0 * pad_x).ceil().min(max_w)
                } else if matches!(item.control, Some(Control::CopyCommand(_))) {
                    (frame.measure(font, body) + 20.0).ceil().min(max_w)
                } else {
                    max_w
                };
                let lines: std::rc::Rc<[String]> = lines.into_iter().map(Cow::into_owned).collect();
                let selection = item
                    .key
                    .filter(|_| markdown.is_none() && approval.is_none() && answers.is_none())
                    .map(|key| {
                        selectable::block(
                            frame,
                            key,
                            ((!compact && !item.preview) || wrap_compact).then_some(body),
                            lines.iter().enumerate().map(|(i, text)| {
                                (
                                    text.as_str(),
                                    transcript_line(
                                        Rect::new(0.0, 0.0, width, 0.0),
                                        (pad_x, pad_y, pad_right, line_h),
                                        i,
                                    ),
                                    font,
                                )
                            }),
                        )
                    });
                rows::Plain {
                    lines,
                    width,
                    selection,
                }
            });
            let lines = std::rc::Rc::clone(&plain.lines);
            let width = plain.width;
            let x = if user {
                area.x + body_width - width
            } else {
                area.x + preview_inset + nesting_inset
            };
            let text_h = markdown
                .as_ref()
                .map_or(lines.len() as f32 * line_h, |m| m.height);
            let image_top = text_h
                + if text_h > 0.0 && !item.images.is_empty() {
                    8.0
                } else {
                    0.0
                };
            let image_tiles = attachments::bubble_tiles(
                Rect::new(
                    x + pad_x,
                    height + pad_y + image_top,
                    (width - 2.0 * pad_x).max(1.0),
                    0.0,
                ),
                item.images.len(),
            );
            let content_h = image_tiles
                .last()
                .map_or(text_h, |tile| tile.bottom() - height - pad_y);
            // 绘制和命中共享排版后的坐标（包括 Markdown 实际高度）。
            let tiles: Vec<_> = item
                .images
                .iter()
                .zip(image_tiles)
                .filter_map(|(path, tile)| {
                    let index = app
                        .agent
                        .chat
                        .history_images
                        .iter()
                        .position(|image| &image.path == path)?;
                    link_controls.push((Control::HistoryImage(index), tile));
                    Some((index, tile))
                })
                .collect();
            let block = Rect::new(
                x,
                height,
                width,
                approval
                    .as_ref()
                    .map(|a| a.height)
                    .or_else(|| answers.as_ref().map(|a| a.height))
                    .unwrap_or(content_h + 2.0 * pad_y),
            );
            let mut bottom = block.bottom();
            if let Some(key) = item.bubble {
                if user {
                    outline_entries.push(crate::app::agent::outline::Entry {
                        key: (key, 0),
                        title: outline::prompt_title(body),
                        depth: 0,
                        top: block.y,
                    });
                } else if let Some(markdown) = &markdown {
                    outline_entries.extend(markdown.headings.iter().enumerate().map(
                        |(index, (level, title, top))| crate::app::agent::outline::Entry {
                            key: (key, index + 1),
                            title: title.clone(),
                            depth: (*level).min(3),
                            top: block.y + top,
                        },
                    ));
                }
            }
            if let Some(key) = item.bubble {
                let strip = bubble_actions(area, block, key, user, &mut actions);
                bottom = strip.bottom();
                // Anchor the action strip to the bubble, including the short gap between them.
                let x = block.x.min(strip.x);
                bubbles.push((
                    key,
                    Rect::new(x, block.y, block.right() - x, bottom - block.y),
                ));
                if let Some(markdown) = &markdown {
                    for (i, link) in markdown.links.iter().enumerate() {
                        let control = Control::Link(key, i);
                        links.insert(control, link.url.clone());
                        link_controls.extend(link.rects.iter().map(|rect| {
                            (
                                control,
                                Rect::new(block.x + rect.x, block.y + rect.y, rect.w, rect.h),
                            )
                        }));
                    }
                }
            }
            if let Some(key) = item.key {
                let selection = if let Some(answers) = &answers {
                    answers.text_block(frame, key)
                } else if let Some(markdown) = &markdown {
                    TextBlock {
                        key,
                        origin: (block.x, block.y),
                        text: markdown.text.clone(),
                        hits: markdown.hits.clone(),
                    }
                } else {
                    let mut selection = plain.selection.clone().expect("keyed row selection");
                    selection.origin = (block.x, block.y);
                    selection
                };
                if !selection.hits.is_empty() {
                    text_blocks.push(selection);
                }
            }
            if let Some(card) = &approval {
                text_blocks.push(card.text_block(frame));
            }
            height = bottom
                + if let Some(card) = &approval {
                    if card.buttons.is_some() && area.h < 48.0 {
                        2.0
                    } else {
                        10.0
                    }
                } else if item.card.is_some()
                    && transcript
                        .get(index + 1)
                        .is_some_and(|next| next.card == item.card)
                {
                    0.0
                } else {
                    gap + if change_card { CHANGE_BOTTOM } else { 0.0 }
                };
            (
                block,
                (pad_x, pad_y, pad_right, line_h),
                role,
                font,
                color,
                fill,
                lines,
                markdown,
                tiles,
                answers,
                review_width,
                approval,
                item,
            )
        })
        .collect::<Vec<_>>();
    row_cache.finish();
    app.agent.chat.rows = row_cache;

    let mut controls: Vec<(Control, Rect)> = blocks
        .iter()
        .flat_map(|(block, .., review_width, approval, item)| {
            let hit = item.control.map(|c| {
                let mut hit = *block;
                if approval.is_some() {
                    hit.h = hit.h.min(49.0);
                }
                if item.review {
                    hit.w -= review_width + CHANGE_INSET + 8.0;
                }
                (c, hit)
            });
            hit.into_iter().chain(
                approval
                    .as_ref()
                    .and_then(|a| a.buttons)
                    .into_iter()
                    .flatten(),
            )
        })
        .collect();
    controls.extend(link_controls);
    let question = app.agent.chat.session.user_input().map(|form| {
        let mut card =
            user_input::Card::layout(app, frame, form, Rect::new(area.x, height, area.w, area.h));
        card.shift((area.h - card.bounds.bottom()).max(0.0));
        height = card.bounds.bottom();
        controls.extend(card.controls());
        text_blocks.push(card.text_block(frame));
        card
    });
    app.agent.chat.transcript_text.layout(text_blocks);
    app.agent.chat.bubbles = bubbles;
    app.agent.chat.bubble_actions = actions;
    app.agent.chat.outline.entries = outline_entries;
    // 滚离底部后保持文档顶部坐标，不能用旧的距底距离跟随流式增量。
    let top = app.agent.chat.max_scroll - app.agent.chat.from_end;
    app.agent.chat.max_scroll = (height - area.h).max(0.0);
    if app.agent.chat.from_end > 0.0 {
        app.agent.chat.from_end = (app.agent.chat.max_scroll - top).max(0.0);
    }
    let reveal_approval = std::mem::take(&mut app.agent.chat.reveal_approval)
        .then(|| {
            blocks
                .iter()
                .find(|(.., card, _)| card.as_ref().is_some_and(|card| card.buttons.is_some()))
                .map(|(block, ..)| *block)
        })
        .flatten();
    let reveal_question = std::mem::take(&mut app.agent.chat.reveal_user_input)
        .then(|| question.as_ref().map(|form| form.bounds))
        .flatten();
    if let Some(block) = reveal_question {
        app.agent.chat.transcript_anchor = None;
        let top = (block.bottom() - area.h).clamp(0.0, block.y);
        app.agent.chat.from_end = (app.agent.chat.max_scroll - top).max(0.0);
    } else if let Some(block) = reveal_approval {
        app.agent.chat.transcript_anchor = None;
        app.agent.chat.from_end = if block.h > area.h {
            (app.agent.chat.max_scroll - block.y).max(0.0)
        } else {
            0.0
        };
    }
    if let Some((key, old_y)) = app.agent.chat.history_anchor.take()
        && let Some(y) = app.agent.chat.transcript_text.top(key)
    {
        app.agent.chat.from_end = (app.agent.chat.max_scroll + old_y - y).max(0.0);
    }
    if let Some((control, old_y)) = app.agent.chat.transcript_anchor.take()
        && let Some((_, row)) = controls.iter().find(|(c, _)| *c == control)
    {
        app.agent.chat.from_end = (app.agent.chat.max_scroll + old_y - row.y).max(0.0);
    }
    if let Some(top) = app
        .agent
        .chat
        .outline
        .jump_target(app.agent.chat.max_scroll)
    {
        app.agent.chat.from_end = app.agent.chat.max_scroll - top;
        app.agent.chat.transcript_anchor = None;
    }
    app.agent.chat.from_end = app.agent.chat.from_end.min(app.agent.chat.max_scroll);
    let scroll = app.agent.chat.max_scroll - app.agent.chat.from_end;
    let offset = area.y - scroll;
    for card in blocks.chunk_by(|(.., a), (.., b)| a.card.is_some() && a.card == b.card) {
        let Some((first, .., item)) = card.first().filter(|(.., item)| item.card.is_some()) else {
            continue;
        };
        let mut bounds = *first;
        bounds.h = card.last().unwrap().0.bottom() - bounds.y;
        if item.review {
            bounds.h += CHANGE_BOTTOM;
        }
        bounds.y += offset;
        if bounds.bottom() > area.y && bounds.y < area.bottom() {
            card_surface(frame, bounds, area, p.group_bg, None);
        }
    }
    let start = blocks.partition_point(|(block, ..)| block.bottom() <= scroll);
    for (
        mut block,
        (pad_x, pad_y, pad_right, line_h),
        role,
        font,
        mut color,
        fill,
        lines,
        markdown,
        tiles,
        answers,
        review_width,
        approval,
        item,
    ) in blocks.into_iter().skip(start)
    {
        block.y += offset;
        if block.y >= area.bottom() {
            break;
        }
        if let Some(fill) = fill {
            frame.rect_clipped(block, RADIUS_ROW, fill, area);
        }
        let clip = area.intersect(block);
        for (index, mut tile) in tiles {
            tile.y += offset;
            if tile.bottom() > clip.y && tile.y < clip.bottom() {
                attachments::thumbnail(
                    app,
                    frame,
                    &app.agent.chat.history_images[index],
                    tile,
                    clip,
                    app.agent_focus_visible(Control::HistoryImage(index)),
                );
            }
        }
        if let Some(approval) = approval {
            approval.draw(app, frame, block, clip, offset);
            continue;
        }
        if let Some(answers) = answers {
            answers.draw(
                app,
                frame,
                item.key.expect("answers belong to a message"),
                block,
                clip,
                offset,
            );
            continue;
        }
        if let Some(control) = item.control {
            let focused = app.agent_focus_visible(control);
            let hovered = app.pointer.hover == Hover::Agent(control);
            if matches!(control, Control::CopyCommand(_)) {
                frame.rect_clipped(block, RADIUS_ROW, p.hover, area);
            }
            if (hovered || focused) && !matches!(role, Role::Error) {
                color = p.text;
            }
            if let Some(expanded) = item.disclosure {
                icons::chevron(
                    frame,
                    (
                        block.x
                            + if changes_card(item) {
                                CHANGE_INSET + 6.0
                            } else {
                                10.0
                            },
                        block.y + pad_y + line_h / 2.0,
                    ),
                    6.5,
                    if expanded {
                        icons::Direction::Down
                    } else {
                        icons::Direction::Right
                    },
                    color,
                    clip,
                );
            }
        }
        if let Some(marker) = item.marker {
            draw_marker(
                app,
                frame,
                marker,
                (block.x + pad_x - 12.0, block.y + pad_y + line_h / 2.0),
                color,
                clip,
            );
        }
        let tail_x = draw_activity_tail(app, frame, item, block, clip, review_width);
        if let Some(markdown) = markdown {
            let selection = item
                .key
                .and_then(|key| app.agent.chat.transcript_text.range(key));
            preview::markdown::draw_plain(
                frame,
                p,
                &markdown.items,
                (block.x, block.y),
                clip,
                selection,
            );
            continue;
        }
        if let Some(key) = item.key {
            selectable::highlight(app, frame, key, offset, clip);
        }
        for (i, text) in lines.iter().enumerate() {
            let color = if i > 0 && item.breakdown.is_some() {
                p.text_muted
            } else {
                color
            };
            let row = transcript_line(block, (pad_x, pad_y, pad_right, line_h), i);
            if row.y >= clip.bottom() {
                break;
            }
            if row.bottom() <= clip.y {
                continue;
            }
            let size = font.size;
            if matches!(item.marker, Some(activities::Marker::Progress(_))) && app.animations_on() {
                // 只在动态行可见时唤醒。滚动、流式更新已有重绘时不额外安排一帧。
                app.agent.indicator_due =
                    Some(std::time::Instant::now() + std::time::Duration::from_millis(50));
                indicator::label(app, frame, font, row, text, color, clip);
            } else if matches!(role, Role::Command) {
                let color = if item.preview {
                    match text.as_bytes().first() {
                        Some(b'+') => p.git_added,
                        Some(b'-') => p.git_deleted,
                        _ => p.text_dim,
                    }
                } else {
                    color
                };
                mono_label(frame, app, size, (row.x, row), text.as_ref(), color, clip);
            } else {
                let label_clip = if item.counts.is_some() || item.review {
                    clip.intersect(Rect::new(
                        clip.x,
                        clip.y,
                        (tail_x - clip.x - 4.0).max(0.0),
                        clip.h,
                    ))
                } else {
                    clip
                };
                frame.text(
                    font,
                    (row.x, ui_baseline(app, row, size)),
                    text.as_ref(),
                    color,
                    label_clip,
                );
                if i == 0
                    && let Some(directory) = item.directory
                {
                    let x = row.x + frame.measure(font, text) + 8.0;
                    let end = (tail_x - 8.0).min(row.right());
                    if end - x >= 20.0 {
                        let dir = ellipsize(frame, directory, size, end - x);
                        frame.text(
                            font,
                            (x, ui_baseline(app, row, size)),
                            &dir,
                            p.text_dim,
                            label_clip,
                        );
                    }
                }
            }
        }
    }
    for &(control, mut rect) in controls.iter().filter(|(control, _)| {
        app.agent_focus_visible(*control)
            && matches!(
                control,
                Control::Activity(_)
                    | Control::ActivityImage(_)
                    | Control::Group(_)
                    | Control::CopyCommand(_)
                    | Control::SubagentOpen(..)
                    | Control::SubagentAction(..)
                    | Control::SubagentParent
                    | Control::SubagentRefresh
                    | Control::Summary(_)
                    | Control::Changes(_)
                    | Control::FilePreview(..)
                    | Control::FileDiff(..)
                    | Control::Link(..)
            )
    }) {
        rect.y += offset;
        card_focus(app, frame, control, rect, area);
    }
    draw_bubble_actions(app, frame, area, offset);
    if let Some(question) = question {
        question.draw(app, frame, area, offset);
        user_input::draw_fields(app, frame, area, offset, &controls);
    }
    app.agent.chat.transcript_controls = controls;
    app.agent.chat.transcript_links = links;
    app.agent.chat.expanded.retain(|control| match *control {
        Control::Group(key) | Control::Activity(key) => {
            app.agent.chat.session.history.iter().any(|message| {
                message
                    .activity
                    .as_ref()
                    .is_some_and(|activity| activity.key == key)
            })
        }
        Control::Summary(turn) => app
            .agent
            .chat
            .session
            .history
            .iter()
            .any(|m| m.turn_key == Some(turn)),
        Control::Changes(key) | Control::FilePreview(key, _) => {
            app.agent.chat.session.history.iter().any(|m| m.key == key)
        }
        Control::Approval(key) => app
            .agent
            .chat
            .session
            .history
            .iter()
            .any(|m| m.approval.as_ref().is_some_and(|a| a.key == key)),
        _ => false,
    });
    if show_welcome {
        welcome::draw(app, frame, area);
    } else {
        app.agent.welcome_motion = None;
    }
}
