// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The cards on the shelves. A click puts the thing on the avatar, or takes it off again, and
//! "Details" opens it, as in Roblox's own program.

use eframe::egui::{
    self, vec2, Align2, Color32, CursorIcon, FontId, Id, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
};

use super::GAP;
use crate::shop::{Cost, Item, Style, Tried, Wish};
use crate::theme::{bold, compact, pal, BLUE, ORANGE};
use crate::types::Action;
use crate::ui::icons::{paint_icon, Icon};
use crate::ui::widgets::{grid, line, loader, paint_remote, pill, remark, Fill};

const USUAL_WIDTH: f32 = 150.0;
/// Below the picture: name, maker, price.
const CAPTION: f32 = 68.0;
/// The same below a whole avatar: name and price.
const SHORT_CAPTION: f32 = 48.0;

/// How many cards go side by side, and how wide they are to fill the line.
pub fn fit(room: f32) -> (usize, f32) {
    let n = ((room + GAP) / (USUAL_WIDTH + GAP)).round().max(1.0);
    (n as usize, ((room + GAP) / n - GAP).floor())
}

pub fn item_cell(width: f32) -> Vec2 {
    vec2(width, width + CAPTION)
}

pub fn style_cell(width: f32) -> Vec2 {
    vec2(width, (width * 1.38).floor() + SHORT_CAPTION)
}

pub fn item_grid(ui: &mut Ui, items: &[Item], tried: &Tried, acts: &mut Vec<Action>) {
    let (cols, width) = fit(ui.available_width());
    grid(ui, cols, items.len(), item_cell(width), |ui, i, rect, id| item_card(ui, &items[i], tried.has(items[i].key), rect, id, acts));
}

pub fn waiting_grid(ui: &mut Ui, rows: usize, cell: impl Fn(f32) -> Vec2) {
    let (cols, width) = fit(ui.available_width());
    grid(ui, cols, cols * rows, cell(width), |ui, _, rect, _| {
        let picture = Rect::from_min_max(rect.min, rect.max - vec2(0.0, SHORT_CAPTION));
        ui.painter().rect_filled(picture, 18, pal(ui).inside.waiting);
    });
}

/// Ends a list that goes on: asks for more as soon as it can be seen. True when it is time to.
pub fn more_below(ui: &mut Ui, loading: bool, error: Option<&String>) -> bool {
    ui.add_space(GAP);
    let end = ui.vertical_centered(|ui| match error {
        Some(e) if !loading => {
            remark(ui, e.clone());
            pill(ui, Some(Icon::Refresh), "Try again", Fill::Glass, 38.0)
        }
        _ => loader(ui, 26.0),
    });
    !loading && if error.is_some() { end.inner.clicked() } else { ui.is_rect_visible(end.response.rect) }
}

/// What a card has in common with every other one.
struct Face {
    resp: Response,
    /// Where the picture goes. It rises a little under the mouse.
    picture: Rect,
    /// "Details", while it can be seen.
    details: Option<Response>,
    hot: bool,
}

fn face(ui: &mut Ui, name: &str, chosen: bool, rect: Rect, picture: Vec2, id: Id) -> Face {
    let p = pal(ui);
    let resp = ui.interact(rect, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, chosen, name));
    let still = Rect::from_min_size(rect.min, picture);
    // On top of the card, so that it is the one that gets the click.
    let strip = Rect::from_min_max(still.left_bottom() + vec2(8.0, -38.0), still.right_bottom() - vec2(8.0, 8.0));
    let details = ui.interact(strip, id.with("details"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    details.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Details: {name}")));
    let hot = resp.hovered() || resp.has_focus() || details.hovered() || details.has_focus();
    let lift = ui.ctx().animate_bool_with_time(id.with("lift"), hot, 0.12);
    let picture = still.translate(vec2(0.0, lift * -3.0));
    ui.painter().rect_filled(picture, 18, if hot { p.inside.button_hover } else { p.inside.waiting });
    Face { resp, picture, details: (hot || chosen).then_some(details), hot }
}

/// Goes over the picture.
fn finish(ui: &Ui, face: &Face, chosen: bool) {
    if chosen {
        ui.painter().rect_stroke(face.picture, 18, Stroke::new(2.5, BLUE), StrokeKind::Inside);
        let corner = face.picture.right_top() + vec2(-18.0, 18.0);
        ui.painter().circle_filled(corner, 11.0, BLUE);
        paint_icon(ui, Icon::Check, corner, 15.0, Color32::WHITE);
    }
    let Some(details) = &face.details else { return };
    let strip = Rect::from_min_max(face.picture.left_bottom() + vec2(8.0, -38.0), face.picture.right_bottom() - vec2(8.0, 8.0));
    let lit = details.hovered() || details.has_focus();
    ui.painter().rect_filled(strip, 15, if lit { BLUE } else { Color32::from_rgba_unmultiplied(16, 21, 32, 215) });
    ui.painter().text(strip.center(), Align2::CENTER_CENTER, "Details", bold(12.5), Color32::WHITE);
}

fn cost_line(ui: &Ui, at: egui::Pos2, cost: Cost, room: f32) {
    let p = pal(ui);
    let mut x = 0.0;
    if matches!(cost, Cost::Robux(_)) {
        paint_icon(ui, Icon::Robux, at + vec2(8.0, 8.5), 16.0, p.text);
        x = 19.0;
    }
    let color = if cost == Cost::NotSold { p.muted } else { p.text };
    line(ui, at + vec2(x, 0.0), &cost.label(), bold(13.5), color, room - x);
}

pub fn item_card(ui: &mut Ui, item: &Item, tried: bool, rect: Rect, id: Id, acts: &mut Vec<Action>) {
    let p = pal(ui);
    let face = face(ui, &item.name, tried, rect, Vec2::splat(rect.width()), id);
    paint_remote(ui, Some(&item.picture), face.picture.shrink(8.0), 12);
    if item.picture.is_empty() {
        paint_icon(ui, Icon::Photo, face.picture.center(), 30.0, p.muted.gamma_multiply(0.5));
    }
    if let Some((_, left)) = item.stock {
        let text = if left > 0 { format!("{} left", compact(left)) } else { "Limited".to_owned() };
        let words = ui.painter().layout_no_wrap(text, bold(11.0), Color32::WHITE);
        let badge = Rect::from_min_size(face.picture.min + Vec2::splat(9.0), words.size() + vec2(14.0, 7.0));
        ui.painter().rect_filled(badge, 10, Color32::from_black_alpha(170));
        ui.painter().galley(badge.center() - words.size() * 0.5, words, ORANGE);
    }
    finish(ui, &face, tried);

    let (at, room) = (rect.min + vec2(2.0, rect.width() + 8.0), rect.width() - 4.0);
    line(ui, at, &item.name, bold(13.0), p.text, room);
    let used = line(ui, at + vec2(0.0, 18.0), &item.maker.name, FontId::proportional(11.5), p.muted, room - 18.0);
    if item.maker.verified {
        paint_icon(ui, Icon::Verified, at + vec2(used + 10.0, 25.5), 13.0, BLUE);
    }
    cost_line(ui, at + vec2(0.0, 37.0), item.cost, room);

    let open = Action::Shop(Wish::Open(item.key));
    if face.details.is_some_and(|details| details.clicked()) {
        acts.push(open);
    } else if face.resp.clicked() {
        // What can't be seen on an avatar can only be looked at.
        acts.push(if item.can_be_tried() { Action::Shop(Wish::Try(item.clone())) } else { open });
    }
}

/// A whole avatar. `busy`: it is being looked into, as it was just clicked.
pub fn style_card(ui: &mut Ui, style: &Style, tried: bool, busy: bool, rect: Rect, id: Id, acts: &mut Vec<Action>) {
    let p = pal(ui);
    let high = rect.height() - SHORT_CAPTION;
    let face = face(ui, &style.name, tried, rect, vec2(rect.width(), high), id);
    paint_remote(ui, Some(&style.picture), face.picture, 18);
    if style.picture.is_empty() {
        paint_icon(ui, Icon::Player, face.picture.center(), 34.0, p.muted.gamma_multiply(0.5));
    }
    if busy && face.hot {
        ui.painter().rect_filled(face.picture, 18, Color32::from_black_alpha(90));
        ui.put(Rect::from_center_size(face.picture.center(), Vec2::splat(30.0)), |ui: &mut Ui| loader(ui, 30.0));
    }
    finish(ui, &face, tried);
    let (at, room) = (rect.min + vec2(2.0, high + 8.0), rect.width() - 4.0);
    line(ui, at, &style.name, bold(13.0), p.text, room);
    cost_line(ui, at + vec2(0.0, 19.0), style_cost(style), room);
    if face.details.is_some_and(|details| details.clicked()) {
        acts.push(Action::Shop(Wish::OpenStyle(style.id.clone())));
    } else if face.resp.clicked() {
        acts.push(Action::Shop(Wish::TryStyle(style.id.clone())));
    }
}

pub fn style_cost(style: &Style) -> Cost {
    match style.price {
        None => Cost::NotSold,
        Some(0) => Cost::Free,
        Some(n) => Cost::Robux(n),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_fill_the_line() {
        for room in 300..1300 {
            let (n, w) = fit(room as f32);
            let used = n as f32 * (w + GAP) - GAP;
            assert!(used <= room as f32 && used > room as f32 - n as f32 && (115.0..=240.0).contains(&w), "{room}: {n} of {w}");
        }
    }
}
