// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Everything that is tried on: what it costs together, buying it, and moving it around.

use eframe::egui::{
    self, pos2, vec2, Align, CursorIcon, FontId, Layout, Rect, RichText, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo,
};

use super::price;
use crate::api::format_commas;
use crate::app::DxmApp;
use crate::shop::{Cost, Item, Key, Tried, Wish, AT_ONCE};
use crate::theme::{bold, card_frame, pal, BLUE, GREEN, ORANGE};
use crate::types::{Action, AvatarLook, Page};
use crate::ui::icons::{icon as icon_space, Icon};
use crate::ui::page_avatar::adjust::adjuster;
use crate::ui::widgets::*;
use crate::wardrobe::{is_adjustable, Fit};

const ROW_H: f32 = 64.0;

impl DxmApp {
    pub(super) fn checkout(&self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let tried = &self.shop.tried;
        if tried.items.is_empty() {
            notice(ui, Icon::Bag, "Nothing tried on", "Click something in the shop to see it on your avatar.");
            return;
        }
        card_frame(ui, 18).wide(ui, |ui| {
            self.sum(ui, acts);
            ui.add_space(8.0);
            self.ways_to_buy(ui, acts);
        });
        ui.add_space(14.0);
        for item in &tried.items {
            row(ui, item, true, tried, acts);
        }
        ui.add_space(6.0);
        hint(ui, "This is what you try on. Your avatar on Roblox stays as it is until you put something on for good.");
    }

    fn sum(&self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let (tried, p) = (&self.shop.tried, pal(ui));
        let left: Vec<&Item> = tried.to_buy().collect();
        ui.horizontal_wrapped(|ui| {
            match tried.total() {
                _ if left.is_empty() => {
                    icon_space(ui, Icon::Check, 24.0, GREEN);
                    ui.label(RichText::new("You have all of it").font(bold(20.0)));
                }
                Some(0) => price(ui, Cost::Free, 24.0),
                Some(sum) => price(ui, Cost::Robux(sum), 24.0),
                None => {
                    ui.label(RichText::new("Some of it isn't for sale").font(bold(18.0)));
                }
            }
            if !left.is_empty() {
                let word = if left.len() == 1 { "for 1 item".to_owned() } else { format!("for {} items", left.len()) };
                ui.label(RichText::new(word).color(p.muted));
            }
            if self.shop.checking {
                loader(ui, 18.0);
                ui.label(muted(ui, "Checking today's prices", 12.5));
            }
        });
        if let (Some(sum), Some(robux)) = (tried.total(), self.me.as_ref().and_then(|me| me.robux)) {
            if sum > robux {
                ui.horizontal_wrapped(|ui| {
                    let short = format!("You have {} Robux, {} too few.", format_commas(robux), format_commas(sum - robux));
                    ui.label(RichText::new(short).color(ORANGE));
                    if pill(ui, None, "Where Robux cost the least", Fill::Plain, 28.0).clicked() {
                        acts.push(Action::Go(Page::Robux));
                    }
                });
            } else if sum > 0 {
                ui.label(RichText::new(format!("You have {} Robux. {} will be left.", format_commas(robux), format_commas(robux - sum))).color(p.muted));
            }
        }
    }

    fn ways_to_buy(&self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let tried = &self.shop.tried;
        if tried.to_buy().next().is_none() {
            if pill(ui, Some(Icon::Shirt), "Put it on your avatar", Fill::Primary, 42.0).clicked() {
                acts.push(Action::Shop(Wish::Keep));
            }
            return;
        }
        let sold: Vec<Key> = tried.to_buy().filter(|item| item.sold_in_games()).map(|item| item.key).collect();
        if self.shop.store.is_none() || sold.is_empty() {
            hint(ui, "Roblox sells each of these on its own page. The button beside an item opens it.");
            return;
        }
        let some = sold[..sold.len().min(AT_ONCE)].to_vec();
        let label = match (some.len(), sold.len()) {
            (1, 1) => "Buy it".to_owned(),
            (n, all) if n == all => format!("Buy {n} items"),
            (n, _) => format!("Buy the first {n}"),
        };
        if pill(ui, Some(Icon::Robux), &label, Fill::Primary, 42.0).on_hover_text("Roblox asks you to confirm before you pay").clicked() {
            acts.push(Action::Shop(Wish::Buy(some)));
        }
        ui.add_space(4.0);
        hint(
            ui,
            "This opens DXMproject's own game, where Roblox shows all of them in one window. The prices are the same as on \
             roblox.com, and DXMproject gets a share of them. What is free is on its own page.",
        );
    }

    /// The sliders for what is tried on. The same can be done with the handles on the avatar.
    pub(super) fn fitting(&mut self, ui: &mut Ui, look: Option<&AvatarLook>, acts: &mut Vec<Action>) {
        let shop = &mut self.shop;
        let all: Vec<(u64, String, String)> =
            shop.tried.adjustable().map(|(piece, item)| (piece.id, piece.name.clone(), item.picture.clone())).collect();
        if !all.iter().any(|(id, ..)| Some(*id) == shop.fitting.item) {
            shop.fitting.item = all.last().map(|(id, ..)| *id);
        }
        let worn = look.and_then(|look| look.worn.iter().find(|a| Some(a.id) == shop.fitting.item));
        let Some(worn) = worn else {
            notice(ui, Icon::Sliders, "Nothing to adjust", "Try on a hat, glasses or another accessory. Roblox lets you adjust all of them except hair and what sits on the waist.");
            return;
        };
        if all.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(8.0);
                for (id, name, picture) in &all {
                    if tile(ui, name, picture, Some(*id) == shop.fitting.item).clicked() {
                        shop.fitting.item = Some(*id);
                    }
                }
            });
            ui.add_space(12.0);
        }
        card_frame(ui, 12).wide(ui, |ui| {
            let room = ui.available_width() - 14.0;
            line(ui, ui.cursor().min + vec2(14.0, 6.0), &worn.name, bold(16.0), pal(ui).text, room);
            ui.add_space(30.0);
            if let Some(fit) = adjuster(ui, worn, &mut shop.fitting) {
                acts.push(Action::Shop(Wish::Fit(worn.id, fit)));
            }
        });
        // "Apply" was clicked.
        if shop.fitting.item.is_none() {
            acts.push(Action::Shop(Wish::Back));
        }
        ui.add_space(8.0);
        hint(ui, "The coloured handles on your avatar do the same. Everything moves while you drag.");
    }
}

fn tile(ui: &mut Ui, name: &str, picture: &String, chosen: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::Tab, true, chosen, name));
    let p = pal(ui);
    ui.painter().rect_filled(rect, 14, if resp.hovered() || resp.has_focus() { p.inside.hover } else { p.inside.waiting });
    paint_remote(ui, Some(picture), rect.shrink(4.0), 11);
    if chosen {
        ui.painter().rect_stroke(rect, 14, Stroke::new(2.0, BLUE), StrokeKind::Inside);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(name)
}

fn cost_in_words(item: &Item) -> String {
    match item.cost {
        _ if item.owned => "You have this".to_owned(),
        Cost::Robux(n) => format!("{} Robux", format_commas(n)),
        other => other.label(),
    }
}

/// One item on a line of its own. With `buttons` it can be changed, taken off and bought.
pub fn row(ui: &mut Ui, item: &Item, buttons: bool, tried: &Tried, acts: &mut Vec<Action>) {
    let p = pal(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    ui.add_space(6.0);
    if !ui.is_rect_visible(rect) {
        return;
    }
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, &item.name));
    let hot = resp.hovered() || resp.has_focus();
    ui.painter().rect_filled(rect, 16, if hot { p.inside.hover } else { p.inside.tile });
    let picture = Rect::from_min_size(rect.min + Vec2::splat(6.0), Vec2::splat(ROW_H - 12.0));
    ui.painter().rect_filled(picture, 12, p.inside.waiting);
    paint_remote(ui, Some(&item.picture), picture, 12);

    let mut right = rect.right() - 12.0;
    let mut clicked = resp.on_hover_cursor(CursorIcon::PointingHand).clicked().then_some(Wish::Open(item.key));
    if buttons {
        let side = UiBuilder::new().id_salt(("tried", item.key)).max_rect(rect.shrink2(vec2(12.0, 0.0)));
        let mut side = ui.new_child(side.layout(Layout::right_to_left(Align::Center)));
        side.spacing_mut().item_spacing.x = 6.0;
        if icon_button(&mut side, Icon::Close, 34.0, "Take it off").clicked() {
            clicked = Some(Wish::Try(item.clone()));
        }
        if icon_button(&mut side, Icon::Out, 34.0, "Its page on roblox.com").clicked() {
            acts.push(Action::OpenUrl(item.key.link()));
            clicked = None;
        }
        if let Some(piece) = item.wearable().find(|piece| is_adjustable(piece.kind)) {
            let moved = tried.fits.iter().any(|(id, fit)| *id == piece.id && *fit != Fit::default());
            if pill(&mut side, Some(Icon::Sliders), if moved { "Adjusted" } else { "Adjust" }, Fill::Glass, 34.0).clicked() {
                clicked = Some(Wish::Adjust(piece.id));
            }
        }
        right = side.min_rect().left() - 10.0;
    }
    let (x, color) = (picture.right() + 12.0, if item.owned { GREEN } else { p.muted });
    line(ui, pos2(x, rect.top() + 13.0), &item.name, bold(14.0), p.text, right - x);
    line(ui, pos2(x, rect.top() + 34.0), &cost_in_words(item), FontId::proportional(12.5), color, right - x);
    if let Some(wish) = clicked {
        acts.push(Action::Shop(wish));
    }
}
