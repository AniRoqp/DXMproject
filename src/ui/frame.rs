// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The window's own edge: minimise, maximise and close in the app's style, and moving and resizing
//! without the grey Windows title bar.

use eframe::egui::{self, pos2, vec2, Color32, CursorIcon, Rect, ResizeDirection, Sense, Stroke, Ui, ViewportCommand};

use crate::theme::pal;
use crate::ui::glass;
use crate::ui::icons::{paint_icon, Icon};

pub const FRAME_H: f32 = 34.0;
const EDGE: f32 = 6.0;
const CORNER: f32 = 14.0;

/// Which edge a point is on, if any.
fn edge_at(screen: Rect, at: egui::Pos2) -> Option<ResizeDirection> {
    if !screen.contains(at) {
        return None;
    }
    let near = |reach: f32| {
        let (left, right) = (at.x - screen.left() < reach, screen.right() - at.x < reach);
        let (top, bottom) = (at.y - screen.top() < reach, screen.bottom() - at.y < reach);
        (left, right, top, bottom)
    };
    let (left, right, top, bottom) = near(EDGE);
    if !(left || right || top || bottom) {
        return None;
    }
    // Corners are easier to hit than a 6 by 6 square would be.
    let (l, r, t, b) = near(CORNER);
    Some(match (l, r, t, b) {
        (true, _, true, _) => ResizeDirection::NorthWest,
        (_, true, true, _) => ResizeDirection::NorthEast,
        (true, _, _, true) => ResizeDirection::SouthWest,
        (_, true, _, true) => ResizeDirection::SouthEast,
        _ if left => ResizeDirection::West,
        _ if right => ResizeDirection::East,
        _ if top => ResizeDirection::North,
        _ => ResizeDirection::South,
    })
}

fn resize_cursor(d: ResizeDirection) -> CursorIcon {
    match d {
        ResizeDirection::North | ResizeDirection::South => CursorIcon::ResizeVertical,
        ResizeDirection::East | ResizeDirection::West => CursorIcon::ResizeHorizontal,
        ResizeDirection::NorthEast | ResizeDirection::SouthWest => CursorIcon::ResizeNeSw,
        ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::ResizeNwSe,
    }
}

/// Makes an empty area move the window. Double-click fills the screen, or goes back.
pub fn drag_area(ui: &Ui, rect: Rect, name: &str) {
    let r = ui.interact(rect, egui::Id::NULL.with(("window-drag", name)), Sense::click_and_drag());
    if r.double_clicked() {
        let full = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!full));
    } else if r.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

/// The strip at the top with the window buttons. Draws nothing below itself.
pub fn window_frame(ui: &mut Ui) {
    let (maximized, focused) = ui.input(|i| (i.viewport().maximized.unwrap_or(false), i.viewport().focused.unwrap_or(true)));
    egui::Panel::top("window-frame")
        .resizable(false)
        .show_separator_line(false)
        .exact_size(FRAME_H)
        .frame(egui::Frame::NONE)
        .show(ui, |ui| {
            let p = pal(ui);
            let strip = ui.max_rect();
            drag_area(ui, strip, "strip");

            const W: f32 = 38.0;
            let size = vec2(W * 3.0 + 6.0, 27.0);
            let pill = Rect::from_min_size(pos2(strip.right() - size.x - 9.0, strip.top() + 7.0), size);
            ui.painter().add(glass::bar_shape(ui.ctx(), &p, pill, 13));
            let buttons = [
                (Icon::Minus, "Minimise"),
                if maximized { (Icon::Shrink, "Back to a window") } else { (Icon::Grow, "Fill the screen") },
                (Icon::Close, "Close"),
            ];
            for (i, (icon, label)) in buttons.into_iter().enumerate() {
                let rect = Rect::from_min_size(pos2(pill.left() + 3.0 + W * i as f32, pill.top() + 3.0), vec2(W, size.y - 6.0));
                let r = ui.interact(rect, egui::Id::NULL.with(("window-button", i)), Sense::click());
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
                let hot = r.hovered() || r.has_focus();
                if hot {
                    let fill = if i == 2 { Color32::from_rgb(232, 60, 60) } else { p.inside.chosen };
                    ui.painter().rect_filled(rect, 10, fill);
                }
                let color = match (hot, i) {
                    (true, 2) => Color32::WHITE,
                    (true, _) => p.text,
                    _ if focused => p.text.gamma_multiply(0.82),
                    _ => p.muted,
                };
                paint_icon(ui, icon, rect.center(), 15.0, color);
                if r.clicked() {
                    ui.ctx().send_viewport_cmd(match i {
                        0 => ViewportCommand::Minimized(true),
                        1 => ViewportCommand::Maximized(!maximized),
                        _ => ViewportCommand::Close,
                    });
                }
            }
        });
}

/// Resizing from the edges, and a thin line that keeps a dark window apart from a dark desktop.
/// Runs after everything else so its cursor wins.
pub fn window_edges(ctx: &egui::Context) {
    let (screen, at, pressed, fixed) = ctx.input(|i| {
        let v = i.viewport();
        let fixed = v.maximized.unwrap_or(false) || v.fullscreen.unwrap_or(false);
        (i.content_rect(), i.pointer.hover_pos(), i.pointer.primary_pressed(), fixed)
    });
    if fixed {
        return;
    }
    let line = if ctx.global_style().visuals.dark_mode { Color32::from_white_alpha(26) } else { Color32::from_black_alpha(40) };
    let top = egui::LayerId::new(egui::Order::Foreground, egui::Id::NULL.with("window-edge"));
    ctx.layer_painter(top).rect_stroke(screen, 0, Stroke::new(1.0, line), egui::StrokeKind::Inside);
    if let Some(d) = at.and_then(|at| edge_at(screen, at)) {
        ctx.set_cursor_icon(resize_cursor(d));
        if pressed {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(d));
        }
    }
}

/// Windows 11 rounds the corners of a window without a title bar when asked to. Windows 10 ignores it.
pub fn round_corners(cc: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
    let Ok(handle) = cc.window_handle() else { return };
    let RawWindowHandle::Win32(w) = handle.as_raw() else { return };
    let hwnd = w.hwnd.get() as windows_sys::Win32::Foundation::HWND;
    let round = DWMWCP_ROUND;
    unsafe {
        DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE as u32, (&raw const round).cast(), size_of_val(&round) as u32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_edge_resizes_its_own_way() {
        let s = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        let at = |x, y| edge_at(s, pos2(x, y));
        assert_eq!(at(400.0, 300.0), None);
        assert_eq!(at(2.0, 300.0), Some(ResizeDirection::West));
        assert_eq!(at(798.0, 300.0), Some(ResizeDirection::East));
        assert_eq!(at(400.0, 1.0), Some(ResizeDirection::North));
        assert_eq!(at(400.0, 599.0), Some(ResizeDirection::South));
        assert_eq!(at(10.0, 1.0), Some(ResizeDirection::NorthWest));
        assert_eq!(at(799.0, 590.0), Some(ResizeDirection::SouthEast));
        assert_eq!(at(790.0, 2.0), Some(ResizeDirection::NorthEast));
        assert_eq!(at(1.0, 598.0), Some(ResizeDirection::SouthWest));
        assert_eq!(at(10.0, 10.0), None, "inside the corner but on no edge");
        assert_eq!(at(-1.0, 300.0), None);
    }

    #[test]
    fn the_close_button_is_clear_of_the_corner() {
        // The pill ends 9 px from the right and starts 7 px down, outside the resize edge.
        let s = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        assert_eq!(edge_at(s, pos2(800.0 - 9.0, 7.0)), None);
    }
}
