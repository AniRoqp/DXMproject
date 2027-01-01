// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Finding games, the page of one, its votes and favourites.

use std::time::Instant;

use super::lists::FreshFav;
use super::questions::Ask;
use super::{DxmApp, DEMO};
use crate::api;
use crate::types::*;

/// Whether Roblox told anything about the game.
fn says_something(facts: &GameFacts) -> bool {
    facts.visits > 0 || facts.dates.created.is_some() || !facts.gallery.pictures.is_empty()
}

impl DxmApp {
    /// Looks for what is in the search field: a link or a number leads to the game itself.
    pub(super) fn start_search(&mut self) {
        let text = self.search.trim().to_owned();
        if text.is_empty() {
            return;
        }
        self.searched = text.clone();
        self.results = None;
        if api::parse_game_link(&text).is_some() {
            let cookie = self.cookie.clone();
            self.ask(Ask::Search, move || api::follow_link(&text, cookie.as_deref()), Msg::LinkInSearch);
        } else {
            self.sid = api::new_session_id();
            let (words, sid) = (text.clone(), self.sid.clone());
            self.ask(Ask::Search, move || api::search_games(&words, &sid), move |games| Msg::Found { words: text, games });
        }
        self.go(Page::Search);
    }

    pub(super) fn take_in_search(&mut self, words: &str, games: Outcome<Vec<Game>>) {
        if words != self.searched {
            return;
        }
        if let Ok(games) = &games {
            self.request_thumbs(games.iter().map(|game| game.universe).collect::<Vec<_>>());
        }
        self.results = Some(games);
    }

    /// The game behind a link from the search field. Whoever has gone elsewhere stays there.
    pub(super) fn take_in_lookup(&mut self, found: Outcome<LinkedGame>) {
        if self.page != Page::Search {
            return;
        }
        match found {
            Ok(found) => {
                // A search without results is nothing to come back to.
                self.page = self.earlier.pop().unwrap_or(Page::Home);
                self.open_link(found);
            }
            Err(e) => self.results = Some(Err(e)),
        }
    }

    /// Opens the game of a link, with the private server if it leads to one.
    pub(super) fn open_link(&mut self, found: LinkedGame) {
        let server = found.private_server.map(|code| (found.game.universe, found.place, code));
        self.open_game(found.game);
        if server.is_some() {
            self.active_private_server = server;
        }
    }

    pub(super) fn open_game(&mut self, game: Game) {
        self.begin_game(game.universe);
        self.load_facts(game.universe);
        self.go(Page::Game(game));
    }

    /// Whoever comes back to a game finds it as it was, or at least has it loaded again.
    pub(super) fn load_missing_facts(&mut self, game: &Game) {
        let id = game.universe;
        if self.shown_game != id {
            self.begin_game(id);
        }
        if self.game_facts.is_none() && !self.asked.running(Ask::Facts(id), Instant::now()) {
            self.load_facts(id);
        }
    }

    fn begin_game(&mut self, id: u64) {
        if self.active_private_server.as_ref().is_some_and(|(universe, ..)| *universe != id) {
            self.active_private_server = None;
        }
        if self.shown_game != id {
            self.shown_game = id;
            self.game_facts = None;
            self.game_passes = None;
            self.game_servers = None;
        }
        self.game_tab = GameTab::About;
        self.game_media_idx = 0;
        if self.joining_nearest.is_none() {
            self.stop_server_search();
        }
    }

    fn load_facts(&mut self, id: u64) {
        self.request_thumbs([id]);
        self.ask_quietly(move || Some(Msg::Details(api::games_by_universe(&[id]).into_iter().next())));
        let cookie = self.cookie.clone();
        self.ask(
            Ask::Facts(id),
            move || Ok(api::game_facts(id, cookie.as_deref())),
            |facts| facts.map_or(Msg::Details(None), |facts| Msg::Facts(Box::new(facts))),
        );
    }

    pub(super) fn take_in_details(&mut self, newer: Game) {
        if let Page::Game(game) = &mut self.page {
            if game.universe == newer.universe {
                let other_name = game.name != newer.name;
                *game = newer;
                if other_name {
                    self.sync_discord_presence();
                }
            }
        }
    }

    pub(super) fn take_in_facts(&mut self, mut facts: GameFacts) {
        let id = facts.universe;
        self.previews.learn(id, facts.gallery.clip);
        if id != self.shown_game {
            return;
        }
        // When nothing was reached, what was known is still the best there is.
        if self.game_facts.as_ref().is_some_and(says_something) && !says_something(&facts) {
            return;
        }
        if let Some(fav) = self.fresh_favs.get(&id) {
            facts.mine.favorite = Some(fav.on);
        }
        self.game_facts = Some(facts);
    }

    pub(super) fn select_game_tab(&mut self, tab: GameTab) {
        self.game_tab = tab;
        let Page::Game(game) = &self.page else { return };
        let (id, place) = (game.universe, game.place);
        match tab {
            GameTab::Store if self.game_passes.is_none() => {
                let cookie = self.cookie.clone();
                self.ask(
                    Ask::Passes(id),
                    move || api::passes_of(id, cookie.as_deref()),
                    move |passes| Msg::Passes { universe: id, passes },
                );
            }
            GameTab::Servers if self.game_servers.is_none() => self.load_servers(id, place, Piece::First),
            _ => {}
        }
    }

    pub(super) fn step_media(&mut self, by: i32) {
        let pictures = self.game_facts.as_ref().map_or(0, |facts| facts.gallery.pictures.len());
        if pictures > 1 {
            let at = (self.game_media_idx % pictures) as i64 + i64::from(by);
            self.game_media_idx = at.rem_euclid(pictures as i64) as usize;
        }
    }

    // Votes

    /// Shows the vote at once and tells Roblox. One at a time per game.
    pub(super) fn vote(&mut self, id: u64, vote: Option<Vote>) {
        let Some(facts) = self.game_facts.as_ref().filter(|facts| facts.universe == id) else { return };
        let (before, cookie) = (facts.mine.vote, self.cookie.clone().unwrap_or_default());
        if before == vote || self.asked.running(Ask::Vote(id), Instant::now()) {
            return;
        }
        self.votes_before.insert(id, before);
        self.show_vote(id, vote);
        self.ask(
            Ask::Vote(id),
            move || api::send_vote(id, vote, &cookie),
            move |done| Msg::Voted { universe: id, vote, done },
        );
    }

    fn show_vote(&mut self, id: u64, vote: Option<Vote>) {
        let Some(facts) = self.game_facts.as_mut().filter(|facts| facts.universe == id) else { return };
        let before = std::mem::replace(&mut facts.mine.vote, vote);
        if let Page::Game(game) = &mut self.page {
            if game.universe == id {
                game.votes.change(before, vote);
            }
        }
    }

    pub(super) fn take_in_vote(&mut self, id: u64, vote: Option<Vote>, done: Outcome<()>) {
        let before = self.votes_before.remove(&id);
        match done {
            Ok(()) => self.say(match vote {
                Some(Vote::Up) => "You gave it a thumbs up.",
                Some(Vote::Down) => "You gave it a thumbs down.",
                None => "Your vote is taken back.",
            }),
            Err(e) => {
                self.show_vote(id, before.flatten());
                self.say(format!("Your vote was not counted: {e}"));
            }
        }
    }

    // Favourites

    /// What the star shows: Roblox's word if there is one, else the list of this PC.
    fn is_fav(&self, game: &Game) -> bool {
        let facts = self.game_facts.as_ref().filter(|facts| facts.universe == game.universe);
        facts.and_then(|facts| facts.mine.favorite).unwrap_or_else(|| self.fav_ids.contains(&game.place))
    }

    pub(super) fn toggle_fav(&mut self, game: &Game) {
        self.set_fav(game, !self.is_fav(game));
    }

    /// For the link window, which never takes anything out.
    pub(super) fn add_fav(&mut self, game: &Game) {
        if self.is_fav(game) {
            self.say(format!("{} is in your favorites already.", game.name));
        } else {
            self.set_fav(game, true);
        }
    }

    fn set_fav(&mut self, game: &Game, on: bool) {
        self.show_fav(game, on);
        self.say(format!("{} {}", game.name, if on { "is a favorite now." } else { "is no longer a favorite." }));
        self.fresh_favs.insert(game.universe, FreshFav { game: game.clone(), on, at: Instant::now() });
        self.tell_fav(game.universe, on);
    }

    fn show_fav(&mut self, game: &Game, on: bool) {
        self.keep_fav(game, on);
        if let Some(facts) = self.game_facts.as_mut().filter(|facts| facts.universe == game.universe) {
            if facts.mine.favorite.replace(on) != Some(on) {
                facts.favorites = facts.favorites.saturating_add_signed(if on { 1 } else { -1 });
            }
        }
    }

    /// While one wish is on its way the next one waits, or they might arrive in the wrong order.
    fn tell_fav(&mut self, id: u64, on: bool) {
        if DEMO {
            return;
        }
        let cookie = self.cookie.clone().unwrap_or_default();
        self.ask(
            Ask::Favourite(id),
            move || api::send_favourite(id, on, &cookie),
            move |done| Msg::Starred { universe: id, on, done },
        );
    }

    pub(super) fn take_in_fav(&mut self, id: u64, on: bool, done: Outcome<()>) {
        let wish = self.fresh_favs.get(&id).cloned();
        match (wish, done) {
            // The user has changed their mind meanwhile.
            (Some(wish), _) if wish.on != on => self.tell_fav(id, wish.on),
            (wish, Err(e)) => {
                self.fresh_favs.remove(&id);
                if let Some(wish) = wish {
                    self.show_fav(&wish.game, !on);
                }
                self.say(format!("Your favorites were not changed: {e}"));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
pub(super) fn facts(id: u64) -> GameFacts {
    GameFacts {
        universe: id,
        dates: Dates { created: Some("1/2/2020".into()), updated: Some("1/2/2020".into()) },
        visits: 5,
        favorites: 10,
        server_size: 8,
        mine: Opinion { may_vote: true, ..Opinion::default() },
        ..GameFacts::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::game;

    fn open(id: u64) -> DxmApp {
        let mut app = DxmApp::for_tests();
        app.open_game(Game { votes: Votes { up: 3, down: 0 }, ..game(id) });
        app.take_in(Msg::Facts(Box::new(facts(id))));
        app
    }

    fn votes(app: &DxmApp) -> (Option<Vote>, u64, u64) {
        let Page::Game(game) = &app.page else { panic!("another page") };
        (app.game_facts.as_ref().unwrap().mine.vote, game.votes.up, game.votes.down)
    }

    #[test]
    fn a_refused_vote_is_taken_back() {
        let mut app = open(1);
        app.vote(1, Some(Vote::Up));
        assert_eq!(votes(&app), (Some(Vote::Up), 4, 0));
        app.vote(1, Some(Vote::Down));
        assert_eq!(votes(&app), (Some(Vote::Up), 4, 0), "one at a time");
        let done = Err("Play it first.".into());
        app.take_in(Msg::Voted { universe: 1, vote: Some(Vote::Up), done });
        assert_eq!(votes(&app), (None, 3, 0));
        // Votes never go below nothing.
        app.game_facts.as_mut().unwrap().mine.vote = Some(Vote::Down);
        app.vote(1, None);
        assert_eq!(votes(&app), (None, 3, 0));
    }

    #[test]
    fn the_star_goes_by_what_it_shows() {
        let mut app = open(1);
        app.game_facts.as_mut().unwrap().mine.favorite = Some(true);
        app.toggle_fav(&game(1));
        let facts = app.game_facts.as_ref().unwrap();
        assert_eq!((facts.mine.favorite, facts.favorites), (Some(false), 9));
        assert!(app.fav_ids.is_empty());
    }

    #[cfg(not(feature = "demo"))]
    fn starred(on: bool, done: Outcome<()>) -> Msg {
        Msg::Starred { universe: 1, on, done }
    }

    #[cfg(not(feature = "demo"))]
    #[test]
    fn a_refused_favourite_goes_back() {
        let mut app = open(1);
        app.toggle_fav(&game(1));
        assert_eq!((app.fav_ids.as_slice(), app.favs.len()), (&[10][..], 1));
        app.take_in(starred(true, Err("No answer.".into())));
        assert!(app.fav_ids.is_empty() && app.favs.is_empty() && !app.is_fav(&game(1)));
        assert_eq!(app.game_facts.as_ref().unwrap().favorites, 10);
    }

    #[cfg(not(feature = "demo"))]
    #[test]
    fn two_fast_clicks_on_the_star_end_as_the_second_one() {
        let mut app = open(1);
        assert_eq!(app.questions(|app| app.tell_fav(1, true)), 1);
        app.fresh_favs.insert(1, FreshFav { game: game(1), on: false, at: Instant::now() });
        assert_eq!(app.questions(|app| app.take_in(starred(true, Ok(())))), 1, "the second wish follows");
        assert_eq!(app.questions(|app| app.take_in(starred(false, Ok(())))), 0);
    }

    fn servers() -> Msg {
        let server = Server { job: "a".into(), seats: Seats { taken: 1, all: 8 }, ping: None, fps: None };
        let servers = Batch { items: vec![server], next: Some("more".into()) };
        Msg::Servers { universe: 1, piece: Piece::First, servers: Ok(servers) }
    }

    #[test]
    fn new_facts_keep_passes_and_servers() {
        let mut app = open(1);
        app.take_in(servers());
        app.take_in(Msg::Passes { universe: 1, passes: Ok(Vec::new()) });
        app.take_in(Msg::Facts(Box::new(GameFacts { visits: 6, ..facts(1) })));
        let servers = app.game_servers.as_ref().unwrap();
        assert_eq!((servers.items.len(), servers.next.as_deref()), (1, Some("more")));
        assert!(app.game_passes.is_some() && app.game_facts.as_ref().unwrap().visits == 6);
        // Facts of nothing don't take the place of real ones.
        let nothing = GameFacts { visits: 0, dates: Dates::default(), ..facts(1) };
        app.take_in(Msg::Facts(Box::new(nothing)));
        assert_eq!(app.game_facts.as_ref().unwrap().visits, 6);
    }

    #[test]
    fn servers_may_come_before_the_facts() {
        let mut app = DxmApp::for_tests();
        app.open_game(game(1));
        app.take_in(servers());
        assert!(app.game_facts.is_none());
        app.take_in(Msg::Facts(Box::new(facts(1))));
        assert!(app.game_facts.is_some());
        assert_eq!(app.game_servers.as_ref().map(|servers| servers.items.len()), Some(1));
    }

    #[test]
    fn answers_about_another_game_change_nothing() {
        let mut app = open(1);
        app.take_in(Msg::Details(Some(Game { name: "Other".into(), ..game(2) })));
        app.take_in(Msg::Facts(Box::new(GameFacts { visits: 99, ..facts(2) })));
        assert!(matches!(&app.page, Page::Game(g) if g.name == "Game 1"));
        assert_eq!(app.game_facts.as_ref().unwrap().visits, 5);
        app.take_in(Msg::Details(Some(Game { name: "Newer".into(), ..game(1) })));
        assert!(matches!(&app.page, Page::Game(g) if g.name == "Newer"));
    }

    #[test]
    fn a_game_is_loaded_again_for_whoever_comes_back_to_it() {
        let mut app = open(1);
        app.take_in(servers());
        app.take_in(Msg::Passes { universe: 1, passes: Ok(Vec::new()) });
        app.open_game(game(2));
        assert_eq!(app.shown_game, 2);
        app.go(app.back.clone());
        assert!(app.shown_game == 1 && app.game_facts.is_none());
        assert!(app.game_servers.is_none() && app.game_passes.is_none(), "those are loaded again, too");
        assert!(app.asked.running(Ask::Facts(1), Instant::now()));
    }

    #[test]
    fn pictures_go_round() {
        let mut app = open(1);
        app.step_media(1);
        assert_eq!(app.game_media_idx, 0, "there are none");
        app.game_facts.as_mut().unwrap().gallery.pictures = vec!["a".into(), "b".into(), "c".into()];
        app.step_media(-1);
        assert_eq!(app.game_media_idx, 2);
        app.step_media(1);
        assert_eq!(app.game_media_idx, 0);
    }

    #[test]
    fn only_the_last_search_counts() {
        let mut app = DxmApp::for_tests();
        app.search = "  ".into();
        app.start_search();
        assert_eq!(app.page, Page::Home);
        app.search = " obby ".into();
        app.start_search();
        assert!(app.page == Page::Search && app.searched == "obby" && app.searching);
        let found = |words: &str| Msg::Found { words: words.into(), games: Ok(vec![game(1)]) };
        app.take_in(found("tycoon"));
        assert!(app.results.is_none());
        app.take_in(found("obby"));
        assert!(app.results.is_some());
    }

    #[test]
    fn a_link_in_the_search_field_opens_the_game() {
        let link = || LinkedGame { game: game(1), place: 11, private_server: Some("abc".into()) };
        let mut app = DxmApp::for_tests();
        app.search = "10".into();
        app.start_search();
        app.take_in(Msg::LinkInSearch(Ok(link())));
        assert!(matches!(&app.page, Page::Game(g) if g.universe == 1));
        assert_eq!(app.back, Page::Home, "the empty search is skipped");
        assert_eq!(app.active_private_server, Some((1, 11, "abc".into())));
        app.open_game(game(2));
        assert!(app.active_private_server.is_none());

        app.start_search();
        app.go(Page::Settings);
        app.take_in(Msg::LinkInSearch(Ok(link())));
        assert_eq!(app.page, Page::Settings, "the user has gone elsewhere");
    }
}
