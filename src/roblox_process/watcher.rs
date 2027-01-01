// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Looks after the running players in the background: tells the app which game is being played, and
//! closes players that stay behind when the user wants that.

use std::collections::HashMap;
use std::mem::replace;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use super::closing::{patience, Clues};
use super::logs::{self, Doing, Report};
use super::processes::{end, list, How, RbxProc};
use super::now_unix_ms;
use crate::app::DEMO;
use crate::types::Msg;

/// The watching thread, as the app sees it.
#[derive(Default)]
pub struct Watcher {
    orders: Arc<Orders>,
}

/// What the app tells the thread while it runs.
#[derive(Default)]
struct Orders {
    auto_close: AtomicBool,
    /// When this app last started a game, in Unix milliseconds. 0 for never.
    launched: AtomicU64,
    over: AtomicBool,
}

impl Watcher {
    /// Returns at once. `tell` is called for all news, on the other thread.
    pub fn start(&self, tell: impl Fn(Msg) + Send + 'static) {
        let orders = self.orders.clone();
        if !DEMO {
            thread::spawn(move || orders.follow(tell));
        }
    }

    /// Whether players that stay behind are closed.
    pub fn auto_close(&self, on: bool) {
        self.orders.auto_close.store(on, Ordering::Relaxed);
    }

    /// A game was started, so it looks more often for a while.
    pub fn expect_player(&self) {
        self.orders.launched.store(now_unix_ms(), Ordering::Relaxed);
    }

    /// Nothing is closed from now on, even if the thread is in the middle of a look.
    pub fn stop(&self) {
        self.orders.over.store(true, Ordering::Relaxed);
        self.auto_close(false);
    }
}

impl Orders {
    fn follow(&self, tell: impl Fn(Msg)) {
        let (mut watch, mut pause) = (Watch::default(), 1000);
        while !self.over.load(Ordering::Relaxed) {
            // No answer from Windows does not mean that Roblox was closed, so nothing is concluded.
            if let Some(running) = list() {
                let reports = logs::read(&running);
                let look = Look {
                    players: running.players.into_iter().zip(reports).collect(),
                    studios: running.studios,
                    auto_close: self.auto_close.load(Ordering::Relaxed),
                    launched: self.launched.load(Ordering::Relaxed),
                    at: now_unix_ms(),
                };
                watch.take_in(&look, end).into_iter().for_each(&tell);
                pause = look.pause();
            }
            thread::sleep(Duration::from_millis(pause));
        }
    }
}

/// Everything seen at one moment. Times are in Unix milliseconds.
struct Look {
    players: Vec<(RbxProc, Report)>,
    studios: usize,
    auto_close: bool,
    /// See `Orders`.
    launched: u64,
    at: u64,
}

impl Look {
    fn since_launch(&self) -> u64 {
        self.at.saturating_sub(self.launched)
    }

    /// The place being played, 0 when only the place is not known.
    fn session<'a>(players: impl Iterator<Item = &'a Report>) -> Option<u64> {
        let playing = players.filter(|r| r.doing == Doing::Playing);
        playing.fold(None, |known, r| r.place.or(known).or(Some(0)))
    }

    /// How long to wait before looking again. Nothing changes for minutes during a game, while the
    /// rules for closing count in steps shorter than a second.
    fn pause(&self) -> u64 {
        let just_launched = self.since_launch() < 60_000;
        let playing = self.players.iter().any(|(_, r)| r.doing == Doing::Playing);
        match self.players.is_empty() {
            true if just_launched => 1000,
            true => 3000,
            false if playing && !just_launched => 2500,
            false if self.auto_close => 700,
            false => 2000,
        }
    }
}

/// What is remembered about one player while it runs.
#[derive(Default)]
struct Memory {
    /// Since when it has looked like one that may be closed.
    closable_since: Option<u64>,
    /// When it was ended.
    ended: Option<u64>,
    /// The app was told that it runs in the background.
    told: bool,
}

#[derive(Default)]
struct Watch {
    studios: usize,
    /// The game the app knows of. Nothing at first, so the first look always tells.
    session: Option<Option<u64>>,
    auto_close: bool,
    /// By process id and start, because the numbers are used again.
    known: HashMap<(u32, u64), Memory>,
}

impl Watch {
    /// Compares a new look with the ones before, ends what should be closed and gives what the app
    /// has to know.
    fn take_in(&mut self, look: &Look, mut end: impl FnMut(&RbxProc) -> bool) -> Vec<Msg> {
        /// An ended player stays in the list for a while.
        const DYING: u64 = 10_000;
        let mut news = Vec::new();
        if replace(&mut self.studios, look.studios) != look.studios {
            news.push(Msg::StudioRunning(look.studios));
        }
        let id = |p: &RbxProc| (p.pid, p.started);
        self.known.retain(|known, _| look.players.iter().any(|(p, _)| id(p) == *known));
        if replace(&mut self.auto_close, look.auto_close) != look.auto_close {
            self.known.values_mut().for_each(|m| m.closable_since = None);
        }

        let mut alive = Vec::new();
        for (player, report) in &look.players {
            let memory = self.known.entry(id(player)).or_default();
            if memory.ended.is_some_and(|t| look.at.saturating_sub(t) < DYING) {
                continue;
            }
            alive.push(report);
            let clues = Clues {
                how: player.how,
                doing: report.doing,
                handing_over: report.handing_over,
                since_launch: look.since_launch(),
                age: if player.started == 0 { 0 } else { look.at.saturating_sub(player.started) },
            };
            let Some(wait) = patience(&clues) else {
                memory.closable_since = None;
                continue;
            };
            if look.at.saturating_sub(*memory.closable_since.get_or_insert(look.at)) < wait {
                continue;
            }
            if !look.auto_close {
                if !replace(&mut memory.told, true) {
                    news.push(Msg::PlayerStays { pid: player.pid });
                }
                continue;
            }
            memory.closable_since = None;
            if end(player) && memory.ended.replace(look.at).is_none() {
                news.push(Msg::PlayerEnded { pid: player.pid });
                if player.how != How::ToTray {
                    news.push(Msg::RobloxClosed);
                }
            }
        }

        let session = Look::session(alive.into_iter());
        if self.session.replace(session) != Some(session) {
            news.push(Msg::Plays(session));
        }
        news
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_767_225_600_000;
    const PLAYING: Report = Report { doing: Doing::Playing, handing_over: false, place: Some(1818) };
    const LEFT: Report = Report { doing: Doing::AppAfterPlay, handing_over: false, place: Some(1818) };

    /// A player that has been running for an hour.
    fn old(pid: u32, how: How, report: Report) -> (RbxProc, Report) {
        (RbxProc { pid, started: NOW - 3_600_000, how }, report)
    }

    /// A watcher with made-up players. Nothing real is ever listed or ended here.
    struct Scene {
        watch: Watch,
        auto_close: bool,
        launched: u64,
        /// Whether ending a player works.
        can_end: bool,
        ended: Vec<u32>,
    }

    impl Scene {
        fn new(auto_close: bool) -> Self {
            Self { watch: Watch::default(), auto_close, launched: 0, can_end: true, ended: Vec::new() }
        }

        fn look(&mut self, after: u64, players: &[(RbxProc, Report)]) -> String {
            let look = Look {
                players: players.to_vec(),
                studios: 0,
                auto_close: self.auto_close,
                launched: self.launched,
                at: NOW + after,
            };
            let (can_end, ended) = (self.can_end, &mut self.ended);
            words(self.watch.take_in(&look, |p| {
                ended.push(p.pid);
                can_end
            }))
        }
    }

    fn words(news: Vec<Msg>) -> String {
        let word = |m| match m {
            Msg::StudioRunning(n) => format!("studios {n}"),
            Msg::Plays(None) => "nobody plays".to_owned(),
            Msg::Plays(Some(place)) => format!("plays {place}"),
            Msg::PlayerEnded { pid } => format!("killed {pid}"),
            Msg::PlayerStays { pid } => format!("detected {pid}"),
            Msg::RobloxClosed => "closed".to_owned(),
            _ => "something else".to_owned(),
        };
        news.into_iter().map(word).collect::<Vec<_>>().join(", ")
    }

    #[test]
    fn the_app_hears_only_about_changes() {
        let mut s = Scene::new(true);
        assert_eq!(s.look(0, &[]), "nobody plays");
        assert_eq!(s.look(3000, &[]), "");
        let loading = Report { place: None, ..PLAYING };
        assert_eq!(s.look(6000, &[old(1, How::Otherwise, loading)]), "plays 0");
        assert_eq!(s.look(7000, &[old(1, How::Otherwise, PLAYING)]), "plays 1818");
        assert_eq!(s.look(9500, &[old(1, How::Otherwise, PLAYING)]), "");
        assert_eq!(s.look(12_000, &[]), "nobody plays");
        assert!(s.ended.is_empty());

        let mut look = Look { players: vec![], studios: 2, auto_close: true, launched: 0, at: NOW };
        assert_eq!(words(s.watch.take_in(&look, |_| true)), "studios 2");
        assert_eq!(words(s.watch.take_in(&look, |_| true)), "");
        look.studios = 0;
        assert_eq!(words(s.watch.take_in(&look, |_| true)), "studios 0");
    }

    #[test]
    fn a_known_place_is_kept_when_another_player_has_none() {
        let playing = |place| Report { place, ..PLAYING };
        let of = |reports: &[Report]| Look::session(reports.iter());
        assert_eq!(of(&[playing(Some(5)), playing(None), LEFT]), Some(5));
        assert_eq!(of(&[playing(Some(5)), playing(Some(6))]), Some(6));
        assert_eq!(of(&[playing(None)]), Some(0));
        assert_eq!(of(&[LEFT]), None);
    }

    #[test]
    fn a_player_back_from_a_game_is_closed_once() {
        let (mut s, back) = (Scene::new(true), [old(7, How::Otherwise, LEFT)]);
        s.look(0, &[old(7, How::Otherwise, PLAYING)]);
        assert_eq!(s.look(1000, &back), "nobody plays");
        assert_eq!(s.look(1700, &back), "", "700 ms are not enough");
        assert_eq!(s.look(1800, &back), "killed 7, closed");
        // It is still listed while it dies, and after that it is judged again without a message.
        assert_eq!(s.look(11_700, &back), "");
        assert_eq!(s.ended, [7]);
        s.look(11_800, &back);
        assert_eq!(s.look(12_600, &back), "");
        assert_eq!(s.ended, [7, 7]);
        // Gone, and the number comes back with another player.
        s.look(13_000, &[]);
        s.look(14_000, &back);
        assert_eq!(s.look(14_800, &back), "killed 7, closed");
    }

    #[test]
    fn going_back_into_a_game_starts_the_wait_again() {
        let (mut s, back) = (Scene::new(true), [old(7, How::Otherwise, LEFT)]);
        s.look(0, &back);
        s.look(700, &[old(7, How::Otherwise, PLAYING)]);
        s.look(1400, &back);
        s.look(2100, &back);
        assert!(s.ended.is_empty());
        s.look(2200, &back);
        assert_eq!(s.ended, [7]);
    }

    #[test]
    fn a_game_that_is_starting_is_left_alone() {
        let app = Report { doing: Doing::AppOnly, ..LEFT };
        let player = [old(7, How::Otherwise, app)];
        let mut s = Scene::new(true);
        s.launched = NOW;
        for after in [0, 7000, 14_999, 15_000, 17_499] {
            s.look(after, &player);
            assert!(s.ended.is_empty(), "{after}");
        }
        assert_eq!(s.look(17_500, &player), "killed 7, closed");
    }

    #[test]
    fn a_player_in_the_tray_goes_without_a_word_about_the_app() {
        let tray = Report { doing: Doing::TrayOnly, ..Default::default() };
        assert_eq!(Scene::new(true).look(0, &[old(7, How::ToTray, tray)]), "killed 7, nobody plays");
        // Somebody opened it and plays.
        let mut s = Scene::new(true);
        assert_eq!(s.look(0, &[old(7, How::ToTray, PLAYING)]), "plays 1818");
        assert!(s.ended.is_empty());
    }

    #[test]
    fn a_player_nothing_is_known_about_stays() {
        for how in [How::Unreadable, How::AsApp, How::ToTray, How::Otherwise] {
            let mut s = Scene::new(true);
            for after in (0..60_000).step_by(700) {
                s.look(after, &[old(7, how, Report::default())]);
            }
            assert!(s.ended.is_empty(), "{how:?}");
        }
    }

    #[test]
    fn a_failed_end_is_tried_again_and_told_when_it_works() {
        let (mut s, back) = (Scene::new(true), [old(7, How::Otherwise, LEFT)]);
        s.can_end = false;
        s.look(0, &back);
        assert_eq!(s.look(800, &back), "");
        s.can_end = true;
        assert_eq!(s.look(1500, &back), "", "the wait starts again");
        assert_eq!(s.look(2300, &back), "killed 7, closed");
        assert_eq!(s.ended, [7, 7]);
    }

    #[test]
    fn without_auto_close_the_user_is_told_once() {
        let (mut s, back) = (Scene::new(false), [old(7, How::Otherwise, LEFT)]);
        assert_eq!(s.look(0, &back), "nobody plays", "it may be a game that teleports");
        assert_eq!(s.look(2000, &back), "detected 7");
        assert_eq!(s.look(4000, &back), "");
        assert!(s.ended.is_empty());
        // Turned on: the wait starts from here.
        s.auto_close = true;
        assert_eq!(s.look(6000, &back), "");
        assert_eq!(s.look(6800, &back), "killed 7, closed");
    }

    #[test]
    fn it_looks_often_only_while_something_can_change() {
        let pause = |players: &[(RbxProc, Report)], auto_close, since_launch| {
            Look { players: players.to_vec(), studios: 0, auto_close, launched: NOW - since_launch, at: NOW }.pause()
        };
        let (game, app) = ([old(1, How::Otherwise, PLAYING)], [old(1, How::Otherwise, LEFT)]);
        assert_eq!([pause(&[], true, 59_999), pause(&[], true, 60_000), pause(&[], true, NOW)], [1000, 3000, 3000]);
        assert_eq!([pause(&game, true, 60_001), pause(&game, false, 60_001), pause(&game, true, 5000)], [2500, 2500, 700]);
        assert_eq!([pause(&app, true, NOW), pause(&app, false, NOW)], [700, 2000]);
    }
}
