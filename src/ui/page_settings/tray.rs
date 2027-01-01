// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The icon in the tray, and starting together with Windows.

use eframe::egui::{Color32, RichText, Ui};

use super::{badge, card, heading, in_demo};
use crate::app::DxmApp;
use crate::auth::save_settings;
use crate::theme::{pal, GREEN, ORANGE, RED};
use crate::tray::set_windows_startup;
use crate::types::{Action, Settings};
use crate::ui::widgets::{hint, toggle};

pub(super) fn show(app: &mut DxmApp, ui: &mut Ui, _: &mut Vec<Action>) {
    card(ui, |ui| {
        heading(ui, "System Tray & Startup", |ui| {
            let (text, color) = summary(&app.settings);
            badge(ui, text, 11.5, color.unwrap_or(pal(ui).muted), true);
        });
        ui.add_space(8.0);
        in_tray(app, ui);
        ui.add_space(6.0);
        with_windows(app, ui);
        hint(
            ui,
            "A right click on the icon in the tray opens the window, switches Discord on and off, looks for updates or quits."
                .to_owned(),
        );
        if let Some(error) = &app.startup_err {
            ui.label(RichText::new(error).size(12.0).color(RED));
        }
    });
}

fn in_tray(app: &mut DxmApp, ui: &mut Ui) {
    let s = &mut app.settings;
    let mut changed = false;
    if toggle(ui, &mut s.tray.on, "Show DXMproject in the tray next to the clock").changed() {
        changed = true;
        app.status = match s.tray.on {
            true => "DXMproject has an icon in the tray now",
            false => "The icon in the tray is gone",
        }
        .to_owned();
    }
    let (mut hide, mut quit) = (false, false);
    ui.add_enabled_ui(s.tray.on, |ui| {
        ui.indent("tray", |ui| {
            changed |= toggle(ui, &mut s.tray.close_hides, "The close button only puts the window away").changed();
            ui.horizontal(|ui| {
                hide = ui.button("Minimize to Tray now").clicked();
                quit = ui.button(RichText::new("Quit DXMproject").color(RED)).clicked();
            });
        });
    });
    if changed {
        save_settings(&app.settings);
        app.sync_tray_state();
    }
    if hide {
        // Where the window went has to be said only once.
        let told = std::mem::replace(&mut app.tray_minimize_balloon_shown, true);
        app.hide_to_tray(ui.ctx(), !told);
    }
    if quit {
        app.quit_app();
    }
}

fn with_windows(app: &mut DxmApp, ui: &mut Ui) {
    // Windows has the last word on both, so the switches work on copies.
    let before = (app.settings.startup.with_windows, app.settings.startup.hidden);
    let (mut on, mut hidden) = before;
    toggle(ui, &mut on, "Start DXMproject automatically with Windows");
    ui.add_enabled_ui(before.0, |ui| {
        ui.indent("startup", |ui| toggle(ui, &mut hidden, "Start in the tray, without a window (--tray)"));
    });
    if (on, hidden) == before || in_demo(app) {
        return;
    }
    app.startup_err = set_windows_startup(on, hidden).err();
    if app.startup_err.is_none() {
        (app.settings.startup.with_windows, app.settings.startup.hidden) = (on, hidden);
        save_settings(&app.settings);
        app.sync_tray_state();
        app.status = match (on, hidden) {
            (true, true) => "DXMproject starts with Windows, in the tray",
            (true, false) => "DXMproject starts with Windows, with its window",
            (false, _) => "DXMproject no longer starts with Windows",
        }
        .to_owned();
    }
}

/// Both switches in a few words, grey if neither is on.
fn summary(s: &Settings) -> (&'static str, Option<Color32>) {
    if s.tray.on {
        (if s.startup.with_windows { "Tray & Startup On" } else { "Tray Active" }, Some(GREEN))
    } else if s.startup.with_windows {
        ("Startup On", Some(ORANGE))
    } else {
        ("Standard Window", None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_badge_sums_up_both_switches() {
        let mut s = Settings::default();
        s.tray.on = false;
        assert_eq!(summary(&s), ("Standard Window", None));
        s.startup.with_windows = true;
        assert_eq!(summary(&s), ("Startup On", Some(ORANGE)));
        s.tray.on = true;
        assert_eq!(summary(&s), ("Tray & Startup On", Some(GREEN)));
        s.startup.with_windows = false;
        assert_eq!(summary(&s), ("Tray Active", Some(GREEN)));
    }
}
