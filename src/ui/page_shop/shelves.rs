// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Search, departments, filters, and everything that was found.

use std::time::{Duration, Instant};

use eframe::egui::{Key as Button, Ui, Vec2};

use super::cards::{fit, item_card, item_cell, item_grid, more_below, style_card, style_cell, waiting_grid};
use super::GAP;
use crate::app::DxmApp;
use crate::shop::{Department, Key, Order, Query, Shop, Style, Wish, AVATARS};
use crate::theme::{bold, card_frame, pal, BLUE};
use crate::types::Action;
use crate::ui::icons::Icon;
use crate::ui::widgets::*;

/// Suggestions are asked for when the typing has paused for this long.
const PAUSE: Duration = Duration::from_millis(280);
/// So many whole avatars are in the row on the front page.
const ROW: usize = 24;

impl DxmApp {
    pub(super) fn shelves(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let before = self.shop.query.clone();
        super::arrive(ui, 0, |ui| self.shop_search(ui, acts));
        ui.add_space(GAP);
        super::arrive(ui, 1, |ui| {
            if self.shop.query.department == AVATARS {
                self.styles(ui, acts);
                return;
            }
            let front = self.shop.query.is_front(&all(&self.shop.departments));
            if front {
                self.front_rows(ui, acts);
            }
            self.found(ui, acts);
        });
        if self.shop.query != before {
            acts.push(Action::Shop(Wish::Load));
        }
    }

    fn shop_search(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        ui.spacing_mut().item_spacing = Vec2::splat(8.0);
        // Roblox has no filters for these.
        let whole = self.shop.query.department == AVATARS;
        ui.horizontal(|ui| {
            let room = ui.available_width() - if whole { 46.0 } else { 2.0 * 46.0 };
            let hint = if whole { "Search whole avatars" } else { "Search, or paste the link of an item" };
            let field = text_box(ui, &mut self.shop.words, hint, room);
            if field.changed() {
                self.shop.typed = Some(Instant::now());
            }
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Button::Enter));
            // An emptied field shows everything again without having to say so.
            let emptied = field.changed() && self.shop.words.is_empty();
            if icon_button(ui, Icon::Search, 36.0, "Search").clicked() || enter || emptied {
                self.shop.typed = None;
                self.shop.suggestions.clear();
                match Key::in_link(&self.shop.words) {
                    Some(key) => acts.push(Action::Shop(Wish::Open(key))),
                    None => self.shop.query.words = self.shop.words.trim().to_owned(),
                }
            }
            if whole {
                return;
            }
            let filters = icon_button(ui, Icon::Sliders, 36.0, "Filters");
            count_badge(ui, filters.rect.right_top() + Vec2::new(-4.0, 5.0), self.shop.query.filters(), BLUE);
            if filters.clicked() {
                self.shop.filters_open = !self.shop.filters_open;
            }
        });
        self.shop_suggestions(ui, acts);

        let (departments, query) = (&self.shop.departments, &mut self.shop.query);
        let place = find(departments, &query.department);
        ui.horizontal_wrapped(|ui| {
            if departments.is_empty() {
                // The same height, so that nothing moves when they arrive.
                ui.allocate_space(Vec2::new(1.0, 34.0));
            }
            for (i, d) in departments.iter().enumerate() {
                if chip(ui, &d.name, i == place.map_or(0, |p| p.0)).clicked() {
                    query.department.clone_from(&d.id);
                }
            }
        });
        if let Some(open) = place.and_then(|(i, _)| departments.get(i)).filter(|d| !d.parts.is_empty()) {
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
        if self.shop.filters_open && !whole {
            filters(ui, &mut self.shop);
        }
    }

    /// What people look for that begins like what was typed.
    fn shop_suggestions(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        if let Some(typed) = self.shop.typed {
            let waited = typed.elapsed();
            if waited < PAUSE {
                ui.ctx().request_repaint_after(PAUSE - waited);
            } else {
                self.shop.typed = None;
                if self.shop.words.trim().len() > 1 && Key::in_link(&self.shop.words).is_none() {
                    acts.push(Action::Shop(Wish::Suggest));
                }
            }
        }
        if self.shop.suggestions.is_empty() {
            return;
        }
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            for words in &self.shop.suggestions {
                if pill(ui, Some(Icon::Search), words, Fill::Glass, 30.0).clicked() {
                    chosen = Some(words.clone());
                }
            }
        });
        if let Some(words) = chosen {
            self.shop.words.clone_from(&words);
            self.shop.query.words = words;
            self.shop.suggestions.clear();
        }
    }

    /// What Roblox suggests to this user, each in a row of its own.
    fn front_rows(&self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let shop = &self.shop;
        let (_, width) = fit(ui.available_width());
        if !shop.recommended.is_empty() || shop.recommended_loading {
            if row_head(ui, "Recommended for you", !shop.recommended.is_empty()) {
                acts.push(Action::Shop(Wish::SeeRecommended));
            }
            if shop.recommended.is_empty() {
                waiting_grid(ui, 1, item_cell);
            }
            shelf(ui, "recommended", shop.recommended.len(), item_cell(width), width * 0.5, |ui, i, rect, id| {
                item_card(ui, &shop.recommended[i], shop.tried.has(shop.recommended[i].key), rect, id, acts);
            });
            ui.add_space(GAP);
        }
        if !shop.styles.is_empty() || shop.styles_loading {
            if row_head(ui, "Explore avatars", !shop.styles.is_empty()) {
                acts.push(Action::Shop(Wish::Show(Query { department: AVATARS.to_owned(), ..Query::default() })));
            }
            if shop.styles.is_empty() {
                waiting_grid(ui, 1, style_cell);
            }
            let some: &[Style] = &shop.styles[..shop.styles.len().min(ROW)];
            shelf(ui, "styles", some.len(), style_cell(width), width * 0.6, |ui, i, rect, id| {
                style_card(ui, &some[i], is_tried(shop, &some[i]), shop.opening, rect, id, acts);
            });
            ui.add_space(GAP);
        }
        ui.label(eframe::egui::RichText::new("Everything").font(bold(18.0)));
        ui.add_space(4.0);
    }

    fn found(&self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let shop = &self.shop;
        if !shop.answered {
            match &shop.error {
                Some(e) if !shop.loading => failed(ui, "Could not reach the shop", e, acts),
                _ => waiting_grid(ui, 3, item_cell),
            }
            return;
        }
        if shop.items.is_empty() && !shop.loading {
            notice(ui, Icon::Search, "Nothing like that in the shop", "Try other words, another department or fewer filters.");
        }
        // What the last choice found stays, but pale, until the new things are there.
        ui.scope(|ui| {
            if shop.loading && !shop.loading_more {
                ui.multiply_opacity(0.45);
            }
            item_grid(ui, &shop.items, &shop.tried, acts);
        });
        if shop.next.is_some() && more_below(ui, shop.loading || shop.loading_more, shop.error.as_ref()) {
            acts.push(Action::Shop(Wish::More));
        }
    }

    /// Whole avatars that somebody put together.
    fn styles(&self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let shop = &self.shop;
        let (cols, width) = fit(ui.available_width());
        match &shop.styles_error {
            Some(e) if shop.styles.is_empty() && !shop.styles_loading => return failed(ui, "Could not get these avatars", e, acts),
            _ if shop.styles.is_empty() && shop.styles_loading => return waiting_grid(ui, 2, style_cell),
            _ if shop.styles.is_empty() => notice(ui, Icon::Player, "No avatars like that", "Try other words."),
            _ => {}
        }
        grid(ui, cols, shop.styles.len(), style_cell(width), |ui, i, rect, id| {
            style_card(ui, &shop.styles[i], is_tried(shop, &shop.styles[i]), shop.opening, rect, id, acts);
        });
        if !shop.more_styles.is_empty() && more_below(ui, shop.styles_loading, shop.styles_error.as_ref()) {
            acts.push(Action::Shop(Wish::MoreStyles));
        }
    }

    pub(super) fn recommended(&self, ui: &mut Ui, acts: &mut Vec<Action>) {
        item_grid(ui, &self.shop.recommended, &self.shop.tried, acts);
    }
}

fn is_tried(shop: &Shop, style: &Style) -> bool {
    shop.tried.style.as_ref().is_some_and(|(id, _)| *id == style.id)
}

fn failed(ui: &mut Ui, title: &str, why: &str, acts: &mut Vec<Action>) {
    notice(ui, Icon::Globe, title, why);
    if ui.vertical_centered(|ui| pill(ui, Some(Icon::Refresh), "Try again", Fill::Primary, 40.0)).inner.clicked() {
        acts.push(Action::Shop(Wish::Load));
    }
}

/// The name of a row. True when the user wants to see all of it.
fn row_head(ui: &mut Ui, title: &str, more: bool) -> bool {
    let all = headed(ui, title, 18.0, |ui| more && pill(ui, None, "See all", Fill::Plain, 30.0).clicked());
    ui.add_space(4.0);
    all
}

/// Where a department is: its place in the menu, and its place among the parts if it is one.
fn find(departments: &[Department], id: &str) -> Option<(usize, Option<usize>)> {
    departments.iter().enumerate().find_map(|(i, d)| {
        let part = d.parts.iter().position(|part| part.id == id);
        (d.id == id || part.is_some()).then_some((i, part))
    })
}

/// The department with everything in it, which comes first.
pub(super) fn all(departments: &[Department]) -> String {
    departments.first().map(|d| d.id.clone()).unwrap_or_default()
}

/// The card with everything that narrows a search down.
fn filters(ui: &mut Ui, shop: &mut Shop) {
    let (query, [least, most, by]) = (&mut shop.query, &mut shop.filter_words);
    card_frame(ui, 16).wide(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(8.0);
        caption(ui, "Sort by");
        ui.horizontal_wrapped(|ui| {
            for (order, _, label) in Order::ALL {
                if chip(ui, label, query.order == order).clicked() {
                    query.order = order;
                }
            }
        });
        caption(ui, "Price in Robux");
        ui.horizontal_wrapped(|ui| {
            let from = text_box(ui, least, "From", 92.0);
            let to = text_box(ui, most, "To", 92.0);
            if from.lost_focus() || to.lost_focus() {
                (query.least, query.most) = (robux_in(least), robux_in(most));
            }
            for (label, range) in [("Any", (None, None)), ("Free", (None, Some(0))), ("Up to 100", (None, Some(100))), ("Up to 500", (None, Some(500)))] {
                if chip(ui, label, (query.least, query.most) == range).clicked() {
                    (query.least, query.most) = range;
                    least.clear();
                    *most = range.1.map_or_else(String::new, |n| n.to_string());
                }
            }
        });
        caption(ui, "Made by");
        ui.horizontal_wrapped(|ui| {
            let room = ui.available_width().min(300.0);
            if text_box(ui, by, "Name of a person or a group", room).lost_focus() {
                let same = query.maker.as_ref().is_some_and(|maker| maker.name == by.trim());
                if !same {
                    let maker = crate::shop::Maker { name: by.trim().to_owned(), ..Default::default() };
                    query.maker = Some(maker).filter(|maker| !maker.name.is_empty());
                }
            }
        });
        toggle(ui, &mut query.limited, "Only limited items");
        toggle(ui, &mut query.not_sold_too, "Also show what isn't for sale");
        if query.filters() > 0 && pill(ui, Some(Icon::Close), "Clear the filters", Fill::Glass, 34.0).clicked() {
            *query = Query { words: query.words.clone(), department: query.department.clone(), ..Query::default() };
            [least, most, by].into_iter().for_each(|words| words.clear());
        }
    });
}

fn caption(ui: &mut Ui, text: &str) {
    ui.label(eframe::egui::RichText::new(text).font(bold(13.0)).color(pal(ui).muted));
}

/// A price somebody typed, with or without commas.
fn robux_in(text: &str) -> Option<u64> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    digits.parse().ok()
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
    fn prices_can_be_typed_in_any_way() {
        assert_eq!(["1,250", " 95 ", "", "none"].map(robux_in), [Some(1250), Some(95), None, None]);
    }
}
