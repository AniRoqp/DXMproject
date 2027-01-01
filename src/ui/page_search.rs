// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What the last search found.

use eframe::egui::Ui;

use crate::app::DxmApp;
use crate::types::Action;
use crate::ui::icons::Icon;
use crate::ui::shell::arrive;
use crate::ui::widgets::*;

impl DxmApp {
    pub fn page_search(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        page_title(ui, &format!("Results for “{}”", self.searched));
        ui.add_space(14.0);
        if self.searching {
            return skeleton_grid(ui, 3);
        }
        match &self.results {
            Some(Ok(none)) if none.is_empty() => {
                notice(ui, Icon::Search, "No games found", "Try fewer words, or paste the link of a game to go straight to it.");
            }
            Some(Ok(games)) => arrive(ui, 0, |ui| Cards::of(self).grid(ui, games, acts)),
            Some(Err(why)) => notice(ui, Icon::Close, "Search failed", why),
            None => {}
        }
    }
}
