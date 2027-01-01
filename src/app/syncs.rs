// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What is renewed by itself: the charts, the two lists of games, the account with its friends, and
//! the friend requests.

use std::time::{Duration, Instant};

use super::questions::Ask;
use super::{keep, DxmApp, DEMO};
use crate::api;
use crate::auth::keep_account;
use crate::pace::{sync_pace, Presence, REFOCUS_STALE};
use crate::roblox_process::now_unix_ms;
use crate::types::*;

const REQUESTS: Ask = Ask::People(SocialTab::Requests);
/// The window never wakes sooner than this only to ask Roblox something.
const SHORTEST_NAP: Duration = Duration::from_secs(5);

/// When to wake up for the first of these.
fn wake(now: Instant, due: impl IntoIterator<Item = Instant>) -> Option<Instant> {
    due.into_iter().min().map(|first| first.max(now + SHORTEST_NAP))
}

/// Where the chosen row is in the new charts. Roblox changes their order.
fn same_row(old: Option<&Vec<Sort>>, chosen: usize, new: &[Sort]) -> usize {
    match old.and_then(|rows| rows.get(chosen)) {
        Some(row) => new.iter().position(|other| other.title == row.title).unwrap_or(0),
        None if chosen < new.len() => chosen,
        None => 0,
    }
}

impl DxmApp {
    /// Asks for one of them now, unless that is under way.
    pub(super) fn sync(&mut self, what: Ask) {
        let Some(cookie) = self.cookie.clone() else { return };
        match what {
            Ask::Charts => {
                let sid = api::new_session_id();
                self.sid.clone_from(&sid);
                let cookie = Some(cookie).filter(|_| !DEMO);
                self.ask_and_hear(
                    what,
                    move |courier| {
                        api::fetch_sorts(&sid, cookie.as_deref(), |rows| courier.tell(Msg::FirstCharts(rows)))
                    },
                    Msg::Charts,
                );
            }
            // Its lists come with the charts.
            Ask::Lists if DEMO => {
                self.asked.end(what, Instant::now(), None);
                self.show_marks();
            }
            Ask::Lists => {
                let (me, recent, favs) = (self.my_id(), self.recent_ids.clone(), self.fav_ids.clone());
                self.ask(
                    what,
                    move || Ok(api::saved_lists(&cookie, me, recent, favs)),
                    |lists| Msg::Lists(lists.unwrap_or_default()),
                );
            }
            Ask::Account if DEMO => _ = self.ask(what, || Ok(super::demo::account()), Msg::Account),
            Ask::Account => _ = self.ask(what, move || api::account_behind(&cookie), Msg::Account),
            REQUESTS => self.load_social_tab(SocialTab::Requests, Piece::First),
            _ => {}
        }
    }

    pub(super) fn sync_everything(&mut self) {
        [Ask::Charts, Ask::Lists, Ask::Account].into_iter().for_each(|what| self.sync(what));
    }

    /// The signed-in person and their friends. `asked`: the user wants to hear how it went.
    pub fn sync_auth_session(&mut self, asked: bool) {
        if asked {
            self.wanted.insert(Ask::Account);
        }
        self.sync(Ask::Account);
    }

    pub fn force_refresh_games(&mut self) {
        self.forget_thumbs();
        self.request_thumbs_of_lists();
        self.sync_everything();
    }

    /// For the marks that turn while something loads.
    pub fn is_sync_active(started: &Option<Instant>) -> bool {
        started.is_some_and(|at| at.elapsed() < Duration::from_secs(30))
    }

    /// Asks for what is due, and says when the next thing will be.
    pub(super) fn sync_in_time(&mut self, now: Instant, minimized: bool, focused: bool) -> Option<Instant> {
        let came_back = focused && !std::mem::replace(&mut self.was_focused, focused);
        if !self.is_signed_in() {
            return None;
        }
        // The requests begin once it is known whose they are.
        let has_requests = self.asked.next(REQUESTS, now, Duration::ZERO).is_some();
        if came_back {
            self.refresh_older_than(REFOCUS_STALE, &[Ask::Lists, Ask::Account]);
            if has_requests {
                self.refresh_older_than(REFOCUS_STALE, &[REQUESTS]);
            }
        }
        let pace = sync_pace(
            Presence::of(self.window_visible, minimized, focused),
            matches!(self.page, Page::Home | Page::Charts),
        );
        let mut timed = vec![(Ask::Charts, pace.sorts), (Ask::Lists, pace.saved), (Ask::Account, pace.social)];
        if has_requests {
            timed.push((REQUESTS, pace.requests));
        }
        for (what, every) in &timed {
            if self.asked.due(*what, now, *every) {
                self.sync(*what);
            }
        }
        wake(now, timed.into_iter().filter_map(|(what, every)| self.asked.next(what, now, every)))
    }

    pub(super) fn take_in_charts(&mut self, answer: Result<Vec<Sort>, String>) {
        let old = self.sorts.as_ref().and_then(|rows| rows.as_ref().ok());
        match answer {
            Ok(mut rows) if !rows.is_empty() => {
                if !rows.iter().any(|row| row.home) {
                    // Only the charts came. The player's own rows from before are better than none.
                    rows.extend(old.into_iter().flatten().filter(|row| row.home).cloned());
                }
                self.chart = same_row(old, self.chart, &rows);
                self.request_thumbs(rows.iter().flat_map(|row| &row.games).map(|game| game.universe).collect::<Vec<_>>());
                self.sorts = Some(Ok(rows));
                self.home_unsaved = true;
            }
            nothing if old.is_none_or(Vec::is_empty) => self.sorts = Some(nothing),
            _ => {}
        }
    }

    pub(super) fn take_in_account(&mut self, answer: Outcome<(Me, Vec<Player>)>) {
        let asked = self.wanted.remove(&Ask::Account);
        let (mut me, friends) = match answer {
            Ok(account) => account,
            Err(e) if api::signed_out(&e) => return self.session_ended(),
            Err(e) => {
                if asked || self.me.is_none() {
                    self.say(format!("Your account could not be loaded: {e}"));
                }
                if self.me.is_none() {
                    self.me_err = Some(e.clone());
                    self.friends_err = Some(e);
                }
                return;
            }
        };
        if let Some(old) = self.me.take().filter(|old| old.player.id == me.player.id) {
            // A part that Roblox didn't send is no reason to lose what is there.
            me.robux = me.robux.or(old.robux);
            for (new, old) in [(&mut me.body, old.body), (&mut me.player.face, old.player.face)] {
                if new.is_empty() {
                    *new = old;
                } else if *new != old {
                    self.ctx.forget_image(&old);
                }
            }
        }
        me.friends = me.friends.max(friends.len() as u64);
        self.remember_account(&me.player);
        self.me = Some(me);
        self.friends = friends;
        self.me_err = None;
        self.friends_err = None;
        self.home_unsaved = true;
        self.sync_tray_state();
        if asked {
            self.say("Your profile and friends are up to date.");
        }

        if self.asked.next(REQUESTS, Instant::now(), Duration::ZERO).is_none() {
            self.sync(REQUESTS);
        }
        match self.page {
            Page::Avatar => self.load_missing_avatar(),
            Page::Profile => self.ensure_my_profile_loaded(),
            _ => {}
        }
    }

    /// Keeps the entry in the list of accounts on this PC up to date.
    fn remember_account(&mut self, player: &Player) {
        let Some(cookie) = self.cookie.as_ref().filter(|_| !DEMO) else { return };
        let before = self.saved_accounts.clone();
        let used = before.iter().find(|account| account.cookie == *cookie).map_or_else(now_unix_ms, |a| a.used);
        keep_account(&mut self.saved_accounts, player, cookie, used);
        if self.saved_accounts != before {
            // Without it, one has to sign in again next time, which is no reason to disturb now.
            let _ = keep::accounts(&self.saved_accounts);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::game;
    use crate::app::questions::Asked;

    const SEC: Duration = Duration::from_secs(1);

    fn rows(titles: &[&str]) -> Vec<Sort> {
        titles.iter().map(|title| Sort { title: (*title).to_owned(), games: vec![game(title.len() as u64)], ..Sort::default() }).collect()
    }

    fn account(id: u64) -> Msg {
        let names = Names::new(format!("player{id}"), "");
        let player = Player { id, names, face: "https://a".into(), ..Player::default() };
        Msg::Account(Ok((Me { player, body: String::new(), friends: 0, robux: Some(5) }, Vec::new())))
    }

    #[test]
    fn the_window_sleeps_until_the_first_is_due() {
        let now = Instant::now() + 1000 * SEC;
        let whats = [Ask::Charts, Ask::Lists, Ask::Account, REQUESTS];
        let first = |asked: &Asked| {
            let due = whats.iter().zip([60, 90, 300, 60]).filter_map(|(what, every)| asked.next(*what, now, every * SEC));
            wake(now, due).unwrap() - now
        };
        let mut asked = Asked::default();
        for (what, ago) in whats.into_iter().zip([10, 20, 30, 40]) {
            asked.end(what, now - ago * SEC, None);
        }
        assert_eq!(first(&asked), 20 * SEC);
        asked.end(Ask::Charts, now - 70 * SEC, None);
        assert_eq!(first(&asked), 5 * SEC, "late already");
        assert_eq!(wake(now, []), None);
    }

    #[cfg(not(feature = "demo"))]
    #[test]
    fn coming_back_renews_everything_but_the_charts() {
        for (age, asks) in [(31, 3), (29, 0)] {
            let mut app = DxmApp::for_tests();
            app.was_focused = false;
            for what in [Ask::Charts, Ask::Lists, Ask::Account, REQUESTS] {
                app.asked.end(what, Instant::now() - age * SEC, None);
            }
            assert_eq!(app.questions(|app| _ = app.sync_in_time(Instant::now(), false, true)), asks, "{age} s");
            assert_eq!(app.questions(|app| _ = app.sync_in_time(Instant::now(), false, true)), 0);
        }
    }

    #[test]
    fn nobody_signed_in_means_nothing_to_wake_for() {
        let mut app = DxmApp::for_tests();
        app.cookie = None;
        assert_eq!(app.questions(|app| assert!(app.sync_in_time(Instant::now(), false, true).is_none())), 0);
    }

    #[test]
    fn requests_follow_the_account() {
        let mut app = DxmApp::for_tests();
        app.sync_everything();
        app.sync_in_time(Instant::now(), false, true);
        assert!(!app.asked.running(REQUESTS, Instant::now()));
        app.take_in(account(1));
        assert_eq!(app.asked.running(REQUESTS, Instant::now()), !DEMO);
    }

    #[test]
    fn the_chosen_row_is_known_by_its_title() {
        let mut app = DxmApp::for_tests();
        app.take_in(Msg::FirstCharts(rows(&["Top", "New"])));
        app.chart = 1;
        app.take_in(Msg::Charts(Ok(rows(&["Liked", "Top", "New"]))));
        assert_eq!(app.chart, 2);
        app.take_in(Msg::FirstCharts(rows(&["Top"])));
        assert_eq!(app.sorts.as_ref().unwrap().as_ref().unwrap().len(), 3, "the early rows came late");
        app.take_in(Msg::Charts(Ok(rows(&["Liked"]))));
        assert_eq!(app.chart, 0);
    }

    #[test]
    fn own_rows_stay_when_only_the_charts_came() {
        let mut app = DxmApp::for_tests();
        let own = |title: &str| Sort { home: true, ..rows(&[title]).remove(0) };
        let titles = |app: &DxmApp| app.sorts.iter().flatten().flatten().map(|row| row.title.clone()).collect::<Vec<_>>();
        app.take_in(Msg::Charts(Ok([rows(&["Top"]), vec![own("For you")]].concat())));
        app.take_in(Msg::Charts(Ok(rows(&["New"]))));
        assert_eq!(titles(&app), ["New", "For you"]);
        app.take_in(Msg::Charts(Ok([rows(&["New"]), vec![own("Picks")]].concat())));
        assert_eq!(titles(&app), ["New", "Picks"]);
    }

    #[test]
    fn charts_survive_a_failure() {
        let mut app = DxmApp::for_tests();
        app.take_in(Msg::Charts(Err("No answer.".into())));
        assert!(matches!(&app.sorts, Some(Err(e)) if e == "No answer."));
        app.take_in(Msg::Charts(Ok(rows(&["Top"]))));
        app.take_in(Msg::Charts(Err("No answer.".into())));
        app.take_in(Msg::Charts(Ok(Vec::new())));
        assert!(matches!(&app.sorts, Some(Ok(rows)) if rows.len() == 1));
    }

    #[test]
    fn an_account_that_fails_to_load_keeps_what_is_shown() {
        let mut app = DxmApp::for_tests();
        app.take_in(account(1));
        app.take_in(Msg::Account(Err("No answer.".into())));
        assert!(app.me_err.is_none() && app.status.is_empty(), "nobody asked");
        app.sync_auth_session(true);
        app.take_in(Msg::Account(Err("No answer.".into())));
        assert!(app.me_err.is_none() && app.status.contains("No answer."));
        let Msg::Account(Ok((mut me, friends))) = account(1) else { unreachable!() };
        me.robux = None;
        me.player.face.clear();
        app.take_in(Msg::Account(Ok((me, friends))));
        let me = app.me.as_ref().unwrap();
        assert_eq!((me.robux, me.player.face.as_str()), (Some(5), "https://a"));

        app.me = None;
        app.take_in(Msg::Account(Err("No answer.".into())));
        assert_eq!(app.me_err.as_deref(), Some("No answer."));
    }

    #[cfg(not(feature = "demo"))]
    #[test]
    fn the_account_is_kept_for_the_next_start() {
        let mut app = DxmApp::for_tests();
        app.take_in(account(1));
        let used = app.saved_accounts[0].used;
        app.take_in(account(1));
        assert_eq!((app.saved_accounts.len(), app.saved_accounts[0].used), (1, used));
    }
}
