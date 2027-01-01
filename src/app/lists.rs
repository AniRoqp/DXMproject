// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Recently played and favourites. Both are kept on this PC and at Roblox, and Roblox needs a while
//! to hear of what was done here, so its lists are joined with what just happened.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::{keep, DxmApp};
use crate::api;
use crate::types::*;

/// How many games either list holds.
const MOST: usize = 24;
/// Roblox can take this long to list a game that was started, or to take note of a favourite.
const STARTED_LASTS: Duration = Duration::from_secs(10 * 60);
const FAV_LASTS: Duration = Duration::from_secs(15);
const MOST_STARTED: usize = 8;

/// A favourite that was changed here a moment ago.
#[derive(Clone)]
pub(super) struct FreshFav {
    pub game: Game,
    pub on: bool,
    pub at: Instant,
}

fn same_game(a: &Game, b: &Game) -> bool {
    a.universe == b.universe || (a.place != 0 && a.place == b.place)
}

fn put_first<T: PartialEq>(list: &mut Vec<T>, item: T, most: usize) {
    list.retain(|other| *other != item);
    list.insert(0, item);
    list.truncate(most);
}

fn put_game(list: &mut Vec<Game>, at: usize, game: Game) {
    list.retain(|other| !same_game(other, &game));
    list.insert(at.min(list.len()), game);
    list.truncate(MOST);
}

/// Roblox's list of games played, or else the one made from what this PC remembers, with the games
/// in front that were started here and are missing in it. `started` has the newest first. `None`:
/// nobody knew anything, so what is shown stays.
fn join_recent(lists: BothSides, shown: &[Game], started: &[(u64, Instant)]) -> Option<Vec<Game>> {
    let BothSides { roblox, here } = lists;
    // Right after a start an empty list only means that Roblox hasn't noticed.
    let roblox = roblox.filter(|list| !list.is_empty() || started.is_empty());
    let known: Vec<&Game> = shown.iter().chain(here.iter().flatten()).collect();
    let missing = |list: &[Game]| -> Vec<Game> {
        let games = started.iter().filter_map(|(place, _)| known.iter().find(|game| game.place == *place));
        games.filter(|game| !list.iter().any(|other| same_game(other, game))).map(|game| (*game).clone()).collect()
    };
    let list = roblox.or_else(|| here.clone())?;
    let mut joined = missing(&list);
    joined.extend(list);
    Some(distinct(joined))
}

/// The same for favourites. What was switched off here stays off, too.
fn join_favs(lists: BothSides, fresh: &HashMap<u64, FreshFav>) -> Option<Vec<Game>> {
    let list = lists.roblox.or(lists.here)?;
    let mut on: Vec<&FreshFav> = fresh.values().filter(|fav| fav.on).collect();
    on.retain(|fav| !list.iter().any(|game| same_game(game, &fav.game)));
    on.sort_by_key(|fav| Reverse(fav.at));
    let mut joined: Vec<Game> = on.into_iter().map(|fav| fav.game.clone()).collect();
    joined.extend(list.into_iter().filter(|game| fresh.get(&game.universe).is_none_or(|fav| fav.on)));
    Some(distinct(joined))
}

fn distinct(games: Vec<Game>) -> Vec<Game> {
    let mut list: Vec<Game> = Vec::new();
    for game in games {
        if list.len() < MOST && !list.iter().any(|other| other.universe == game.universe) {
            list.push(game);
        }
    }
    list
}

fn places(games: &[Game]) -> Vec<u64> {
    games.iter().map(|game| game.place).filter(|place| *place != 0).collect()
}

impl DxmApp {
    /// Takes in what Roblox and this PC know about both lists.
    pub(super) fn join_lists(&mut self, answer: SavedLists) {
        let now = Instant::now();
        self.just_launched.retain(|(_, at)| now.saturating_duration_since(*at) < STARTED_LASTS);
        self.fresh_favs.retain(|_, fav| now.saturating_duration_since(fav.at) < FAV_LASTS);

        // The places on disk may be more than could be looked up, so only Roblox's own list
        // replaces them.
        let SavedLists { recent, favs } = answer;
        let (theirs, their_favs) = (recent.roblox.is_some(), favs.roblox.is_some());
        if let Some(recent) = join_recent(recent, &self.recent, &self.just_launched) {
            self.recent = recent;
            if theirs && !(self.recent.is_empty() && self.recent_ids.is_empty()) {
                self.recent_ids = places(&self.recent);
                keep::recent(&self.recent_ids);
            }
        }
        if let Some(favs) = join_favs(favs, &self.fresh_favs) {
            self.favs = favs;
            if their_favs {
                self.fav_ids = places(&self.favs);
                keep::favourites(&self.fav_ids);
            }
        }
        self.home_unsaved = true;
        self.request_thumbs_of_lists();
    }

    pub(super) fn request_thumbs_of_lists(&mut self) {
        let ids: Vec<u64> = self.recent.iter().chain(&self.favs).map(|game| game.universe).collect();
        self.request_thumbs(ids);
    }

    /// A game was started from here. If nobody knows which one is at that place, Roblox is asked.
    pub(super) fn count_as_played(&mut self, place: u64, game: Option<Game>) {
        if place == 0 {
            return;
        }
        self.just_launched.retain(|(other, _)| *other != place);
        self.just_launched.insert(0, (place, Instant::now()));
        self.just_launched.truncate(MOST_STARTED);
        put_first(&mut self.recent_ids, place, MOST);
        keep::recent(&self.recent_ids);
        match game {
            Some(game) => self.add_recent(game),
            None => self.ask_quietly(move || {
                api::games_by_places(&[place]).into_iter().next().map(Msg::RecentGame)
            }),
        }
    }

    /// Puts a game in front, but behind those that were started after it.
    pub(super) fn add_recent(&mut self, game: Game) {
        let id = game.universe;
        let started = |place| self.just_launched.iter().position(|(other, _)| *other == place);
        let mine = started(game.place).unwrap_or(0);
        let at = self.recent.iter().take_while(|other| started(other.place).is_some_and(|nth| nth < mine)).count();
        put_game(&mut self.recent, at, game);
        self.home_unsaved = true;
        self.request_thumbs([id]);
    }

    /// Puts a favourite into the lists of this PC, or takes it out.
    pub(super) fn keep_fav(&mut self, game: &Game, on: bool) {
        if on {
            put_first(&mut self.fav_ids, game.place, MOST);
            put_game(&mut self.favs, 0, game.clone());
            self.request_thumbs([game.universe]);
        } else {
            self.fav_ids.retain(|place| *place != game.place);
            self.favs.retain(|other| !same_game(other, game));
        }
        self.fav_ids.retain(|place| *place != 0);
        keep::favourites(&self.fav_ids);
        self.home_unsaved = true;
    }

    /// Which game is at this place, if it is on screen somewhere.
    pub(super) fn known_game(&self, place: u64) -> Option<Game> {
        let open = if let Page::Game(game) = &self.page { Some(game) } else { None };
        let playing = |profile: &'_ Option<Profile>| profile.as_ref().and_then(|p| p.games.playing.clone());
        if place == 0 {
            return None;
        }
        open.into_iter()
            .chain(&self.recent)
            .chain(&self.favs)
            .chain(self.sorts.iter().flatten().flatten().flat_map(|row| &row.games))
            .chain(self.results.iter().flatten().flatten())
            .find(|game| game.place == place)
            .cloned()
            .or_else(|| playing(&self.friend_profile).filter(|game| game.place == place))
            .or_else(|| playing(&self.my_profile).filter(|game| game.place == place))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game for every letter.
    fn games(letters: &str) -> Vec<Game> {
        letters.bytes().map(|c| crate::app::game(u64::from(c))).collect()
    }

    fn both(roblox: Option<&str>, here: Option<&str>) -> BothSides {
        BothSides { roblox: roblox.map(games), here: here.map(games) }
    }

    fn letters(games: Option<Vec<Game>>) -> Option<String> {
        games.map(|list| list.iter().map(|game| game.universe as u8 as char).collect())
    }

    #[test]
    fn games_started_here_come_before_roblox_lists_them() {
        let now = Instant::now();
        for (started, roblox, here, shown, expected) in [
            ("", Some("ABC"), None, "X", Some("ABC")),
            ("D", Some("ABC"), None, "DAB", Some("DABC")),
            ("D", Some("ADB"), None, "DA", Some("ADB")),
            ("", Some("AB"), None, "DA", Some("AB")),
            ("D", Some(""), Some("DA"), "DA", Some("DA")),
            ("D", Some(""), Some("AC"), "DA", Some("DAC")),
            ("", Some(""), None, "A", Some("")),
            ("", None, Some("B"), "A", Some("B")),
            ("", None, None, "A", None),
            // The newest start first; one nobody can describe is left out.
            ("DEZ", Some("AB"), Some("E"), "D", Some("DEAB")),
        ] {
            let started: Vec<(u64, Instant)> = games(started).iter().map(|game| (game.place, now)).collect();
            let list = join_recent(both(roblox, here), &games(shown), &started);
            assert_eq!(letters(list).as_deref(), expected, "{roblox:?} {here:?} {shown}");
        }
    }

    #[test]
    fn changed_favourites_win_over_an_older_list() {
        let fresh = |letter: &str, on| {
            let game = games(letter).remove(0);
            HashMap::from([(game.universe, FreshFav { game, on, at: Instant::now() })])
        };
        let join = |fresh: &HashMap<u64, FreshFav>| letters(join_favs(both(Some("AB"), None), fresh)).unwrap();
        assert_eq!(join(&fresh("F", true)), "FAB");
        assert_eq!(join(&fresh("A", false)), "B");
        assert_eq!(join(&HashMap::new()), "AB");
        assert_eq!(join(&fresh("B", true)), "AB");
        assert!(join_favs(both(None, None), &fresh("B", true)).is_none());
    }

    #[test]
    fn old_news_is_forgotten() {
        let mut app = DxmApp::for_tests();
        let Some(long_ago) = Instant::now().checked_sub(Duration::from_secs(11 * 60)) else { return };
        let game = games("D").remove(0);
        app.recent = games("DA");
        app.just_launched = vec![(game.place, long_ago)];
        app.fresh_favs.insert(65, FreshFav { game: games("A").remove(0), on: false, at: long_ago });
        app.join_lists(SavedLists { recent: both(Some("AB"), None), favs: both(Some("AB"), None) });
        assert_eq!(letters(Some(app.recent.clone())).unwrap(), "AB");
        assert_eq!(letters(Some(app.favs.clone())).unwrap(), "AB");
        assert_eq!((app.recent_ids.as_slice(), app.fav_ids.as_slice()), (&[650, 660][..], &[650, 660][..]));
    }

    #[test]
    fn lists_have_an_end_and_no_game_twice() {
        let many: Vec<Game> = (1..=40).map(crate::app::game).collect();
        let twice: Vec<Game> = many.iter().flat_map(|game| [game.clone(), game.clone()]).collect();
        let list = join_recent(BothSides { roblox: Some(twice), here: None }, &[], &[]).unwrap();
        assert_eq!(list, many[..MOST]);
    }

    #[test]
    fn what_this_pc_remembers_is_not_cut_to_what_could_be_looked_up() {
        let mut app = DxmApp::for_tests();
        app.recent_ids = vec![650, 660, 670];
        app.join_lists(SavedLists { recent: both(None, Some("A")), ..SavedLists::default() });
        assert_eq!((app.recent.len(), app.recent_ids.len()), (1, 3));
    }

    #[test]
    fn playing_puts_a_place_in_front() {
        let mut app = DxmApp::for_tests();
        app.recent_ids = vec![1, 2, 3];
        app.count_as_played(3, None);
        assert_eq!(app.recent_ids, [3, 1, 2]);
        app.recent_ids = (1..=24).collect();
        app.count_as_played(99, None);
        assert_eq!((app.recent_ids.len(), app.recent_ids[0], app.recent_ids[23]), (24, 99, 23));
        let before = app.recent_ids.clone();
        app.count_as_played(0, None);
        assert_eq!(app.recent_ids, before);
        assert_eq!(app.just_launched.iter().map(|(place, _)| *place).collect::<Vec<_>>(), [99, 3]);
    }

    #[test]
    fn slow_answers_do_not_change_the_order_of_what_was_played() {
        let mut app = DxmApp::for_tests();
        for letter in ["A", "B"] {
            app.count_as_played(games(letter)[0].place, None);
        }
        app.add_recent(games("B").remove(0));
        app.add_recent(games("A").remove(0));
        assert_eq!(letters(Some(app.recent.clone())).unwrap(), "BA");
    }

    #[test]
    fn the_open_page_knows_a_game_best() {
        let named = |name: &str| Game { name: name.into(), ..crate::app::game(5) };
        let mut app = DxmApp::for_tests();
        app.sorts = Some(Ok(vec![Sort { title: "Top".into(), games: vec![named("charts")], ..Sort::default() }]));
        assert_eq!(app.known_game(50).unwrap().name, "charts");
        app.favs = vec![named("favourites")];
        assert_eq!(app.known_game(50).unwrap().name, "favourites");
        app.page = Page::Game(named("open"));
        assert_eq!(app.known_game(50).unwrap().name, "open");
        assert!(app.known_game(0).is_none() && app.known_game(51).is_none());
    }
}
