// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Many things of one size in a grid or in a row that moves sideways. Only those in sight are drawn.

use std::ops::Range;

use eframe::egui::{
    self, emath::Rangef, pos2, scroll_area::ScrollBarVisibility, vec2, Color32, Rect, Role,
    ScrollArea, Sense, Stroke, Ui, UiBuilder, Vec2,
};

use super::{lit, named};
use crate::ui::icons::{paint_icon, Icon};

pub const GAP: f32 = 16.0;

/// How far past the edge a thing may stick out while the pointer is on it.
const OVERHANG: f32 = 3.0;
/// Shown around what the keyboard moved to. The next row has to peek in, or Tab would find nothing there.
const PEEK: f32 = GAP + 4.0;

/// Which of `count` things, one every `step` with `GAP` between them, are within `view`.
fn in_sight(view: Rangef, step: f32, count: usize) -> Range<usize> {
    let whole = |x: f32| x.clamp(0.0, count as f32) as usize;
    whole(((view.min + GAP) / step).floor())..whole((view.max / step).ceil())
}

/// The space `count` things take, with a gap between them but none at the end.
fn span(count: usize, step: f32) -> f32 {
    (count as f32 * step - GAP).max(0.0)
}

/// Rows of `cols` things each, from left to right. `draw` gets a number, its place and a lasting id.
pub fn grid(ui: &mut Ui, cols: usize, count: usize, cell: Vec2, mut draw: impl FnMut(&mut Ui, usize, Rect, egui::Id)) {
    if count == 0 {
        return;
    }
    let step = cell + Vec2::splat(GAP);
    let rows = count.div_ceil(cols);
    let (id, area) = ui.allocate_space(vec2(span(cols, step.x), span(rows, step.y)));
    if !ui.is_rect_visible(area.expand(OVERHANG)) {
        return;
    }
    let view = ui.clip_rect().y_range().expand(OVERHANG);
    for row in in_sight(Rangef::new(view.min - area.top(), view.max - area.top()), step.y, rows) {
        for i in row * cols..((row + 1) * cols).min(count) {
            let at = area.min + step * vec2((i % cols) as f32, row as f32);
            let id = id.with(i);
            draw(ui, i, Rect::from_min_size(at, cell), id);
            if ui.memory(|m| m.has_focus(id)) && ui.ctx().read_response(id).is_some_and(|r| r.gained_focus()) {
                ui.scroll_to_rect(Rect::from_min_size(at, cell).expand(PEEK), None);
            }
        }
    }
}

/// One row that can be wider than the page. Touchpads, Shift and the wheel, and touch move it; for
/// everybody else there are two buttons on top, `buttons` below the upper edge.
pub fn shelf(
    ui: &mut Ui,
    id: &str,
    count: usize,
    cell: Vec2,
    buttons: f32,
    mut draw: impl FnMut(&mut Ui, usize, Rect, egui::Id),
) {
    if count == 0 {
        return;
    }
    let step = cell.x + GAP;
    // Takes the same from the layout whether it is in sight or not. What comes after it in the page
    // would get other ids otherwise.
    let (_, row) = ui.allocate_space(vec2(ui.available_width(), cell.y));
    let mut inner = ui.new_child(UiBuilder::new().id_salt(id).max_rect(row));
    if !ui.is_rect_visible(row.expand(OVERHANG)) {
        return;
    }
    inner.spacing_mut().scroll.fade.strength = 0.0;
    ScrollArea::horizontal()
        .id_salt("row")
        .auto_shrink(false)
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .show_viewport(&mut inner, |ui, view| {
            let whole = span(count, step);
            ui.set_min_size(vec2(whole, cell.y));
            let base = ui.scope_id();
            let origin = ui.max_rect().min;
            for i in in_sight(view.x_range(), step, count) {
                let at = origin + vec2(i as f32 * step, 0.0);
                draw(ui, i, Rect::from_min_size(at, cell), base.with(i));
            }
            let end = whole - row.width();
            for forward in [false, true] {
                let hidden = if forward { end - view.left() } else { view.left() };
                let x = if forward { row.right() - 24.0 } else { row.left() + 24.0 };
                if hidden > 1.0 && turn_button(ui, row, pos2(x, row.top() + buttons), forward) {
                    let to = next_stop(view.left(), step, row.width(), end, forward);
                    ui.scroll_with_delta(vec2(view.left() - to, 0.0));
                }
            }
        });
    // The row has kept this to itself, but the page may have to move as well.
    let focused = ui.memory(|m| m.focused()).and_then(|id| ui.ctx().read_response(id));
    if focused.is_some_and(|r| r.gained_focus() && row.contains_rect(r.rect.intersect(row)) && r.rect.intersects(row)) {
        ui.scroll_to_rect(row.expand(PEEK), None);
    }
}

/// Where a click on a button takes the row: on by as many whole things as fit in it.
fn next_stop(now: f32, step: f32, view: f32, end: f32, forward: bool) -> f32 {
    let fit = ((view + GAP) / step).floor().max(1.0);
    // From the last thing that starts before the edge, so that nothing is skipped half seen.
    let at = now / step;
    let to = if forward { (at + 0.01).floor() + fit } else { (at - 0.01).ceil() - fit };
    (to * step).clamp(0.0, end.max(0.0))
}

/// Is always there when it leads somewhere, so that the keyboard and screen readers find it, but is
/// seen only when it is of use.
fn turn_button(ui: &Ui, row: Rect, at: egui::Pos2, forward: bool) -> bool {
    let (icon, name) = if forward { (Icon::Forward, "Next") } else { (Icon::Back, "Previous") };
    let spot = Rect::from_center_size(at, Vec2::splat(40.0));
    let resp = named(ui.interact(spot, ui.scope_id().with(name), Sense::click()), Role::Button, name);
    if lit(&resp) || ui.rect_contains_pointer(row) {
        let fill = Color32::from_rgba_unmultiplied(16, 21, 32, if lit(&resp) { 245 } else { 205 });
        ui.painter().circle(at, 20.0, fill, Stroke::new(1.0, Color32::from_white_alpha(60)));
        paint_icon(ui, icon, at, 22.0, Color32::WHITE);
    }
    resp.clicked()
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, TouchPhase};

    use super::super::bench::Bench;
    use super::*;

    const CELL: Vec2 = vec2(84.0, 50.0);

    /// Draws a shelf of `count` and returns what was in sight and where the first of them began.
    fn look(ui: &mut Ui, count: usize, opened: &mut Vec<usize>) -> (Vec<usize>, f32) {
        let mut seen = (Vec::new(), f32::NAN);
        shelf(ui, "test", count, CELL, 25.0, |ui, i, rect, id| {
            if seen.0.is_empty() {
                seen.1 = rect.left();
            }
            seen.0.push(i);
            if ui.interact(rect, id, Sense::click()).clicked() {
                opened.push(i);
            }
        });
        seen
    }

    #[test]
    fn only_what_is_in_sight_counts() {
        for (min, max, want) in [
            (0.0, 100.0, 0..1),
            (0.0, 101.0, 0..2),
            (84.0, 200.0, 1..2),
            (83.0, 200.0, 0..2),
            (950.0, 2000.0, 9..10),
            (-300.0, -10.0, 0..0),
            (5000.0, 6000.0, 10..10),
        ] {
            assert_eq!(in_sight(Rangef::new(min, max), 100.0, 10), want, "{min} to {max}");
        }
    }

    #[test]
    fn a_click_moves_on_by_what_fits_and_never_past_the_ends() {
        // Ten things every 100, 350 of them in sight: three whole ones.
        let go = |now, forward| next_stop(now, 100.0, 350.0, 634.0, forward);
        assert_eq!([go(0.0, true), go(300.0, true), go(600.0, true)], [300.0, 600.0, 634.0]);
        assert_eq!([go(634.0, false), go(400.0, false), go(100.0, false)], [400.0, 100.0, 0.0]);
        assert_eq!([go(250.0, true), go(250.0, false)], [500.0, 0.0]);
        // Something wider than the row still moves, and a row without an end stays.
        assert_eq!(next_stop(0.0, 500.0, 300.0, 900.0, true), 500.0);
        assert_eq!(next_stop(0.0, 100.0, 350.0, -50.0, true), 0.0);
    }

    #[test]
    fn the_button_on_top_gets_the_click_and_the_row_glides() {
        let mut b = Bench::new(400.0, 200.0);
        let mut opened = Vec::new();
        b.click(pos2(376.0, 25.0), |ui| drop(look(ui, 20, &mut opened)));
        let mut seen = (vec![], 0.0);
        let mut between = 0;
        for _ in 0..20 {
            b.frame(vec![], |ui| seen = look(ui, 20, &mut opened));
            between += usize::from(seen.1 != 0.0);
        }
        assert!(between > 1, "it jumped");
        assert_eq!(seen, (vec![4, 5, 6, 7], 0.0));
        b.click(pos2(24.0, 25.0), |ui| drop(look(ui, 20, &mut opened)));
        b.settle(|ui| seen = look(ui, 20, &mut opened));
        assert_eq!(seen.0, [0, 1, 2, 3]);
        assert!(opened.is_empty(), "{opened:?}");
        b.click(pos2(150.0, 25.0), |ui| drop(look(ui, 20, &mut opened)));
        assert_eq!(opened, [1]);
    }

    #[test]
    fn the_wheel_alone_leaves_the_row_to_the_page() {
        for (modifiers, moves) in [(Modifiers::NONE, false), (Modifiers::SHIFT, true)] {
            let mut b = Bench::new(400.0, 200.0);
            b.point(pos2(200.0, 25.0), |ui| drop(look(ui, 20, &mut vec![])));
            let wheel = Event::MouseWheel { unit: MouseWheelUnit::Point, delta: vec2(0.0, -90.0), phase: TouchPhase::Move, source: MouseWheelSource::Wheel, modifiers };
            b.frame(vec![Event::ModifiersChanged(modifiers), wheel], |ui| drop(look(ui, 20, &mut vec![])));
            let mut seen = (vec![], 0.0);
            b.settle(|ui| seen = look(ui, 20, &mut vec![]));
            assert_eq!((seen.0[0], seen.1) != (0, 0.0), moves, "{modifiers:?}: {seen:?}");
        }
    }

    #[test]
    fn a_row_that_fits_or_is_empty_has_no_buttons() {
        let mut b = Bench::new(400.0, 200.0);
        for count in [0, 1, 4] {
            let out = b.point(pos2(200.0, 25.0), |ui| drop(look(ui, count, &mut vec![])));
            assert!(!super::super::bench::shapes(&out).iter().any(|s| matches!(s, egui::Shape::Circle(_))), "{count}");
        }
        let out = b.point(pos2(200.0, 25.0), |ui| drop(look(ui, 5, &mut vec![])));
        assert!(super::super::bench::shapes(&out).iter().any(|s| matches!(s, egui::Shape::Circle(_))));
    }

    #[test]
    fn a_row_out_of_sight_keeps_its_space_and_draws_nothing() {
        let mut b = Bench::new(400.0, 200.0);
        b.frame(vec![], |ui| {
            ui.add_space(500.0);
            let top = ui.cursor().top();
            assert!(look(ui, 20, &mut vec![]).0.is_empty());
            assert_eq!(ui.cursor().top() - top, 50.0 + ui.spacing().item_spacing.y);
        });
    }

    #[test]
    fn a_long_grid_draws_what_the_window_shows_and_reserves_the_rest() {
        let mut b = Bench::new(1160.0, 700.0);
        b.frame(vec![], |ui| {
            let mut drawn = Vec::new();
            grid(ui, 5, 1000, vec2(219.0, 175.0), |_, i, _, _| drawn.push(i));
            assert_eq!(drawn, (0..20).collect::<Vec<_>>());
            assert_eq!(ui.min_rect().height(), 200.0 * 191.0 - GAP);
        });
    }

    #[test]
    fn tab_walks_through_the_whole_page() {
        let mut b = Bench::new(400.0, 200.0);
        let mut reached = std::collections::HashSet::new();
        for _ in 0..60 {
            let tab = Event::Key { key: Key::Tab, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
            for events in [vec![tab], vec![], vec![], vec![], vec![], vec![], vec![], vec![], vec![]] {
                b.frame(events, |ui| {
                    ScrollArea::vertical().show(ui, |ui| {
                        grid(ui, 3, 30, vec2(100.0, 80.0), |ui, i, rect, id| {
                            if ui.interact(rect, id, Sense::click()).has_focus() {
                                reached.insert(i);
                            }
                        });
                    });
                });
            }
        }
        assert_eq!(reached.len(), 30, "{reached:?}");
    }
}
