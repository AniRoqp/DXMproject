use std::sync::atomic::Ordering;
use eframe::egui::{self, Color32, RichText, Sense};
use crate::app::DxmApp;
use crate::auth::{data_dir, save_settings, write_ids};
use crate::fastflags::{
    export_effective_flags_json, format_flag_value, import_custom_flags_json, parse_flag_value,
    save_fastflags, sync_client_fastflags, LightingMode, RendererMode,
};
use crate::overlay::{Spot, HOTKEY};
use crate::roblox_process::{
    apply_fps_setting, close_tray_roblox_processes, find_player, handler_status, register, restore,
};
use crate::theme::{
    accent_color, apply_theme, card_frame, effective_dark_mode, is_dark_color, pal, Palette,
    GREEN, ORANGE, RED,
};
use crate::tray::set_windows_startup;
use crate::types::{Action, BgMode, Settings, TextColorMode};
use crate::ui::icons::Icon;
use crate::ui::widgets::*;
use crate::updater::{releases_url, UpdateKind, RELEASES_REPO};

const SETTINGS_PARTS: [&str; 12] = [
    "Everything", "Accounts", "Updates", "Look", "Roblox", "Layout", "Overlay", "Servers", "Discord", "Tray", "FastFlags", "Advanced",
];

#[derive(Clone, Copy)]
struct ThemePack {
    name: &'static str,
    dark: bool,
    bg_mode: BgMode,
    bg_color: [u8; 3],
    text_mode: TextColorMode,
    borders: Option<[u8; 3]>,
    profile: Option<[u8; 3]>,
    friends: Option<[u8; 3]>,
    games: Option<[u8; 3]>,
    text_border: Option<[u8; 3]>,
    preview_accent: [u8; 3],
}

const THEME_PACKS: [ThemePack; 6] = [
    ThemePack {
        name: "Light",
        dark: false,
        bg_mode: BgMode::ThemeDefault,
        bg_color: [248, 249, 250],
        text_mode: TextColorMode::Auto,
        borders: None,
        profile: None,
        friends: None,
        games: None,
        text_border: None,
        preview_accent: [0, 148, 255],
    },
    ThemePack {
        name: "Waves",
        dark: true,
        bg_mode: BgMode::ThemeDefault,
        bg_color: [22, 30, 46],
        text_mode: TextColorMode::Auto,
        borders: None,
        profile: None,
        friends: None,
        games: None,
        text_border: None,
        preview_accent: [10, 132, 255],
    },
    ThemePack {
        name: "Mint",
        dark: true,
        bg_mode: BgMode::SolidColor,
        bg_color: [14, 22, 30],
        text_mode: TextColorMode::Auto,
        borders: Some([34, 197, 148]),
        profile: Some([0, 214, 143]),
        friends: Some([56, 224, 168]),
        games: Some([28, 170, 132]),
        text_border: Some([48, 210, 160]),
        preview_accent: [0, 214, 143],
    },
    ThemePack {
        name: "Rose",
        dark: true,
        bg_mode: BgMode::SolidColor,
        bg_color: [56, 18, 34],
        text_mode: TextColorMode::Auto,
        borders: Some([232, 92, 142]),
        profile: Some([255, 118, 168]),
        friends: Some([248, 138, 180]),
        games: Some([212, 76, 128]),
        text_border: Some([244, 122, 168]),
        preview_accent: [255, 118, 168],
    },
    ThemePack {
        name: "Ocean",
        dark: true,
        bg_mode: BgMode::SolidColor,
        bg_color: [14, 28, 48],
        text_mode: TextColorMode::Auto,
        borders: Some([62, 162, 240]),
        profile: Some([76, 194, 255]),
        friends: Some([96, 210, 255]),
        games: Some([52, 146, 224]),
        text_border: Some([86, 188, 255]),
        preview_accent: [76, 194, 255],
    },
    ThemePack {
        name: "Sand",
        dark: false,
        bg_mode: BgMode::SolidColor,
        bg_color: [244, 237, 226],
        text_mode: TextColorMode::Auto,
        borders: Some([178, 156, 130]),
        profile: Some([152, 124, 94]),
        friends: Some([134, 156, 118]),
        games: Some([168, 144, 118]),
        text_border: Some([154, 132, 106]),
        preview_accent: [152, 124, 94],
    },
];

impl DxmApp {
    pub fn page_settings(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let p = pal(ui);
        let width = ui.available_width().min(780.0);
        let side = (ui.available_width() - width) * 0.5;
        ui.horizontal_top(|ui| {
        ui.add_space(side);
        ui.vertical(|ui| {
            ui.set_width(width);
            page_title(ui, "Settings");
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                for (i, name) in SETTINGS_PARTS.into_iter().enumerate() {
                    if chip(ui, name, self.settings_part == i).clicked() {
                        self.settings_part = i;
                    }
                }
            });
            ui.add_space(12.0);
            let part = self.settings_part;
            let show = |i: usize| part == 0 || part == i;

            // Accounts card
            if show(1) {
            card_frame(ui, 18).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Accounts").font(crate::theme::bold(17.0)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("+ Add account").clicked() {
                            acts.push(Action::AddAccount);
                        }
                        if self.cookie.is_some() {
                            if ui.button("Sign out").clicked() {
                                self.sign_out();
                            }
                            if ui.button("Refresh").clicked() {
                                self.sync_auth_session(true);
                                self.status = "Refreshing profile & friends...".to_string();
                            }
                        }
                    });
                });
                ui.add_space(6.0);

                if !self.saved_accounts.is_empty() {
                    let active_id = self.me.as_ref().map(|m| m.user.id);
                    let saved = self.saved_accounts.clone();
                    for acc in &saved {
                        let is_active = active_id == Some(acc.id)
                            || self.cookie.as_deref() == Some(acc.cookie.as_str());
                        egui::Frame::new()
                            .fill(if is_active {
                                p.selected_bg.gamma_multiply(0.35)
                            } else {
                                p.surface_bg
                            })
                            .stroke(egui::Stroke::new(1.0, p.border))
                            .corner_radius(14)
                            .inner_margin(egui::Margin::symmetric(10, 7))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let _ = thumb_styled(
                                        ui,
                                        Some(&acc.headshot),
                                        egui::vec2(28.0, 28.0),
                                        14,
                                        true,
                                    );
                                    ui.add_space(4.0);
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 0.0;
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(&acc.display).font(crate::theme::bold(13.0)));
                                            if acc.verified {
                                                verified_badge_tip(ui, 12.5, "Verified Account");
                                            }
                                            if is_active {
                                                ui.label(RichText::new("• Active").size(11.5).color(GREEN));
                                            }
                                        });
                                        hint(ui, format!("@{}", acc.name));
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.button(RichText::new("Remove").size(11.5).color(RED)).clicked() {
                                                acts.push(Action::RemoveAccount(acc.id));
                                            }
                                            if !is_active && ui.button("Switch").clicked() {
                                                acts.push(Action::SwitchAccount(acc.id));
                                            }
                                        },
                                    );
                                });
                            });
                        ui.add_space(5.0);
                    }
                } else if self.cookie.is_none() {
                    ui.label(RichText::new("Not signed in.").color(p.muted));
                    ui.add_space(6.0);
                    if ui.button("Sign in with Quick Login").clicked() {
                        acts.push(Action::StartQuickLogin);
                    }
                }
            });
            ui.add_space(12.0);
            }

            if RELEASES_REPO.is_some() && show(2) {
                self.settings_updates_card(ui, acts);
                ui.add_space(12.0);
            }

            // Theme & Background card
            if show(3) {
                self.settings_theme_card(ui);
                ui.add_space(12.0);
            }

            // Roblox Client & Performance card
            if show(4) {
            card_frame(ui, 18).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Roblox Client & Performance").font(crate::theme::bold(17.0)));
                ui.add_space(8.0);
                let prev_fps = self.settings.target_fps;
                let fps_label = |fps: Option<u32>| match fps {
                    None => "Default".to_string(),
                    Some(999) => "999 FPS (Unlimited)".to_string(),
                    Some(n) => format!("{n} FPS"),
                };
                ui.horizontal(|ui| {
                    ui.label("Target FPS limit:");
                    egui::ComboBox::from_id_salt("target_fps")
                        .selected_text(fps_label(self.settings.target_fps))
                        .show_ui(ui, |ui| {
                            for opt in [None, Some(60), Some(120), Some(144), Some(240), Some(999)] {
                                ui.selectable_value(&mut self.settings.target_fps, opt, fps_label(opt));
                            }
                        });
                });
                if self.settings.target_fps != prev_fps {
                    save_settings(&self.settings);
                    self.player_path = find_player();
                    self.status = match apply_fps_setting(self.settings.target_fps) {
                        Ok(()) => format!("Target FPS set to {}", fps_label(self.settings.target_fps)),
                        Err(e) => format!("Saved preference, but {e}"),
                    };
                }
                ui.add_space(4.0);
                hint(
                    ui,
                    "Writes DFIntTaskSchedulerTargetFps to ClientSettings\\ClientAppSettings.json (applied on launch)."
                        .to_string(),
                );

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(10.0);

                // The same limits as the performance panel in the top bar
                let p = pal(ui);
                let accent = accent_color(ui);
                let accent_fg = if is_dark_color([accent.r(), accent.g(), accent.b()]) {
                    Color32::WHITE
                } else {
                    Color32::from_rgb(16, 19, 26)
                };
                let mut limits_changed = false;
                let mut trim_now = false;

                ui.horizontal(|ui| {
                    ui.label("DXMproject RAM limit:");
                    let cur_txt = self
                        .settings
                        .ram_limit_mb
                        .map(|mb| format!("{mb} MB"))
                        .unwrap_or_else(|| "Auto".to_string());
                    ui.label(RichText::new(cur_txt).strong().color(accent));
                    if let Some(used_mb) = crate::telemetry::current_process_ram_mb() {
                        ui.label(
                            RichText::new(format!("(currently {used_mb:.0} MB)"))
                                .size(12.0)
                                .color(p.muted),
                        );
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    for (opt, lbl) in [
                        (None, "Auto"),
                        (Some(192), "192 MB"),
                        (Some(256), "256 MB"),
                        (Some(512), "512 MB"),
                        (Some(1024), "1024 MB"),
                    ] {
                        let sel = self.settings.ram_limit_mb == opt;
                        let btn = egui::Button::new(
                            RichText::new(lbl)
                                .font(crate::theme::bold(12.0))
                                .color(if sel { accent_fg } else { p.text }),
                        )
                        .fill(if sel { accent } else { p.surface_bg })
                        .corner_radius(14);
                        if ui.add(btn).clicked() && !sel {
                            self.settings.ram_limit_mb = opt;
                            limits_changed = true;
                        }
                    }
                    let mut mb_val = self.settings.ram_limit_mb.unwrap_or(512) as f32;
                    if ui
                        .add(
                            egui::Slider::new(&mut mb_val, 128.0..=2048.0)
                                .step_by(32.0)
                                .suffix(" MB").fixed_decimals(0),
                        )
                        .changed()
                    {
                        self.settings.ram_limit_mb = Some((mb_val.round() as u32).clamp(128, 2048));
                        limits_changed = true;
                    }
                    if ui.button("Trim RAM Now").clicked() {
                        trim_now = true;
                    }
                });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label("DXMproject CPU limit:");
                    let cur_txt = self
                        .settings
                        .cpu_limit_pct
                        .map(|pct| format!("{pct}%"))
                        .unwrap_or_else(|| "Unlimited".to_string());
                    ui.label(RichText::new(cur_txt).strong().color(accent));
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    for (opt, lbl) in [
                        (None, "Unlimited"),
                        (Some(25), "25%"),
                        (Some(50), "50%"),
                        (Some(75), "75%"),
                    ] {
                        let sel = self.settings.cpu_limit_pct == opt;
                        let btn = egui::Button::new(
                            RichText::new(lbl)
                                .font(crate::theme::bold(12.0))
                                .color(if sel { accent_fg } else { p.text }),
                        )
                        .fill(if sel { accent } else { p.surface_bg })
                        .corner_radius(14);
                        if ui.add(btn).clicked() && !sel {
                            self.settings.cpu_limit_pct = opt;
                            limits_changed = true;
                        }
                    }
                    let mut cpu_val = self.settings.cpu_limit_pct.unwrap_or(100) as f32;
                    if ui
                        .add(
                            egui::Slider::new(&mut cpu_val, 15.0..=100.0)
                                .step_by(5.0)
                                .suffix("%").fixed_decimals(0),
                        )
                        .changed()
                    {
                        let v = cpu_val.round() as u8;
                        self.settings.cpu_limit_pct = if v >= 100 { None } else { Some(v.clamp(10, 95)) };
                        limits_changed = true;
                    }
                });
                hint(
                    ui,
                    "Caps only DXMproject itself (also behind the chip button in the top bar); Roblox games stay uncapped."
                        .to_string(),
                );
                if limits_changed {
                    save_settings(&self.settings);
                }
                if limits_changed || trim_now {
                    self.apply_runtime_resource_limits(trim_now);
                }

                ui.add_space(10.0);
                let prev_auto_close = self.settings.auto_close_roblox;
                toggle(ui, 
                    &mut self.settings.auto_close_roblox,
                    "Auto-close Roblox app after leaving a game (also closes Roblox tray)",
                );
                if self.settings.auto_close_roblox != prev_auto_close {
                    save_settings(&self.settings);
                    self.auto_close_flag
                        .store(self.settings.auto_close_roblox, Ordering::Relaxed);
                    if self.settings.auto_close_roblox {
                        close_tray_roblox_processes();
                        self.status = "Auto-close Roblox app enabled.".to_string();
                    } else {
                        self.status = "Auto-close Roblox app disabled.".to_string();
                    }
                }
                hint(
                    ui,
                    "Closes the Roblox desktop/tray app after leaving a game. Active only while DXMproject is running - closing DXMproject stops it completely so the official Roblox app runs normally."
                        .to_string(),
                );

                ui.add_space(10.0);
                if let Some(path) = &self.player_path.clone() {
                    let ver = path
                        .parent()
                        .and_then(|d| d.file_name())
                        .and_then(|n| n.to_str())
                        .unwrap_or("Unknown");
                    ui.label(format!("Detected Roblox version: {ver}"));
                    hint(ui, path.display().to_string());
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("Open Roblox folder").clicked() {
                            if let Some(dir) = path.parent() {
                                let _ = open::that(dir);
                            }
                        }
                        if ui.button("Re-scan").clicked() {
                            self.player_path = find_player();
                            self.roblox_update_available = None;
                            if let Some(ref p) = self.player_path {
                                self.status = format!("Found Roblox at {}", p.display());
                                self.check_updates(false);
                            } else {
                                self.status = "RobloxPlayerBeta.exe was not found.".to_string();
                            }
                        }
                        if ui.button("Check Update").clicked() {
                            self.check_updates(true);
                        }
                    });
                } else {
                    ui.colored_label(
                        ORANGE,
                        "RobloxPlayerBeta.exe was not found. Install Roblox once from roblox.com first.",
                    );
                    ui.add_space(4.0);
                    if ui.button("Re-scan").clicked() {
                        self.player_path = find_player();
                        self.roblox_update_available = None;
                        if let Some(ref p) = self.player_path {
                            self.status = format!("Found Roblox at {}", p.display());
                            self.check_updates(false);
                        } else {
                            self.status =
                                "RobloxPlayerBeta.exe was still not found on this PC.".to_string();
                        }
                    }
                }
            });
            ui.add_space(12.0);
            }

            if show(5) {
                self.settings_layout_card(ui, acts);
                ui.add_space(12.0);
            }
            if show(6) {
                self.settings_overlay_card(ui);
                ui.add_space(12.0);
            }
            if show(7) {
                self.settings_servers_card(ui);
                ui.add_space(12.0);
            }
            if show(8) {
                self.settings_discord_card(ui);
                ui.add_space(12.0);
            }
            if show(9) {
                self.settings_tray_startup_card(ui);
                ui.add_space(12.0);
            }
            if show(10) {
                self.settings_fastflags_card(ui);
                ui.add_space(12.0);
            }
            // Roblox links, data and cache
            if show(11) {
                self.settings_advanced_card(ui);
            }
        });
        });
    }

    fn settings_overlay_card(&mut self, ui: &mut egui::Ui) {
        let before = self.settings.overlay.clone();
        let o = &mut self.settings.overlay;
        let mut show = false;

        card_frame(ui, 18).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("In-game overlay").font(crate::theme::bold(17.0)));
            ui.add_space(8.0);
            toggle(ui, &mut o.on, "Show live numbers on top of Roblox");
            ui.add_space(6.0);
            ui.add_enabled_ui(o.on, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let stats = [("FPS", &mut o.fps), ("CPU", &mut o.cpu), ("GPU", &mut o.gpu), ("RAM", &mut o.ram), ("PING", &mut o.ping)];
                    for (name, on) in stats {
                        let (icon, fill) = if *on { (Some(Icon::Check), Fill::Primary) } else { (None, Fill::Glass) };
                        if pill_sized(ui, icon, name, fill, 34.0, 84.0).clicked() {
                            *on = !*on;
                        }
                    }
                });
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    if let Some(i) = segmented(ui, &Spot::ALL.map(|s| s.2), o.spot.index()) {
                        o.spot = Spot::ALL[i].0;
                    }
                    show = pill(ui, None, "Preview", Fill::Glass, 38.0).clicked();
                });
            });
            ui.add_space(8.0);
            hint(
                ui,
                format!(
                    "Appears only while Roblox is in front, and DXMproject has to be running (the tray is enough). \
                     {HOTKEY} hides it during a game. The numbers come from Windows; nothing is added to Roblox."
                ),
            );
        });

        let changed = self.settings.overlay != before;
        if changed {
            save_settings(&self.settings);
        }
        if changed || show {
            self.overlay.apply(&self.settings.overlay, true);
        }
    }

    fn settings_discord_card(&mut self, ui: &mut egui::Ui) {
        let p = pal(ui);
        let rpc_status = self.discord_rpc.status();
        let mut changed = false;

        card_frame(ui, 18).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("Discord Rich Presence").font(crate::theme::bold(17.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (badge_txt, badge_col) = if !self.settings.discord_rpc_enabled {
                        ("Disabled", p.muted)
                    } else if rpc_status.connected {
                        ("Connected", GREEN)
                    } else {
                        ("Waiting for Discord", ORANGE)
                    };
                    egui::Frame::new()
                        .fill(p.surface_bg)
                        .stroke(egui::Stroke::new(1.0, badge_col.gamma_multiply(0.55)))
                        .corner_radius(14)
                        .inner_margin(egui::Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.label(RichText::new(badge_txt).font(crate::theme::bold(11.5)).color(badge_col));
                        });
                });
            });
            ui.add_space(8.0);

            if toggle(ui, 
                    &mut self.settings.discord_rpc_enabled,
                    "Show active Roblox game and launcher status on Discord",
                )
                .changed()
            {
                changed = true;
            }

            if self.settings.discord_rpc_enabled {
                ui.add_space(6.0);
                if toggle(ui, 
                        &mut self.settings.discord_rpc_show_idle,
                        "Show \"Browsing DXMproject\" while in the launcher",
                    )
                    .changed()
                {
                    changed = true;
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label("Application ID (optional):");
                    let edit = egui::TextEdit::singleline(&mut self.settings.discord_rpc_app_id)
                        .hint_text(format!(
                            "Default ({})",
                            crate::discord_rpc::DEFAULT_DISCORD_APP_ID
                        ))
                        .desired_width(210.0);
                    if ui.add(edit).lost_focus() {
                        let trimmed = self.settings.discord_rpc_app_id.trim().to_string();
                        if self.settings.discord_rpc_app_id != trimmed {
                            self.settings.discord_rpc_app_id = trimmed;
                        }
                        changed = true;
                    }
                    if !self.settings.discord_rpc_app_id.trim().is_empty()
                        && ui.button("Use Default").clicked()
                    {
                        self.settings.discord_rpc_app_id.clear();
                        changed = true;
                    }
                });
                ui.add_space(4.0);
                hint(
                    ui,
                    "Shows the active game name, creator, icon, elapsed timer, and \"Open on Roblox\" button. Leave Application ID blank for default Roblox RPC, or use your own ID from discord.com/developers/applications."
                        .to_string(),
                );
                if !rpc_status.status_text.is_empty() {
                    ui.add_space(4.0);
                    hint(ui, format!("Status: {}", rpc_status.status_text));
                }
            } else {
                ui.add_space(4.0);
                hint(
                    ui,
                    "Discord Rich Presence is off. Enable it to broadcast what Roblox game you're playing."
                        .to_string(),
                );
            }
        });

        if changed {
            save_settings(&self.settings);
            self.sync_discord_presence();
            self.sync_tray_state();
        }
    }

    fn settings_tray_startup_card(&mut self, ui: &mut egui::Ui) {
        let p = pal(ui);
        let mut save_needed = false;

        card_frame(ui, 18).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("System Tray & Startup").font(crate::theme::bold(17.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (badge_txt, badge_col) =
                        match (self.settings.tray_enabled, self.settings.start_with_windows) {
                            (true, true) => ("Tray & Startup On", GREEN),
                            (true, false) => ("Tray Active", GREEN),
                            (false, true) => ("Startup On", ORANGE),
                            (false, false) => ("Standard Window", p.muted),
                        };
                    egui::Frame::new()
                        .fill(p.surface_bg)
                        .stroke(egui::Stroke::new(1.0, badge_col.gamma_multiply(0.55)))
                        .corner_radius(14)
                        .inner_margin(egui::Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.label(RichText::new(badge_txt).font(crate::theme::bold(11.5)).color(badge_col));
                        });
                });
            });
            ui.add_space(8.0);

            let prev_tray = self.settings.tray_enabled;
            if toggle(ui, 
                    &mut self.settings.tray_enabled,
                    "Keep DXMproject icon in the Windows system tray",
                )
                .changed()
            {
                save_needed = true;
                self.status = if self.settings.tray_enabled {
                    "System Tray Mode enabled.".to_string()
                } else {
                    "System Tray Mode disabled.".to_string()
                };
            }

            ui.indent("tray_sub_options", |ui| {
                ui.add_enabled_ui(self.settings.tray_enabled, |ui| {
                    if toggle(ui, 
                            &mut self.settings.tray_minimize_on_close,
                            "Minimize to system tray when clicking Close (X)",
                        )
                        .changed()
                    {
                        save_needed = true;
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui.button("Minimize to Tray now").clicked() {
                            let show_tip = !self.tray_minimize_balloon_shown;
                            self.tray_minimize_balloon_shown = true;
                            self.hide_to_tray(&ui.ctx().clone(), show_tip);
                        }
                        if ui.button(RichText::new("Quit DXMproject").color(RED)).clicked() {
                            self.quit_app();
                        }
                    });
                });
            });
            if prev_tray != self.settings.tray_enabled {
                self.sync_tray_state();
            }

            ui.add_space(10.0);

            let mut startup_enabled = self.settings.start_with_windows;
            if toggle(ui, 
                    &mut startup_enabled,
                    "Start DXMproject automatically with Windows",
                )
                .changed()
            {
                match set_windows_startup(startup_enabled, self.settings.start_minimized_to_tray) {
                    Ok(()) => {
                        self.settings.start_with_windows = startup_enabled;
                        self.startup_err = None;
                        save_needed = true;
                        self.status = if startup_enabled {
                            "Enabled Start with Windows.".to_string()
                        } else {
                            "Disabled Start with Windows.".to_string()
                        };
                    }
                    Err(e) => {
                        self.startup_err = Some(e);
                    }
                }
            }

            ui.indent("startup_sub_options", |ui| {
                ui.add_enabled_ui(self.settings.start_with_windows, |ui| {
                    if toggle(ui, 
                            &mut self.settings.start_minimized_to_tray,
                            "Start minimized to system tray on boot (--tray)",
                        )
                        .changed()
                    {
                        match set_windows_startup(true, self.settings.start_minimized_to_tray) {
                            Ok(()) => {
                                self.startup_err = None;
                                save_needed = true;
                            }
                            Err(e) => {
                                self.startup_err = Some(e);
                            }
                        }
                    }
                });
            });

            ui.add_space(4.0);
            hint(
                ui,
                "Right-click the tray icon to open DXMproject, toggle Discord RPC, check updates, or quit.".to_string(),
            );
            if let Some(err) = &self.startup_err {
                ui.add_space(4.0);
                ui.label(RichText::new(err).size(12.0).color(RED));
            }
        });

        if save_needed {
            save_settings(&self.settings);
            self.sync_tray_state();
        }
    }

    fn settings_fastflags_card(&mut self, ui: &mut egui::Ui) {
        let p = pal(ui);

        card_frame(ui, 18).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut changed = false;
            let mut removed_keys: Vec<String> = Vec::new();

            ui.horizontal(|ui| {
                ui.label(RichText::new("FastFlags").font(crate::theme::bold(17.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Reset").clicked() {
                        for k in self.fastflags.custom_flags.keys() {
                            removed_keys.push(k.clone());
                        }
                        self.fastflags.reset_all();
                        changed = true;
                    }
                    if ui.button("Quality").clicked() {
                        self.fastflags.apply_quality_preset();
                        changed = true;
                    }
                    if ui.button("Max FPS").clicked() {
                        self.fastflags.apply_competitive_preset();
                        changed = true;
                    }
                });
            });
            ui.add_space(8.0);

            ui.horizontal_wrapped(|ui| {
                ui.label("Renderer:");
                let prev_ren = self.fastflags.renderer;
                egui::ComboBox::from_id_salt("ff_renderer")
                    .selected_text(self.fastflags.renderer.label())
                    .show_ui(ui, |ui| {
                        for mode in RendererMode::ALL {
                            ui.selectable_value(&mut self.fastflags.renderer, mode, mode.label());
                        }
                    });
                if self.fastflags.renderer != prev_ren {
                    changed = true;
                }

                ui.add_space(12.0);
                ui.label("Lighting:");
                let prev_light = self.fastflags.lighting;
                egui::ComboBox::from_id_salt("ff_lighting")
                    .selected_text(self.fastflags.lighting.label())
                    .show_ui(ui, |ui| {
                        for mode in LightingMode::ALL {
                            ui.selectable_value(&mut self.fastflags.lighting, mode, mode.label());
                        }
                    });
                if self.fastflags.lighting != prev_light {
                    changed = true;
                }
            });

            ui.add_space(8.0);
            let prev = (
                self.fastflags.disable_shadows,
                self.fastflags.low_quality_textures,
                self.fastflags.disable_post_fx,
                self.fastflags.disable_grass,
                self.fastflags.disable_telemetry,
            );
            toggle(ui, &mut self.fastflags.disable_shadows, "Disable player & world shadows");
            toggle(ui, &mut self.fastflags.low_quality_textures, "Low texture quality");
            toggle(ui, &mut self.fastflags.disable_post_fx, "Disable post-processing (bloom/blur)");
            toggle(ui, &mut self.fastflags.disable_grass, "Disable 3D grass");
            toggle(ui, &mut self.fastflags.disable_telemetry, "Disable telemetry");
            if prev
                != (
                    self.fastflags.disable_shadows,
                    self.fastflags.low_quality_textures,
                    self.fastflags.disable_post_fx,
                    self.fastflags.disable_grass,
                    self.fastflags.disable_telemetry,
                )
            {
                changed = true;
            }

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.label(RichText::new("Custom Flags").font(crate::theme::bold(14.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button(if self.ff_json_open { "Hide JSON" } else { "JSON" })
                        .clicked()
                    {
                        self.ff_json_open = !self.ff_json_open;
                        if self.ff_json_open && self.ff_json_buf.trim().is_empty() {
                            self.ff_json_buf = export_effective_flags_json(
                                &self.fastflags,
                                self.settings.target_fps,
                            );
                        }
                    }
                });
            });
            ui.add_space(4.0);

            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.ff_new_key)
                        .hint_text("FFlag name")
                        .desired_width(230.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.ff_new_val)
                        .hint_text("Value")
                        .desired_width(120.0),
                );
                if ui.button("Add").clicked() {
                    let key = self.ff_new_key.trim().to_string();
                    if key.is_empty() {
                        self.ff_err = Some("Enter a FastFlag name.".to_string());
                    } else {
                        let val = if self.ff_new_val.trim().is_empty() {
                            serde_json::Value::Bool(true)
                        } else {
                            parse_flag_value(&self.ff_new_val)
                        };
                        self.fastflags.custom_flags.insert(key, val);
                        self.ff_new_key.clear();
                        self.ff_new_val.clear();
                        self.ff_err = None;
                        changed = true;
                    }
                }
            });

            if !self.fastflags.custom_flags.is_empty() {
                ui.add_space(6.0);
                let entries: Vec<(String, serde_json::Value)> = self
                    .fastflags
                    .custom_flags
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                for (k, v) in entries {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&k).monospace().size(12.0));
                        ui.label(RichText::new("=").color(p.muted));
                        ui.label(RichText::new(format_flag_value(&v)).monospace().size(12.0).color(p.muted));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(RichText::new("Remove").size(11.0).color(RED)).clicked() {
                                self.fastflags.custom_flags.remove(&k);
                                removed_keys.push(k.clone());
                                changed = true;
                            }
                        });
                    });
                }
            }

            if self.ff_json_open {
                ui.add_space(6.0);
                ui.add(
                    egui::TextEdit::multiline(&mut self.ff_json_buf)
                        .font(egui::TextStyle::Monospace)
                        .desired_rows(6)
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("Import JSON").clicked() {
                        match import_custom_flags_json(&self.ff_json_buf, &mut self.fastflags) {
                            Ok(n) => {
                                self.ff_err = None;
                                self.status = format!("Imported {n} FastFlags.");
                                changed = true;
                            }
                            Err(e) => self.ff_err = Some(e),
                        }
                    }
                    if ui.button("Load Current").clicked() {
                        self.ff_json_buf = export_effective_flags_json(
                            &self.fastflags,
                            self.settings.target_fps,
                        );
                        self.ff_err = None;
                    }
                    if ui.button("Copy").clicked() {
                        ui.ctx().copy_text(export_effective_flags_json(
                            &self.fastflags,
                            self.settings.target_fps,
                        ));
                        self.status = "Copied FastFlags JSON.".to_string();
                    }
                });
            }

            if let Some(err) = &self.ff_err {
                ui.add_space(4.0);
                ui.colored_label(RED, err);
            }

            if changed {
                if let Err(e) = save_fastflags(&self.fastflags) {
                    self.ff_err = Some(format!("Failed saving fastflags.json: {e}"));
                } else {
                    self.player_path = find_player();
                    let removed_refs: Vec<&str> =
                        removed_keys.iter().map(String::as_str).collect();
                    match sync_client_fastflags(
                        &self.fastflags,
                        self.settings.target_fps,
                        &removed_refs,
                    ) {
                        Ok(()) => {
                            self.ff_err = None;
                            self.status = "FastFlags updated.".to_string();
                        }
                        Err(e) => {
                            self.ff_err = Some(e);
                        }
                    }
                }
            }
        });
    }

    fn settings_theme_card(&mut self, ui: &mut egui::Ui) {
        let p = pal(ui);
        let accent = accent_color(ui);
        let accent_fg = if is_dark_color([accent.r(), accent.g(), accent.b()]) {
            Color32::WHITE
        } else {
            Color32::from_rgb(16, 19, 26)
        };
        let mut changed = false;

        card_frame(ui, 18).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let def_s = Settings::default();
            let has_custom = self.settings.bg_mode != BgMode::ThemeDefault
                || self.settings.text_mode != TextColorMode::Auto
                || self.settings.glass_edition
                || self.settings.corner_roundness != def_s.corner_roundness
                || self.settings.borders_color.is_some()
                || self.settings.profile_color.is_some()
                || self.settings.friends_color.is_some()
                || self.settings.games_border_color.is_some()
                || self.settings.text_border_color.is_some();

            ui.horizontal(|ui| {
                ui.label(RichText::new("Theme").font(crate::theme::bold(17.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if has_custom && ui.button("Reset to Default").clicked() {
                        self.settings.bg_mode = BgMode::ThemeDefault;
                        self.settings.text_mode = TextColorMode::Auto;
                        self.settings.glass_edition = false;
                        self.settings.glass_opacity = def_s.glass_opacity;
                        self.settings.glass_highlight = def_s.glass_highlight;
                        self.settings.corner_roundness = def_s.corner_roundness;
                        self.settings.borders_color = None;
                        self.settings.profile_color = None;
                        self.settings.friends_color = None;
                        self.settings.games_border_color = None;
                        self.settings.text_border_color = None;
                        changed = true;
                    }
                });
            });
            ui.add_space(8.0);

            // 1. Simple 1-click theme chips
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                ui.label(RichText::new("Style:").color(p.muted));
                for pack in THEME_PACKS {
                    let is_active = self.settings.bg_mode == pack.bg_mode
                        && self.settings.borders_color == pack.borders
                        && self.settings.profile_color == pack.profile
                        && self.settings.friends_color == pack.friends
                        && self.settings.games_border_color == pack.games
                        && self.settings.text_border_color == pack.text_border
                        && if pack.bg_mode == BgMode::ThemeDefault {
                            effective_dark_mode(&self.settings) == pack.dark
                        } else {
                            self.settings.bg_color == pack.bg_color
                        };

                    let dot = Color32::from_rgb(
                        pack.preview_accent[0],
                        pack.preview_accent[1],
                        pack.preview_accent[2],
                    );
                    let resp = egui::Frame::new()
                        .fill(if is_active { p.selected_bg } else { p.surface_bg })
                        .stroke(egui::Stroke::new(
                            if is_active { 1.5 } else { 1.0 },
                            if is_active { accent } else { p.border },
                        ))
                        .corner_radius(14)
                        .inner_margin(egui::Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (dr, _) = ui.allocate_exact_size(
                                    egui::vec2(10.0, 10.0),
                                    Sense::hover(),
                                );
                                ui.painter().circle_filled(dr.center(), 4.5, dot);
                                ui.label(RichText::new(pack.name).font(crate::theme::bold(12.5)));
                            });
                        })
                        .response
                        .interact(Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);

                    if resp.clicked() {
                        self.settings.dark = pack.dark;
                        self.settings.bg_mode = pack.bg_mode;
                        if pack.bg_mode == BgMode::SolidColor {
                            self.settings.bg_color = pack.bg_color;
                        }
                        self.settings.text_mode = pack.text_mode;
                        self.settings.borders_color = pack.borders;
                        self.settings.profile_color = pack.profile;
                        self.settings.friends_color = pack.friends;
                        self.settings.games_border_color = pack.games;
                        self.settings.text_border_color = pack.text_border;
                        changed = true;
                    }
                }
            });

            ui.add_space(10.0);

            // 2. Simple Mode + Background switcher
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                ui.label(RichText::new("Mode:").color(p.muted));
                let active_dark = effective_dark_mode(&self.settings);
                for (dark_opt, label) in [(false, "Light"), (true, "Dark")] {
                    let selected = active_dark == dark_opt;
                    let btn = egui::Button::new(
                        RichText::new(label)
                            .font(crate::theme::bold(12.5))
                            .color(if selected { accent_fg } else { p.text }),
                    )
                    .fill(if selected { accent } else { p.surface_bg })
                    .corner_radius(14);
                    if ui.add(btn).clicked() && !selected {
                        self.settings.dark = dark_opt;
                        self.settings.text_mode = TextColorMode::Auto;
                        changed = true;
                    }
                }

                ui.add_space(10.0);
                ui.label(RichText::new("Background:").color(p.muted));
                for (mode_opt, label) in [
                    (BgMode::ThemeDefault, "Waves"),
                    (BgMode::SolidColor, "Solid Color"),
                    (BgMode::Wallpaper, "Wallpaper"),
                ] {
                    let selected = self.settings.bg_mode == mode_opt;
                    let btn = egui::Button::new(
                        RichText::new(label)
                            .font(crate::theme::bold(12.5))
                            .color(if selected { accent_fg } else { p.text }),
                    )
                    .fill(if selected { accent } else { p.surface_bg })
                    .corner_radius(14);
                    if ui.add(btn).clicked() && !selected {
                        self.settings.bg_mode = mode_opt;
                        self.settings.text_mode = TextColorMode::Auto;
                        if mode_opt == BgMode::SolidColor {
                            self.settings.dark = is_dark_color(self.settings.bg_color);
                        }
                        changed = true;
                        if mode_opt == BgMode::Wallpaper
                            && self.wallpaper_tex.is_none()
                            && !self.settings.bg_wallpaper.trim().is_empty()
                        {
                            let path = self.settings.bg_wallpaper.clone();
                            self.request_wallpaper_load(path);
                        }
                    }
                }
            });

            if self.settings.bg_mode == BgMode::SolidColor {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label("Background color:");
                    if ui.color_edit_button_srgb(&mut self.settings.bg_color).changed() {
                        self.settings.dark = is_dark_color(self.settings.bg_color);
                        self.settings.text_mode = TextColorMode::Auto;
                        changed = true;
                    }
                    let [r, g, b] = self.settings.bg_color;
                    ui.label(
                        RichText::new(format!("#{r:02X}{g:02X}{b:02X}"))
                            .monospace()
                            .size(12.0)
                            .color(p.muted),
                    );
                });
            } else if self.settings.bg_mode == BgMode::Wallpaper {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Choose Image...").clicked() {
                        self.open_wallpaper_picker();
                    }
                    if !self.settings.bg_wallpaper.is_empty() && ui.button("Clear").clicked() {
                        self.settings.bg_wallpaper.clear();
                        self.settings.bg_mode = BgMode::ThemeDefault;
                        self.wallpaper_tex = None;
                        self.wallpaper_err = None;
                        changed = true;
                    }
                    ui.add_space(8.0);
                    ui.label("Dim:");
                    let mut pct = (self.settings.bg_overlay * 100.0).round();
                    if ui.add(egui::Slider::new(&mut pct, 0.0..=85.0).suffix("%").fixed_decimals(0)).changed() {
                        self.settings.bg_overlay = (pct / 100.0).clamp(0.0, 0.85);
                        changed = true;
                    }
                });
                if let Some(err) = &self.wallpaper_err {
                    ui.colored_label(RED, err);
                }
            }

            // The wave and picture backgrounds are glass already; this is for the flat ones.
            if !p.liquid || self.settings.glass_edition {
                ui.add_space(6.0);
                changed |= toggle(ui, &mut self.settings.glass_edition, "Frosted cards").changed();
            }
            if self.settings.glass_edition {
                ui.add_space(6.0);
                egui::Frame::new()
                    .fill(p.surface_bg)
                    .stroke(egui::Stroke::new(1.0, p.border))
                    .corner_radius(14)
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(12.0, 6.0);
                            ui.horizontal(|ui| {
                                ui.label("Glass frost:");
                                let mut pct = (self.settings.glass_opacity * 100.0).round();
                                if ui
                                    .add(egui::Slider::new(&mut pct, 20.0..=92.0).suffix("%").fixed_decimals(0))
                                    .changed()
                                {
                                    self.settings.glass_opacity = (pct / 100.0).clamp(0.20, 0.92);
                                    changed = true;
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Liquid sheen:");
                                let mut sheen_pct = (self.settings.glass_highlight * 100.0).round();
                                if ui
                                    .add(egui::Slider::new(&mut sheen_pct, 0.0..=100.0).suffix("%").fixed_decimals(0))
                                    .changed()
                                {
                                    self.settings.glass_highlight =
                                        (sheen_pct / 100.0).clamp(0.0, 1.0);
                                    changed = true;
                                }
                            });
                        });
                    });
            }

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.label("Card roundness:");
                let mut r = f32::from(self.settings.corner_roundness);
                if ui.add(egui::Slider::new(&mut r, 6.0..=28.0).step_by(1.0).suffix(" px").fixed_decimals(0)).changed() {
                    self.settings.corner_roundness = r.round() as u8;
                    changed = true;
                }
            });
            ui.add_space(4.0);
            if self.settings_border_colors_section(ui, p) {
                changed = true;
            }
        });

        if changed {
            save_settings(&self.settings);
            apply_theme(ui.ctx(), &self.settings);
        }
    }

    fn settings_border_colors_section(&mut self, ui: &mut egui::Ui, p: Palette) -> bool {
        let mut changed = false;
        let toggle_id = egui::Id::NULL.with("settings_borders_drawer_open");
        let mut is_open = ui
            .ctx()
            .data(|d| d.get_temp::<bool>(toggle_id))
            .unwrap_or(false);

        ui.horizontal(|ui| {
            let arrow = if is_open { "▾" } else { "▸" };
            let r = ui.add(
                egui::Label::new(
                    RichText::new(format!("{arrow} Border Colors (optional)"))
                        .size(13.0)
                        .color(p.muted),
                )
                .sense(Sense::click()),
            );
            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                is_open = !is_open;
                ui.ctx().data_mut(|d| d.insert_temp(toggle_id, is_open));
            }
        });

        if !is_open {
            return false;
        }

        ui.add_space(6.0);
        let rows = [
            ("Borders", self.settings.borders_color, p.border, 0u8),
            ("Profile", self.settings.profile_color, p.profile_border, 1),
            ("Friends", self.settings.friends_color, p.friends_border, 2),
            ("Games", self.settings.games_border_color, p.games_border, 3),
            ("Text boxes", self.settings.text_border_color, p.text_border, 4),
        ];
        for (label, cur, fallback, slot_id) in rows {
            ui.horizontal(|ui| {
                ui.add_sized([90.0, 20.0], egui::Label::new(label));
                let mut rgb = cur.unwrap_or([fallback.r(), fallback.g(), fallback.b()]);
                if ui.color_edit_button_srgb(&mut rgb).changed() {
                    match slot_id {
                        0 => self.settings.borders_color = Some(rgb),
                        1 => self.settings.profile_color = Some(rgb),
                        2 => self.settings.friends_color = Some(rgb),
                        3 => self.settings.games_border_color = Some(rgb),
                        _ => self.settings.text_border_color = Some(rgb),
                    }
                    changed = true;
                }
                if cur.is_some() && crate::ui::widgets::pill(ui, None, "Reset", crate::ui::widgets::Fill::Glass, 28.0).clicked() {
                    match slot_id {
                        0 => self.settings.borders_color = None,
                        1 => self.settings.profile_color = None,
                        2 => self.settings.friends_color = None,
                        3 => self.settings.games_border_color = None,
                        _ => self.settings.text_border_color = None,
                    }
                    changed = true;
                }
            });
        }
        changed
    }

    fn settings_advanced_card(&mut self, ui: &mut egui::Ui) {
        let p = pal(ui);
        card_frame(ui, 18).show(ui, |ui| {
            ui.set_width(ui.available_width());

            let header = ui
                .horizontal(|ui| {
                    let angle = if self.settings_advanced_open {
                        std::f32::consts::FRAC_PI_2
                    } else {
                        0.0
                    };
                    let chevron = crate::ui::icons::icon_image(ui, crate::ui::icons::Icon::Forward, 16.2)
                    .rotate(angle, egui::Vec2::splat(0.5))
                    .tint(p.muted);
                    let arrow_resp = ui.add(chevron.sense(Sense::click()));
                    let title_resp = ui.add(
                        egui::Label::new(RichText::new("Advanced").font(crate::theme::bold(17.0)))
                            .sense(Sense::click()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let summary = if self.settings_advanced_open {
                            "Hide"
                        } else {
                            "Roblox Links  •  Data & Cache"
                        };
                        ui.add(
                            egui::Label::new(RichText::new(summary).size(12.0).color(p.muted))
                                .sense(Sense::click()),
                        )
                    })
                    .inner
                        .clicked()
                        || arrow_resp.clicked()
                        || title_resp.clicked()
                });

            if header.response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if header.inner {
                self.settings_advanced_open = !self.settings_advanced_open;
            }

            if self.settings_advanced_open {
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(10.0);

                // Roblox Links subsection
                ui.label(RichText::new("Roblox Links").font(crate::theme::bold(15.0)));
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Make DXMproject open when you click Play on roblox.com.")
                        .color(p.muted),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Active handler:").color(p.muted));
                    ui.label(RichText::new(&self.handler).strong());
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Use DXMproject for Roblox links").clicked() {
                        self.status = register().unwrap_or_else(|e| format!("Error: {e}"));
                        self.handler = handler_status();
                    }
                    if ui.button("Restore original").clicked() {
                        self.status = restore().unwrap_or_else(|e| format!("Error: {e}"));
                        self.handler = handler_status();
                    }
                });

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(10.0);

                // Data & Cache subsection
                ui.label(RichText::new("Data & Cache").font(crate::theme::bold(15.0)));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Refresh games").clicked() {
                        self.force_refresh_games();
                    }
                    if ui.button("Clear Continue list").clicked() {
                        self.just_launched.clear();
                        self.recent_ids.clear();
                        self.recent.clear();
                        write_ids("recent.txt", &self.recent_ids);
                    }
                    if ui.button("Open data folder").clicked() {
                        let _ = open::that(data_dir());
                    }
                });
                ui.add_space(6.0);
                hint(ui, format!("Saved in {}", data_dir().display()));
            }
        });
    }

    fn settings_updates_card(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let p = pal(ui);
        let accent = accent_color(ui);
        let accent_fg = if is_dark_color([accent.r(), accent.g(), accent.b()]) {
            Color32::WHITE
        } else {
            Color32::from_rgb(16, 19, 26)
        };

        card_frame(ui, 18).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("DXMproject Updates").font(crate::theme::bold(17.0)));
                ui.add_space(4.0);
                egui::Frame::new()
                    .fill(p.surface_bg)
                    .stroke(egui::Stroke::new(1.0, p.border))
                    .corner_radius(14)
                    .inner_margin(egui::Margin::symmetric(7, 2))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                .font(crate::theme::bold(11.0))
                                .color(p.muted),
                        );
                    });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(url) = releases_url().filter(|_| ui.button("Releases").clicked()) {
                        acts.push(Action::OpenUrl(url));
                    }
                    let check_label = if self.app_update_checking {
                        "Checking..."
                    } else {
                        "Check for Updates"
                    };
                    if ui
                        .add_enabled(
                            !self.app_update_checking && !self.app_update_downloading,
                            egui::Button::new(check_label),
                        )
                        .clicked()
                    {
                        self.check_app_updates(true);
                    }
                });
            });

            ui.add_space(4.0);
            hint(
                ui,
                "New versions come from this project's GitHub releases. Each download is checked against GitHub's checksum before it is installed, and nothing is installed until you click Update."
                    .to_string(),
            );
            ui.add_space(6.0);
            let prev_auto_check = self.settings.auto_check_updates;
            toggle(ui, 
                &mut self.settings.auto_check_updates,
                "Tell me about new versions within 10 minutes of their release",
            );
            if self.settings.auto_check_updates != prev_auto_check {
                save_settings(&self.settings);
                self.status = if self.settings.auto_check_updates {
                    "Watching for new versions.".to_string()
                } else {
                    "No longer watching for new versions. Check for Updates still works."
                        .to_string()
                };
            }

            if self.app_update_downloading {
                ui.add_space(10.0);
                let (done, total) = self
                    .app_update_progress
                    .as_ref()
                    .map(|(d, t)| (d.load(Ordering::Relaxed), t.load(Ordering::Relaxed)))
                    .unwrap_or((0, 0));
                let frac = if total > 0 {
                    (done as f32 / total as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let bar_text = if total > 0 {
                    format!(
                        "{:.1} / {:.1} MB ({:.0}%)",
                        done as f64 / (1024.0 * 1024.0),
                        total as f64 / (1024.0 * 1024.0),
                        frac * 100.0
                    )
                } else {
                    format!("{:.1} MB downloaded...", done as f64 / (1024.0 * 1024.0))
                };
                ui.add(
                    egui::ProgressBar::new(frac)
                        .text(bar_text)
                        .animate(true)
                        .corner_radius(14),
                );
            } else if let Some(rel) = self.app_update_available.clone() {
                ui.add_space(10.0);
                let is_patch = rel.kind == UpdateKind::Patch;
                let already_patched =
                    self.app_patch_applied.as_deref() == Some(rel.version.as_str());
                egui::Frame::new()
                    .fill(p.surface_bg)
                    .stroke(egui::Stroke::new(1.0, GREEN.gamma_multiply(0.55)))
                    .corner_radius(14)
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let heading = if already_patched {
                                format!("Patch v{} active (no restart needed)", rel.version)
                            } else if is_patch {
                                format!("Small patch ready: v{} (No restart)", rel.version)
                            } else {
                                format!("New version ready: v{}", rel.version)
                            };
                            ui.label(RichText::new(heading).font(crate::theme::bold(13.5)).color(GREEN));
                            if rel.exe_size > 0 && !already_patched {
                                let name_prefix = rel
                                    .exe_name
                                    .as_deref()
                                    .map(|n| format!("{n} · "))
                                    .unwrap_or_default();
                                ui.label(
                                    RichText::new(format!(
                                        "({name_prefix}{:.1} MB)",
                                        rel.exe_size as f64 / (1024.0 * 1024.0)
                                    ))
                                    .size(11.5)
                                    .color(p.muted),
                                );
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if already_patched {
                                        if self.app_staged_patch.is_some()
                                            && crate::ui::widgets::pill(ui, None, "Restart Now", crate::ui::widgets::Fill::Glass, 28.0).clicked()
                                        {
                                            self.start_app_update_download(true);
                                        }
                                    } else if is_patch {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(format!(
                                                        "Apply Patch v{}",
                                                        rel.version
                                                    ))
                                                    .font(crate::theme::bold(12.0))
                                                    .color(accent_fg),
                                                )
                                                .fill(accent)
                                                .corner_radius(14),
                                            )
                                            .on_hover_text(
                                                "Applies patch in background without closing DXMproject",
                                            )
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            self.start_app_update_download(false);
                                        }
                                    } else {
                                        let btn_txt = if rel.exe_url.is_some() {
                                            format!("Update v{}", rel.version)
                                        } else {
                                            format!("Open Release v{}", rel.version)
                                        };
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(btn_txt)
                                                        .font(crate::theme::bold(12.0))
                                                        .color(accent_fg),
                                                )
                                                .fill(accent)
                                                .corner_radius(14),
                                            )
                                            .on_hover_text(
                                                "Closes DXMproject, downloads update, and launches automatically",
                                            )
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            self.start_app_update_download(true);
                                        }
                                    }
                                },
                            );
                        });
                        if !rel.title.is_empty() && rel.title != rel.tag_name {
                            ui.add_space(4.0);
                            ui.label(RichText::new(&rel.title).font(crate::theme::bold(12.5)).color(p.text));
                        }
                        if !rel.notes.is_empty() {
                            ui.add_space(6.0);
                            egui::ScrollArea::vertical()
                                .id_salt("dxmproject_release_notes")
                                .max_height(110.0)
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&rel.notes).size(12.0).color(p.text),
                                        )
                                        .wrap(),
                                    );
                                });
                        }
                    });
            } else if let Some(status) = &self.app_update_status {
                ui.add_space(6.0);
                ui.label(RichText::new(status).size(12.0).color(p.muted));
            }

            if let Some(err) = &self.app_update_error {
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(err).size(12.0).color(ORANGE));
                    if let Some(rel) = &self.app_update_available {
                        if crate::ui::widgets::pill(ui, None, "Download in Browser", crate::ui::widgets::Fill::Glass, 28.0).clicked() {
                            acts.push(Action::OpenUrl(rel.html_url.clone()));
                        }
                    }
                });
            }
        });
    }
}
