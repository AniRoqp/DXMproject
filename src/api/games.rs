// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Games: their names and numbers, and which game a place belongs to.
//!
//! Roblox starts places but describes universes, so the two are matched all the time.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

use serde_json::Value;

use super::http::{both, lock, par_map, Call};
use super::pictures::game_icons;
use super::text::{distinct, enc, filled, flag, id_of, joined, list, number, str_of};
use crate::types::{Creator, Game, Outcome, Votes};

/// Universes of places seen so far. The pairs never change.
static PLACES: Mutex<BTreeMap<u64, u64>> = Mutex::new(BTreeMap::new());

pub fn remember_place_universe(place: u64, universe: u64) {
    if place != 0 && universe != 0 {
        lock(&PLACES).insert(place, universe);
    }
}

fn remember(games: &[Game]) {
    games.iter().for_each(|g| remember_place_universe(g.place, g.universe));
}

pub(super) fn universe_of_place(place: u64) -> Option<u64> {
    let known = lock(&PLACES).get(&place).copied();
    if place == 0 || known.is_some() {
        return known;
    }
    let v = Call::get("apis", format!("universes/v1/places/{place}/universe")).json().ok()?;
    let universe = id_of(&v["universeId"])?;
    remember_place_universe(place, universe);
    Some(universe)
}

/// The universes of several places; those Roblox doesn't know are left out.
pub(super) fn universes_of_places(places: &[u64]) -> Vec<u64> {
    par_map(places, 8, |place| universe_of_place(*place)).into_iter().flatten().collect()
}

pub fn games_by_places(places: &[u64]) -> Vec<Game> {
    games_by_universe(&universes_of_places(places))
}

/// Describes games by their universes, in the order given. What can't be described is left out.
pub fn games_by_universe(ids: &[u64]) -> Vec<Game> {
    let ids = distinct(ids.iter().copied());
    let answers = par_map(&ids.chunks(50).collect::<Vec<_>>(), 4, |ids| {
        let ask = |what: &str| Call::get("games", format!("v1/{what}?universeIds={}", joined(ids))).json().unwrap_or_default();
        let (details, votes) = both(|| ask("games"), || ask("games/votes"));
        read_details(&details, &votes)
    });
    let mut found: HashMap<u64, Game> = answers.into_iter().flatten().map(|g| (g.universe, g)).collect();
    let games: Vec<Game> = ids.iter().filter_map(|id| found.remove(id)).collect();
    remember(&games);
    games
}

fn read_details(details: &Value, votes: &Value) -> Vec<Game> {
    let votes: HashMap<u64, &Value> = list(votes, "data").filter_map(|v| Some((id_of(&v["id"])?, v))).collect();
    let one = |g: &Value| {
        let universe = id_of(&g["id"])?;
        let votes = votes.get(&universe).copied().unwrap_or(&Value::Null);
        let creator = &g["creator"];
        Some(Game {
            universe,
            place: number(&g["rootPlaceId"]),
            name: str_of(&g["name"]),
            about: str_of(&g["description"]),
            creator: Creator { name: str_of(&creator["name"]), verified: flag(&creator["hasVerifiedBadge"]) },
            playing: number(&g["playing"]),
            votes: Votes { up: number(&votes["upVotes"]), down: number(&votes["downVotes"]) },
        })
    };
    list(details, "data").filter_map(one).collect()
}

/// Games as charts and the search list them, without adverts.
pub(super) fn read_cards<'a>(cards: impl Iterator<Item = &'a Value>) -> Vec<Game> {
    let one = |g: &Value| {
        Some(Game {
            universe: id_of(&g["universeId"])?,
            place: id_of(&g["rootPlaceId"])?,
            name: filled(&g["name"])?,
            about: str_of(&g["description"]),
            creator: Creator { name: str_of(&g["creatorName"]), verified: flag(&g["creatorHasVerifiedBadge"]) },
            playing: number(&g["playerCount"]),
            votes: Votes { up: number(&g["totalUpVotes"]), down: number(&g["totalDownVotes"]) },
        })
    };
    let games: Vec<Game> = cards.filter(|g| !flag(&g["isSponsored"])).filter_map(one).collect();
    remember(&games);
    games
}

pub fn search_games(query: &str, sid: &str) -> Outcome<Vec<Game>> {
    let path = format!("search-api/omni-search?searchQuery={}&sessionId={sid}&pageType=all", enc(query));
    Ok(read_search(&Call::get("apis", path).json()?))
}

fn read_search(v: &Value) -> Vec<Game> {
    let groups = list(v, "searchResults").filter(|g| g["contentGroupType"] == "Game");
    read_cards(groups.flat_map(|g| list(g, "contents")))
}

/// The universes in somebody's list of games.
pub(super) fn universes(path: &str, cookie: Option<&str>) -> Outcome<Vec<u64>> {
    Ok(read_universes(&Call::get("games", path).cookie(cookie).json()?))
}

fn read_universes(v: &Value) -> Vec<u64> {
    for g in list(v, "data") {
        remember_place_universe(number(&g["rootPlace"]["id"]), number(&g["id"]));
    }
    distinct(list(v, "data").map(|g| number(&g["id"])))
}

pub(super) fn favourites(user: u64, which: &str, cookie: Option<&str>) -> Outcome<Vec<u64>> {
    universes(&format!("v2/users/{user}/favorite/games?{which}"), cookie)
}

/// The game at a place and the address of its square icon, for the Discord status.
pub fn game_and_icon_at(place: u64) -> Option<(Game, Option<String>)> {
    let game = games_by_places(&[place]).pop()?;
    let icon = game_icons(&[game.universe]).ok().and_then(|mut icons| icons.remove(&game.universe));
    Some((game, icon))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use serde_json::json;

    use super::super::http::fake;
    use super::*;

    #[test]
    fn cards_need_ids_and_a_name_and_are_no_adverts() {
        let v = json!([
            { "universeId": 11, "rootPlaceId": 21, "name": "Kite Hill", "creatorName": "Nadia", "creatorHasVerifiedBadge": true,
              "playerCount": 340, "totalUpVotes": 90, "totalDownVotes": 10, "description": "Fly." },
            { "universeId": 12, "rootPlaceId": 22, "name": "Ad", "isSponsored": true },
            { "universeId": 13, "name": "No place" },
            { "universeId": 14, "rootPlaceId": 24, "name": "B" },
            { "universeId": "14", "rootPlaceId": 24, "name": "B" },
        ]);
        let kite = Game {
            universe: 11,
            place: 21,
            name: "Kite Hill".to_owned(),
            about: "Fly.".to_owned(),
            creator: Creator { name: "Nadia".to_owned(), verified: true },
            playing: 340,
            votes: Votes { up: 90, down: 10 },
        };
        let plain = Game { universe: 14, place: 24, name: "B".to_owned(), ..Default::default() };
        assert_eq!(read_cards(v.as_array().unwrap().iter()), [kite, plain]);
        assert_eq!(universe_of_place(21), Some(11), "a launch from a card needs no lookup");
    }

    #[test]
    fn a_search_gives_games_only() {
        let game = json!({ "universeId": 11, "rootPlaceId": 21, "name": "Kite Hill" });
        let v = json!({ "searchResults": [
            { "contentGroupType": "Game", "contents": [game] },
            { "contentGroupType": "User", "contents": [{ "contentId": 7, "username": "lea" }] },
        ] });
        assert_eq!(read_search(&v).iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["Kite Hill"]);
        assert!(read_search(&json!({})).is_empty());
    }

    #[test]
    fn details_keep_the_order_and_teach_places() {
        let asked = Arc::new(AtomicUsize::new(0));
        let count = asked.clone();
        let _a = fake::answers(move |a| match a.url {
            "https://games.roblox.com/v1/games?universeIds=7400008,7400007,7400009" => {
                count.fetch_add(1, Ordering::SeqCst);
                fake::ok(json!({ "data": [
                    { "id": 7_400_007, "rootPlaceId": 7_400_071, "name": "Seven", "creator": { "name": "Ann", "hasVerifiedBadge": false }, "playing": 5, "description": "" },
                    { "id": 7_400_008, "rootPlaceId": 7_400_081, "name": "Eight", "creator": { "name": "Bo", "hasVerifiedBadge": true }, "playing": null },
                ] }))
            }
            "https://games.roblox.com/v1/games/votes?universeIds=7400008,7400007,7400009" => {
                fake::ok(json!({ "data": [{ "id": 7_400_007, "upVotes": 3, "downVotes": 1 }] }))
            }
            _ => None,
        });
        let games = games_by_universe(&[7_400_008, 0, 7_400_007, 7_400_009, 7_400_008]);
        let text = |g: &Game| format!("{} {} {} {} {} {}/{}", g.name, g.place, g.creator.name, g.creator.verified, g.playing, g.votes.up, g.votes.down);
        assert_eq!(games.iter().map(text).collect::<Vec<_>>(), ["Eight 7400081 Bo true 0 0/0", "Seven 7400071 Ann false 5 3/1"]);
        assert_eq!(universes_of_places(&[7_400_071, 7_400_081]), [7_400_007, 7_400_008]);
        assert!(games_by_universe(&[0]).is_empty());
        assert_eq!(asked.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn unknown_places_are_asked_for_again_and_known_ones_are_not() {
        let asked = Arc::new(AtomicUsize::new(0));
        let count = asked.clone();
        let _a = fake::answers(move |a| {
            (a.url == "https://apis.roblox.com/universes/v1/places/7400100/universe").then(|| {
                let first = count.fetch_add(1, Ordering::SeqCst) == 0;
                fake::ok(json!({ "universeId": if first { Value::Null } else { json!(7_400_101) } })).unwrap()
            })
        });
        assert_eq!([(); 3].map(|()| universe_of_place(7_400_100)), [None, Some(7_400_101), Some(7_400_101)]);
        assert_eq!((universe_of_place(0), asked.load(Ordering::SeqCst)), (None, 2));
        remember_place_universe(7_400_200, 0);
        assert_eq!(universe_of_place(7_400_200), None);
    }

    #[test]
    fn a_discord_status_can_do_without_the_icon() {
        let _a = fake::answers(|a| match a.url {
            "https://games.roblox.com/v1/games?universeIds=7400301" => {
                fake::ok(json!({ "data": [{ "id": 7_400_301, "rootPlaceId": 7_400_302, "name": "Hill" }] }))
            }
            _ => None,
        });
        remember_place_universe(7_400_302, 7_400_301);
        let (game, icon) = game_and_icon_at(7_400_302).unwrap();
        assert_eq!((game.name.as_str(), icon), ("Hill", None));
        assert!(game_and_icon_at(0).is_none());
    }

    #[test]
    fn a_list_of_games_names_each_universe_once() {
        let v = json!({ "data": [{ "id": 5, "rootPlace": { "id": 7_400_401 } }, { "id": 5 }, { "name": "?" }, { "id": 6, "rootPlace": null }] });
        assert_eq!(read_universes(&v), [5, 6]);
        assert_eq!(universe_of_place(7_400_401), Some(5));
    }
}
