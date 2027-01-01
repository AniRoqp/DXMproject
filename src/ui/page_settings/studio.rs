// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What DXMproject does for Roblox Studio.

use eframe::egui::Ui;

use super::{card, in_demo, title};
use crate::app::DxmApp;
use crate::auth::save_settings;
use crate::studio::switch_flags;
use crate::types::Action;
use crate::ui::widgets::{hint, toggle};

pub(super) fn show(app: &mut DxmApp, ui: &mut Ui, _: &mut Vec<Action>) {
    let s = &mut app.settings;
    let (studio, overlay) = (s.studio, s.overlay.studio);
    card(ui, |ui| {
        ui.label(title("Roblox Studio"));
        for (on, name, about) in [
            (
                &mut s.studio.fastflags,
                "Use my FastFlags in Studio too",
                "Opening Studio from here puts them into its folder, and switching this off takes them out again. Your frame \
                 limit is for games only.",
            ),
            (
                &mut s.overlay.studio,
                "Show the overlay on top of Studio",
                "With CPU, GPU and RAM. Studio draws several pictures at a time, which makes a frame count wrong, and there \
                 is no server to measure a ping to.",
            ),
            (
                &mut s.studio.discord,
                "Tell Discord when Studio is open",
                "Your friends see that you are building something, but not where.",
            ),
        ] {
            ui.add_space(6.0);
            toggle(ui, on, name);
            hint(ui, about.to_owned());
        }
    });

    let now = app.settings.studio;
    if (studio, overlay) == (now, app.settings.overlay.studio) {
        return;
    }
    save_settings(&app.settings);
    if overlay != app.settings.overlay.studio {
        app.overlay.apply(&app.settings.overlay, false);
    }
    if studio.discord != now.discord {
        app.sync_discord_presence();
    }
    // When it fails the switch stays on: the flags are written as soon as Studio is found.
    if studio.fastflags != now.fastflags && !in_demo(app) {
        app.status = match (switch_flags(now.fastflags), now.fastflags) {
            (Err(why), _) => why,
            (Ok(()), true) => "Studio uses your FastFlags from its next start".to_owned(),
            (Ok(()), false) => "Studio goes back to its own flags at its next start".to_owned(),
        };
    }
}
