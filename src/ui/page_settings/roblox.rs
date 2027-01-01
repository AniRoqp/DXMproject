// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The Roblox client, and how much of the PC DXMproject itself may take.

use std::ops::RangeInclusive;
use std::path::Path;

use eframe::egui::{ComboBox, RichText, Ui};

use super::{card, choice, in_demo, let_go, row, rule, slider, title};
use crate::app::{DxmApp, DEMO};
use crate::auth::save_settings;
use crate::roblox_process::{apply_fps_setting, close_tray_roblox_processes, find_player};
use crate::telemetry::current_process_ram_mb;
use crate::theme::{accent_color, ORANGE};
use crate::types::Action;
use crate::ui::widgets::{hint, muted, toggle};

pub(super) fn show(app: &mut DxmApp, ui: &mut Ui, acts: &mut Vec<Action>) {
    card(ui, |ui| {
        ui.label(title("Roblox Client & Performance"));
        ui.add_space(8.0);
        frame_limit(app, ui);
        rule(ui);
        own_limits(app, ui);
        ui.add_space(8.0);
        auto_close(app, ui);
        ui.add_space(8.0);
        installed(app, ui, acts);
    });
}

// ---- Frames ----

const FPS: [Option<u32>; 6] = [None, Some(60), Some(120), Some(144), Some(240), Some(999)];

fn fps_label(limit: Option<u32>) -> String {
    match limit {
        None => "Default".to_owned(),
        Some(999) => "999 FPS (Unlimited)".to_owned(),
        Some(n) => format!("{n} FPS"),
    }
}

fn frame_limit(app: &mut DxmApp, ui: &mut Ui) {
    let before = app.settings.fps;
    row(ui, 31.0, 10.0, |ui| {
        ui.label("Target FPS limit:");
        ComboBox::from_id_salt("fps-limit").selected_text(fps_label(before)).height(300.0).show_ui(ui, |ui| {
            for limit in FPS {
                ui.selectable_value(&mut app.settings.fps, limit, fps_label(limit));
            }
        });
    });
    hint(
        ui,
        "Goes into Roblox's ClientSettings\\ClientAppSettings.json as DFIntTaskSchedulerTargetFps and counts from the next \
         game you start."
            .to_owned(),
    );
    let now = app.settings.fps;
    if now == before {
        return;
    }
    save_settings(&app.settings);
    if in_demo(app) {
        return;
    }
    app.player_path = find_player();
    app.status = match (apply_fps_setting(now), now) {
        (Err(why), _) => format!("Your choice is saved, but {why}"),
        (Ok(()), None) => "Roblox goes back to its own frame limit".to_owned(),
        (Ok(()), Some(_)) => format!("Roblox may draw up to {}", fps_label(now)),
    };
}

// ---- DXMproject's own share of the PC ----

/// A limit with buttons for the usual values and a slider for the ones in between. `None` is no limit.
struct Limit {
    name: &'static str,
    none: &'static str,
    unit: &'static str,
    usual: &'static [u32],
    range: RangeInclusive<u32>,
    step: f64,
    /// Where the slider stands without a limit.
    rest: u32,
}

const RAM: Limit = Limit {
    name: "DXMproject RAM limit:",
    none: "Auto",
    unit: " MB",
    usual: &[192, 256, 512, 1024],
    range: 128..=2048,
    step: 32.0,
    rest: 512,
};

const CPU: Limit = Limit {
    name: "DXMproject CPU limit:",
    none: "Unlimited",
    unit: "%",
    usual: &[25, 50, 75],
    range: 15..=100,
    step: 5.0,
    rest: 100,
};

impl Limit {
    fn text(&self, limit: Option<u32>) -> String {
        limit.map_or(self.none.to_owned(), |v| format!("{v}{}", self.unit))
    }

    /// `more` comes behind the slider.
    fn show(&self, ui: &mut Ui, limit: &mut Option<u32>, in_use: Option<f32>, more: impl FnOnce(&mut Ui)) {
        ui.horizontal(|ui| {
            ui.label(self.name);
            ui.label(RichText::new(self.text(*limit)).color(accent_color(ui)));
            if let Some(mb) = in_use {
                ui.label(muted(ui, format!("(now {mb:.0} MB)"), 12.0));
            }
        });
        row(ui, 31.0, 6.0, |ui| {
            for value in std::iter::once(None).chain(self.usual.iter().copied().map(Some)) {
                if choice(ui, &self.text(value), 12.0, *limit == value) {
                    *limit = value;
                }
            }
            let mut at = limit.unwrap_or(self.rest);
            if ui.add(slider(&mut at, self.range.clone()).step_by(self.step).suffix(self.unit)).changed() {
                *limit = Some(at);
            }
            more(ui);
        });
    }
}

fn own_limits(app: &mut DxmApp, ui: &mut Ui) {
    let s = &mut app.settings;
    let before = (s.limits.ram_mb, s.limits.cpu_percent);
    let mut trim = false;
    RAM.show(ui, &mut s.limits.ram_mb, current_process_ram_mb(), |ui| trim = ui.button("Trim RAM Now").clicked());
    ui.add_space(8.0);
    let mut cpu = s.limits.cpu_percent.map(u32::from);
    CPU.show(ui, &mut cpu, None, |_| {});
    s.limits.cpu_percent = cpu_share(cpu);
    let changed = before != (s.limits.ram_mb, s.limits.cpu_percent);
    hint(ui, "These hold back DXMproject alone, like the chip button at the top. Your games keep the whole PC.");

    // Not on the way: dragging past 15% would slow down the very window the slider is in.
    if let_go(ui, "limits", changed) {
        save_settings(&app.settings);
        app.apply_runtime_resource_limits(false);
    }
    if trim {
        app.apply_runtime_resource_limits(true);
    }
}

/// The whole processor is no limit.
fn cpu_share(pct: Option<u32>) -> Option<u8> {
    pct.and_then(|pct| u8::try_from(pct).ok()).filter(|pct| *pct < 100)
}

// ---- The client ----

fn auto_close(app: &mut DxmApp, ui: &mut Ui) {
    let clicked = toggle(ui, &mut app.settings.close_roblox, "Close the Roblox app when I leave a game, also in the tray");
    hint(
        ui,
        "DXMproject has to be running for this, the tray is enough. Without it the Roblox app stays open as usual.".to_owned(),
    );
    if !clicked.changed() {
        return;
    }
    save_settings(&app.settings);
    if in_demo(app) {
        return;
    }
    let on = app.settings.close_roblox;
    app.watcher.auto_close(on);
    if on {
        close_tray_roblox_processes();
    }
    app.status = match on {
        true => "Roblox closes when you leave a game",
        false => "Roblox stays open when you leave a game",
    }
    .to_owned();
}

fn installed(app: &mut DxmApp, ui: &mut Ui, acts: &mut Vec<Action>) {
    let mut scan = false;
    match &app.player_path {
        Some(path) => {
            ui.label(format!("Detected Roblox version: {}", version(path)));
            hint(ui, path.display().to_string());
            let mut check = false;
            ui.horizontal(|ui| {
                if ui.button("Open Roblox folder").clicked() {
                    acts.extend(path.parent().map(|dir| Action::ShowFolder(dir.to_owned())));
                }
                scan = ui.button("Re-scan").clicked();
                check = ui.button("Check Update").clicked();
            });
            if check {
                app.check_updates(true);
            }
        }
        // The app looks for it in the background when it starts, and for the links at the same time.
        None if app.handler == "Checking..." && !DEMO => {
            ui.label(muted(ui, "Looking for Roblox...", 14.0));
        }
        None => {
            let text = "RobloxPlayerBeta.exe is not on this PC. Get Roblox from roblox.com once, then look again.";
            ui.label(RichText::new(text).color(ORANGE));
            scan = ui.button("Re-scan").clicked();
        }
    }
    if scan && !in_demo(app) {
        app.player_path = find_player();
        app.roblox_update_available = None;
        app.status = match &app.player_path {
            Some(path) => format!("Roblox is in {}", path.display()),
            None => "There is still no Roblox on this PC".to_owned(),
        };
        if app.player_path.is_some() {
            app.check_updates(false);
        }
    }
}

/// Roblox names the folder of a player after its version.
fn version(player: &Path) -> String {
    player.parent().and_then(Path::file_name).map_or("Unknown".into(), |name| name.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::super::tests::{frame, window};
    use super::*;

    #[test]
    fn frame_limits_have_names() {
        let names = [None, Some(60), Some(90), Some(999)].map(fps_label);
        assert_eq!(names, ["Default", "60 FPS", "90 FPS", "999 FPS (Unlimited)"]);
    }

    #[test]
    fn a_slider_at_its_end_is_no_cpu_limit() {
        for (at, want) in [(Some(100), None), (Some(95), Some(95)), (Some(15), Some(15)), (None, None)] {
            assert_eq!(cpu_share(at), want);
        }
        assert_eq!((CPU.text(None), CPU.text(Some(50))), ("Unlimited".to_owned(), "50%".to_owned()));
        assert_eq!((RAM.text(None), RAM.text(Some(256))), ("Auto".to_owned(), "256 MB".to_owned()));
    }

    #[test]
    fn a_limit_stays_until_somebody_moves_it() {
        for width in [744.0, 684.0] {
            let (ctx, input) = window(width);
            for before in [None, Some(192), Some(333), Some(4096)] {
                let mut limit = before;
                for _ in 0..3 {
                    let right = frame(&ctx, input.clone(), |ui| {
                        RAM.show(ui, &mut limit, Some(71.4), |ui| _ = ui.button("Trim RAM Now"));
                    });
                    assert!(right <= width, "{right} of {width}");
                }
                assert_eq!(limit, before);
            }
        }
    }

    #[test]
    fn the_version_is_the_folder() {
        let path = Path::new(r"C:\Roblox\Versions\version-0123456789abcdef\RobloxPlayerBeta.exe");
        assert_eq!(version(path), "version-0123456789abcdef");
        assert_eq!(version(Path::new(r"C:\RobloxPlayerBeta.exe")), "Unknown");
    }
}
