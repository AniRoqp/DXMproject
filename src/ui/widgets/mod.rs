// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The pieces every page is put together from.
//!
//! An idle window draws nothing. So nothing in here asks for another frame unless something on
//! screen is moving, and what is scrolled away keeps its place but is neither laid out nor painted.

#[cfg(test)]
pub(crate) mod bench;
mod controls;
mod games;
mod people;
mod pictures;
mod row;
mod text;

use std::f32::consts::TAU;
use std::time::Duration;

use eframe::egui::{
    self, vec2, Color32, CursorIcon, Pos2, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind,
    Ui, Vec2, WidgetInfo,
};

use crate::theme::accent_color;

pub use controls::*;
pub use games::*;
pub use people::*;
pub use pictures::*;
pub(in crate::ui) use row::{grid, shelf};
pub use text::*;

/// Asks for the next picture of something that moves for as long as it is there. Fourteen a second
/// look smooth for a ring and cost far less than the rate of the screen.
pub fn tick(ctx: &egui::Context) {
    ctx.request_repaint_after(Duration::from_millis(70));
}

/// The ring that turns while something loads.
pub fn loader(ui: &mut Ui, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if ui.is_rect_visible(rect) {
        let r = size * 0.5 - 1.5;
        ui.painter().circle_stroke(rect.center(), r, Stroke::new(2.0, Color32::from_white_alpha(30)));
        turning_arc(ui, rect.center(), r, Stroke::new(2.2, accent_color(ui)));
    }
    resp
}

/// The moving part of a ring: a good quarter of it, once round in 1.1 s.
fn turning_arc(ui: &Ui, center: Pos2, r: f32, stroke: Stroke) {
    let turns = ui.input(|i| i.time) / 1.1;
    arc(ui.painter(), center, r, turns.fract() as f32, 0.28, stroke);
    tick(ui.ctx());
}

/// A part of a circle with round ends. `from` and `len` are in turns, clockwise from the top.
pub fn arc(painter: &egui::Painter, center: Pos2, r: f32, from: f32, len: f32, stroke: Stroke) {
    if len <= 0.0 {
        return;
    }
    let at = |turn: f32| {
        let (sin, cos) = (turn.rem_euclid(1.0) * TAU).sin_cos();
        center + vec2(sin, -cos) * r
    };
    // One piece for about every three points of length.
    let pieces = (r * len * TAU / 3.0).clamp(6.0, 96.0) as usize;
    let points = (0..=pieces).map(|i| at(from + len * i as f32 / pieces as f32)).collect();
    painter.add(Shape::line(points, stroke));
    for end in [from, from + len] {
        painter.circle_filled(at(end), stroke.width * 0.5, stroke.color);
    }
}

/// What can be clicked gets the pointing hand, and a name for screen readers.
pub(super) fn named(resp: Response, role: Role, name: &str) -> Response {
    resp.widget_info(|| WidgetInfo::labeled(role, resp.enabled(), name));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// The same for what can be chosen or switched on.
fn named_choice(resp: Response, role: Role, on: bool, name: &str) -> Response {
    resp.widget_info(|| WidgetInfo::selected(role, resp.enabled(), on, name));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Keyboard focus looks the same as the pointer being there.
pub(super) fn lit(resp: &Response) -> bool {
    resp.hovered() || resp.has_focus()
}

/// A filled shape with a line of light on its edge. The line goes on top: as part of the same shape
/// it would take the place of the fill, and a see-through one would be lost.
pub(super) fn edged(ui: &Ui, rect: Rect, radius: u8, fill: Color32, edge: Color32) {
    ui.painter().rect_filled(rect, radius, fill);
    ui.painter().rect_stroke(rect, radius, Stroke::new(1.0, edge), StrokeKind::Inside);
}

/// The corner radius that turns something this high into a pill.
fn round(height: f32) -> u8 {
    (height * 0.5).round() as u8
}

#[cfg(test)]
mod tests {
    use eframe::egui::pos2;

    use super::bench::Bench;
    use super::*;

    #[test]
    fn a_ring_asks_for_frames_only_while_it_can_be_seen() {
        for (above, wakes) in [(0.0, true), (900.0, false)] {
            let mut b = Bench::new(400.0, 300.0);
            b.settle(|ui| {
                ui.add_space(above);
                loader(ui, 24.0);
            });
            assert_eq!(b.wait <= Duration::from_millis(70), wakes, "{:?}", b.wait);
        }
    }

    #[test]
    fn an_arc_of_any_length_stays_on_its_circle() {
        let mut b = Bench::new(200.0, 200.0);
        let middle = pos2(100.0, 100.0);
        for (r, len, pieces) in [(6.0, 0.28, 6), (90.0, 1.0, 96), (20.0, 0.5, 20)] {
            let out = b.frame(vec![], |ui| arc(ui.painter(), middle, r, 1234.75, len, Stroke::new(2.0, Color32::WHITE)));
            let path = out.shapes.iter().find_map(|s| if let Shape::Path(p) = &s.shape { Some(p) } else { None }).expect("a line");
            assert_eq!(path.points.len(), pieces + 1);
            assert!(path.points.iter().all(|p| (p.distance(middle) - r).abs() < 0.01));
            assert!(path.points[0].distance(middle - vec2(r, 0.0)) < 0.1, "three quarters round is on the left");
        }
        for len in [0.0, -1.0] {
            let out = b.frame(vec![], |ui| arc(ui.painter(), middle, 9.0, 0.0, len, Stroke::new(2.0, Color32::WHITE)));
            assert!(!out.shapes.iter().any(|s| matches!(s.shape, Shape::Path(_))));
        }
    }
}
