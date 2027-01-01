// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The grid of pictures that outfits and items are picked from.

use eframe::egui::{self, pos2, vec2, FontId, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::theme::{bold, pal, BLUE};
use crate::ui::icons::{paint_icon, Icon};
use crate::ui::widgets::*;

const GAP: f32 = 12.0;
const WIDTH: f32 = 128.0;
/// Room for the two lines of text below the picture.
const CAPTION: f32 = 48.0;

/// What a tile shows.
pub(super) struct Face<'a> {
    pub picture: &'a String,
    pub name: &'a str,
    pub about: String,
    /// Framed in blue, with a check mark.
    pub marked: bool,
}

/// How many tiles go in a line, and how wide they are to fill it.
fn columns(room: f32) -> (usize, f32) {
    let n = ((room + GAP) / (WIDTH + GAP)).round().max(2.0);
    (n as usize, ((room + GAP) / n - GAP).floor())
}

/// Draws the tiles that can be seen and keeps the space of the others. Each one that is drawn is
/// handed to `each`, which knows what clicks on it do.
pub(super) fn tiles<'a, T>(
    ui: &mut Ui,
    items: &'a [T],
    face: impl Fn(&'a T) -> Face<'a>,
    mut each: impl FnMut(&'a T, egui::Response),
) {
    let (columns, width) = columns(ui.available_width());
    let size = vec2(width, width + CAPTION);
    let step = size + Vec2::splat(GAP);
    let lines = items.len().div_ceil(columns);
    let height = (lines as f32 * step.y - GAP).max(0.0);
    let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());

    // One line more on both sides, so that the Tab key can walk on to what is out of sight.
    let seen = ui.clip_rect();
    let first = (((seen.top() - all.top()) / step.y) as usize).saturating_sub(1);
    let last = (((seen.bottom() - all.top()) / step.y).ceil() as usize + 1).min(lines);
    for (i, item) in items.iter().enumerate().take(last * columns).skip(first * columns) {
        let at = vec2((i % columns) as f32 * step.x, (i / columns) as f32 * step.y);
        let rect = Rect::from_min_size(all.min + at, size);
        let resp = ui.interact(rect, ui.scope_id().with(("tile", i)), Sense::click());
        let face = face(item);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), face.marked, face.name));
        if resp.gained_focus() {
            resp.scroll_to_me(None);
        }
        if ui.is_rect_visible(rect) {
            paint(ui, rect, &face, resp.hovered() || resp.has_focus());
        }
        each(item, resp.on_hover_cursor(egui::CursorIcon::PointingHand));
    }
}

fn paint(ui: &Ui, rect: Rect, face: &Face, hot: bool) {
    let p = pal(ui);
    ui.painter().rect_filled(rect, 18, if hot { p.inside.button_hover } else { p.inside.tile });
    let picture = Rect::from_min_size(rect.min + Vec2::splat(6.0), Vec2::splat(rect.width() - 12.0));
    ui.painter().rect_filled(picture, 13, p.inside.waiting);
    paint_remote(ui, Some(face.picture), picture, 13);

    let (x, y, room) = (rect.left() + 10.0, picture.bottom() + 6.0, rect.width() - 20.0);
    line(ui, pos2(x, y), face.name, bold(12.5), p.text, room);
    line(ui, pos2(x, y + 17.0), &face.about, FontId::proportional(11.5), p.muted, room);
    if face.marked {
        ui.painter().rect_stroke(rect, 18, Stroke::new(2.0, BLUE), StrokeKind::Inside);
        let disc = picture.right_top() + vec2(-14.0, 14.0);
        ui.painter().circle_filled(disc, 11.0, BLUE);
        paint_icon(ui, Icon::Check, disc, 15.0, egui::Color32::WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::page_avatar::tests::frames;

    #[test]
    fn tiles_fill_the_line() {
        for (room, n, w) in [(268.0, 2, 128.0), (288.0, 2, 138.0), (416.0, 3, 130.0), (708.0, 5, 132.0), (728.0, 5, 136.0)] {
            assert_eq!(columns(room), (n, w), "{room}");
        }
        for room in 200..=1200 {
            let (n, w) = columns(room as f32);
            let used = n as f32 * (w + GAP) - GAP;
            assert!(n >= 2 && used <= room as f32 && used > room as f32 - n as f32, "{room}: {n} of {w}");
        }
    }

    #[test]
    fn only_tiles_in_sight_are_drawn() {
        let names: Vec<String> = (0..1000).map(|i| format!("Hat {i}")).collect();
        let (mut drawn, mut height) = (Vec::new(), 0.0);
        frames(vec2(708.0, 700.0), |ui| {
            drawn.clear();
            egui::ScrollArea::vertical().show(ui, |ui| {
                let face = |name| Face { picture: name, name, about: "Hat".to_owned(), marked: name == "Hat 1" };
                tiles(ui, &names, face, |name, _| drawn.push(name.clone()));
                height = ui.min_size().y;
            });
        });
        // Four lines reach into the window, and one more waits for the Tab key.
        assert!(drawn.len() <= 25 && drawn.starts_with(&names[..20]), "{}", drawn.len());
        assert_eq!(height, 200.0 * (132.0 + CAPTION + GAP) - GAP);
    }

    #[test]
    fn an_empty_list_takes_no_space() {
        frames(vec2(400.0, 400.0), |ui| {
            tiles::<String>(ui, &[], |_| unreachable!(), |_, _| unreachable!());
            assert_eq!(ui.min_size().y, 0.0);
        });
    }
}
