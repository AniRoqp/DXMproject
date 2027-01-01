// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What the Studio and Robux pages load, and opening Studio.

use std::time::Instant;

use super::presence::unix_now;
use super::questions::Ask;
use super::DxmApp;
use crate::api;
use crate::robux;
use crate::studio::{self, Creations, Local, Target};
use crate::types::*;

impl DxmApp {
    // Studio

    /// Reads what is on this PC, then asks Roblox. As long as it knows nothing, the page sends this
    /// in every frame, so a failure has to wait then.
    pub(super) fn load_studio(&mut self) {
        let (Some(cookie), Some(me)) = (self.cookie.clone(), self.my_id()) else { return };
        if self.workshop.local.is_none() && !self.asked.may(Ask::Studio, Instant::now()) {
            return;
        }
        self.ask_and_hear(
            Ask::Studio,
            move |courier| {
                let local = studio::look_around(me);
                let (exe, opened) = (local.exe.clone(), local.opened.keys().copied().collect::<Vec<_>>());
                courier.tell(Msg::StudioLocal(me, local));
                let version = || exe.into_iter().for_each(|exe| courier.tell(Msg::StudioNewest(studio::newest(&exe))));
                api::both(version, || studio::fetch_creations(&cookie, &opened)).1
            },
            move |creations| Msg::StudioCreations(me, creations),
        );
    }

    pub(super) fn take_in_studio(&mut self, local: Local) {
        self.workshop.installed = local.exe.is_some();
        self.workshop.local = Some(local);
        self.sync_tray_state();
    }

    pub(super) fn take_in_creations(&mut self, found: Result<Creations, String>) {
        if let Ok(creations) = &found {
            self.request_thumbs(creations.list.iter().map(|creation| creation.universe).collect::<Vec<_>>());
        }
        put(&mut self.workshop.creations, found);
    }

    pub(super) fn open_in_studio(&mut self, target: Target) {
        if !self.workshop.may_open(&target) {
            self.say("Studio is starting already.");
            return;
        }
        self.say("Opening Roblox Studio...");
        let flags = self.settings.studio.fastflags;
        self.workers.question(Ask::Errand, move |_| studio::open(&target, flags), Msg::StudioOpened);
    }

    pub(super) fn studio_opened(&mut self, answer: Result<(), String>) {
        if let Err(e) = answer {
            self.workshop.opening = None;
            self.say(e);
        }
    }

    pub(super) fn studios_run(&mut self, count: usize) {
        let before = std::mem::replace(&mut self.workshop.running, count);
        self.workshop.since = if count == 0 { None } else { self.workshop.since.or_else(|| Some(unix_now())) };
        if count < before && self.page == Page::Studio {
            // Its list of files has changed.
            self.load_studio();
        }
        self.sync_discord_presence();
    }

    // Robux

    /// Packs and exchange rates. Until the packs have answered, the page sends this in every frame.
    pub(super) fn load_robux(&mut self) {
        if self.shelf.stores.is_none() {
            self.shelf.stores = Some(robux::Stores::load());
        }
        if self.ask(Ask::Packs, robux::fetch_packs, Msg::RobuxPacks) {
            self.ask(Ask::Rates, robux::Rates::fetch, Msg::RobuxRates);
        }
    }

    pub(super) fn read_stores(&mut self) {
        if self.ask(Ask::Stores, robux::Stores::refresh, Msg::StoresRead) {
            self.say("Reading the App Store of every country...");
        }
    }

    pub(super) fn stores_read(&mut self, answer: Result<robux::Stores, String>) {
        match answer {
            Ok(stores) => {
                let read = stores.prices.iter().flatten().count();
                self.shelf.stores = Some(stores);
                self.say(format!("Read the prices of {read} countries."));
            }
            Err(e) => self.say(format!("The prices could not be read: {e}")),
        }
    }
}

/// Puts an answer on a shelf, except for an error when there is something better.
pub(super) fn put<T>(shelf: &mut Option<Result<T, String>>, answer: Result<T, String>) {
    if answer.is_ok() || !matches!(shelf, Some(Ok(_))) {
        *shelf = Some(answer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::Creation;

    #[test]
    fn the_page_may_ask_in_every_frame() {
        let mut app = DxmApp::for_tests();
        assert_eq!(app.questions(DxmApp::load_studio), 1);
        assert!(app.workshop.loading);
        assert_eq!(app.questions(DxmApp::load_studio), 0);
        app.take_in(Msg::StudioCreations(1, Err("broke".into())));
        assert_eq!(app.questions(DxmApp::load_studio), 0, "still nothing, and only just failed");
        app.take_in(Msg::StudioLocal(1, Local::default()));
        assert_eq!(app.questions(DxmApp::load_studio), 1, "the button");
        app.me = None;
        assert_eq!(app.questions(DxmApp::load_studio), 0);

        assert_eq!(app.questions(DxmApp::load_robux), 2);
        assert_eq!(app.questions(DxmApp::load_robux), 0);
    }

    #[test]
    fn every_creation_gets_its_pictures() {
        let mut app = DxmApp::for_tests();
        let list = vec![Creation { universe: 5, ..Default::default() }, Creation { universe: 6, group: 9, ..Default::default() }];
        let found = Msg::StudioCreations(1, Ok(Creations { list, ..Default::default() }));
        assert_eq!(app.questions(|app| app.take_in(found)), 4);
        app.take_in(Msg::StudioCreations(1, Err("No answer.".into())));
        assert!(matches!(&app.workshop.creations, Some(Ok(found)) if found.list.len() == 2));
    }

    #[test]
    fn time_in_studio_counts_from_the_first_window() {
        let mut app = DxmApp::for_tests();
        app.studios_run(1);
        let since = app.workshop.since;
        assert!(since.is_some());
        app.workshop.since = Some(5);
        app.studios_run(2);
        assert_eq!(app.workshop.since, Some(5));
        app.page = Page::Studio;
        assert_eq!(app.questions(|app| app.studios_run(1)), 1, "files may have changed");
        app.studios_run(0);
        assert_eq!(app.workshop.since, None);
    }

    #[test]
    fn studio_opens_once_per_click() {
        let mut app = DxmApp::for_tests();
        app.open_in_studio(Target::Start);
        app.open_in_studio(Target::Start);
        assert_eq!(app.status, "Studio is starting already.");
        app.take_in(Msg::StudioOpened(Err("Studio is not installed.".into())));
        assert!(app.workshop.opening.is_none() && app.status == "Studio is not installed.");
    }

    #[test]
    fn prices_survive_a_failure() {
        let mut shelf = None;
        put(&mut shelf, Err::<u8, _>("No answer.".to_owned()));
        assert!(matches!(shelf, Some(Err(_))));
        put(&mut shelf, Ok(5));
        put(&mut shelf, Err("No answer.".to_owned()));
        assert_eq!(shelf, Some(Ok(5)));
    }
}
