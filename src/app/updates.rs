// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Newer versions of Roblox and of DXMproject.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use super::questions::Ask;
use super::{keep, DxmApp, DEMO};
use crate::api;
use crate::types::{Msg, Outcome};
use crate::updater::{self, Progress, Release, Way, CHECK_EVERY, RELEASES_REPO};

/// What is known about a newer DXMproject, and what has been done about it.
#[derive(Default)]
pub struct AppUpdate {
    pub checking: bool,
    pub newer: Option<Release>,
    /// What the last look or download came to.
    pub outcome: Option<Outcome<String>>,
    /// How far a patch is, for as long as it is on its way.
    pub loading: Option<Arc<Progress>>,
    pub patch: Option<Patch>,
}

/// A version that takes over when this one closes.
pub struct Patch {
    pub version: String,
    /// Where its program waits. Nothing once the updater brings one of its own.
    pub program: Option<PathBuf>,
}

impl AppUpdate {
    pub fn error(&self) -> Option<&str> {
        self.outcome.as_ref()?.as_ref().err().map(String::as_str)
    }

    /// The patch that makes `release` the version in use, if it is there already.
    pub fn patched(&self, release: &Release) -> Option<&Patch> {
        self.patch.as_ref().filter(|patch| patch.version == release.version)
    }
}

impl DxmApp {
    /// Asks whether there is a newer Roblox. `asked`: the user wants to hear about it either way.
    pub fn check_updates(&mut self, asked: bool) {
        if asked {
            self.wanted.insert(Ask::RobloxUpdate);
            self.say("Looking for a newer Roblox...");
        }
        let player = self.player_path.clone();
        self.ask(
            Ask::RobloxUpdate,
            move || api::newer_roblox(player.as_deref()),
            move |newer| Msg::RobloxChecked { asked, newer },
        );
    }

    pub(super) fn roblox_checked(&mut self, asked: bool, newer: Outcome<Option<api::RobloxBuild>>) {
        let asked = self.wanted.remove(&Ask::RobloxUpdate) || asked;
        let text = match newer {
            Ok(Some(build)) => {
                let text = format!("Roblox {} is available.", build.version);
                if self.is_news(&build.folder) {
                    self.tell_roblox_update(&build.version);
                }
                self.roblox_update_available = Some(build);
                text
            }
            Ok(None) => {
                self.roblox_update_available = None;
                "Roblox is up to date.".to_owned()
            }
            Err(e) => format!("Roblox could not be checked: {e}"),
        };
        if asked {
            self.say(text);
        }
    }

    /// Whether an update hasn't been announced yet, in this run or an earlier one. From now on it
    /// has been.
    fn is_news(&mut self, name: &str) -> bool {
        let new = self.announced.updates.insert(name.to_owned());
        if new {
            keep::announced(&self.announced);
        }
        new
    }

    /// The same for DXMproject.
    pub fn check_app_updates(&mut self, asked: bool) {
        if self.asked.running(Ask::Patch, Instant::now()) {
            return;
        }
        if asked {
            self.wanted.insert(Ask::AppUpdate);
            let text = "Looking for a new version...";
            self.update.outcome = Some(Ok(text.to_owned()));
            self.say(text);
        }
        self.ask(Ask::AppUpdate, updater::newer_release, move |newer| Msg::AppChecked { asked, newer });
    }

    pub(super) fn app_checked(&mut self, asked: bool, newer: Outcome<Option<Release>>) {
        let asked = self.wanted.remove(&Ask::AppUpdate) || asked;
        let text = match newer {
            Ok(Some(release)) => {
                let text = format!("DXMproject {} is available.", release.version);
                if self.is_news(&format!("dxmproject:{}", release.tag)) {
                    self.tell_app_update(&release);
                }
                self.update.newer = Some(release);
                text
            }
            Ok(None) => {
                self.update.newer = None;
                "DXMproject is up to date.".to_owned()
            }
            // Without the user this stays quiet, and is tried again.
            Err(_) if !asked => return,
            Err(e) => {
                self.say(format!("DXMproject could not look for a new version: {e}"));
                self.update.outcome = Some(Err(e));
                return;
            }
        };
        self.update.outcome = Some(Ok(text.clone()));
        if asked {
            self.say(text);
        }
    }

    /// Looks for a new version when it is time, and says when that will be.
    pub(super) fn check_app_updates_in_time(&mut self, now: Instant) -> Option<Instant> {
        if DEMO || !self.settings.check_updates || RELEASES_REPO.is_none() {
            return None;
        }
        if self.asked.due(Ask::AppUpdate, now, CHECK_EVERY) {
            self.check_app_updates(false);
        }
        self.asked.next(Ask::AppUpdate, now, CHECK_EVERY)
    }

    /// Updates DXMproject: in the background, to be in place at the next start, or with a restart.
    pub fn start_app_update_download(&mut self, restart: bool) {
        if DEMO {
            self.demo_refuses();
            return;
        }
        // A second click must not start a second updater.
        if self.quitting || self.asked.running(Ask::Patch, Instant::now()) {
            return;
        }
        let Some(release) = self.update.newer.clone() else { return };
        self.update.outcome = None;
        let Some(program) = &release.program else {
            self.say("This version has no program to download, so its page opens instead.");
            self.open_outside(release.page);
            return;
        };
        if restart || release.way == Way::WithRestart {
            match updater::open_updater(&release) {
                Ok(()) => {
                    self.update.patch.iter_mut().for_each(|patch| patch.program = None);
                    self.quit_app();
                }
                Err(e) => self.update_failed(e),
            }
        } else {
            let progress = Arc::new(Progress::of(program.source.size));
            self.update.loading = Some(progress.clone());
            let (ctx, version) = (self.ctx.clone(), release.version.clone());
            self.ask(
                Ask::Patch,
                move || updater::stage_patch(&release, &progress, &ctx),
                move |program| Msg::PatchLoaded { version, program },
            );
        }
    }

    pub(super) fn patch_loaded(&mut self, version: String, program: Outcome<PathBuf>) {
        match program {
            Ok(program) => {
                let text = format!("DXMproject {version} is ready. It is in place the next time you start.");
                self.update.patch = Some(Patch { version, program: Some(program) });
                self.update.outcome = Some(Ok(text.clone()));
                self.say(text);
            }
            Err(e) => self.update_failed(e),
        }
    }

    fn update_failed(&mut self, e: String) {
        self.say(format!("The update did not work: {e}"));
        self.update.outcome = Some(Err(e));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updater::{Program, Source};

    fn release(tag: &str) -> Release {
        let page = "https://github.com/AniRoqp/DXMproject/releases";
        let source = Source { url: format!("{page}/a.exe"), size: 9, sha256: "0".repeat(64) };
        Release {
            version: tag.trim_start_matches('v').to_owned(),
            tag: tag.to_owned(),
            title: String::new(),
            notes: "- Faster start".into(),
            page: page.to_owned(),
            way: Way::Quietly,
            program: Some(Program { name: "a.exe".into(), source }),
        }
    }

    fn checked(asked: bool, newer: Outcome<Option<Release>>) -> Msg {
        Msg::AppChecked { asked, newer }
    }

    #[test]
    fn a_version_is_announced_once() {
        let mut app = DxmApp::for_tests();
        for (tag, announced) in [("v1.2.0", 1), ("v1.2.0", 1), ("v1.2.1", 2)] {
            app.take_in(checked(false, Ok(Some(release(tag)))));
            assert_eq!(app.notices.len(), announced, "{tag}");
        }
        for _ in 0..2 {
            let build = api::RobloxBuild { version: "0.700".into(), folder: "version-a".into() };
            app.take_in(Msg::RobloxChecked { asked: false, newer: Ok(Some(build)) });
        }
        assert_eq!(app.notices.len(), 3);
        assert!(app.status.is_empty(), "nobody asked");
    }

    #[test]
    fn the_user_hears_an_answer_that_was_on_its_way_already() {
        let mut app = DxmApp::for_tests();
        app.check_app_updates(false);
        assert_eq!(app.questions(|app| app.check_app_updates(true)), 0);
        app.take_in(checked(false, Ok(None)));
        assert_eq!(app.status, "DXMproject is up to date.");
        app.say("");
        app.take_in(checked(false, Err("No answer.".into())));
        assert!(app.status.is_empty() && app.update.error().is_none());
        app.take_in(checked(true, Err("No answer.".into())));
        assert_eq!(app.update.error(), Some("No answer."));
    }

    #[cfg(not(feature = "demo"))]
    #[test]
    fn versions_are_looked_for_every_ten_minutes() {
        let mut app = DxmApp::for_tests();
        let now = Instant::now();
        app.settings.check_updates = false;
        assert!(app.check_app_updates_in_time(now).is_none());
        app.settings.check_updates = true;
        assert_eq!(app.questions(|app| _ = app.check_app_updates_in_time(now)), 1);
        app.take_in(checked(false, Ok(None)));
        let next = app.check_app_updates_in_time(now).unwrap();
        assert!(next >= now + CHECK_EVERY && next < now + CHECK_EVERY * 2);
    }

    #[cfg(not(feature = "demo"))]
    #[test]
    fn a_patch_waits_for_the_end() {
        let mut app = DxmApp::for_tests();
        app.start_app_update_download(false);
        assert!(app.update.loading.is_none(), "there is nothing to download");
        app.update.newer = Some(release("v1.2.0"));
        app.start_app_update_download(false);
        assert!(app.asked.running(Ask::Patch, Instant::now()) && app.update.loading.is_some());
        assert_eq!(app.questions(|app| app.start_app_update_download(false)), 0);
        let loaded = |program| Msg::PatchLoaded { version: "1.2.0".into(), program };
        app.take_in(loaded(Err("The file is damaged.".into())));
        assert!(app.update.error().is_some() && app.update.patch.is_none() && app.update.loading.is_none());
        app.take_in(loaded(Ok("C:\\a.exe.staged".into())));
        assert!(app.update.patched(&release("v1.2.0")).unwrap().program.is_some());
        assert!(app.update.patched(&release("v1.2.1")).is_none());
    }
}
