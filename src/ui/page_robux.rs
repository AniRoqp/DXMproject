//! Robux prices: this country's packs ranked by value, and Premium across App Stores.

use eframe::egui::{self, pos2, vec2, FontId, Rect, RichText, Sense};

use crate::api::format_commas;
use crate::app::DxmApp;
use crate::auth::save_settings;
use crate::robux::{money, Pack, Rates, COUNTRIES, PLANS, RATES_BY, REDEEM, SHOP, TRANSACTIONS};
use crate::theme::{bold, card_frame, pal, GREEN, RED};
use crate::types::Action;
use crate::ui::icons::{paint_icon, Icon};
use crate::ui::shell::arrive;
use crate::ui::widgets::*;

impl DxmApp {
    pub fn page_robux(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        if self.shelf.packs.is_none() && !self.shelf.loading {
            acts.push(Action::LoadRobux);
        }
        let width = ui.available_width().min(960.0);
        let side = (ui.available_width() - width) * 0.5;
        ui.horizontal_top(|ui| {
            ui.add_space(side);
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    page_title(ui, "Robux");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.shelf.loading {
                            loader(ui, 24.0);
                        } else if icon_button(ui, Icon::Refresh, 38.0, "Read the prices again").clicked() {
                            acts.push(Action::LoadRobux);
                        }
                        self.currency_choice(ui);
                        ui.label(RichText::new("Show prices in").color(pal(ui).muted));
                    });
                });
                ui.add_space(12.0);
                arrive(ui, 0, |ui| self.pack_cards(ui, acts));
                ui.add_space(16.0);
                arrive(ui, 1, |ui| self.store_card(ui, acts));
                ui.add_space(12.0);
                self.rates_note(ui, acts);
            });
        });
    }

    /// The currency prices are shown in: the chosen one, or the one Roblox charges here.
    fn shown_currency(&self) -> String {
        let chosen = &self.settings.robux_currency;
        if !chosen.is_empty() {
            return chosen.clone();
        }
        let pack = self.shelf.packs.as_ref().and_then(|p| p.as_ref().ok()).and_then(|p| p.first());
        pack.map_or("USD".to_owned(), |p| p.currency.clone())
    }

    fn currency_choice(&mut self, ui: &mut egui::Ui) {
        let now = self.shown_currency();
        let Some(Ok(rates)) = &self.shelf.rates else {
            ui.add_enabled_ui(false, |ui| pill(ui, None, &now, Fill::Glass, 36.0));
            return;
        };
        let mut picked = None;
        egui::ComboBox::from_id_salt("robux-currency").selected_text(&now).width(110.0).height(320.0).show_ui(ui, |ui| {
            ui.add(egui::TextEdit::singleline(&mut self.shelf.find_currency).hint_text("Find").desired_width(96.0));
            if ui.selectable_label(self.settings.robux_currency.is_empty(), "My country's").clicked() {
                picked = Some(String::new());
            }
            let want = self.shelf.find_currency.trim().to_uppercase();
            // The ones people look for most, then every other by name.
            let first = ["THB", "USD", "EUR", "GBP", "JPY", "KRW", "SGD", "MYR", "PHP", "IDR", "VND", "INR"];
            let rest = rates.currencies().filter(|c| !first.contains(c));
            for c in first.into_iter().chain(rest).filter(|c| c.contains(&want)) {
                if ui.selectable_label(now == c, c).clicked() {
                    picked = Some(c.to_owned());
                }
            }
        });
        if let Some(c) = picked {
            self.settings.robux_currency = c;
            self.shelf.find_currency.clear();
            save_settings(&self.settings);
        }
    }

    fn pack_cards(&self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let p = pal(ui);
        let packs = match &self.shelf.packs {
            Some(Ok(packs)) => packs,
            Some(Err(e)) => {
                notice(ui, Icon::Robux, "Roblox's prices could not be read", e);
                return;
            }
            None => {
                card_frame(ui, 20).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.vertical_centered(|ui| loader(ui, 30.0));
                });
                return;
            }
        };
        let Some(best) = packs.first() else { return };
        let currency = self.shown_currency();
        let rates = self.shelf.rates.as_ref().and_then(|r| r.as_ref().ok());
        card_frame(ui, 22).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Most Robux for your money").font(bold(13.0)).color(crate::theme::accent_color(ui)));
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("{} Robux", format_commas(best.robux))).font(bold(30.0)));
                ui.label(RichText::new(format!("for {}", price(best.price, best, rates, &currency))).font(bold(18.0)).color(p.muted));
            });
            let mut about = format!("{} for every 100 Robux", price(best.per_hundred(), best, rates, &currency));
            if let Some(x) = best.extra() {
                about += &format!(", and {x:.0}% more than the phone app gives for the same price");
            }
            ui.label(RichText::new(about).color(p.muted));
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                if pill(ui, Some(Icon::Out), "Open Roblox's shop", Fill::Primary, 42.0).clicked() {
                    acts.push(Action::OpenUrl(SHOP.into()));
                }
                if pill(ui, None, "Redeem a gift card", Fill::Glass, 42.0).clicked() {
                    acts.push(Action::OpenUrl(REDEEM.into()));
                }
                if pill(ui, None, "My transactions", Fill::Glass, 42.0).clicked() {
                    acts.push(Action::OpenUrl(TRANSACTIONS.into()));
                }
            });
            ui.add_space(4.0);
            hint(
                ui,
                "These are the prices Roblox's own shop page shows this PC right now. You pay on roblox.com; DXMproject \
                 never sees your card and never buys anything."
                    .to_owned(),
            );
        });
        ui.add_space(10.0);

        let dearest = packs.iter().map(Pack::per_hundred).fold(0.0, f64::max);
        for (i, pack) in packs.iter().enumerate() {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::hover());
            ui.add_space(6.0);
            ui.painter().rect_filled(rect, 16, if i == 0 { p.selected_bg } else { p.surface_bg });
            rank(ui, rect, i);
            let x = rect.left() + 62.0;
            line(ui, pos2(x, rect.top() + 11.0), &format!("{} Robux", format_commas(pack.robux)), bold(15.0), p.text, 180.0);
            let sub = pack.in_app.filter(|n| *n < pack.robux).map_or(String::new(), |n| format!("{} in the phone app", format_commas(n)));
            line(ui, pos2(x, rect.top() + 33.0), &sub, FontId::proportional(12.0), p.muted, 180.0);

            let right = rect.right() - 18.0;
            right_line(ui, pos2(right, rect.top() + 11.0), &price(pack.price, pack, rates, &currency), bold(15.0), p.text);
            let paid = if currency == pack.currency { String::new() } else { format!("charged as {}", money(pack.price, &pack.currency)) };
            right_line(ui, pos2(right, rect.top() + 33.0), &paid, FontId::proportional(12.0), p.muted);

            let mid = rect.left() + rect.width() * 0.40;
            let w = (right - 150.0 - mid).max(40.0);
            let each = format!("{} per 100", price(pack.per_hundred(), pack, rates, &currency));
            line(ui, pos2(mid, rect.top() + 13.0), &each, FontId::proportional(13.0), p.text, w);
            share_bar(ui, Rect::from_min_size(pos2(mid, rect.top() + 38.0), vec2(w, 5.0)), pack.per_hundred() / dearest, i == 0);
        }
    }

    fn store_card(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let p = pal(ui);
        let currency = self.shown_currency();
        let Some(stores) = &self.shelf.stores else { return };
        card_frame(ui, 20).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("Premium price by country").font(bold(18.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.shelf.reading_stores {
                        loader(ui, 24.0);
                        ui.label(RichText::new("Reading every store").color(p.muted));
                    } else if pill(ui, Some(Icon::Refresh), "Read again", Fill::Glass, 34.0).clicked() {
                        acts.push(Action::ReadStores);
                    }
                });
            });
            ui.add_space(6.0);
            let names = PLANS.map(|n| format!("Premium {n}"));
            if let Some(i) = segmented(ui, &[&names[0], &names[1], &names[2]], self.shelf.plan) {
                self.shelf.plan = i;
            }
            ui.add_space(4.0);
            hint(
                ui,
                format!(
                    "Roblox does not publish Robux pack prices for other countries, so these are not pack prices. They are what \
                     a month of Premium costs in each country's App Store, read on {}. Percentages compare with your country. \
                     A store charges the price of the country an account belongs to.",
                    stores.day
                ),
            );
            ui.add_space(6.0);
            let Some(Ok(rates)) = &self.shelf.rates else {
                let text = match &self.shelf.rates {
                    Some(Err(e)) => format!("No exchange rates, so the countries can't be compared: {e}"),
                    _ => "Getting today's exchange rates...".to_owned(),
                };
                hint(ui, text);
                return;
            };
            let list = stores.ranking(self.shelf.plan, rates, &currency);
            let dearest = list.iter().filter_map(|x| x.1).fold(0.0, f64::max);
            let here = self.shelf.packs.as_ref().and_then(|p| p.as_ref().ok()).and_then(|p| p.first()).map(|p| p.currency.as_str());
            let mine = list.iter().find(|(i, _)| Some(COUNTRIES[*i].currency) == here).and_then(|x| x.1);
            for (n, (i, shown)) in list.into_iter().enumerate() {
                let c = &COUNTRIES[i];
                let home = Some(c.currency) == here;
                let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                if home || r.hovered() {
                    ui.painter().rect_filled(rect, 13, if home { p.selected_bg } else { p.hover_bg });
                }
                let y = rect.center().y - 9.0;
                if shown.is_some() {
                    rank(ui, rect, n);
                }
                let name = if home { format!("{}  ·  you", c.name) } else { c.name.to_owned() };
                line(ui, pos2(rect.left() + 62.0, y), &name, bold(14.0), if shown.is_some() { p.text } else { p.muted }, 170.0);
                let right = rect.right() - 18.0;
                let Some(v) = shown else {
                    right_line(ui, pos2(right, y), "No data", FontId::proportional(13.0), p.muted);
                    continue;
                };
                right_line(ui, pos2(right, y), &money(v, &currency), bold(14.0), p.text);
                let mid = rect.left() + rect.width() * 0.34;
                let w = rect.width() * 0.24;
                share_bar(ui, Rect::from_min_size(pos2(mid, rect.center().y - 2.0), vec2(w, 5.0)), v / dearest, n == 0);
                if let Some(local) = stores.prices[i].map(|p| p[self.shelf.plan]).filter(|_| c.currency != currency) {
                    line(ui, pos2(mid + w + 18.0, y), &money(local, c.currency), FontId::proportional(13.0), p.muted, 120.0);
                }
                if let Some(mine) = mine.filter(|_| !home) {
                    let off = (v / mine - 1.0) * 100.0;
                    let color = if off < -0.5 { GREEN } else if off > 0.5 { RED } else { p.muted };
                    right_line(ui, pos2(right - 128.0, y), &format!("{off:+.0}%"), bold(13.0), color);
                }
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Open this country's App Store page").clicked() {
                    acts.push(Action::OpenUrl(c.page()));
                }
            }
        });
    }

    fn rates_note(&self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let text = match &self.shelf.rates {
            Some(Ok(r)) => format!("Exchange rates of {}. Your bank may use slightly different ones.", r.day),
            _ => return,
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(text).size(12.5).color(pal(ui).muted));
            if ui.link(RichText::new("Rates By Exchange Rate API").size(12.5)).clicked() {
                acts.push(Action::OpenUrl(RATES_BY.into()));
            }
        });
    }
}

/// An amount in the pack's currency, shown in the chosen one when there is a rate for it.
fn price(amount: f64, pack: &Pack, rates: Option<&Rates>, currency: &str) -> String {
    match rates.and_then(|r| r.convert(amount, &pack.currency, currency)) {
        Some(v) => money(v, currency),
        None => money(amount, &pack.currency),
    }
}

fn rank(ui: &egui::Ui, row: Rect, i: usize) {
    let p = pal(ui);
    let at = pos2(row.left() + 32.0, row.center().y);
    if i == 0 {
        ui.painter().circle_filled(at, 14.0, GREEN.gamma_multiply(0.22));
        paint_icon(ui, Icon::Star, at, 16.0, GREEN);
    } else {
        ui.painter().text(at, egui::Align2::CENTER_CENTER, (i + 1).to_string(), bold(13.5), p.muted);
    }
}

fn right_line(ui: &egui::Ui, at: egui::Pos2, text: &str, font: FontId, color: egui::Color32) {
    ui.painter().text(at, egui::Align2::RIGHT_TOP, text, font, color);
}

fn share_bar(ui: &egui::Ui, rect: Rect, part: f64, best: bool) {
    let p = pal(ui);
    ui.painter().rect_filled(rect, 3, p.placeholder);
    let fill = Rect::from_min_size(rect.min, vec2(rect.width() * part.clamp(0.02, 1.0) as f32, rect.height()));
    ui.painter().rect_filled(fill, 3, if best { GREEN } else { p.text.gamma_multiply(0.7) });
}
