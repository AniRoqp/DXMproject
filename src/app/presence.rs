// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What is being played, and what Discord and the tray icon say about it.

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use super::joining::Launch;
use super::questions::Ask;
use super::DxmApp;
use crate::api;
use crate::discord_rpc::{Button, Card, Picture, Wish};
use crate::tray;
use crate::types::*;

/// A game and its picture, by place.
pub(super) struct Known {
    pub game: Game,
    pub icon: Option<String>,
}

/// A game that runs or is about to, as far as is known.
#[derive(Clone, Default)]
struct Played {
    /// 0: in some game.
    place: u64,
    game: Option<Game>,
    icon: Option<String>,
    /// It was seen running, not only started.
    seen: bool,
    since: u64,
}

pub(super) fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

fn filled(text: &str) -> Option<&str> {
    Some(text.trim()).filter(|text| !text.is_empty())
}

fn plain(first: &str, second: impl Into<String>, since: u64) -> Card {
    Card { lines: [first.to_owned(), second.into()], since, ..Card::default() }
}

fn picture_of(game: &str, icon: Option<String>) -> Option<Picture> {
    icon.map(|source| Picture { source, hover: game.to_owned() })
}

fn about_game(played: &Played) -> Card {
    let name = played.game.as_ref().and_then(|game| filled(&game.name)).unwrap_or("Playing Roblox");
    let creator = played.game.as_ref().and_then(|game| filled(&game.creator.name));
    let second = match (creator, played.seen) {
        (Some(creator), _) => format!("By {creator}"),
        (None, false) => "Launching via DXMproject".to_owned(),
        (None, true) => "In-game via DXMproject".to_owned(),
    };
    let button = (played.place != 0).then(|| Button {
        label: "Open on Roblox".to_owned(),
        url: format!("https://www.roblox.com/games/{}", played.place),
    });
    Card { picture: picture_of(name, played.icon.clone()), button, ..plain(name, second, played.since) }
}

/// What to say while only this program is open.
fn about_page(page: &Page, icon: Option<String>, since: u64) -> Card {
    let word = match page {
        Page::Home => "Home",
        Page::Charts => "Charts",
        Page::Notifications => "Notifications",
        Page::Shop => "Shop",
        Page::Studio => "Studio",
        Page::Robux => "Robux",
        Page::Settings => "Settings",
        Page::Search => "Searching games",
        Page::Avatar => "Customizing Avatar",
        Page::Profile | Page::Friend(_) => "Viewing Profile",
        Page::AddFriend => "Adding Friends",
        Page::Login => "Signing in",
        Page::Game(game) => {
            let text = format!("Viewing {}", game.name);
            return Card { picture: picture_of(&game.name, icon), ..plain("Browsing DXMproject", text, since) };
        }
    };
    plain("Browsing DXMproject", word, since)
}

/// The line in the tray's menu, and what the icon says under the mouse. `me` is the @name; `None`
/// inside means that Roblox hasn't said who that is.
fn tray_texts(playing: Option<&str>, me: Option<Option<&str>>) -> (String, String) {
    const NAME: &str = "DXMproject";
    let account = me.flatten();
    match (playing, account) {
        (Some(game), Some(me)) => (format!("Playing: {game}"), format!("{NAME} (@{me}) — Playing {game}")),
        (Some(game), None) => (format!("Playing: {game}"), format!("{NAME} — Playing {game}")),
        (None, Some(me)) => (format!("Signed in: @{me}"), format!("{NAME} — @{me}")),
        (None, None) if me.is_some() => ("Starting session...".to_owned(), NAME.to_owned()),
        (None, None) => ("Not signed in".to_owned(), NAME.to_owned()),
    }
}

impl DxmApp {
    /// The game that runs, or else the one that was just started from here.
    fn played(&self) -> Option<Played> {
        let (place, seen, since, started) = match (self.playing, &self.launch) {
            (Some((place, since)), _) => (place, true, since, None),
            (None, Some(launch)) => (launch.place, false, launch.clicked, launch.game.clone()),
            (None, None) => return None,
        };
        if place == 0 {
            return Some(Played { seen, since, ..Played::default() });
        }
        let known = self.known_places.get(&place);
        let game = known.map(|known| known.game.clone()).or_else(|| self.known_game(place)).or(started);
        let icon = known
            .and_then(|known| known.icon.clone())
            .or_else(|| self.covers.icon.get(&game.as_ref()?.universe).cloned());
        Some(Played { place, game, icon, seen, since })
    }

    /// Brings Discord and the tray in line with what is going on. Costs little when nothing changed.
    pub fn sync_discord_presence(&mut self) {
        let played = self.played();
        if let Some(played) = played.as_ref().filter(|played| played.game.is_none() || played.icon.is_none()) {
            self.look_up_place(played.place);
        }
        let s = &self.settings;
        self.discord_rpc.wish(match s.discord.on {
            true => Wish::On { app_id: s.discord.app_id.clone(), card: self.card(played.as_ref()) },
            false => Wish::Off,
        });
        self.sync_tray_state();
    }

    fn card(&self, played: Option<&Played>) -> Option<Card> {
        if let Some(played) = played {
            return Some(about_game(played));
        }
        if let Some(since) = self.workshop.since.filter(|_| self.settings.studio.discord && self.workshop.running > 0) {
            return Some(plain("Roblox Studio", "Building", since));
        }
        (self.is_signed_in() && self.settings.discord.when_idle).then(|| {
            let icon = if let Page::Game(game) = &self.page { self.covers.icon.get(&game.universe).cloned() } else { None };
            about_page(&self.page, icon, self.began)
        })
    }

    /// A name or a picture is missing. If Roblox doesn't know either, it is asked again much later.
    fn look_up_place(&mut self, place: u64) {
        let wanted = self.settings.discord.on || self.tray.is_some();
        if place != 0 && wanted && self.asked.may(Ask::Place(place), Instant::now()) {
            self.ask(
                Ask::Place(place),
                move || Ok(api::game_and_icon_at(place)),
                move |found| Msg::PlaceKnown { place, found: found.ok().flatten() },
            );
        }
    }

    pub(super) fn place_found(&mut self, place: u64, found: Option<(Game, Option<String>)>) {
        if let Some((game, icon)) = found {
            self.request_thumbs([game.universe]);
            self.known_places.insert(place, Known { game, icon });
            self.sync_discord_presence();
        }
    }

    pub(super) fn tray_look(&self) -> tray::Look {
        let played = self.playing.and_then(|_| self.played());
        let game = played.as_ref().map(|played| {
            played.game.as_ref().and_then(|game| filled(&game.name)).unwrap_or("Roblox")
        });
        let me = self.is_signed_in().then(|| self.me.as_ref().map(|me| me.player.names.user.as_str()));
        let (line, hover) = tray_texts(game, me);
        tray::Look {
            icon: self.settings.tray.on.then_some(hover),
            menu: tray::Menu {
                window: self.window_visible,
                line,
                discord: self.settings.discord.on,
                studio: self.workshop.installed,
            },
        }
    }

    pub fn sync_tray_state(&self) {
        if let Some(tray) = &self.tray {
            tray.show(self.tray_look());
        }
    }

    // What the watcher reports

    /// Another game runs, or none any more.
    pub(super) fn game_runs(&mut self, place: Option<u64>) {
        if place == self.playing.map(|(place, _)| place) {
            return;
        }
        let launch = self.launch.take();
        if place.is_none() {
            self.told_players.clear();
        }
        // Counting from the click is only right for the game that was clicked.
        let clicked = |place| launch.as_ref().filter(|launch| launch.place == place).map(|launch| launch.clicked);
        self.playing = place.map(|place| (place, clicked(place).unwrap_or_else(unix_now)));
        if let (Some(place), Some(Launch { game: Some(game), .. })) = (place, launch) {
            // The place in the log is the one that was asked for, and its game may be on no page.
            if self.known_game(place).is_none() && game.place == place {
                self.known_places.entry(place).or_insert(Known { game, icon: None });
            }
        }
        self.sync_discord_presence();
    }

    pub(super) fn roblox_closed(&mut self) {
        let starting = self.launch.take().is_some();
        self.playing = None;
        self.told_players.clear();
        if starting && self.joining_nearest.is_none() {
            self.say("Roblox was closed.");
        }
        self.sync_discord_presence();
        // Roblox knows now what was played last.
        self.sync(Ask::Lists);
        self.sync(Ask::Account);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::game;

    fn texts(app: &mut DxmApp) -> Option<(String, String)> {
        let played = app.played();
        app.card(played.as_ref()).map(|card| card.lines.into())
    }

    fn said(first: &str, second: &str) -> Option<(String, String)> {
        Some((first.to_owned(), second.to_owned()))
    }

    #[test]
    fn a_running_game_comes_first() {
        let mut app = DxmApp::for_tests();
        app.workshop.running = 1;
        app.workshop.since = Some(5);
        app.game_runs(Some(10));
        assert_eq!(texts(&mut app), said("Playing Roblox", "In-game via DXMproject"));
        app.recent = vec![Game { creator: Creator { name: "Studio A".into(), verified: false }, ..game(1) }];
        app.covers.icon.insert(1, "https://tr.rbxcdn.com/1".into());
        assert_eq!(texts(&mut app), said("Game 1", "By Studio A"));
        let card = about_game(&app.played().unwrap());
        assert_eq!(card.button.unwrap().url, "https://www.roblox.com/games/10");
        assert_eq!(card.picture.unwrap().hover, "Game 1");
        app.game_runs(None);
        assert_eq!(texts(&mut app), said("Roblox Studio", "Building"));
        app.settings.studio.discord = false;
        assert_eq!(texts(&mut app), said("Browsing DXMproject", "Home"));
        app.settings.discord.when_idle = false;
        assert_eq!(texts(&mut app), None);
    }

    #[test]
    fn an_unknown_place_has_no_link_and_is_not_asked_for() {
        let mut app = DxmApp::for_tests();
        app.settings.discord.on = true;
        assert_eq!(app.questions(|app| app.look_up_place(0)), 0);
        app.settings.discord.on = false;
        app.game_runs(Some(0));
        assert_eq!(about_game(&app.played().unwrap()).button, None);
    }

    #[test]
    fn a_game_on_its_way_counts_from_the_click() {
        let mut app = DxmApp::for_tests();
        app.launch = Some(Launch { place: 10, game: None, since: Instant::now(), clicked: 77 });
        assert_eq!(texts(&mut app), said("Playing Roblox", "Launching via DXMproject"));
        app.game_runs(Some(10));
        assert!(app.launch.is_none());
        assert_eq!(app.playing, Some((10, 77)));
        app.launch = Some(Launch { place: 20, game: None, since: Instant::now(), clicked: 78 });
        app.game_runs(Some(30));
        assert_ne!(app.playing, Some((30, 78)), "another game was clicked");
    }

    #[test]
    fn a_place_without_a_picture_is_not_asked_for_all_the_time() {
        let mut app = DxmApp::for_tests();
        app.settings.discord.on = true;
        assert_eq!(app.questions(|app| app.look_up_place(10)), 1);
        app.settings.discord.on = false;
        app.playing = Some((10, 1));
        app.take_in(Msg::PlaceKnown { place: 10, found: Some((game(1), None)) });
        app.settings.discord.on = true;
        assert_eq!(app.questions(|app| app.look_up_place(10)), 0);
    }

    #[test]
    fn every_page_has_its_words() {
        let words = |page: Page| about_page(&page, None, 0).lines[1].clone();
        for (page, text) in [
            (Page::Home, "Home"),
            (Page::Charts, "Charts"),
            (Page::Notifications, "Notifications"),
            (Page::Shop, "Shop"),
            (Page::Studio, "Studio"),
            (Page::Robux, "Robux"),
            (Page::Settings, "Settings"),
            (Page::Search, "Searching games"),
            (Page::Game(game(1)), "Viewing Game 1"),
            (Page::Avatar, "Customizing Avatar"),
            (Page::Profile, "Viewing Profile"),
            (Page::Friend(Player::default()), "Viewing Profile"),
            (Page::AddFriend, "Adding Friends"),
            (Page::Login, "Signing in"),
        ] {
            assert_eq!(words(page), text);
        }
    }

    #[test]
    fn the_tray_says_who_and_what() {
        for (playing, me, line, tip) in [
            (Some("Obby"), Some(Some("bee")), "Playing: Obby", "DXMproject (@bee) — Playing Obby"),
            (Some("Obby"), None, "Playing: Obby", "DXMproject — Playing Obby"),
            (None, Some(Some("bee")), "Signed in: @bee", "DXMproject — @bee"),
            (None, None, "Not signed in", "DXMproject"),
            (None, Some(None), "Starting session...", "DXMproject"),
        ] {
            assert_eq!(tray_texts(playing, me), (line.to_owned(), tip.to_owned()));
        }
        let mut app = DxmApp::for_tests();
        app.launch = Some(Launch { place: 10, game: None, since: Instant::now(), clicked: 7 });
        assert_eq!(app.tray_look().menu.line, "Signed in: @builder", "only games seen running count");
        app.game_runs(Some(10));
        assert_eq!(app.tray_look().menu.line, "Playing: Roblox");
    }
}
