// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What friends see on Discord.

use eframe::egui::{Color32, RichText, Ui};

use super::{badge, card, heading, in_demo, row};
use crate::app::DxmApp;
use crate::auth::save_settings;
use crate::discord_rpc::{Status, OUR_APP_ID};
use crate::theme::{pal, GREEN, ORANGE};
use crate::types::{Action, Settings};
use crate::ui::widgets::{hint, muted, text_box, toggle};

pub(super) fn show(app: &mut DxmApp, ui: &mut Ui, _: &mut Vec<Action>) {
    let status = app.discord_rpc.status();
    let s = &mut app.settings;
    let mut changed = false;
    card(ui, |ui| {
        heading(ui, "Discord Rich Presence", |ui| {
            let (text, color) = state(s.discord.on, status.connected, pal(ui).muted);
            badge(ui, text, 11.5, color, true);
        });
        ui.add_space(8.0);
        changed |= toggle(ui, &mut s.discord.on, "Show on Discord what I play and what DXMproject is doing").changed();
        if s.discord.on {
            changed |= details(ui, s, &status);
        } else {
            hint(ui, "Nothing is sent to Discord. Switched on, your profile there shows the Roblox game you are in.");
        }
    });
    if changed {
        save_settings(&app.settings);
        app.sync_discord_presence();
        // Its menu has the same switch.
        app.sync_tray_state();
        in_demo(app);
    }
}

fn details(ui: &mut Ui, s: &mut Settings, status: &Status) -> bool {
    let mut changed =
        toggle(ui, &mut s.discord.when_idle, "Show \"Browsing DXMproject\" while I am not in a game").changed();
    let mut typing = false;
    row(ui, 34.0, 10.0, |ui| {
        ui.label("Application ID (optional):");
        let id = &mut s.discord.app_id;
        let field = text_box(ui, id, &format!("Default ({OUR_APP_ID})"), 210.0);
        typing = field.has_focus();
        if field.lost_focus() {
            *id = id.trim().to_owned();
            changed = true;
        }
        if !id.trim().is_empty() && ui.button("Use Default").clicked() {
            id.clear();
            changed = true;
        }
    });
    if !typing && !can_be_used(&s.discord.app_id) {
        let text = "An application ID is a number with at least 15 digits. Until then the default is used.";
        ui.label(RichText::new(text).size(12.5).color(ORANGE));
    }
    hint(
        ui,
        "Discord shows the game with its name, creator, picture and how long you have been in it, and a button that opens it on \
         Roblox. Leave the ID empty unless you made an application of your own at discord.com/developers/applications."
            .to_owned(),
    );
    if !status.text.is_empty() {
        ui.label(muted(ui, format!("Status: {}", status.text), 12.5));
    }
    changed
}

fn state(on: bool, connected: bool, off: Color32) -> (&'static str, Color32) {
    match (on, connected) {
        (false, _) => ("Disabled", off),
        (true, true) => ("Connected", GREEN),
        (true, false) => ("Waiting for Discord", ORANGE),
    }
}

/// Empty means the default. `discord_rpc` also falls back to it for anything that is no ID.
fn can_be_used(id: &str) -> bool {
    let id = id.trim();
    id.is_empty() || id.len() >= 15 && id.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_badge_follows_the_switch_first() {
        let off = Color32::GRAY;
        assert_eq!(state(false, false, off), ("Disabled", off));
        assert_eq!(state(false, true, off), ("Disabled", off));
        assert_eq!(state(true, true, off), ("Connected", GREEN));
        assert_eq!(state(true, false, off), ("Waiting for Discord", ORANGE));
    }

    #[test]
    fn only_a_long_number_can_be_an_application_id() {
        for (id, ok) in [
            ("", true), ("  ", true), (OUR_APP_ID, true), (" 123456789012345 ", true),
            ("12345678901234", false), ("12345678901234x", false), ("my app", false),
        ] {
            assert_eq!(can_be_used(id), ok, "{id:?}");
        }
    }
}
