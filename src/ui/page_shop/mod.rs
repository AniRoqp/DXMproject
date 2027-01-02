// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Roblox's Marketplace, arranged like in Roblox's own program: shelves on the left, and the
//! player's avatar on the right, which puts on at once whatever is clicked.
//!
//! An item, a whole avatar, the checkout and the sliders take the place of the shelves while they
//! are open. Buying itself happens in Roblox's own windows.

mod cards;
mod checkout;
mod details;
mod shelves;
mod side;

use eframe::egui::{vec2, Align, Layout, RichText, Ui};

use crate::app::DxmApp;
use crate::shop::{View, Wish};
use crate::theme::{bold, compact};
use crate::types::{Action, Page};
use crate::ui::icons::{icon as icon_space, Icon};
use crate::ui::shell::arrive;
use crate::ui::widgets::*;

const GAP: f32 = 16.0;
/// Of the line at the top, on both sides.
const HEAD_H: f32 = 40.0;

impl DxmApp {
    pub fn page_shop(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let look = self.show_tried();
        let (left, right) = columns(ui.available_width());
        ui.horizontal_top(|ui| {
            let list = ui.vertical(|ui| {
                ui.set_width(left);
                self.shop_head(ui, acts);
                ui.add_space(12.0);
                // By number, as the view may be changed while it is drawn.
                match self.shop.open.last() {
                    None => self.shelves(ui, acts),
                    Some(View::Recommended) => self.recommended(ui, acts),
                    Some(View::Item(open)) => self.item_page(ui, open, acts),
                    Some(View::Style(id)) => self.style_page(ui, id, acts),
                    Some(View::Checkout) => self.checkout(ui, acts),
                    Some(View::Adjust) => self.fitting(ui, look.as_ref(), acts),
                }
                ui.add_space(24.0);
            });
            ui.add_space(GAP - ui.spacing().item_spacing.x);
            ui.vertical(|ui| {
                ui.set_width(right);
                self.beside_the_shelves(ui, look.as_ref(), list.response.rect.height(), acts);
            });
        });
    }

    /// What is open, and the Robux there are to spend when the bar doesn't say so.
    fn shop_head(&self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let line = vec2(ui.available_width(), HEAD_H);
        ui.allocate_ui_with_layout(line, Layout::left_to_right(Align::Center), |ui| {
            let title = match self.shop.open.last() {
                None => {
                    if segmented(ui, &["Marketplace", "Customize"], 0).is_some() {
                        acts.push(Action::Go(Page::Avatar));
                    }
                    None
                }
                Some(View::Recommended) => Some("Recommended for you"),
                Some(View::Item(_)) => Some("Item"),
                Some(View::Style(_)) => Some("Avatar"),
                Some(View::Checkout) => Some("Checkout"),
                Some(View::Adjust) => Some("Adjust"),
            };
            if let Some(title) = title {
                if icon_button(ui, Icon::Back, 38.0, "Back (Esc)").clicked() {
                    acts.push(Action::Shop(Wish::Back));
                }
                ui.label(RichText::new(title).font(bold(20.0)));
            }
            at_end(ui, |ui| {
                if self.shop.open.is_empty() {
                    if self.shop.loading {
                        loader(ui, 24.0);
                    } else if icon_button(ui, Icon::Refresh, 38.0, "Load it again").clicked() {
                        acts.push(Action::Shop(Wish::Load));
                    }
                }
                let robux = self.me.as_ref().and_then(|me| me.robux);
                if let Some(robux) = robux.filter(|_| !self.bar_shows_robux(ui.ctx().content_rect().width())) {
                    let pill = pill(ui, Some(Icon::Robux), &compact(robux), Fill::Glass, 36.0);
                    if pill.on_hover_text("Your Robux. Shows where they cost the least.").clicked() {
                        acts.push(Action::Go(Page::Robux));
                    }
                }
            });
        });
    }
}

/// The shelves and the avatar. In a small window the avatar gives up room first.
fn columns(page: f32) -> (f32, f32) {
    let right = (page * 0.3).clamp(280.0, 440.0);
    (page - GAP - right, right)
}

/// What something costs, with the sign of Robux in front.
fn price(ui: &mut Ui, cost: crate::shop::Cost, size: f32) {
    if let crate::shop::Cost::Robux(_) = cost {
        icon_space(ui, Icon::Robux, size * 1.1, crate::theme::pal(ui).text);
    }
    ui.label(RichText::new(cost.label()).font(bold(size)));
}

#[cfg(test)]
mod tests {
    use super::super::widgets::bench::Bench;
    use super::*;
    use crate::shop::{Cost, Department, Inside, Item, Key, Maker, Opened, Piece, Style, AVATARS};
    use crate::types::AvatarLook;
    use crate::wardrobe::read_avatar;

    pub fn item(id: u64, kind: u64, cost: Cost) -> Item {
        let name = format!("A thing with a name that is far too long for its card, number {id}");
        let maker = Maker { id: 1, name: "Somebody with a long name".to_owned(), group: false, verified: true };
        let pieces = vec![Piece { id, name: name.clone(), kind }];
        Item { key: Key { id, bundle: false }, name, maker, cost, pieces, about: "Words. ".repeat(80), ..Item::default() }
    }

    fn look() -> AvatarLook {
        let parts = ["head", "torso", "rightArm", "leftArm", "rightLeg", "leftLeg"];
        let colors: serde_json::Map<_, _> = parts.iter().map(|p| (format!("{p}Color"), "F5CD30".into())).collect();
        read_avatar(&serde_json::json!({ "playerAvatarType": "R15", "scales": {}, "bodyColors": colors, "assets": [] })).unwrap()
    }

    fn filled() -> DxmApp {
        let mut app = DxmApp::for_tests();
        app.page = Page::Shop;
        app.wardrobe.load(look());
        app.me.as_mut().unwrap().robux = Some(2400);
        let part = |name: &str| Department { name: name.to_owned(), id: name.to_lowercase(), parts: Vec::new() };
        let names = ["All", "Avatars", "Backgrounds", "Body", "Clothing", "Accessories", "Animations", "Makeup"];
        app.shop.departments = names.map(part).into();
        app.shop.departments[5].parts = ["Head Accessories", "Face Accessories", "Neck", "Shoulder", "Waist"].map(part).into();
        let things = [Cost::Free, Cost::Robux(95), Cost::NotSold, Cost::Robux(1_250_000)];
        app.shop.items = (1..40).map(|id| item(id, if id % 5 == 0 { 61 } else { 8 }, things[id as usize % 4])).collect();
        app.shop.items[2].stock = Some((1000, 12));
        app.shop.recommended = app.shop.items[..12].to_vec();
        let inside = Inside { items: app.shop.items[..6].to_vec(), body: look(), fits: Vec::new() };
        let style = |id: u64| Style {
            id: id.to_string(),
            name: "A whole avatar with a long name".to_owned(),
            price: Some(67),
            inside: Some(inside.clone()),
            ..Style::default()
        };
        app.shop.styles = (1..12).map(style).collect();
        (app.shop.answered, app.shop.filters_open) = (true, true);
        app.shop.suggestions = ["hat", "hat black", "hatsune miku"].map(str::to_owned).into();
        app
    }

    /// Every view in the smallest window, in a usual one and in a wide one.
    #[test]
    fn every_view_fits_its_half_of_the_page() {
        for width in [820.0, 1240.0, 1640.0] {
            let mut app = filled();
            let mut bench = Bench::new(width, 900.0);
            let views: [fn(&mut DxmApp); 8] = [
                |_| {},
                |app| app.shop.query.department = AVATARS.to_owned(),
                |app| app.shop.open.push(View::Recommended),
                |app| {
                    let item = Some(item(3, 8, Cost::Robux(95)));
                    let similar = Some(app.shop.items.clone());
                    app.shop.open.push(View::Item(Box::new(Opened { key: Key { id: 3, bundle: false }, item, similar, error: None })));
                },
                |app| app.shop.open.push(View::Style("2".to_owned())),
                |app| {
                    app.shop.try_change(|tried| tried.items = (1..9).map(|id| item(id, 8, Cost::Robux(95))).collect());
                    app.shop.open.push(View::Checkout);
                },
                |app| {
                    app.shop.fitting.item = Some(3);
                    app.shop.open.push(View::Adjust);
                },
                |app| app.shop.open.push(View::Item(Box::default())),
            ];
            for (n, show) in views.into_iter().enumerate() {
                show(&mut app);
                let (left, _) = columns(width);
                let mut wide = 0.0_f32;
                bench.settle(|ui| {
                    ui.set_width(width);
                    let mut acts = Vec::new();
                    app.page_shop(ui, &mut acts);
                    wide = ui.min_rect().width();
                });
                assert!(wide <= width + 0.5, "view {n} takes {wide} of {width}, the shelves {left}");
            }
        }
    }

    #[test]
    fn the_avatar_keeps_its_room() {
        for page in [820.0, 1000.0, 1240.0, 1640.0] {
            let (left, right) = columns(page);
            assert!(left >= 520.0 && right >= 280.0 && left + right + GAP == page, "{page}: {left} and {right}");
        }
    }
}
