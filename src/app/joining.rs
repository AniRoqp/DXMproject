// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The servers of a game, which of them is the nearest, and joining one.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use super::presence::unix_now;
use super::questions::Ask;
use super::workers::Courier;
use super::{DxmApp, DEMO};
use crate::api;
use crate::roblox_process::{self as roblox, Seat};
use crate::servers::{self, Atlas, Near, Pings, ServerConfig, Whereabouts, SITES};
use crate::types::*;

/// A game that hasn't shown up after this long won't.
pub(super) const LAUNCH_LASTS: Duration = Duration::from_secs(20);

/// A game on its way, from the click until it is seen running.
pub(super) struct Launch {
    pub place: u64,
    pub game: Option<Game>,
    /// When it really began. Looking for the nearest server comes before that.
    pub since: Instant,
    /// The time of the click, in Unix seconds.
    pub clicked: u64,
}

/// The listed servers worth asking about: unknown ones, those with the best connections first.
fn to_ask(list: &[Server], known: &HashMap<String, Whereabouts>, most: u32) -> Vec<String> {
    let mut unknown: Vec<&Server> = list.iter().filter(|server| !known.contains_key(&server.job)).collect();
    unknown.sort_by_key(|server| server.ping.unwrap_or(u64::MAX));
    unknown.into_iter().take(most as usize).map(|server| server.job.clone()).collect()
}

impl DxmApp {
    // The list

    pub(super) fn load_servers(&mut self, id: u64, place: u64, piece: Piece) {
        let more = piece == Piece::Next;
        let after = self.game_servers.as_ref().filter(|_| more).and_then(|servers| servers.next.clone());
        if more && (after.is_none() || self.asked.running(Ask::Servers(id), Instant::now())) {
            return;
        }
        let (cookie, hide_full) = (self.cookie.clone(), self.settings.servers.hide_full);
        self.ask(
            Ask::Servers(id),
            move || api::servers_of(place, after.as_deref(), cookie.as_deref(), hide_full),
            move |servers| Msg::Servers { universe: id, piece, servers },
        );
        self.measure_pings(false);
    }

    pub(super) fn take_in_servers(&mut self, piece: Piece, servers: Batch<Server>) {
        match &mut self.game_servers {
            Some(known) if piece == Piece::Next => known.join(servers, |server| server.job.clone()),
            all => *all = Some(servers),
        }
        if self.settings.servers.auto_locate {
            if let Page::Game(game) = &self.page {
                self.locate_servers(game.place);
            }
        }
    }

    // Where servers are

    /// Times the way to every data centre: once per run, and again when the user wants it.
    pub(super) fn measure_pings(&mut self, again: bool) {
        if again || self.atlas.pings.is_empty() {
            self.ask_and_hear(
                Ask::Pings,
                |courier| Ok(drop(measure(courier))),
                |_| Msg::PingsDone,
            );
        }
    }

    pub(super) fn take_in_ping(&mut self, site: usize, ping: Option<servers::Ping>) {
        self.atlas.pings.resize(SITES.len(), None);
        if let Some(known) = self.atlas.pings.get_mut(site) {
            *known = ping;
        }
    }

    /// Asks where the listed servers stand. Looking for the nearest one does that as well, and
    /// must not be stopped by it.
    pub(super) fn locate_servers(&mut self, place: u64) {
        let (Some(cookie), None) = (self.cookie.clone(), self.joining_nearest) else { return };
        let Some(servers) = &self.game_servers else { return };
        let jobs = to_ask(&servers.items, &self.atlas.places, self.settings.servers.scan);
        if jobs.is_empty() {
            return;
        }
        if DEMO {
            self.make_up_places(jobs);
            return;
        }
        let number = self.next_server_search();
        self.atlas.asking = jobs.iter().cloned().collect();
        self.atlas.note = None;
        let newest = self.server_search.clone();
        self.workers.question(
            Ask::Places,
            move |courier| {
                Ok(servers::locate_each(place, &jobs, &cookie, |job, site| {
                    courier.tell(Msg::Located { job: job.to_owned(), at: site });
                    newest.load(Ordering::Relaxed) == number
                }))
            },
            move |note| Msg::LocatingDone { search: number, note: note.unwrap_or_else(Some) },
        );
    }

    pub(super) fn take_in_place(&mut self, job: String, site: Whereabouts) {
        self.atlas.asking.remove(&job);
        self.atlas.places.insert(job, site);
    }

    pub(super) fn locating_done(&mut self, number: u64, note: Option<String>) {
        if number == self.server_search.load(Ordering::Relaxed) {
            self.atlas.asking.clear();
            self.atlas.note = note;
        }
    }

    /// Ends every search for servers. What was found out stays.
    pub(super) fn stop_server_search(&mut self) {
        self.next_server_search();
        self.atlas.asking.clear();
        self.joining_nearest = None;
    }

    fn next_server_search(&mut self) -> u64 {
        self.server_search.fetch_add(1, Ordering::Relaxed) + 1
    }

    // Joining

    pub(super) fn play(&mut self, game: Game) {
        let place = game.place;
        if self.settings.servers.play_nearest {
            self.join_nearest(place, Some(game));
        } else {
            self.join(place, Some(game), Seat::Any);
        }
    }

    /// Starts a game unless one is on its way: a double click would start Roblox twice.
    pub(super) fn join(&mut self, place: u64, game: Option<Game>, seat: Seat) {
        if self.expect_game(place, game) {
            self.stop_server_search();
            self.say(match seat {
                Seat::Any => "Asking Roblox for a ticket...",
                Seat::Server(_) => "Joining that server...",
                Seat::Private(_) => "Joining the private server...",
                Seat::Telling(_) => "Opening the shop on Roblox...",
            });
            self.launch(place, seat);
        }
    }

    /// Remembers what is about to start, for the lists and for Discord.
    fn expect_game(&mut self, place: u64, game: Option<Game>) -> bool {
        if self.asked.running(Ask::Launch, Instant::now()) {
            self.say("One moment, a game is starting already.");
            return false;
        }
        let game = game.or_else(|| self.known_game(place)).or_else(|| self.game_of_private_server(place));
        self.launch = Some(Launch { place, game, since: Instant::now(), clicked: unix_now() });
        true
    }

    /// A private server need not be at the place its game starts in.
    fn game_of_private_server(&self, place: u64) -> Option<Game> {
        match (&self.active_private_server, &self.page) {
            (Some((id, at, _)), Page::Game(game)) if *at == place && game.universe == *id => Some(game.clone()),
            _ => None,
        }
    }

    fn launch(&mut self, place: u64, seat: Seat) {
        let Some(cookie) = self.cookie.clone() else { return };
        self.watcher.expect_player();
        let game = self.launch.as_mut().and_then(|launch| {
            launch.since = Instant::now();
            launch.game.clone()
        });
        let played = !matches!(seat, Seat::Telling(_));
        self.ask(Ask::Launch, move || roblox::start_game(place, seat, &cookie), Msg::Launched);
        if played {
            self.count_as_played(place, game);
        }
        self.sync_discord_presence();
    }

    pub(super) fn launch_done(&mut self, answer: Outcome<String>) {
        if answer.is_err() {
            self.launch = None;
            self.sync_discord_presence();
        }
        self.say(answer.unwrap_or_else(|e| e));
    }

    /// Forgets a launch that led to nothing, and says when to look again.
    pub(super) fn expire_launch(&mut self, now: Instant) -> Option<Instant> {
        // Looking for the nearest server may take longer, and the game hasn't even been started.
        let launch = self.launch.as_ref().filter(|_| self.joining_nearest.is_none())?;
        let end = launch.since + LAUNCH_LASTS;
        if end > now {
            return Some(end);
        }
        self.launch = None;
        self.sync_discord_presence();
        None
    }

    /// Looks for the nearest open server and joins it.
    pub(super) fn join_nearest(&mut self, place: u64, game: Option<Game>) {
        let Some(cookie) = self.cookie.clone().filter(|_| self.joining_nearest != Some(place)) else { return };
        if !self.expect_game(place, game) {
            return;
        }
        self.stop_server_search();
        let number = self.next_server_search();
        self.joining_nearest = Some(place);
        self.say("Looking for the nearest server...");

        let (now, config) = (Instant::now(), self.settings.servers.clone());
        // Half a measurement could name the wrong city.
        let measuring = self.asked.running(Ask::Pings, now);
        let pings = if measuring { Pings::new() } else { self.atlas.pings.clone() };
        let first = pings.is_empty() && !measuring;
        if first {
            self.asked.begin(Ask::Pings, now);
            self.show_marks();
        }
        let atlas = Atlas { pings, places: self.atlas.places.clone(), ..Atlas::default() };
        let newest = self.server_search.clone();
        self.workers.question(
            Ask::Places,
            move |courier| {
                let wanted = || newest.load(Ordering::Relaxed) == number;
                find_nearest(place, &cookie, &config, atlas, courier, first, &wanted)
            },
            move |found| Msg::Nearest { search: number, place, found },
        );
    }

    pub(super) fn nearest_found(&mut self, number: u64, place: u64, found: Outcome<Near>) {
        if number != self.server_search.load(Ordering::Relaxed) || self.joining_nearest != Some(place) {
            return;
        }
        self.joining_nearest = None;
        match found {
            Ok(Near { job, site, ms }) => {
                let city = SITES.get(site).map_or("another city", |site| site.city);
                self.say(format!("Joining a server in {city}, about {ms:.0} ms away."));
                self.launch(place, Seat::Server(job));
            }
            Err(e) => {
                self.say(format!("{e} Roblox picks a server instead."));
                self.launch(place, Seat::Any);
            }
        }
    }

    pub(super) fn stop_searching(&mut self) {
        if self.joining_nearest.is_some() {
            self.launch = None;
        }
        self.stop_server_search();
        self.say("The search was stopped.");
    }
}

fn measure(courier: &Courier) -> Pings {
    servers::measure_all(|site, ping| courier.tell(Msg::Ping { site, ping }))
}

/// The best open server in the nearest data centre, or the nearest one known. `first` when nothing
/// was measured so far.
fn find_nearest(
    place: u64,
    cookie: &str,
    config: &ServerConfig,
    mut atlas: Atlas,
    courier: &Courier,
    first: bool,
    wanted: &dyn Fn() -> bool,
) -> Outcome<Near> {
    if atlas.pings.is_empty() {
        atlas.pings = measure(courier);
        if first {
            courier.tell(Msg::PingsDone);
        }
    }
    let (nearest, _) = *atlas.nearest().first().ok_or("No data centre answered.")?;
    let list = api::servers_of(place, None, Some(cookie), true)
        .map_err(|e| format!("The servers could not be listed: {e}"))?;
    let best = |atlas: &Atlas| -> Option<Near> {
        let server = atlas.best(&list.items, config)?;
        let site = atlas.site(&server.job)?;
        Some(Near { job: server.job.clone(), site, ms: atlas.ping_to(site)?.typical })
    };
    let good_enough = |atlas: &Atlas| best(atlas).is_some_and(|best| best.site == nearest);
    let mut why = None;
    if !good_enough(&atlas) && wanted() {
        let jobs = to_ask(&list.items, &atlas.places, config.scan);
        why = servers::locate_each(place, &jobs, cookie, |job, site| {
            courier.tell(Msg::Located { job: job.to_owned(), at: site.clone() });
            atlas.places.insert(job.to_owned(), site);
            wanted() && !good_enough(&atlas)
        });
    }
    best(&atlas).ok_or_else(|| why.unwrap_or_else(|| "No open server was found nearby.".to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{game, games::facts};

    fn server(id: &str, ping: Option<u64>) -> Server {
        Server { job: id.into(), seats: Seats { taken: 1, all: 8 }, ping, fps: None }
    }

    fn servers_tab() -> DxmApp {
        let mut app = DxmApp::for_tests();
        app.settings.servers.auto_locate = false;
        app.open_game(game(1));
        app.take_in(Msg::Facts(Box::new(facts(1))));
        app
    }

    fn answer(universe: u64, piece: Piece, jobs: &[&str], next: Option<&str>) -> Msg {
        let items = jobs.iter().map(|job| server(job, None)).collect();
        Msg::Servers { universe, piece, servers: Ok(Batch { items, next: next.map(str::to_owned) }) }
    }

    fn listed(app: &DxmApp) -> Vec<&str> {
        app.game_servers.iter().flat_map(|servers| &servers.items).map(|server| server.job.as_str()).collect()
    }

    #[test]
    fn the_best_connections_are_asked_about_first() {
        let list = [server("a", None), server("b", Some(90)), server("c", Some(20)), server("d", Some(50))];
        let known = HashMap::from([("d".to_owned(), Whereabouts::Full)]);
        assert_eq!(to_ask(&list, &known, 10), ["c", "b", "a"]);
        assert_eq!(to_ask(&list, &known, 1), ["c"]);
    }

    #[test]
    fn pages_of_servers_are_joined_without_repeating_any() {
        let mut app = servers_tab();
        assert_eq!(app.questions(|app| app.load_servers(1, 10, Piece::Next)), 0, "there is no next page yet");
        app.load_servers(1, 10, Piece::First);
        assert!(app.game_servers_loading);
        app.take_in(answer(1, Piece::First, &["a", "b"], Some("2")));
        assert!(!app.game_servers_loading);
        app.load_servers(1, 10, Piece::Next);
        assert_eq!(app.questions(|app| app.load_servers(1, 10, Piece::Next)), 0, "one page at a time");
        app.take_in(answer(1, Piece::Next, &["b", "c"], None));
        assert_eq!(listed(&app), ["a", "b", "c"]);
    }

    #[test]
    fn a_failed_refresh_keeps_the_servers() {
        let mut app = servers_tab();
        app.take_in(answer(1, Piece::First, &["a"], None));
        let servers = Err("Too many requests.".into());
        app.take_in(Msg::Servers { universe: 1, piece: Piece::First, servers });
        assert_eq!(listed(&app), ["a"]);
        assert_eq!(app.game_servers_err.as_deref(), Some("Too many requests."));
    }

    #[test]
    fn another_game_does_not_end_the_mark_of_this_one() {
        let mut app = servers_tab();
        app.load_servers(1, 10, Piece::First);
        app.take_in(answer(2, Piece::First, &["x"], None));
        assert!(app.game_servers_loading && listed(&app).is_empty());
    }

    #[cfg(not(feature = "demo"))]
    #[test]
    fn a_double_click_starts_one_game() {
        let mut app = DxmApp::for_tests();
        app.do_action(Action::Play(game(1)));
        assert!(app.asked.running(Ask::Launch, Instant::now()) && app.launch.is_some());
        assert_eq!(app.questions(|app| app.do_action(Action::Play(game(1)))), 0);
        app.take_in(Msg::Launched(Err("No ticket.".into())));
        assert!(app.launch.is_none() && app.status == "No ticket.");
        assert!(app.questions(|app| app.do_action(Action::Play(game(1)))) > 0);
    }

    #[cfg(not(feature = "demo"))]
    #[test]
    fn a_game_that_never_shows_up_is_forgotten() {
        let mut app = DxmApp::for_tests();
        app.do_action(Action::Play(game(1)));
        let now = Instant::now();
        assert!(app.expire_launch(now + Duration::from_secs(18)).is_some() && app.launch.is_some());
        assert!(app.expire_launch(now + Duration::from_secs(21)).is_none() && app.launch.is_none());
    }

    #[cfg(not(feature = "demo"))]
    #[test]
    fn only_the_newest_search_joins() {
        let mut app = DxmApp::for_tests();
        app.join_nearest(10, None);
        let number = app.server_search.load(Ordering::Relaxed);
        assert!(app.joining_nearest == Some(10) && app.atlas.measuring);
        app.nearest_found(number - 1, 10, Ok(Near { job: "old".into(), site: 0, ms: 9.0 }));
        assert_eq!(app.joining_nearest, Some(10));
        // Asking where others are must not stop it.
        app.locate_servers(10);
        assert_eq!(app.server_search.load(Ordering::Relaxed), number);
        app.nearest_found(number, 10, Ok(Near { job: "job".into(), site: 5, ms: 23.4 }));
        assert_eq!(app.status, "Joining a server in Frankfurt, about 23 ms away.");
        assert!(app.joining_nearest.is_none() && app.asked.running(Ask::Launch, Instant::now()));
    }

    #[cfg(not(feature = "demo"))]
    #[test]
    fn a_stopped_search_joins_nothing() {
        let mut app = DxmApp::for_tests();
        app.join_nearest(10, None);
        let number = app.server_search.load(Ordering::Relaxed);
        app.stop_searching();
        app.nearest_found(number, 10, Ok(Near { job: "job".into(), site: 5, ms: 23.4 }));
        assert!(app.launch.is_none() && !app.asked.running(Ask::Launch, Instant::now()));
        assert!(app.just_launched.is_empty(), "nothing was played");
    }

    #[test]
    fn places_are_kept_but_only_the_newest_search_has_the_last_word() {
        let mut app = servers_tab();
        app.atlas.asking = ["a".to_owned(), "b".to_owned()].into();
        app.take_in_place("a".into(), Whereabouts::Site(0));
        let number = app.server_search.load(Ordering::Relaxed);
        app.locating_done(number + 5, Some("late".into()));
        assert!(app.atlas.asking.len() == 1 && app.atlas.note.is_none() && app.atlas.places.len() == 1);
        app.locating_done(number, None);
        assert!(app.atlas.asking.is_empty());
    }
}
