// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What somebody wears and the badges they earned, in rows that move sideways.

use eframe::egui::{self, pos2, vec2, Color32, FontId, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2};

use crate::api::format_commas;
use crate::theme::{accent_color, bold, card_frame_of, pal, GREEN};
use crate::types::{Action, Badge, Wearable};
use crate::ui::icons::{paint_icon, Icon};
use crate::ui::people::text_width;
use crate::ui::widgets::{line, lit, muted, named, paint_remote, shelf, verified_mark};

const ITEM: Vec2 = vec2(134.0, 192.0);
const BADGE: Vec2 = vec2(134.0, 168.0);
/// From the top of a card to the middle of its picture, where the arrows of the row go.
const ARROWS: f32 = 65.0;

fn item_link(id: u64) -> String {
    format!("https://www.roblox.com/catalog/{id}")
}

fn badge_link(id: u64) -> String {
    format!("https://www.roblox.com/badges/{id}")
}

/// `None` is no price: not for sale, or the catalogue didn't say.
fn price_text(price: Option<u64>) -> Option<String> {
    Some(match price? {
        0 => "Free".into(),
        n => format_commas(n),
    })
}

pub(super) fn worn(ui: &mut Ui, items: &[Wearable], acts: &mut Vec<Action>) {
    shelf(ui, "worn", items.len(), ITEM, ARROWS, |ui, i, rect, id| {
        let (item, p) = (&items[i], pal(ui));
        let resp = tile(ui, rect, id, &item.name);
        let picture = Rect::from_min_size(rect.min + vec2(12.0, 10.0), Vec2::splat(110.0));
        ui.painter().rect_filled(picture, 12, p.inside.waiting);
        paint_remote(ui, Some(&item.picture), picture, 12);
        let (left, room) = (rect.left() + 10.0, ITEM.x - 20.0);
        line(ui, pos2(left, rect.top() + 127.0), &item.name, bold(12.5), p.text, room);
        line(ui, pos2(left, rect.top() + 145.0), &item.kind.name, FontId::proportional(11.0), p.muted, room);
        let price = price_text(item.price);
        let mid = rect.top() + 174.0;
        match (&price, item.price) {
            (Some(text), Some(1..)) => {
                let gold = if ui.visuals().dark_mode { Color32::from_rgb(0xF5, 0xC2, 0x42) } else { Color32::from_rgb(0xB8, 0x7E, 0x08) };
                paint_icon(ui, Icon::Robux, pos2(left + 6.0, mid), 15.0, gold);
                line(ui, pos2(left + 16.0, mid - 8.0), text, bold(12.5), p.text, room - 16.0);
            }
            (Some(text), _) => _ = line(ui, pos2(left, mid - 8.0), text, bold(12.0), GREEN, room),
            (None, _) => {}
        }
        let resp = resp.on_hover_ui(|ui| {
            about(ui, &item.name, &item.kind.name);
            if !item.creator.name.is_empty() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("By {}", item.creator.name)).size(12.5));
                    if item.creator.verified {
                        verified_mark(ui, "Creator", 13.0);
                    }
                });
            }
            if let Some(text) = price {
                let text = if item.price == Some(0) { text } else { format!("{text} Robux") };
                ui.label(RichText::new(text).size(12.5));
            }
        });
        if resp.clicked() {
            acts.push(Action::OpenUrl(item_link(item.id)));
        }
    });
}

pub(super) fn badges(ui: &mut Ui, badges: &[Badge], acts: &mut Vec<Action>) {
    shelf(ui, "badges", badges.len(), BADGE, ARROWS, |ui, i, rect, id| {
        let (badge, p) = (&badges[i], pal(ui));
        let resp = tile(ui, rect, id, &badge.name);
        let center = pos2(rect.center().x, rect.top() + 60.0);
        ui.painter().circle_filled(center, 46.0, p.inside.waiting);
        paint_remote(ui, Some(&badge.picture), Rect::from_center_size(center, Vec2::splat(86.0)), 43);
        let room = BADGE.x - 20.0;
        let centred = |y: f32, text: &str, font: FontId, color: Color32| {
            let left = rect.center().x - text_width(ui, text, font.clone()).min(room) * 0.5;
            line(ui, pos2(left, rect.top() + y), text, font, color, room);
        };
        centred(117.0, &badge.name, bold(12.5), p.text);
        let date = if badge.earned.is_empty() { "Badge" } else { &badge.earned };
        centred(137.0, date, FontId::proportional(11.0), p.muted);
        let resp = resp.on_hover_ui(|ui| {
            about(ui, &badge.name, &badge.about);
            if !badge.earned.is_empty() {
                ui.label(RichText::new(format!("Earned {}", badge.earned)).size(12.5));
            }
        });
        if resp.clicked() {
            acts.push(Action::OpenUrl(badge_link(badge.id)));
        }
    });
}

/// The start of a hover box.
fn about(ui: &mut Ui, name: &str, text: &str) {
    ui.set_max_width(240.0);
    ui.label(RichText::new(name).font(bold(13.0)));
    if !text.is_empty() {
        ui.label(muted(ui, text, 12.5));
    }
}

/// An empty card that can be clicked as a whole.
fn tile(ui: &mut Ui, rect: Rect, id: egui::Id, name: &str) -> Response {
    let p = pal(ui);
    let mut inside = ui.new_child(UiBuilder::new().scope_id(id).max_rect(rect));
    let card = card_frame_of(ui, 0, p.profile);
    let resp = card.show(&mut inside, |ui| ui.allocate_exact_size(rect.size(), Sense::click())).inner.1;
    let resp = named(resp, egui::Role::Button, name);
    if lit(&resp) {
        ui.painter().rect_stroke(rect, p.radius, Stroke::new(1.5, accent_color(ui)), StrokeKind::Inside);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::widgets::bench::Bench;

    #[test]
    fn links_and_prices() {
        assert_eq!(item_link(7), "https://www.roblox.com/catalog/7");
        assert_eq!(badge_link(7), "https://www.roblox.com/badges/7");
        assert_eq!((price_text(None), price_text(Some(0))), (None, Some("Free".into())));
    }

    fn twelve() -> Vec<Badge> {
        (0..12).map(|id| Badge { id, name: format!("{id}, longer than its card is wide"), ..Default::default() }).collect()
    }

    #[test]
    fn a_click_on_a_card_opens_its_page() {
        let (list, mut acts) = (twelve(), vec![]);
        Bench::new(760.0, 300.0).click(pos2(150.0 + 67.0, 60.0), |ui| badges(ui, &list, &mut acts));
        assert!(matches!(&acts[..], [Action::OpenUrl(url)] if *url == badge_link(1)));
    }

    #[test]
    fn an_arrow_moves_the_row_and_opens_nothing() {
        for width in [1200.0, 760.0] {
            let (list, mut acts) = (twelve(), vec![]);
            let mut bench = Bench::new(width, 300.0);
            let mut draw = |ui: &mut Ui| {
                badges(ui, &list, &mut acts);
                assert!(ui.min_rect().right() <= width, "the row pushes the page wider");
            };
            bench.click(pos2(width - 24.0, ARROWS), &mut draw);
            bench.settle(&mut draw);
            bench.click(pos2(80.0, 140.0), &mut draw);
            assert!(matches!(&acts[..], [Action::OpenUrl(_)]), "only the card was clicked");
            assert!(!matches!(&acts[..], [Action::OpenUrl(url)] if *url == badge_link(0)), "the row has moved");
        }
    }
}
