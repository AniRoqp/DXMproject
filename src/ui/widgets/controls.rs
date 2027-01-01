// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Buttons, chips, switches and the text field.

use eframe::egui::{
    self, epaint::RectShape, pos2, vec2, Align2, Color32, CornerRadius, FontId, Frame, Margin, Rect,
    Response, Role, Sense, Stroke, TextEdit, Ui, Vec2,
};

use super::{at_end, edged, lit, loader, named, named_choice, round};
use crate::theme::{bold, lerp_color, pal};
use crate::types::Action;
use crate::ui::glass::primary_shape;
use crate::ui::icons::{paint_icon, Icon};

/// What a button stands on.
pub enum Fill {
    Glass,
    /// Blue, for the one thing most people came to do.
    Primary,
    /// Nothing, until the pointer is there.
    Plain,
}

/// A round button with an icon, words, or both.
pub fn pill(ui: &mut Ui, icon: Option<Icon>, label: &str, fill: Fill, height: f32) -> Response {
    pill_sized(ui, icon, label, fill, height, 0.0)
}

pub fn pill_sized(ui: &mut Ui, icon: Option<Icon>, label: &str, fill: Fill, height: f32, min_w: f32) -> Response {
    button(ui, icon, label, label, fill, height, min_w)
}

pub fn icon_button(ui: &mut Ui, icon: Icon, size: f32, tip: &str) -> Response {
    button(ui, Some(icon), "", tip, Fill::Glass, size, 0.0).on_hover_text(tip)
}

fn button(ui: &mut Ui, icon: Option<Icon>, label: &str, name: &str, fill: Fill, height: f32, min_w: f32) -> Response {
    const GAP: f32 = 6.0;
    let p = pal(ui);
    let ink = match fill {
        Fill::Primary => Color32::WHITE,
        Fill::Glass => p.text,
        Fill::Plain => p.muted,
    };
    let font = (height * 0.38).clamp(12.0, 16.0);
    let words = ui.painter().layout_no_wrap(label.to_owned(), bold(font), ink);
    let (icon_size, inside, width) = if label.is_empty() {
        (height * 0.54, height * 0.54, height)
    } else {
        let front = if icon.is_some() { font + 5.0 + GAP } else { 0.0 };
        let inside = front + words.size().x;
        (font + 5.0, inside, inside + height * 0.84)
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(width.max(min_w), height), Sense::click());
    let resp = named(resp, Role::Button, name);
    if !ui.is_rect_visible(rect) {
        return resp;
    }

    let face = if resp.is_pointer_button_down_on() { rect.shrink(1.0) } else { rect };
    let (radius, hot) = (round(face.height()), lit(&resp));
    match fill {
        Fill::Primary => {
            ui.painter().add(primary_shape(ui.ctx(), face, radius, hot));
        }
        Fill::Glass => {
            let fill = if hot { p.inside.button_hover } else { p.inside.button };
            edged(ui, face, radius, fill, Color32::from_white_alpha(18));
        }
        Fill::Plain if hot => {
            ui.painter().rect_filled(face, radius, p.inside.hover);
        }
        Fill::Plain => {}
    }
    let (left, middle) = (rect.center().x - inside * 0.5, rect.center().y);
    if let Some(icon) = icon {
        paint_icon(ui, icon, pos2(left + icon_size * 0.5, middle), icon_size, ink);
    }
    if !label.is_empty() {
        ui.painter().galley(pos2(left + inside - words.size().x, middle - words.size().y * 0.5), words, ink);
    }
    resp
}

/// One of several filters. The caller changes the choice.
pub fn chip(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let p = pal(ui);
    let ink = if selected { p.text } else { p.muted };
    let words = ui.painter().layout_no_wrap(label.to_owned(), bold(13.0), ink);
    let (rect, resp) = ui.allocate_exact_size(vec2(words.size().x + 28.0, 34.0), Sense::click());
    let resp = named_choice(resp, Role::Tab, selected, label);
    if ui.is_rect_visible(rect) {
        let (fill, edge) = match (selected, lit(&resp)) {
            (true, _) => (p.inside.chosen, Color32::from_white_alpha(46)),
            (false, true) => (p.inside.button_hover, Color32::TRANSPARENT),
            (false, false) => (p.inside.tile, Color32::TRANSPARENT),
        };
        edged(ui, rect, round(rect.height()), fill, edge);
        ui.painter().galley(rect.center() - words.size() * 0.5, words, ink);
    }
    resp
}

/// A few choices on one track. Returns the one that was clicked, unless it is chosen already.
///
/// A `selected` past the end means that none is: it isn't known yet, or is something else.
pub fn segmented(ui: &mut Ui, labels: &[&str], selected: usize) -> Option<usize> {
    const EDGE: f32 = 3.0;
    let p = pal(ui);
    let ink = |i: usize| if i == selected { p.text } else { p.muted };
    let words: Vec<_> = labels.iter().enumerate().map(|(i, l)| ui.painter().layout_no_wrap((*l).to_owned(), bold(13.0), ink(i))).collect();
    let width = words.iter().map(|w| w.size().x + 30.0).sum::<f32>() + EDGE * 2.0;
    let (track, whole) = ui.allocate_exact_size(vec2(width, 38.0), Sense::hover());
    ui.painter().rect_filled(track, round(track.height()), Color32::from_black_alpha(if ui.visuals().dark_mode { 82 } else { 18 }));

    let mut clicked = None;
    let mut left = track.left() + EDGE;
    for (i, words) in words.into_iter().enumerate() {
        let part = Rect::from_min_size(pos2(left, track.top() + EDGE), vec2(words.size().x + 30.0, track.height() - EDGE * 2.0));
        left = part.right();
        let resp = ui.interact(part, whole.id.with(i), Sense::click());
        let resp = named_choice(resp, Role::Tab, i == selected, labels[i]);
        if i == selected || lit(&resp) {
            ui.painter().rect_filled(part, round(part.height()), if i == selected { p.inside.chosen } else { p.inside.hover });
        }
        ui.painter().galley(part.center() - words.size() * 0.5, words, ink(i));
        if resp.clicked() && i != selected {
            clicked = Some(i);
        }
    }
    clicked
}

/// A switch with its words on the left. The whole row can be clicked.
pub fn toggle(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    const SWITCH: Vec2 = vec2(46.0, 27.0);
    const EDGE: f32 = 2.0;
    const KNOB: f32 = 11.5;
    let p = pal(ui);
    let width = ui.available_width();
    let words = ui.painter().layout(label.to_owned(), FontId::proportional(14.0), p.text, (width - SWITCH.x - EDGE - 24.0).max(1.0));
    let high = words.size().y.max(SWITCH.y) + 8.0;
    let (rect, mut resp) = ui.allocate_exact_size(vec2(width, high), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let resp = named_choice(resp, Role::Switch, *on, label);
    // Asked for even when it can't be seen, or the switch would still have to move when it is.
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.16);
    if ui.is_rect_visible(rect) {
        ui.painter().galley(pos2(rect.left(), rect.center().y - words.size().y * 0.5), words, p.text);
        let right = pos2(rect.right() - EDGE, rect.center().y);
        let track = Rect::from_center_size(right - vec2(SWITCH.x * 0.5, 0.0), SWITCH);
        let glow = if lit(&resp) { 90 } else { 62 };
        let off = if ui.visuals().dark_mode { Color32::from_white_alpha(glow) } else { Color32::from_black_alpha(glow) };
        ui.painter().rect_filled(track, round(SWITCH.y), lerp_color(off, Color32::from_rgb(48, 209, 88), t));
        let inset = EDGE + KNOB;
        let knob = pos2(egui::lerp(track.left() + inset..=track.right() - inset, t), track.center().y);
        let shade = Rect::from_center_size(knob + vec2(0.0, 1.0), Vec2::splat(KNOB * 2.0));
        ui.painter().add(RectShape::filled(shade, CornerRadius::same(round(KNOB * 2.0)), Color32::from_black_alpha(50)).with_blur_width(2.0));
        ui.painter().circle_filled(knob, KNOB, Color32::WHITE);
    }
    resp
}

/// A rounded field for one line of text, `width` across with its edge. The response is the one of
/// the text field.
pub fn text_box(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    const SIDE: i8 = 12;
    let p = pal(ui);
    Frame::new()
        .fill(p.inside.field.fill)
        .stroke(Stroke::new(1.0, p.inside.field.line))
        .corner_radius(17)
        .inner_margin(Margin::symmetric(SIDE, 0))
        .show(ui, |ui| {
            let inside = vec2((width - f32::from(SIDE) * 2.0 - 2.0).max(1.0), 32.0);
            ui.add_sized(inside, TextEdit::singleline(text).frame(Frame::NONE).align(Align2::LEFT_CENTER).hint_text(hint))
        })
        .inner
}

/// At the right end of the line: loads the charts again, or shows that they are loading.
pub fn sync_refresh_control(ui: &mut Ui, syncing: bool, tip: &str, acts: &mut Vec<Action>) {
    const SIZE: f32 = 36.0;
    at_end(ui, |ui| {
        if syncing {
            // As large as the button, so that nothing below moves.
            let (spot, _) = ui.allocate_exact_size(Vec2::splat(SIZE), Sense::hover());
            ui.put(Rect::from_center_size(spot.center(), Vec2::splat(18.0)), |ui: &mut Ui| loader(ui, 18.0));
        } else if icon_button(ui, Icon::Refresh, SIZE, tip).clicked() {
            acts.push(Action::RefreshGames);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::super::bench::{find, shapes, Bench};
    use super::*;

    #[test]
    fn segments_report_only_a_change() {
        let labels = ["Small", "Normal", "Large"];
        for (selected, target, want) in [(0, "Small", None), (0, "Large", Some(2)), (usize::MAX, "Small", Some(0)), (3, "Large", Some(2))] {
            let mut b = Bench::new(600.0, 200.0);
            let out = b.frame(vec![], |ui| assert_eq!(segmented(ui, &labels, selected), None));
            let mut got = None;
            b.click(find(&out, target).center(), |ui| got = got.or(segmented(ui, &labels, selected)));
            assert_eq!(got, want, "{target} with {selected} chosen");
        }
    }

    #[test]
    fn a_choice_past_the_end_lights_up_nothing() {
        let lights = |selected| {
            let out = Bench::new(600.0, 200.0).frame(vec![], |ui| assert_eq!(segmented(ui, &["One", "Two"], selected), None));
            shapes(&out).iter().filter(|s| matches!(s, egui::Shape::Rect(_))).count()
        };
        assert_eq!((lights(0), lights(2), lights(usize::MAX)), (2, 1, 1));
    }

    #[test]
    fn twins_with_the_same_words_are_told_apart() {
        let mut got = (None, None);
        Bench::new(600.0, 200.0).click(pos2(100.0, 65.0), |ui| {
            got.0 = got.0.or(segmented(ui, &["Left", "Right"], 0));
            got.1 = got.1.or(segmented(ui, &["Left", "Right"], 0));
        });
        assert_eq!(got, (None, Some(1)));
    }

    #[test]
    fn a_switch_flips_once_from_anywhere_on_its_row() {
        for x in [5.0, 300.0, 580.0] {
            let (mut on, mut changes) = (false, 0);
            Bench::new(600.0, 200.0).click(pos2(x, 17.0), |ui| changes += usize::from(toggle(ui, &mut on, "Show it").changed()));
            assert!(on && changes == 1, "{x}: {on} after {changes}");
        }
    }

    #[test]
    fn a_dead_switch_stays_as_it_is() {
        let mut on = true;
        Bench::new(600.0, 200.0).click(pos2(300.0, 17.0), |ui| {
            ui.add_enabled_ui(false, |ui| assert!(!toggle(ui, &mut on, "Show it").changed()));
        });
        assert!(on);
    }

    #[test]
    fn a_switch_at_rest_lets_the_window_sleep() {
        let mut on = false;
        let mut b = Bench::new(600.0, 200.0);
        b.click(pos2(300.0, 17.0), |ui| drop(toggle(ui, &mut on, "Show it")));
        assert!(b.wait < std::time::Duration::from_millis(100), "it moves");
        b.settle(|ui| drop(toggle(ui, &mut on, "Show it")));
        assert!(b.wait > std::time::Duration::from_secs(60), "{:?}", b.wait);
    }

    #[test]
    fn long_words_make_a_switch_higher_not_wider() {
        Bench::new(300.0, 400.0).frame(vec![], |ui| {
            let one = toggle(ui, &mut false, "Short").rect;
            let many = toggle(ui, &mut false, "Words that go on for so long that they need a second line, or a third").rect;
            assert_eq!((one.height(), one.width()), (35.0, many.width()));
            assert!(many.height() > 40.0 && many.right() <= 300.0);
        });
    }

    #[test]
    fn buttons_have_the_size_they_ask_for() {
        Bench::new(900.0, 400.0).frame(vec![], |ui| {
            let size = |r: Response| r.rect.size();
            assert_eq!(size(pill(ui, Some(Icon::Play), "", Fill::Glass, 38.0)), vec2(38.0, 38.0));
            assert_eq!(size(icon_button(ui, Icon::Play, 28.0, "Play")), vec2(28.0, 28.0));
            assert_eq!(size(pill_sized(ui, None, "Play", Fill::Primary, 44.0, 200.0)), vec2(200.0, 44.0));
            let (bare, iconic) = (size(pill(ui, None, "Play", Fill::Plain, 30.0)), size(pill(ui, Some(Icon::Play), "Play", Fill::Plain, 30.0)));
            assert!((iconic.x - bare.x - 23.0).abs() < 0.01, "a 17 point icon and the 6 behind it");
            assert_eq!(size(chip(ui, "Play", false)).y, 34.0);
            let mut text = String::new();
            ui.vertical(|ui| {
                text_box(ui, &mut text, "Find", 190.0);
                assert_eq!(ui.min_rect().size(), vec2(190.0, 34.0));
            });
        });
    }

    #[test]
    fn a_button_that_is_off_cannot_be_clicked() {
        for (enabled, want) in [(true, 1), (false, 0)] {
            let mut clicks = 0;
            Bench::new(300.0, 100.0).click(pos2(20.0, 20.0), |ui| {
                clicks += usize::from(ui.add_enabled_ui(enabled, |ui| pill(ui, None, "Trim", Fill::Glass, 40.0)).inner.clicked());
            });
            assert_eq!(clicks, want);
        }
    }

    #[test]
    fn the_refresh_button_and_its_ring_share_a_place() {
        let place = |syncing| {
            let mut rect = Rect::NOTHING;
            Bench::new(600.0, 200.0).frame(vec![], |ui| {
                rect = ui.horizontal(|ui| sync_refresh_control(ui, syncing, "Again", &mut Vec::new())).response.rect;
            });
            rect
        };
        assert_eq!(place(true), place(false));
        let mut acts = Vec::new();
        Bench::new(600.0, 200.0).click(pos2(582.0, 18.0), |ui| {
            ui.horizontal(|ui| sync_refresh_control(ui, false, "Again", &mut acts));
        });
        assert!(matches!(acts[..], [Action::RefreshGames]));
    }
}
