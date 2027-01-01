// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Roblox's charts: one chip for each, and the games of the chosen one.

use eframe::egui::{Ui, Vec2};

use crate::app::DxmApp;
use crate::types::Action;
use crate::ui::icons::Icon;
use crate::ui::shell::arrive;
use crate::ui::widgets::*;

impl DxmApp {
    pub fn page_charts(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            page_title(ui, "Charts");
            let syncing = Self::is_sync_active(&self.sorts_sync_started);
            sync_refresh_control(ui, syncing, "Updates by itself now and then. Click to do it now", acts);
        });
        ui.add_space(12.0);
        let sorts = match &self.sorts {
            None => return skeleton_grid(ui, 4),
            Some(Err(why)) => return notice(ui, Icon::Close, "Could not load the charts", why),
            Some(Ok(none)) if none.is_empty() => {
                return notice(ui, Icon::Charts, "No charts right now", "Roblox sent an empty list. Try again in a little while.");
            }
            Some(Ok(sorts)) => sorts,
        };

        let mut picked = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(8.0);
            for (i, sort) in sorts.iter().enumerate() {
                if chip(ui, &sort.title, i == self.chart).clicked() {
                    picked = Some(i);
                }
            }
        });
        ui.add_space(18.0);
        // After a refresh there may be fewer charts than before. Then none is chosen until the app has noticed.
        if let Some(sort) = sorts.get(self.chart) {
            arrive(ui, 1, |ui| wide_grid(ui, &sort.games, &self.covers.wide, self.current_card_preview(), acts));
        }
        self.chart = picked.unwrap_or(self.chart);
    }
}
