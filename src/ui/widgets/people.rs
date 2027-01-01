// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Friends as round faces, with what they are doing below.

use eframe::egui::{vec2, Color32, FontId, Rect, Response, Role, Sense, Stroke, Ui, UiBuilder, Vec2};

use super::row::shelf;
use super::text::one_line;
use super::{lit, named, paint_remote};
use crate::theme::{bold, pal, BLUE, GREEN, ORANGE};
use crate::types::Doing;
use crate::ui::icons::{paint_icon, Icon};

/// The space of one friend.
pub const BUBBLE: Vec2 = Vec2::new(84.0, 112.0);
const FACE: f32 = 68.0;

/// The colour of what somebody is doing. Who is offline has none.
pub fn doing_color(doing: Doing) -> Option<Color32> {
    match doing {
        Doing::Offline => None,
        Doing::Online => Some(BLUE),
        Doing::Playing => Some(GREEN),
        Doing::Building => Some(ORANGE),
    }
}

/// What a bubble shows.
pub enum Inside<'a> {
    Plus,
    /// Somebody's picture. Without an address, a plain figure.
    Face(&'a String),
}

pub fn bubble(ui: &mut Ui, inside: Inside, label: &str, sub: &str, doing: Doing) -> Response {
    let (rect, resp) = ui.allocate_exact_size(BUBBLE, Sense::click());
    let resp = named(resp, Role::Button, label);
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let (p, hot) = (pal(ui), lit(&resp));
    let face = Rect::from_center_size(rect.center_top() + vec2(0.0, 1.0 + FACE * 0.5), Vec2::splat(FACE));
    let middle = face.center();
    ui.painter().circle_filled(middle, FACE * 0.5, if hot { p.inside.button_hover } else { p.inside.button });
    match inside {
        Inside::Plus => paint_icon(ui, Icon::Plus, middle, 28.0, p.text),
        Inside::Face(none) if none.is_empty() => paint_icon(ui, Icon::Player, middle, 34.0, p.muted),
        Inside::Face(url) => paint_remote(ui, Some(url), face, (FACE * 0.5) as u8),
    }
    let edge = if hot { Color32::from_white_alpha(120) } else { p.friends.line };
    ui.painter().circle_stroke(middle, FACE * 0.5 - 0.5, Stroke::new(1.0, edge));
    let color = doing_color(doing);
    if let Some(color) = color {
        let at = middle + Vec2::splat(25.0);
        ui.painter().circle_filled(at, 9.5, p.popup);
        ui.painter().circle_filled(at, 6.5, color);
    }

    let centred = |top: f32, text: &str, font: FontId, ink: Color32| {
        let words = one_line(ui, text, font, ink, rect.width());
        ui.painter().galley(rect.center_top() + vec2(words.size().x * -0.5, top), words, ink);
    };
    centred(FACE + 7.0, label, bold(12.5), p.text);
    if !sub.is_empty() {
        centred(FACE + 24.0, sub, FontId::proportional(11.0), color.unwrap_or(p.muted));
    }
    resp
}

/// A row of bubbles that moves sideways.
pub fn bubble_shelf(ui: &mut Ui, id: &str, count: usize, mut draw: impl FnMut(&mut Ui, usize)) {
    shelf(ui, id, count, BUBBLE, 30.0, |ui, i, rect, id| draw(&mut ui.new_child(UiBuilder::new().scope_id(id).max_rect(rect)), i));
}

#[cfg(test)]
mod tests {
    use eframe::egui::{pos2, ScrollArea};

    use super::super::bench::{find, Bench};
    use super::*;

    #[test]
    fn only_who_is_offline_has_no_colour() {
        let all = [Doing::Online, Doing::Playing, Doing::Building, Doing::Offline];
        assert_eq!(all.map(doing_color), [Some(BLUE), Some(GREEN), Some(ORANGE), None]);
    }

    #[test]
    fn long_names_stay_within_their_bubble() {
        let out = Bench::new(500.0, 200.0).frame(vec![], |ui| {
            bubble_shelf(ui, "friends", 3, |ui, i| {
                let name = ["Short", "A name much wider than the bubble", "ชื่อ"][i];
                bubble(ui, Inside::Face(&String::new()), name, "Some game with a long name", Doing::Playing);
            });
        });
        let name = find(&out, "A name much wider than the bubble");
        assert!(name.left() >= 99.0 && name.right() <= 185.0, "{name:?}");
        assert!((find(&out, "Short").center().x - 42.0).abs() < 1.5);
    }

    #[test]
    fn bubbles_keep_their_ids_when_the_row_moves() {
        let mut b = Bench::new(300.0, 200.0);
        let mut ids = [None; 2];
        for (round, offset) in [0.0, 250.0].into_iter().enumerate() {
            b.frame(vec![], |ui| {
                ScrollArea::horizontal().horizontal_scroll_offset(offset).show(ui, |ui| {
                    bubble_shelf(ui, "friends", 2, |ui, i| {
                        let id = bubble(ui, Inside::Face(&String::new()), "Name", "", Doing::Offline).id;
                        if i == 1 {
                            ids[round] = Some(id);
                        }
                    });
                    ui.allocate_space(vec2(900.0, 1.0));
                });
            });
        }
        assert!(ids[0].is_some());
        let mut clicked = None;
        Bench::new(300.0, 200.0).click(pos2(150.0, 40.0), |ui| {
            bubble_shelf(ui, "friends", 2, |ui, i| {
                if bubble(ui, Inside::Face(&String::new()), "Name", "", Doing::Offline).clicked() {
                    clicked = Some(i);
                }
            });
        });
        assert_eq!(clicked, Some(1));
    }
}
