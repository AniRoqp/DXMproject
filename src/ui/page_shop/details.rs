// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Everything about one item, and about a whole avatar.

use eframe::egui::{vec2, CursorIcon, FontId, Label, RichText, Sense, Ui, Vec2};

use super::cards::{item_grid, style_cost};
use super::checkout::row;
use super::price;
use super::shelves::all;
use crate::api::format_commas;
use crate::app::DxmApp;
use crate::shop::{Cost, Item, Maker, Opened, Query, Wish};
use crate::theme::{bold, pal, BLUE, GREEN};
use crate::types::{Action, Outfit};
use crate::ui::icons::{icon as icon_space, Icon};
use crate::ui::widgets::*;
use crate::wardrobe;

/// The picture is not larger than this.
const PICTURE: f32 = 300.0;

impl DxmApp {
    pub(super) fn item_page(&self, ui: &mut Ui, open: &Opened, acts: &mut Vec<Action>) {
        let Some(item) = &open.item else {
            match &open.error {
                Some(e) => notice(ui, Icon::Search, "Could not open this item", e),
                None => {
                    ui.vertical_centered(|ui| loader(ui, 30.0));
                }
            }
            return;
        };
        beside_picture(ui, &item.picture, 1.0, |ui| {
            title(ui, &item.name);
            self.maker(ui, &item.maker, acts);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                price(ui, item.cost, 24.0);
                if item.owned {
                    ui.add_space(6.0);
                    icon_space(ui, Icon::Check, 18.0, GREEN);
                    ui.label(RichText::new("You have this").font(bold(13.5)).color(GREEN));
                }
            });
            ui.add_space(8.0);
            self.item_buttons(ui, item, acts);
            ui.add_space(8.0);
            facts(ui, item);
        });
        if !item.about.is_empty() {
            section(ui, "Description");
            ui.add(Label::new(muted(ui, &item.about, 13.5)).wrap());
        }
        section(ui, "More like this");
        match &open.similar {
            Some(similar) if similar.is_empty() => remark(ui, "Roblox has nothing to suggest."),
            Some(similar) => item_grid(ui, similar, &self.shop.tried, acts),
            None => match &open.error {
                Some(e) => remark(ui, e.clone()),
                None => {
                    loader(ui, 24.0);
                }
            },
        }
    }

    /// Who made it. Leads to everything else they sell.
    fn maker(&self, ui: &mut Ui, maker: &Maker, acts: &mut Vec<Action>) {
        if maker.name.is_empty() {
            return;
        }
        ui.horizontal(|ui| {
            let by = Label::new(RichText::new(format!("By {}", maker.name)).color(BLUE)).sense(Sense::click()).truncate();
            let by = ui.add(by).on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Everything they sell");
            if by.clicked() {
                let department = all(&self.shop.departments);
                acts.push(Action::Shop(Wish::Show(Query { maker: Some(maker.clone()), department, ..Query::default() })));
            }
            if maker.verified {
                verified_mark(ui, "creator", 15.0);
            }
        });
    }

    fn item_buttons(&self, ui: &mut Ui, item: &Item, acts: &mut Vec<Action>) {
        let store = self.shop.store.is_some() && item.sold_in_games();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(8.0);
            if let Some(wear) = self.wear(item)
                && pill(ui, Some(Icon::Shirt), "Put it on", Fill::Primary, 40.0).clicked()
            {
                acts.push(wear);
            }
            if store && pill(ui, Some(Icon::Robux), "Buy", Fill::Primary, 40.0).on_hover_text("Roblox asks you to confirm before you pay").clicked() {
                acts.push(Action::Shop(Wish::Buy(vec![item.key])));
            }
            if item.can_be_tried() {
                let tried = self.shop.tried.has(item.key);
                let (icon, label) = if tried { (Icon::Close, "Take it off") } else { (Icon::Shirt, "Try it on") };
                let fill = if tried || item.owned || store { Fill::Glass } else { Fill::Primary };
                if pill(ui, Some(icon), label, fill, 40.0).on_hover_text("Shows it on your avatar. Nothing is bought or changed.").clicked() {
                    acts.push(Action::Shop(Wish::Try(item.clone())));
                }
                if tried
                    && let Some((piece, _)) = self.shop.tried.adjustable().find(|(_, of)| of.key == item.key)
                    && pill(ui, Some(Icon::Sliders), "Adjust", Fill::Glass, 40.0).on_hover_text("Move, turn and resize it").clicked()
                {
                    acts.push(Action::Shop(Wish::Adjust(piece.id)));
                }
            }
            let label = match item.cost {
                _ if item.owned || item.in_games_only => "See it on Roblox",
                Cost::NotSold => "See it on Roblox",
                Cost::Free => "Get it on Roblox",
                Cost::Robux(_) => "Buy on Roblox",
            };
            if pill(ui, Some(Icon::Out), label, Fill::Glass, 40.0).on_hover_text("Opens its page on roblox.com in your browser").clicked() {
                acts.push(Action::OpenUrl(item.key.link()));
            }
            if let Some(on) = item.favorited {
                let (icon, tip) = if on { (Icon::Star, "Take it off your favorites") } else { (Icon::StarLine, "Add it to your favorites") };
                if icon_button(ui, icon, 40.0, tip).clicked() {
                    acts.push(Action::Shop(Wish::Favorite(item.key, !on)));
                }
            }
        });
        if store {
            hint(ui, "\"Buy\" opens DXMproject's own game, where Roblox sells it at the same price and gives DXMproject a share.");
        }
    }

    /// How something that is owned gets onto the avatar for good, unless it is there already.
    fn wear(&self, item: &Item) -> Option<Action> {
        if !item.owned {
            return None;
        }
        let look = self.wardrobe.look.as_ref()?;
        if item.can_be_tried() && item.wearable().all(|piece| wardrobe::wears(look, piece.id)) {
            return None;
        }
        match (item.asset(), item.outfit) {
            (Some(asset), _) if item.can_be_tried() => Some(Action::ToggleWorn(asset)),
            (None, Some(id)) => {
                let (name, picture) = (item.name.clone(), item.picture.clone());
                Some(Action::WearOutfit(Outfit { id, name, picture, own: false }))
            }
            _ => None,
        }
    }

    /// A whole avatar, and what it consists of.
    pub(super) fn style_page(&self, ui: &mut Ui, id: &str, acts: &mut Vec<Action>) {
        let Some(style) = self.shop.style(id) else {
            notice(ui, Icon::Player, "This avatar isn't there any more", "Go back and choose another one.");
            return;
        };
        let on = self.shop.tried.style.as_ref().is_some_and(|(tried, _)| tried == id);
        beside_picture(ui, &style.picture, 1.3, |ui| {
            title(ui, &style.name);
            self.maker(ui, &style.maker, acts);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                price(ui, style_cost(style), 24.0);
                ui.label(muted(ui, "for all of it", 13.5));
            });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(8.0);
                if on && pill(ui, None, "Checkout", Fill::Primary, 40.0).clicked() {
                    acts.push(Action::Shop(Wish::Checkout));
                }
                let (icon, label, fill) =
                    if on { (Icon::Close, "Take it off", Fill::Glass) } else { (Icon::Shirt, "Try it on", Fill::Primary) };
                if ui.add_enabled_ui(!self.shop.opening, |ui| pill(ui, Some(icon), label, fill, 40.0)).inner.clicked() {
                    acts.push(Action::Shop(Wish::TryStyle(id.to_owned())));
                }
            });
            ui.add_space(8.0);
            fact(ui, "Favorites", &format_commas(style.favorites));
            hint(ui, "It takes the place of your whole avatar while you try it: body, colours and everything on it.");
        });
        section(ui, "What it consists of");
        match &style.inside {
            Some(inside) => {
                for item in &inside.items {
                    row(ui, item, false, &self.shop.tried, acts);
                }
                if inside.items.is_empty() {
                    remark(ui, "Nothing but the body.");
                }
            }
            None if self.shop.opening => {
                loader(ui, 26.0);
            }
            None => remark(ui, self.shop.styles_error.clone().unwrap_or_else(|| "Try it on to see what it consists of.".to_owned())),
        }
    }
}

/// A picture with something at its right. In a narrow window the picture is smaller. `tall` is its
/// height in parts of its width.
fn beside_picture(ui: &mut Ui, url: &String, tall: f32, add: impl FnOnce(&mut Ui)) {
    let wide = (ui.available_width() * 0.38).min(PICTURE).floor();
    let room = ui.available_width() - wide - 18.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 18.0;
        let (rect, _) = ui.allocate_exact_size(vec2(wide, wide * tall), Sense::hover());
        ui.painter().rect_filled(rect, 20, pal(ui).inside.waiting);
        paint_remote(ui, Some(url), if tall > 1.0 { rect } else { rect.shrink(8.0) }, 16);
        ui.vertical(|ui| {
            ui.set_width(room);
            ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
            add(ui);
        });
    });
}

fn title(ui: &mut Ui, text: &str) {
    ui.add(Label::new(RichText::new(text).font(bold(24.0))).wrap());
}

fn facts(ui: &mut Ui, item: &Item) {
    let kind = item.kind();
    if !kind.is_empty() {
        fact(ui, "Kind", &kind);
    }
    fact(ui, "Favorites", &format_commas(item.favorites));
    if let Some((total, left)) = item.stock {
        fact(ui, "Limited", &format!("{} of {} left", format_commas(left), format_commas(total)));
    }
    if item.in_games_only {
        fact(ui, "Sold", "Only inside experiences");
    }
    if item.key.bundle && !item.pieces.is_empty() {
        fact(ui, "Parts", &item.pieces.iter().map(|piece| piece.name.as_str()).collect::<Vec<_>>().join(", "));
    }
}

fn fact(ui: &mut Ui, name: &str, value: &str) {
    let p = pal(ui);
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(86.0, 18.0), Sense::hover());
        line(ui, rect.min, name, FontId::proportional(13.5), p.muted, rect.width());
        ui.add(Label::new(RichText::new(value).size(13.5)).wrap());
    });
}
