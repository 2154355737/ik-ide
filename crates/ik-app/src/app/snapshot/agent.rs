//! Agent 面板的离屏交互测试。

use super::*;
use crate::app::agent::{ActivityState, Control, Progress, Role};
use crate::keymap::Action;

fn new_local_chat(app: &mut App) {
    app.press_agent(Control::New);
    app.run_menu_command(crate::app::MenuCommand::AgentNewLocalChat);
}

mod citations;
mod conversation;
mod links;
mod long_history;
mod numbers;
mod outline;
mod parallel;
mod plan;
mod queue;
mod resource_style;
mod sizing;
mod subagents;
mod surfaces;
mod terminal;
mod viewed_images;

fn center(rect: Rect) -> (f32, f32) {
    (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0)
}

fn pixels(app: &App, rect: Rect) -> Vec<u32> {
    let image = app.frame.renderer.as_ref().unwrap().snapshot().unwrap();
    let (x0, x1) = ((rect.x * SCALE) as usize, (rect.right() * SCALE) as usize);
    let (y0, y1) = ((rect.y * SCALE) as usize, (rect.bottom() * SCALE) as usize);
    let stride = image.width as usize;
    (y0..y1)
        .flat_map(|y| {
            image.pixels[y * stride + x0..y * stride + x1]
                .iter()
                .copied()
        })
        .collect()
}

fn click_transcript(app: &mut App, control: Control) {
    let history = app.agent_parts().unwrap().history;
    let (_, mut row) = *app
        .agent
        .chat
        .transcript_controls
        .iter()
        .find(|(c, _)| *c == control)
        .expect("transcript row exists");
    row.y += history.y - app.agent.chat.max_scroll + app.agent.chat.from_end;
    let visible = row.intersect(history);
    assert!(visible.h > 0.0, "{control:?} must be visible");
    let (x, y) = center(visible);
    assert_eq!(app.agent_control_at(x, y), Some(control));
    click(app, (x, y));
    paint(app);
}

fn transcript_text(app: &mut App) -> String {
    app.agent.chat.transcript_text.select_all();
    let text = app.agent.chat.transcript_text.text().unwrap();
    app.agent.chat.transcript_text.clear();
    text
}

mod activity_flow;
mod attachment_flow;
mod basics;
mod interaction_flow;
