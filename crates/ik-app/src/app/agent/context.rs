//! Text attachments share measured geometry between rendering and input handling.

use std::path::Path;

use cpui_render::Rect;

pub(super) const HEIGHT: f32 = 32.0;
pub(super) const GAP: f32 = 6.0;

pub(super) fn chips(
    context: &[(String, String)],
    width: f32,
    mut measure: impl FnMut(&str) -> f32,
) -> Vec<(String, Rect)> {
    let basename = |name: &str| {
        Path::new(name).file_name().map_or_else(
            || name.to_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
    };
    let names: Vec<_> = context.iter().map(|(name, _)| basename(name)).collect();
    let mut x = 0.0;
    let mut y = 0.0;
    context
        .iter()
        .zip(&names)
        .map(|((path, _), name)| {
            let label = if names.iter().filter(|other| *other == name).count() > 1 {
                path.clone()
            } else {
                name.clone()
            };
            let w = (measure(&label) + 64.0).min(280.0).min(width);
            if x > 0.0 && x + w > width {
                x = 0.0;
                y += HEIGHT + GAP;
            }
            let rect = Rect::new(x, y, w, HEIGHT);
            x += w + GAP;
            (label, rect)
        })
        .collect()
}

pub(super) fn height(chips: &[(String, Rect)]) -> f32 {
    chips.last().map_or(0.0, |(_, rect)| rect.bottom())
}

pub(crate) fn remove(rect: Rect) -> Rect {
    Rect::new(rect.right() - HEIGHT, rect.y, HEIGHT, HEIGHT)
}
