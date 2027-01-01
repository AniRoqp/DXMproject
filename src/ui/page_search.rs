use eframe::egui;

use crate::app::DxmApp;
use crate::types::Action;
use crate::ui::icons::Icon;
use crate::ui::shell::arrive;
use crate::ui::widgets::*;

impl DxmApp {
    pub fn page_search(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        page_title(ui, &format!("Results for “{}”", self.searched));
        ui.add_space(14.0);
        if self.searching {
            skeleton_grid(ui, 3);
            return;
        }
        match &self.results {
            Some(Err(e)) => notice(ui, Icon::Close, "Search failed", e),
            Some(Ok(v)) if v.is_empty() => {
                notice(ui, Icon::Search, "No games found", "Try fewer words, or paste a game link.");
            }
            Some(Ok(v)) => {
                let preview = self.current_card_preview();
                arrive(ui, 0, |ui| wide_grid(ui, v, &self.wide, preview, acts));
            }
            None => {}
        }
    }
}
