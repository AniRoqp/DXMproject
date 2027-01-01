// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The strip of numbers over the game.

use eframe::egui::Ui;

use super::{card, row, title};
use crate::app::DxmApp;
use crate::auth::save_settings;
use crate::overlay::{OverlayConfig, Spot, HOTKEY};
use crate::types::Action;
use crate::ui::icons::Icon;
use crate::ui::widgets::{hint, pill, pill_sized, segmented, toggle, Fill};

pub(super) fn show(app: &mut DxmApp, ui: &mut Ui, _: &mut Vec<Action>) {
    let before = app.settings.overlay.clone();
    let mut preview = false;
    card(ui, |ui| preview = controls(ui, &mut app.settings.overlay));
    let changed = app.settings.overlay != before;
    if changed {
        save_settings(&app.settings);
    }
    if changed || preview {
        // Shown for a moment even without a game, so every change can be seen.
        app.overlay.apply(&app.settings.overlay, true);
    }
}

/// Says whether a preview is wanted.
fn controls(ui: &mut Ui, o: &mut OverlayConfig) -> bool {
    let mut preview = false;
    ui.label(title("In-game overlay"));
    ui.add_space(8.0);
    toggle(ui, &mut o.on, "Show live numbers on top of Roblox");
    ui.add_enabled_ui(o.on, |ui| {
        ui.add_space(6.0);
        row(ui, 34.0, 10.0, |ui| {
            let numbers = [(&mut o.fps, "FPS"), (&mut o.cpu, "CPU"), (&mut o.gpu, "GPU"), (&mut o.ram, "RAM"), (&mut o.ping, "PING")];
            for (on, name) in numbers {
                let (icon, fill) = if *on { (Some(Icon::Check), Fill::Primary) } else { (None, Fill::Glass) };
                *on ^= pill_sized(ui, icon, name, fill, 34.0, 84.0).clicked();
            }
        });
        ui.add_space(10.0);
        row(ui, 38.0, 10.0, |ui| {
            if let Some(i) = segmented(ui, &Spot::ALL.map(|s| s.2), o.spot.index()) {
                o.spot = Spot::ALL[i].0;
            }
            preview = pill(ui, None, "Preview", Fill::Glass, 38.0).clicked();
        });
    });
    ui.add_space(6.0);
    hint(
        ui,
        format!(
            "It is there while Roblox is the window in front, as long as DXMproject runs, which it also does in the tray. {HOTKEY} \
             hides it and brings it back. Windows knows all of these numbers, so nothing is put into Roblox."
        ),
    );
    preview
}
