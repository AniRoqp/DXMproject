use eframe::egui;

use crate::app::DxmApp;
use crate::types::Action;
use crate::ui::icons::Icon;
use crate::ui::shell::arrive;
use crate::ui::widgets::*;

impl DxmApp {
    pub fn page_charts(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let syncing = Self::is_sync_active(&self.sorts_sync_started);
        ui.horizontal(|ui| {
            page_title(ui, "Charts");
            sync_refresh_control(ui, syncing, "Charts refresh on their own. Click to do it now.", acts);
        });
        ui.add_space(12.0);
        let mut picked = None;
        match &self.sorts {
            None => skeleton_grid(ui, 4),
            Some(Err(e)) => notice(ui, Icon::Close, "Could not load the charts", e),
            Some(Ok(sorts)) => {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                    for (i, s) in sorts.iter().enumerate() {
                        if chip(ui, &s.title, self.chart == i).clicked() {
                            picked = Some(i);
                        }
                    }
                });
                ui.add_space(18.0);
                if let Some(s) = sorts.get(self.chart) {
                    let preview = self.current_card_preview();
                    arrive(ui, 0, |ui| wide_grid(ui, &s.games, &self.wide, preview, acts));
                }
            }
        }
        if let Some(i) = picked {
            self.chart = i;
        }
    }
}
