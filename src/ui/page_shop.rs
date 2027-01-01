// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Roblox's Marketplace: departments, search, and a window for one item or for everything that is
//! being tried on. Buying happens on roblox.com.

use eframe::egui::{
    self, pos2, vec2, Align, Color32, ComboBox, FontId, Frame, Id, Key as Button, Label, Layout,
    Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2,
};

use crate::api::format_commas;
use crate::app::DxmApp;
use crate::shop::{limit_label, Cost, Department, Item, Key, Opened, Order, Query, Window, Wish, LIMITS};
use crate::theme::{bold, compact, pal, Palette, BLUE, GREEN, ORANGE};
use crate::types::{Action, Outfit};
use crate::ui::icons::{icon as icon_space, paint_icon, Icon};
use crate::ui::shell::arrive;
use crate::ui::widgets::*;
use crate::wardrobe;

const GAP: f32 = 16.0;
const USUAL_WIDTH: f32 = 178.0;
/// Below the picture: name, maker, price.
const CAPTION: f32 = 70.0;
const MARGIN: f32 = 20.0;

impl DxmApp {
    pub fn page_shop(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let before = self.shop.query.clone();
        ui.horizontal(|ui| {
            page_title(ui, "Shop");
            at_end(ui, |ui| {
                if self.shop.loading {
                    loader(ui, 24.0);
                } else if icon_button(ui, Icon::Refresh, 38.0, "Load it again").clicked() {
                    acts.push(Action::Shop(Wish::Load));
                }
                let n = self.shop.tried.len();
                if n > 0 && pill(ui, Some(Icon::Shirt), &format!("Fitting room ({n})"), Fill::Primary, 38.0).clicked() {
                    acts.push(Action::Shop(Wish::FittingRoom));
                }
            });
        });
        ui.add_space(12.0);
        arrive(ui, 0, |ui| self.shop_filters(ui, acts));
        ui.add_space(GAP);
        arrive(ui, 1, |ui| self.shop_items(ui, acts));
        ui.add_space(24.0);
        if self.shop.query != before {
            acts.push(Action::Shop(Wish::Load));
        }
    }

    fn shop_filters(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        ui.spacing_mut().item_spacing = Vec2::splat(8.0);
        ui.horizontal(|ui| {
            let room = ui.available_width() - 46.0;
            let field = text_box(ui, &mut self.shop.words, "Search the shop, or paste the link of an item", room);
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Button::Enter));
            // An emptied field shows everything again without having to say so.
            let emptied = field.changed() && self.shop.words.is_empty();
            if icon_button(ui, Icon::Search, 36.0, "Search").clicked() || enter || emptied {
                match Key::in_link(&self.shop.words) {
                    Some(key) => acts.push(Action::Shop(Wish::Open(key))),
                    None => self.shop.query.words = self.shop.words.trim().to_owned(),
                }
            }
        });

        let query = &mut self.shop.query;
        let place = find(&self.shop.departments, &query.department);
        row_of_chips(ui, &self.shop.departments, place.map_or(0, |p| p.0), query);
        if let Some(open) = place.and_then(|(i, _)| self.shop.departments.get(i)).filter(|d| !d.parts.is_empty()) {
            ui.horizontal_wrapped(|ui| {
                if chip(ui, &format!("All {}", open.name.to_lowercase()), query.department == open.id).clicked() {
                    query.department.clone_from(&open.id);
                }
                for part in &open.parts {
                    if chip(ui, part.name.trim_end_matches(" Accessory"), query.department == part.id).clicked() {
                        query.department.clone_from(&part.id);
                    }
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            ComboBox::from_id_salt("shop-order").selected_text(query.order.label()).width(170.0).height(300.0).show_ui(ui, |ui| {
                for (order, _, label) in Order::ALL {
                    ui.selectable_value(&mut query.order, order, label);
                }
            });
            ComboBox::from_id_salt("shop-limit").selected_text(limit_label(query.most)).width(120.0).height(300.0).show_ui(ui, |ui| {
                for most in LIMITS {
                    ui.selectable_value(&mut query.most, most, limit_label(most));
                }
            });
            if chip(ui, "Limited", query.limited).on_hover_text("Only things of which there is a fixed number").clicked() {
                query.limited = !query.limited;
            }
            if let Some(maker) = &query.maker
                && pill(ui, Some(Icon::Close), &format!("By {}", maker.name), Fill::Glass, 34.0).on_hover_text("Show everybody's again").clicked()
            {
                query.maker = None;
            }
        });
    }

    fn shop_items(&self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let shop = &self.shop;
        let (cols, width) = fit(ui.available_width());
        let cell = vec2(width, width + CAPTION);
        if !shop.answered {
            match &shop.error {
                Some(e) if !shop.loading => {
                    notice(ui, Icon::Globe, "Could not reach the shop", e);
                    if ui.vertical_centered(|ui| pill(ui, Some(Icon::Refresh), "Try again", Fill::Primary, 40.0)).inner.clicked() {
                        acts.push(Action::Shop(Wish::Load));
                    }
                }
                _ => grid(ui, cols, cols * 3, cell, |ui, _, rect, _| {
                    let picture = Rect::from_min_size(rect.min, Vec2::splat(width));
                    ui.painter().rect_filled(picture, 18, pal(ui).inside.waiting);
                }),
            }
            return;
        }
        if shop.items.is_empty() && !shop.loading {
            notice(ui, Icon::Search, "Nothing like that in the shop", "Try other words, another department or a higher price.");
        }
        // What the last choice found stays, but pale, until the new things are there.
        ui.scope(|ui| {
            if shop.loading && !shop.loading_more {
                ui.multiply_opacity(0.45);
            }
            grid(ui, cols, shop.items.len(), cell, |ui, i, rect, id| {
                card(ui, &shop.items[i], shop.tries(shop.items[i].key), rect, id, acts);
            });
        });
        if shop.next.is_none() {
            return;
        }
        ui.add_space(GAP);
        let end = ui.vertical_centered(|ui| match &shop.error {
            Some(e) if !shop.loading_more => {
                remark(ui, e.clone());
                pill(ui, Some(Icon::Refresh), "Try again", Fill::Glass, 38.0)
            }
            _ => loader(ui, 26.0),
        });
        let asked = if shop.error.is_some() { end.inner.clicked() } else { ui.is_rect_visible(end.response.rect) };
        if asked && !shop.loading && !shop.loading_more {
            acts.push(Action::Shop(Wish::More));
        }
    }

    // The window

    pub fn shop_window(&mut self, ctx: &egui::Context, acts: &mut Vec<Action>) {
        let screen = ctx.content_rect();
        if self.page != crate::types::Page::Shop || matches!(self.shop.window, Window::None) || !screen.is_positive() {
            return;
        }
        let p = Palette::of(ctx.global_style().visuals.dark_mode);
        let size = (screen.size() - Vec2::splat(48.0)).min(vec2(940.0, 620.0)) - Vec2::splat(MARGIN * 2.0);
        let frame = Frame::new()
            .fill(p.popup)
            .stroke(Stroke::new(1.0, p.card.line))
            .corner_radius(p.radius)
            .inner_margin(MARGIN);
        let modal = egui::Modal::new(Id::NULL.with("shop window"))
            .backdrop_color(Color32::from_black_alpha(140))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_min_size(size);
                ui.set_max_size(size);
                let left = (size.x * 0.44).floor();
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = MARGIN;
                    self.shop_figure(ui, vec2(left, size.y), acts);
                    ui.allocate_ui_with_layout(vec2(size.x - left - MARGIN, size.y), Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                        match &self.shop.window {
                            Window::Item(open) => self.shop_details(ui, open, acts),
                            _ => self.fitting_room(ui, acts),
                        }
                    });
                });
            });
        if modal.backdrop_response.clicked() {
            acts.push(Action::Shop(Wish::CloseWindow));
        }
    }

    /// The avatar with everything that was tried, or the picture of an item that wasn't.
    fn shop_figure(&mut self, ui: &mut Ui, size: Vec2, acts: &mut Vec<Action>) {
        let p = pal(ui);
        let shown = match &self.shop.window {
            Window::Item(open) if !self.shop.tries(open.key) => Some(open.item.as_ref().map(|item| item.picture.clone())),
            _ if self.shop.tried.is_empty() => Some(self.me.as_ref().map(|me| me.body.clone())),
            _ => None,
        };
        if let Some(picture) = shown {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().rect_filled(rect, p.radius, p.inside.waiting);
            let square = Rect::from_center_size(rect.center(), Vec2::splat(rect.width().min(rect.height())));
            paint_remote(ui, picture.as_ref(), square, p.radius);
            return;
        }
        let again = self.shop.stage.draw(ui, size, self.shop.flat.as_deref());
        let rect = Rect::from_min_size(ui.min_rect().min, size);
        if self.shop.stage.is_empty() && self.shop.flat.is_none() {
            let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(24.0)).layout(Layout::top_down(Align::Center)));
            ui.add_space(size.y * 0.5 - 60.0);
            match &self.shop.stage.problem {
                Some(e) => notice(ui, Icon::Shirt, "Roblox could not draw this", e),
                None => {
                    loader(ui, 34.0);
                    remark(ui, "Roblox is drawing your avatar...");
                }
            }
        }
        if again {
            acts.push(Action::Shop(Wish::Redraw));
        }
    }

    fn shop_details(&self, ui: &mut Ui, open: &Opened, acts: &mut Vec<Action>) {
        let Some(item) = &open.item else {
            window_head(ui, "", acts);
            match &open.error {
                Some(e) => notice(ui, Icon::Search, "Could not open this item", e),
                None => {
                    ui.vertical_centered(|ui| loader(ui, 30.0));
                }
            }
            return;
        };
        window_head(ui, &item.name, acts);
        ui.horizontal(|ui| {
            let by = Label::new(RichText::new(format!("By {}", item.maker.name)).color(BLUE)).sense(Sense::click()).truncate();
            let by = ui.add(by).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Everything they sell");
            if by.clicked() {
                let maker = Some(item.maker.clone());
                acts.push(Action::Shop(Wish::Show(Query { maker, department: all(&self.shop.departments), ..Query::default() })));
            }
            if item.maker.verified {
                verified_mark(ui, "creator", 15.0);
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            price(ui, item.cost, 24.0);
            if item.owned {
                ui.add_space(6.0);
                icon_space(ui, Icon::Check, 18.0, GREEN);
                ui.label(RichText::new("You have this").font(bold(13.5)).color(GREEN));
            }
        });
        ui.add_space(6.0);
        self.shop_buttons(ui, item, acts);
        ui.add_space(6.0);

        let similar_h = 148.0;
        let facts_h = (ui.available_height() - similar_h).max(60.0);
        ScrollArea::vertical().id_salt("item-facts").max_height(facts_h).auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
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
            if !item.about.is_empty() {
                ui.add_space(6.0);
                ui.add(Label::new(muted(ui, &item.about, 13.5)).wrap());
            }
        });
        ui.label(RichText::new("More like this").font(bold(14.0)));
        match &open.similar {
            Some(similar) if similar.is_empty() => remark(ui, "Roblox has nothing to suggest."),
            Some(similar) => shelf(ui, "similar", similar.len(), vec2(84.0, 106.0), 42.0, |ui, i, rect, id| {
                small_card(ui, &similar[i], rect, id, acts);
            }),
            None if open.error.is_some() => {}
            None => {
                loader(ui, 24.0);
            }
        }
    }

    fn shop_buttons(&self, ui: &mut Ui, item: &Item, acts: &mut Vec<Action>) {
        ui.horizontal_wrapped(|ui| {
            if item.owned {
                let on = self.wardrobe.look.as_ref().is_some_and(|look| {
                    item.wearable().next().is_some() && item.wearable().all(|piece| wardrobe::wears(look, piece.id))
                });
                let wear = match (item.asset(), item.outfit) {
                    _ if on => None,
                    (Some(asset), _) if item.can_be_tried() => Some(Action::ToggleWorn(asset)),
                    (None, Some(id)) => {
                        let (name, picture) = (item.name.clone(), item.picture.clone());
                        Some(Action::WearOutfit(Outfit { id, name, picture, own: false }))
                    }
                    _ => None,
                };
                if let Some(wear) = wear
                    && pill(ui, Some(Icon::Shirt), "Put it on", Fill::Primary, 40.0).clicked()
                {
                    acts.push(wear);
                }
            }
            if item.can_be_tried() {
                let tried = self.shop.tries(item.key);
                let (icon, label) = if tried { (Icon::Close, "Take it off") } else { (Icon::Shirt, "Try it on") };
                let fill = if tried || item.owned { Fill::Glass } else { Fill::Primary };
                if pill(ui, Some(icon), label, fill, 40.0).on_hover_text("Shows it on your avatar. Nothing is bought or changed.").clicked() {
                    acts.push(Action::Shop(Wish::Try(item.clone())));
                }
            }
            let store = self.shop.store.is_some() && item.sold_in_games();
            if store && pill(ui, Some(Icon::Robux), "Buy", Fill::Primary, 40.0).on_hover_text("Roblox asks you to confirm before you pay").clicked() {
                acts.push(Action::Shop(Wish::Buy(item.key)));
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
        });
        if self.shop.store.is_some() && item.sold_in_games() {
            hint(ui, "\"Buy\" opens DXMproject's own game, where Roblox sells it at the same price and gives DXMproject a share.");
        }
    }

    fn fitting_room(&self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let p = pal(ui);
        window_head(ui, "Fitting room", acts);
        hint(ui, "Your avatar with these on, as many as you like. Nothing is bought, and your avatar on Roblox stays as it is.");
        ui.add_space(6.0);
        let list_h = (ui.available_height() - 62.0).max(80.0);
        ScrollArea::vertical().id_salt("tried").max_height(list_h).auto_shrink(false).show(ui, |ui| {
            if self.shop.tried.is_empty() {
                notice(ui, Icon::Shirt, "Nothing tried on", "Press \"Try it on\" on something in the shop.");
            }
            for item in &self.shop.tried {
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 60.0), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &item.name));
                let hot = resp.hovered() || resp.has_focus();
                ui.painter().rect_filled(rect, 16, if hot { p.inside.hover } else { p.inside.tile });
                let picture = Rect::from_min_size(rect.min + Vec2::splat(6.0), Vec2::splat(48.0));
                ui.painter().rect_filled(picture, 12, p.inside.waiting);
                paint_remote(ui, Some(&item.picture), picture, 12);
                let (x, room) = (picture.right() + 12.0, rect.width() - 120.0);
                line(ui, pos2(x, rect.top() + 11.0), &item.name, bold(14.0), p.text, room);
                line(ui, pos2(x, rect.top() + 32.0), &cost_in_words(item), FontId::proportional(12.5), p.muted, room);
                let off = Rect::from_center_size(pos2(rect.right() - 28.0, rect.center().y), Vec2::splat(34.0));
                if ui.put(off, |ui: &mut Ui| icon_button(ui, Icon::Close, 34.0, "Take it off")).clicked() {
                    acts.push(Action::Shop(Wish::Try(item.clone())));
                } else if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    acts.push(Action::Shop(Wish::Open(item.key)));
                }
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            match self.shop.total() {
                Some(0) => price(ui, Cost::Free, 20.0),
                Some(sum) => {
                    price(ui, Cost::Robux(sum), 20.0);
                    ui.label(RichText::new("for all of it").color(p.muted));
                }
                None => {
                    ui.label(RichText::new("Some of it is not for sale").color(p.muted));
                }
            }
            at_end(ui, |ui| {
                if !self.shop.tried.is_empty() && pill(ui, None, "Take everything off", Fill::Glass, 38.0).clicked() {
                    acts.push(Action::Shop(Wish::Undress));
                }
            });
        });
    }
}

/// Where a department is: its place in the menu, and its place among the parts if it is one.
fn find(departments: &[Department], id: &str) -> Option<(usize, Option<usize>)> {
    departments.iter().enumerate().find_map(|(i, d)| {
        let part = d.parts.iter().position(|part| part.id == id);
        (d.id == id || part.is_some()).then_some((i, part))
    })
}

/// The department with everything in it, which comes first.
fn all(departments: &[Department]) -> String {
    departments.first().map(|d| d.id.clone()).unwrap_or_default()
}

fn row_of_chips(ui: &mut Ui, departments: &[Department], open: usize, query: &mut Query) {
    ui.horizontal_wrapped(|ui| {
        if departments.is_empty() {
            // The same height, so that nothing moves when they arrive.
            ui.add_space(0.0);
            ui.allocate_space(vec2(1.0, 34.0));
        }
        for (i, d) in departments.iter().enumerate() {
            if chip(ui, &d.name, i == open).clicked() {
                query.department.clone_from(&d.id);
            }
        }
    });
}

/// How many cards go side by side, and how wide they are to fill the line.
fn fit(room: f32) -> (usize, f32) {
    let n = ((room + GAP) / (USUAL_WIDTH + GAP)).round().max(1.0);
    (n as usize, ((room + GAP) / n - GAP).floor())
}

fn cost_in_words(item: &Item) -> String {
    match item.cost {
        _ if item.owned => "You have this".to_owned(),
        Cost::Robux(n) => format!("{} Robux", format_commas(n)),
        other => other.label(),
    }
}

fn price(ui: &mut Ui, cost: Cost, size: f32) {
    if let Cost::Robux(_) = cost {
        icon_space(ui, Icon::Robux, size * 1.1, pal(ui).text);
    }
    ui.label(RichText::new(cost.label()).font(bold(size)));
}

fn fact(ui: &mut Ui, name: &str, value: &str) {
    let p = pal(ui);
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(86.0, 18.0), Sense::hover());
        line(ui, rect.min, name, FontId::proportional(13.5), p.muted, rect.width());
        ui.add(Label::new(RichText::new(value).size(13.5)).wrap());
    });
}

fn window_head(ui: &mut Ui, title: &str, acts: &mut Vec<Action>) {
    ui.horizontal_top(|ui| {
        let room = ui.available_width() - 48.0;
        ui.allocate_ui(vec2(room, 0.0), |ui| {
            ui.set_width(room);
            ui.add(Label::new(RichText::new(title).font(bold(22.0))).wrap());
        });
        if icon_button(ui, Icon::Close, 36.0, "Close").clicked() {
            acts.push(Action::Shop(Wish::CloseWindow));
        }
    });
}

fn card(ui: &mut Ui, item: &Item, tried: bool, rect: Rect, id: Id, acts: &mut Vec<Action>) {
    let p = pal(ui);
    let resp = ui.interact(rect, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &item.name));
    let still = Rect::from_min_size(rect.min, Vec2::splat(rect.width()));
    // On top of the card, so that it is the one that gets the click.
    let corner = Rect::from_center_size(still.right_bottom() - Vec2::splat(25.0), Vec2::splat(36.0));
    let button = item.can_be_tried().then(|| {
        let label = if tried { "Take it off" } else { "Try it on" };
        let button = ui.interact(corner, id.with("try"), Sense::click());
        button.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, tried, format!("{label}: {}", item.name)));
        button.on_hover_text(label).on_hover_cursor(egui::CursorIcon::PointingHand)
    });
    let on_button = button.as_ref().is_some_and(|b| b.hovered() || b.has_focus());
    let hot = resp.hovered() || resp.has_focus() || on_button;
    let lift = ui.ctx().animate_bool_with_time(id.with("lift"), hot, 0.12);
    let picture = still.translate(vec2(0.0, lift * -3.0));

    ui.painter().rect_filled(picture, 18, if hot { p.inside.button_hover } else { p.inside.waiting });
    paint_remote(ui, Some(&item.picture), picture.shrink(8.0), 12);
    if item.picture.is_empty() {
        paint_icon(ui, Icon::Photo, picture.center(), 30.0, p.muted.gamma_multiply(0.5));
    }
    if tried {
        ui.painter().rect_stroke(picture, 18, Stroke::new(2.0, BLUE), egui::StrokeKind::Inside);
    }
    if let Some((_, left)) = item.stock {
        let text = if left > 0 { format!("{} left", compact(left)) } else { "Limited".to_owned() };
        let words = ui.painter().layout_no_wrap(text, bold(11.0), Color32::WHITE);
        let badge = Rect::from_min_size(picture.min + Vec2::splat(9.0), words.size() + vec2(14.0, 7.0));
        ui.painter().rect_filled(badge, 10, Color32::from_black_alpha(170));
        ui.painter().galley(badge.center() - words.size() * 0.5, words, ORANGE);
    }
    if let Some(button) = &button
        && (hot || tried)
    {
        let center = corner.center() + vec2(0.0, lift * -3.0);
        let fill = if tried || on_button { BLUE } else { Color32::from_black_alpha(170) };
        ui.painter().circle_filled(center, if button.is_pointer_button_down_on() { 17.0 } else { 18.0 }, fill);
        paint_icon(ui, if tried { Icon::Check } else { Icon::Shirt }, center, 20.0, Color32::WHITE);
    }

    let (at, room) = (still.left_bottom() + vec2(2.0, 9.0), rect.width() - 4.0);
    line(ui, at, &item.name, bold(13.5), p.text, room);
    let small = FontId::proportional(12.0);
    let used = line(ui, at + vec2(0.0, 19.0), &format!("By {}", item.maker.name), small, p.muted, room - 18.0);
    if item.maker.verified {
        paint_icon(ui, Icon::Verified, at + vec2(used + 10.0, 26.5), 14.0, BLUE);
    }
    let sold = item.cost != Cost::NotSold;
    let mut x = 0.0;
    if matches!(item.cost, Cost::Robux(_)) {
        paint_icon(ui, Icon::Robux, at + vec2(8.0, 47.0), 17.0, p.text);
        x = 20.0;
    }
    line(ui, at + vec2(x, 38.0), &item.cost.label(), bold(14.0), if sold { p.text } else { p.muted }, room - x);

    if button.is_some_and(|b| b.clicked()) {
        acts.push(Action::Shop(Wish::Try(item.clone())));
    } else if resp.clicked() {
        acts.push(Action::Shop(Wish::Open(item.key)));
    }
}

fn small_card(ui: &mut Ui, item: &Item, rect: Rect, id: Id, acts: &mut Vec<Action>) {
    let p = pal(ui);
    let resp = ui.interact(rect, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &item.name));
    let picture = Rect::from_min_size(rect.min, Vec2::splat(rect.width()));
    ui.painter().rect_filled(picture, 14, if resp.hovered() || resp.has_focus() { p.inside.button_hover } else { p.inside.waiting });
    paint_remote(ui, Some(&item.picture), picture.shrink(5.0), 9);
    line(ui, picture.left_bottom() + vec2(3.0, 5.0), &cost_in_words(item), bold(11.5), p.muted, rect.width() - 4.0);
    if resp.on_hover_text(&item.name).clicked() {
        acts.push(Action::Shop(Wish::Open(item.key)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_belongs_to_its_department() {
        let d = |id: &str, parts| Department { name: id.to_uppercase(), id: id.to_owned(), parts };
        let menu = [d("all", vec![]), d("body", vec![d("hair", vec![]), d("heads", vec![])])];
        assert_eq!(find(&menu, "all"), Some((0, None)));
        assert_eq!(find(&menu, "heads"), Some((1, Some(1))));
        assert_eq!((find(&menu, ""), find(&menu, "shoes")), (None, None));
        assert_eq!(all(&menu), "all");
    }

    #[test]
    fn cards_fill_the_line() {
        for room in 300..1300 {
            let (n, w) = fit(room as f32);
            let used = n as f32 * (w + GAP) - GAP;
            assert!(used <= room as f32 && used > room as f32 - n as f32 && (130.0..=280.0).contains(&w), "{room}: {n} of {w}");
        }
    }
}
