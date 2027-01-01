// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The start, with the home page as it was last time, and the end.

use std::sync::mpsc::channel;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use eframe::egui;

use super::questions::Ask;
use super::workers::{on_a_thread, Job};
use super::{DxmApp, DEMO};
use crate::auth::{self, Announced, SavedAccount};
use crate::avatar_gpu::AvatarGpu;
use crate::cache::{self, HomeSnapshot};
use crate::fastflags::{self, FastFlagsConfig};
use crate::images::{self, RemoteImages};
use crate::overlay::OverlayConfig;
use crate::roblox_process as roblox;
use crate::tray::{self, Tray};
use crate::types::{Background, Msg, Settings};
use crate::wardrobe;
use crate::ui::glass::{self, SkinPixels};
use crate::{studio, theme, updater};

/// The home page is written down this often at most.
const SAVE_HOME_EVERY: Duration = Duration::from_secs(60);
/// Addresses of pictures stop working some time after they were given out.
const ADDRESSES_LAST_MS: u64 = 24 * 60 * 60 * 1000;
/// How long the end may take for a last change of the avatar.
const LAST_CHANGE: Duration = Duration::from_secs(4);

/// What the first picture needs and no window is needed for, so it can be made on another thread
/// while there is none yet.
pub struct StartupArt {
    skin: SkinPixels,
    fonts: Vec<(&'static str, Vec<u8>)>,
}

impl StartupArt {
    pub fn load() -> Self {
        Self { skin: SkinPixels::decode(), fonts: theme::read_system_fonts() }
    }
}

/// What the program begins with.
pub(super) struct Parts {
    pub ctx: egui::Context,
    /// How work gets done on another thread.
    pub start: fn(Job),
    pub visible: bool,
    pub gpu: Option<AvatarGpu>,
    pub settings: Settings,
    pub overlay: OverlayConfig,
    pub cookie: Option<String>,
    pub accounts: Vec<SavedAccount>,
    pub fastflags: FastFlagsConfig,
    pub announced: Announced,
}

impl Parts {
    fn of(cc: &eframe::CreationContext<'_>, start_in_tray: bool) -> Self {
        let mut settings = auth::load_settings();
        if DEMO {
            settings.tray.on = false;
            settings.discord.on = false;
            settings.close_roblox = false;
            settings.check_updates = false;
        }
        Self {
            ctx: cc.egui_ctx.clone(),
            start: on_a_thread,
            visible: !start_in_tray,
            gpu: cc.wgpu_render_state.as_ref().and_then(AvatarGpu::new),
            overlay: settings.overlay.clone(),
            settings,
            // The word means nothing to Roblox, and `api` doesn't even send it.
            cookie: if DEMO { Some("demo".to_owned()) } else { auth::load_cookie() },
            accounts: if DEMO { Vec::new() } else { auth::load_accounts() },
            fastflags: fastflags::load_fastflags(),
            announced: Announced::load(),
        }
    }

    #[cfg(test)]
    pub fn for_tests() -> Self {
        let mut settings = Settings::default();
        settings.discord.on = false;
        Self {
            ctx: egui::Context::default(),
            start: drop,
            visible: true,
            gpu: None,
            overlay: OverlayConfig { on: false, ..settings.overlay.clone() },
            settings,
            cookie: Some("session of 1".to_owned()),
            accounts: Vec::new(),
            fastflags: FastFlagsConfig::default(),
            announced: Announced::default(),
        }
    }
}

impl DxmApp {
    /// Before the first frame, so there is nothing slow in here: no network, no registry and no
    /// looking for Roblox. May run again when the graphics have to be started another way.
    pub fn new(cc: &eframe::CreationContext<'_>, start_in_tray: bool, art: StartupArt) -> Self {
        let mut app = Self::assemble(Parts::of(cc, start_in_tray));
        let ctx = app.ctx.clone();
        app.images = Some(RemoteImages::install(&ctx));
        glass::install(&ctx, art.skin);
        theme::install_fonts(&ctx, art.fonts);
        theme::apply_theme(&ctx, &app.settings.style);

        // The tray and the watcher have something to say all the time, whoever is signed in.
        let (tray, watcher) = (app.workers.reporter(), app.workers.reporter());
        app.tray = Some(Tray::new(app.tray_look(), move |pick| tray.tell(Msg::Tray(pick))));
        app.watcher.auto_close(app.settings.close_roblox);
        app.watcher.start(move |news| watcher.tell(news));
        app.look_at_this_pc();
        app.apply_runtime_resource_limits(false);
        if app.settings.style.back.shows == Background::Picture {
            app.load_wallpaper();
        }
        app.recent_ids = auth::read_ids("recent.txt");
        app.fav_ids = auth::read_ids("favorites.txt");
        if app.is_signed_in() {
            if let Some(last) = cache::load() {
                app.show_last_home(last, roblox::now_unix_ms());
            }
            app.sync_everything();
        } else {
            app.say("Sign in to see your friends and games.");
        }
        app.sync_discord_presence();
        app
    }

    /// The registry and the folders of Roblox take a moment, so the window doesn't wait for them.
    fn look_at_this_pc(&mut self) {
        if DEMO {
            self.handler = "Not looked at in the demo".to_owned();
            return;
        }
        let courier = self.workers.courier(Ask::Errand);
        let (flags, fps) = (self.fastflags.clone(), self.settings.fps);
        let in_tray = self.settings.startup.hidden;
        self.workers.run(move || {
            let startup_enabled = tray::is_windows_startup_enabled();
            courier.tell(Msg::ThisPc {
                player: roblox::find_player(),
                handler: roblox::handler_status(),
                startup: startup_enabled,
                studio: studio::find_studio().is_some(),
            });
            if startup_enabled {
                tray::sync_windows_startup_path_if_enabled(in_tray);
            }
            if let Err(e) = fastflags::sync_client_fastflags(&flags, fps, &[]) {
                auth::log(&format!("[startup] FastFlags were not written: {e}"));
            }
            images::prune_disk_cache();
        });
    }

    /// Something to look at until Roblox has answered, and when there is no network.
    fn show_last_home(&mut self, last: HomeSnapshot, now_ms: u64) {
        if now_ms.saturating_sub(last.saved_ms) < ADDRESSES_LAST_MS {
            let now = Instant::now();
            last.covers.wide.keys().for_each(|id| self.asked.end(Ask::Wide(*id), now, None));
            last.covers.icon.keys().for_each(|id| self.asked.end(Ask::Icon(*id), now, None));
        }
        self.me = last.me;
        self.friends = last.friends;
        self.recent = last.recent;
        self.favs = last.favs;
        self.sorts = (!last.sorts.is_empty()).then_some(Ok(last.sorts));
        self.covers = last.covers;
        self.wardrobe.beyond = last.beyond;
    }

    /// Writes the home page down for the next start. Only in frames that are drawn for another
    /// reason; the last time is at the end.
    pub(super) fn save_home_if_due(&mut self) {
        if self.home_saved.elapsed() >= SAVE_HOME_EVERY {
            if let Some(job) = self.home_to_save() {
                self.workers.run(job);
            }
        }
    }

    fn home_to_save(&mut self) -> Option<Job> {
        if !self.home_unsaved || self.me.is_none() {
            return None;
        }
        self.home_unsaved = false;
        self.home_saved = Instant::now();
        let home = HomeSnapshot {
            saved_ms: roblox::now_unix_ms(),
            me: self.me.clone(),
            friends: self.friends.clone(),
            sorts: self.sorts.iter().flatten().flatten().cloned().collect(),
            recent: self.recent.clone(),
            favs: self.favs.clone(),
            beyond: match &self.wardrobe.look {
                Some(look) => wardrobe::only_here(look).into_iter().cloned().collect(),
                None => self.wardrobe.beyond.clone(),
            },
            ..HomeSnapshot::default()
        }
        .with_covers(&self.covers);
        let (file, account) = (self.home_file.clone(), self.workers.account());
        Some(Box::new(move || {
            // The file may have been deleted for the next account while this was waiting.
            let owner = hold(&file);
            if *owner == account {
                cache::save(&home);
            }
        }))
    }

    /// Nobody else gets to see this home page. Call it with the new account's number in place.
    pub(super) fn delete_saved_home(&mut self) {
        let mut owner = hold(&self.home_file);
        *owner = self.workers.account();
        cache::clear();
    }

    /// The last thing that happens before the program is gone.
    pub(super) fn finish(&mut self) {
        self.stop_helpers();
        // A slider that is still held, or a home page that was just arranged, isn't saved yet.
        self.save_settings();
        if let Some(save) = self.last_avatar_change() {
            let (done, wait) = channel();
            self.workers.run(move || {
                save();
                let _ = done.send(());
            });
            let _ = wait.recv_timeout(LAST_CHANGE);
        }
        if let Some(save) = self.home_to_save() {
            save();
        }
        if DEMO {
            return;
        }
        if self.settings.close_roblox {
            roblox::close_tray_roblox_processes();
        }
        if let Some(program) = self.update.patch.as_ref().and_then(|patch| patch.program.as_ref()) {
            updater::swap_after_exit(program);
        }
    }

    fn stop_helpers(&mut self) {
        self.watcher.stop();
        if let Some(tray) = &self.tray {
            tray.shutdown();
        }
        self.overlay.shutdown();
        self.discord_rpc.shutdown();
        self.stop_sign_in();
    }
}

/// When the graphics could not be started there is no proper end, and the helpers would stay.
impl Drop for DxmApp {
    fn drop(&mut self) {
        self.stop_helpers();
    }
}

fn hold(file: &Mutex<u32>) -> MutexGuard<'_, u32> {
    file.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::app::game;
    use crate::types::{Covers, Sort};

    fn home(saved_ms: u64) -> HomeSnapshot {
        HomeSnapshot {
            saved_ms,
            recent: vec![game(5)],
            covers: Covers {
                wide: HashMap::from([(5, "https://tr.rbxcdn.com/5".to_owned())]),
                icon: HashMap::from([(5, "https://tr.rbxcdn.com/6".to_owned())]),
            },
            ..HomeSnapshot::default()
        }
    }

    #[test]
    fn addresses_of_pictures_are_trusted_for_a_day() {
        const HOUR: u64 = 60 * 60 * 1000;
        for (age, asks) in [(23, false), (25, true)] {
            let mut app = DxmApp::for_tests();
            app.show_last_home(home(1000 * HOUR), (1000 + age) * HOUR);
            assert_eq!(app.recent.len(), 1);
            assert_eq!(app.questions(|app| app.request_thumbs([5])) > 0, asks, "{age} hours old");
        }
    }

    #[test]
    fn the_home_page_of_the_last_account_is_not_saved_again() {
        // One test, because the file is one and the same.
        let mut app = DxmApp::for_tests();
        app.sorts = Some(Ok(vec![Sort { title: "Top".into(), games: vec![game(5)], ..Sort::default() }]));
        assert!(app.home_to_save().is_none(), "nothing has changed");
        app.home_unsaved = true;
        let late = app.home_to_save().unwrap();
        app.forget_account();
        late();
        assert!(cache::load().is_none());
    }
}
