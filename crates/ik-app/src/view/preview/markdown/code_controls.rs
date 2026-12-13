//! Markdown 代码块控件与任务勾选框。
use super::*;

/// 绘制代码块或图右上角的一个按钮：不透明底色遮住下方内容，中间绘制图标 `icon`。
pub(super) fn code_button(
    frame: &mut Frame<'_>,
    p: &Palette,
    button: Rect,
    clip: Rect,
    icon: fn(&mut Frame<'_>, (f32, f32), Color, Rect),
) {
    frame.rect_clipped(button, 6.0, p.editor_bg, clip);
    frame.rect_clipped(button, 6.0, p.text.alpha(0.08), clip);
    let center = (button.x + button.w / 2.0, button.y + button.h / 2.0);
    icon(frame, center, p.text_muted, clip);
}

/// 绘制围栏代码块 `code` 的语言按钮：当前语言的名称和朝下的箭头，右边缘在 `right`，与按钮
/// `slot`（代码块右上角的复制按钮）同高、同样式；返回按钮的范围，代码块放不下时返回 `None`。
pub(super) fn language_button(
    frame: &mut Frame<'_>,
    p: &Palette,
    code: Rect,
    slot: Rect,
    right: f32,
    name: &str,
    clip: Rect,
) -> Option<Rect> {
    // 字号 12、左右内边距 8、箭头宽 8、与名称间隔 4（逻辑像素，取自调参）。
    const SIZE: f32 = 12.0;
    const PAD: f32 = 8.0;
    const ARROW: f32 = 8.0;
    const GAP: f32 = 4.0;
    let room = right - (code.x + 6.0) - PAD * 2.0 - ARROW;
    if room < 0.0 {
        return None;
    }
    let name = crate::view::truncate_end(frame, name, SIZE, (room - GAP).max(0.0));
    let name_w = frame.measure(Font::ui(SIZE), &name);
    let gap = if name.is_empty() { 0.0 } else { GAP };
    let w = PAD * 2.0 + name_w + gap + ARROW;
    let chip = Rect::new(right - w, slot.y, w, slot.h);
    frame.rect_clipped(chip, 6.0, p.editor_bg, clip);
    frame.rect_clipped(chip, 6.0, p.text.alpha(0.08), clip);
    let center_y = chip.y + chip.h / 2.0;
    frame.text(
        Font::ui(SIZE),
        (chip.x + PAD, center_y + SIZE * 0.35),
        &name,
        p.text_muted,
        clip,
    );
    let arrow = (chip.right() - PAD - ARROW / 2.0, center_y);
    icons::chevron(
        frame,
        arrow,
        ARROW,
        icons::Direction::Down,
        p.text_muted,
        clip,
    );
    Some(chip)
}

/// 返回代码块 `code`（屏幕坐标，逻辑像素）右上角的复制按钮。
///
/// 边长 28 逻辑像素，离代码块右边和上边各 6 逻辑像素（取自调参）。
pub(crate) fn copy_button(code: Rect) -> Rect {
    const SIZE: f32 = 28.0;
    Rect::new(code.right() - SIZE - 6.0, code.y + 6.0, SIZE, SIZE)
}

/// 任务列表的勾选框（逻辑像素）：选中时填强调色并画对勾，未选中时只画一个细边框。
pub(super) fn draw_check(frame: &mut Frame<'_>, p: &Palette, r: Rect, checked: bool, clip: Rect) {
    if checked {
        frame.rect_clipped(r, 3.0, p.accent, clip);
        let (x, y, w, h) = (r.x, r.y, r.w, r.h);
        let mark = [
            Stroke::Line(x + w * 0.26, y + h * 0.52, x + w * 0.43, y + h * 0.69),
            Stroke::Line(x + w * 0.43, y + h * 0.69, x + w * 0.75, y + h * 0.33),
        ];
        frame.stroke(&mark, 1.5, p.text_on_accent, clip);
    } else {
        frame.rect_clipped(r, 3.0, p.text_muted.alpha(0.6), clip);
        frame.surface_clipped(r.inset(1.0, 1.0), 2.0, p.editor_bg, clip);
    }
}
