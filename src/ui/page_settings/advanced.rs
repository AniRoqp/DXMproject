// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What is rarely needed: the links of roblox.com, and the files DXMproject keeps.

use eframe::egui::{self, pos2, vec2, Align2, CursorIcon, FontId, RichText, Sense, Ui, WidgetInfo};

use super::{card, rule};
use crate::app::DxmApp;
use crate::auth::{data_dir, write_ids};
use crate::roblox_process::{handler_status, register, restore};
use crate::theme::{bold, pal};
use crate::types::Action;
use crate::ui::icons::{paint_icon, Icon};
use crate::ui::widgets::{hint, muted};

pub(super) fn show(app: &mut DxmApp, ui: &mut Ui, acts: &mut Vec<Action>) {
    card(ui, |ui| {
        app.settings_advanced_open ^= header(ui, app.settings_advanced_open);
        if app.settings_advanced_open {
            rule(ui);
            links(app, ui);
            rule(ui);
            data(app, ui, acts);
        }
    });
}

/// The whole line opens and closes the card. Says when it was clicked.
fn header(ui: &mut Ui, open: bool) -> bool {
    let p = pal(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), open, "Advanced"));
    let arrow = if resp.hovered() || resp.has_focus() { p.text } else { p.muted };
    let (icon, about) = if open { (Icon::Down, "Hide") } else { (Icon::Forward, "Roblox Links  •  Data & Cache") };
    let (left, right) = (rect.left_center(), rect.right_center());
    paint_icon(ui, icon, left + vec2(8.0, 0.0), 16.0, arrow);
    ui.painter().text(pos2(left.x + 26.0, left.y), Align2::LEFT_CENTER, "Advanced", bold(17.0), p.text);
    ui.painter().text(right, Align2::RIGHT_CENTER, about, FontId::proportional(12.0), p.muted);
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn links(app: &mut DxmApp, ui: &mut Ui) {
    ui.label(RichText::new("Roblox Links").font(bold(15.0)));
    ui.label(muted(ui, "When you press Play on roblox.com, DXMproject can be the one that starts the game.", 14.0));
    ui.horizontal(|ui| {
        ui.label(muted(ui, "Active handler:", 14.0));
        ui.label(RichText::new(&app.handler).strong());
    });
    ui.horizontal(|ui| {
        let take = ui.button("Use DXMproject for Roblox links").clicked();
        let give_back = ui.button("Restore original").clicked();
        if take || give_back {
            let said = if take { register() } else { restore() };
            app.status = said.unwrap_or_else(|why| format!("Error: {why}"));
            app.handler = handler_status();
        }
    });
}

fn data(app: &mut DxmApp, ui: &mut Ui, acts: &mut Vec<Action>) {
    ui.label(RichText::new("Data & Cache").font(bold(15.0)));
    ui.horizontal(|ui| {
        if ui.button("Refresh games").on_hover_text("Reads charts, lists, friends and pictures again").clicked() {
            app.force_refresh_games();
        }
        let clear = ui
            .button("Clear Continue list")
            .on_hover_text("Empties it on this PC. Roblox keeps its own list, so it fills up again in a few minutes.");
        if clear.clicked() {
            app.just_launched.clear();
            app.recent_ids.clear();
            app.recent.clear();
            write_ids("recent.txt", &[]);
        }
        if ui.button("Open data folder").clicked() {
            acts.push(Action::ShowFolder(data_dir()));
        }
    });
    hint(ui, format!("Saved in {}", data_dir().display()));
}
