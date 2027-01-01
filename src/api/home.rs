// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The home and charts pages: public charts, Roblox's picks for the player, recently played and
//! favourites.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::games::{favourites, games_by_universe, read_cards, universes_of_places};
use super::http::{Call, SITE, both, lock, mark, page, session};
use super::session::who_am_i;
use super::text::{distinct, filled, flag, list, loose_number, new_session_id, str_of};
use crate::types::{BothSides, Game, Outcome, SavedLists, Sort};

/// Roblox's number for the "Continue" row, whatever the row is called in the player's language.
const CONTINUE: u64 = 100_000_003;
/// How long one answer of the home feed serves everybody who asks.
const KEEP: Duration = Duration::from_secs(8);

/// The player's own home page on Roblox. Games are only numbers in it.
#[derive(Clone, Default)]
struct HomeFeed {
    /// What they played last. `None`: there was no such row.
    going_on: Option<Vec<u64>>,
    rows: Vec<FeedRow>,
}

#[derive(Clone, Debug, PartialEq)]
struct FeedRow {
    title: String,
    universes: Vec<u64>,
}

fn read_home(v: &Value) -> HomeFeed {
    let mut home = HomeFeed::default();
    for row in list(v, "sorts") {
        let title = str_of(&row["topic"]);
        if row["treatmentType"] == "Sponsored" || title.to_lowercase().contains("sponsored") {
            continue;
        }
        let games = list(row, "recommendationList")
            .filter(|g| g["contentType"] == "Game" && !flag(&g["contentMetadata"]["isSponsored"]))
            .filter_map(|g| loose_number(&g["contentId"]));
        let mut games = distinct(games);
        // The grid goes on and on. The other rows are only as long as they look.
        games.truncate(if row["treatmentType"] == "SortlessGrid" { 120 } else { 24 });
        if title.eq_ignore_ascii_case("continue") || loose_number(&row["topicId"]) == Some(CONTINUE) {
            home.going_on.get_or_insert(games);
        } else if !title.trim().is_empty() && !games.is_empty() {
            home.rows.push(FeedRow { title, universes: games });
        }
    }
    home
}

type Kept<T> = Mutex<Option<(u64, Instant, T)>>;

/// Asks once for everybody of the same session who wants the answer at about the same time.
fn shared<T: Clone>(kept: &Kept<T>, session: u64, ask: impl FnOnce() -> Outcome<T>) -> Outcome<T> {
    // Locked while asking: who comes meanwhile waits here and then finds the answer.
    let mut kept = lock(kept);
    if let Some((of, at, answer)) = &*kept
        && *of == session
        && at.elapsed() < KEEP
    {
        return Ok(answer.clone());
    }
    let answer = ask()?;
    *kept = Some((session, Instant::now(), answer.clone()));
    Ok(answer)
}

/// It is a large answer, and both the charts and the saved lists want it when the program starts.
fn home_feed(sid: &str, cookie: &str) -> Outcome<HomeFeed> {
    static KEPT: Kept<HomeFeed> = Mutex::new(None);
    shared(&KEPT, mark(Some(cookie)), || {
        let body = json!({ "pageType": "Home", "sessionId": sid, "supportedTreatmentTypes": ["SortlessGrid", "Carousel"] });
        Ok(read_home(&Call::ask("apis", "discovery-api/omni-recommendation", body).account(cookie).from_page(SITE).json()?))
    })
}

fn by_universe(ids: &[u64]) -> HashMap<u64, Game> {
    games_by_universe(ids).into_iter().map(|g| (g.universe, g)).collect()
}

fn pick(games: &HashMap<u64, Game>, ids: &[u64]) -> Vec<Game> {
    ids.iter().filter_map(|id| games.get(id)).cloned().collect()
}

/// The rows of the home and charts pages: the charts first, then Roblox's picks for the player.
///
/// `early` gets the first page of the charts as soon as it is there, so that an empty screen
/// doesn't have to wait for the rest.
pub fn fetch_sorts(sid: &str, cookie: Option<&str>, early: impl FnOnce(Vec<Sort>) + Send) -> Outcome<Vec<Sort>> {
    let (charts, own) = both(|| charts(sid, cookie, early), || own_rows(sid, cookie));
    match charts {
        Err(e) if own.is_empty() => Err(e),
        charts => Ok(worth_showing(charts.unwrap_or_default().into_iter().chain(own))),
    }
}

fn own_rows(sid: &str, cookie: Option<&str>) -> Vec<Sort> {
    let Some(Ok(home)) = session(cookie).map(|c| home_feed(sid, c)) else { return Vec::new() };
    let all: Vec<u64> = home.rows.iter().flat_map(|row| &row.universes).copied().collect();
    let games = by_universe(&all);
    let rows = home.rows.into_iter();
    worth_showing(rows.map(|row| Sort { title: row.title, games: pick(&games, &row.universes), home: true }))
}

fn charts(sid: &str, cookie: Option<&str>, early: impl FnOnce(Vec<Sort>)) -> Outcome<Vec<Sort>> {
    let ask = |token: Option<&str>| {
        let path = format!("explore-api/v1/get-sorts?sessionId={sid}&device=computer&country=all");
        let v = Call::get("apis", page(path, "sortsPageToken", token)).cookie(cookie).json()?;
        Ok::<_, String>(read_charts(&v))
    };
    let (mut rows, mut next) = ask(None)?;
    if !rows.is_empty() {
        early(rows.clone());
    }
    for _ in 1..3 {
        let Some(Ok((more, after))) = next.map(|token| ask(Some(&token))) else { break };
        rows.extend(more);
        next = after;
    }
    Ok(rows)
}

fn read_charts(v: &Value) -> (Vec<Sort>, Option<String>) {
    let rows = list(v, "sorts").filter(|row| row["contentType"] == "Games");
    let rows = rows.map(|row| Sort {
        title: str_of(&row["sortDisplayName"]),
        games: read_cards(list(row, "games")),
        home: false,
    });
    (worth_showing(rows), filled(&v["nextSortsPageToken"]))
}

/// Rows with games in them, each title once.
fn worth_showing(rows: impl Iterator<Item = Sort>) -> Vec<Sort> {
    let mut seen = HashSet::new();
    rows.filter(|row| !row.games.is_empty() && seen.insert(row.title.to_lowercase())).collect()
}

/// Recently played and favourites as Roblox knows them, with the lists of this PC as the reserve.
///
/// The app writes what comes back over its own lists. So `None` means that nothing is known, and
/// an empty list that Roblox really has none.
pub fn saved_lists(
    cookie: &str,
    user: Option<u64>,
    recent_places: Vec<u64>,
    favourite_places: Vec<u64>,
) -> SavedLists {
    let (recent, favs) = both(
        || home_feed(&new_session_id(), cookie).ok()?.going_on,
        || {
            let user = user.or_else(|| Some(who_am_i(cookie).ok()?.id))?;
            favourites(user, "sortOrder=Desc&limit=25", Some(cookie)).ok()
        },
    );
    // Next to a list from Roblox, this PC only adds what was launched a moment ago.
    let wanted = if recent.as_ref().is_some_and(|ids| !ids.is_empty()) { 8 } else { usize::MAX };
    let recent_places = &recent_places[..recent_places.len().min(wanted)];
    let favourite_places = if favs.is_some() { &[][..] } else { &favourite_places };
    let (local_recent, local_favs) =
        both(|| universes_of_places(recent_places), || universes_of_places(favourite_places));

    let (recent_ids, fav_ids) = (recent.as_deref().unwrap_or_default(), favs.as_deref().unwrap_or_default());
    let games = by_universe(&[recent_ids, fav_ids, &local_recent, &local_favs].concat());
    let found = |ids: &[u64]| Some(pick(&games, ids)).filter(|games| !games.is_empty());
    // Ids without a single description are a failed request, not an empty list.
    let theirs = |ids: &Option<Vec<u64>>| ids.as_ref().and_then(|ids| if ids.is_empty() { Some(Vec::new()) } else { found(ids) });
    SavedLists {
        recent: BothSides { roblox: theirs(&recent), here: found(&local_recent) },
        favs: BothSides { roblox: theirs(&favs), here: found(&local_favs) },
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    use super::super::games::remember_place_universe;
    use super::super::http::fake;
    use super::*;
    use crate::app::DEMO;

    #[test]
    fn the_home_feed_is_read() {
        let v = json!({ "sorts": [
            { "topic": "Continue", "topicId": 100000003, "treatmentType": "Carousel", "recommendationList": [
                { "contentType": "Game", "contentId": 501 }, { "contentType": "Game", "contentId": "502" },
                { "contentType": "Game", "contentId": 501 }, { "contentType": "CatalogCategory", "contentId": 9 }] },
            { "topic": "Sponsored picks", "treatmentType": "Carousel", "recommendationList": [{ "contentType": "Game", "contentId": 900 }] },
            { "topic": "For You", "topicId": 3, "treatmentType": "SortlessGrid", "recommendationList": [
                { "contentType": "Game", "contentId": 503 }, { "contentType": "Game", "contentId": 0 },
                { "contentType": "Game", "contentId": 504, "contentMetadata": { "isSponsored": true } }] },
            { "topic": "", "recommendationList": [{ "contentType": "Game", "contentId": 505 }] },
            { "topic": "Nothing here", "recommendationList": [] },
            { "topic": "Picks", "treatmentType": "Sponsored", "recommendationList": [{ "contentType": "Game", "contentId": 900 }] },
        ] });
        let home = read_home(&v);
        assert_eq!(home.going_on, Some(vec![501, 502]));
        assert_eq!(home.rows, [FeedRow { title: "For You".to_owned(), universes: vec![503] }]);

        let home = read_home(&json!({ "sorts": [{ "topic": "Weiter", "topicId": "100000003", "recommendationList": [] }] }));
        assert_eq!((home.going_on, home.rows.len()), (Some(vec![]), 0));
        let home = read_home(&json!({}));
        assert_eq!((home.going_on, home.rows.len()), (None, 0));

        let long: Vec<Value> = (1..40).map(|id| json!({ "contentType": "Game", "contentId": id })).collect();
        let row = |kind: &str| json!({ "topic": kind, "treatmentType": kind, "recommendationList": long });
        let home = read_home(&json!({ "sorts": [row("Carousel"), row("SortlessGrid")] }));
        assert_eq!([home.rows[0].universes.len(), home.rows[1].universes.len()], [24, 39]);
    }

    #[test]
    fn one_answer_serves_everybody_of_a_session() {
        let (kept, asked) = (Kept::new(None), AtomicUsize::new(0));
        let ask = |session: u64, works: bool| {
            shared(&kept, session, || {
                thread::sleep(Duration::from_millis(20));
                let n = asked.fetch_add(1, Ordering::SeqCst) + 1;
                if works { Ok(n) } else { Err("no".to_owned()) }
            })
        };
        assert_eq!(both(|| ask(1, true), || ask(1, true)), (Ok(1), Ok(1)));
        assert_eq!(ask(2, true), Ok(2), "another account never gets it");
        assert!(ask(3, false).is_err());
        assert_eq!(ask(3, true), Ok(4), "a failure is not kept");
        let long_ago = Instant::now().checked_sub(KEEP).unwrap();
        *lock(&kept) = Some((3, long_ago, 9));
        assert_eq!(ask(3, true), Ok(5));
    }

    fn titles(rows: &[Sort]) -> Vec<(&str, usize)> {
        rows.iter().map(|r| (r.title.as_str(), r.games.len())).collect()
    }

    #[test]
    fn a_page_of_charts_is_read() {
        let v = json!({ "sorts": [
            { "contentType": "Games", "sortDisplayName": "Top Trending", "games": [
                { "universeId": 11, "rootPlaceId": 21, "name": "Kite Hill", "playerCount": 340 },
                { "universeId": 12, "rootPlaceId": 22, "name": "Ad", "isSponsored": true }, { "universeId": 13, "name": "No place" }] },
            { "contentType": "Filters", "sortDisplayName": "Filters" },
            { "contentType": "Games", "sortDisplayName": "TOP TRENDING", "games": [{ "universeId": 14, "rootPlaceId": 24, "name": "B" }] },
            { "contentType": "Games", "sortDisplayName": "Quiet", "games": [] },
        ], "nextSortsPageToken": "p 2/x" });
        let (rows, next) = read_charts(&v);
        assert_eq!((titles(&rows), rows[0].games[0].playing), (vec![("Top Trending", 1)], 340));
        assert_eq!(next.as_deref(), Some("p 2/x"));
    }

    fn row(title: &str, universe: u64) -> Value {
        json!({ "contentType": "Games", "sortDisplayName": title, "games": [{ "universeId": universe, "rootPlaceId": universe, "name": "G" }] })
    }

    #[test]
    fn charts_come_in_pages_and_the_first_one_early() {
        let _a = fake::answers(|a| match a.url.strip_prefix("https://apis.roblox.com/explore-api/v1/get-sorts?sessionId=charts1&device=computer&country=all")? {
            "" => fake::ok(json!({ "sorts": [row("One", 1)], "nextSortsPageToken": "p 2/x" })),
            "&sortsPageToken=p%202%2Fx" => fake::ok(json!({ "sorts": [row("ONE", 2), row("Two", 2)], "nextSortsPageToken": "p3" })),
            "&sortsPageToken=p3" => fake::refuse(500, ""),
            _ => None,
        });
        let mut early = Vec::new();
        let rows = fetch_sorts("charts1", None, |rows| early = rows).unwrap();
        assert_eq!(titles(&early), [("One", 1)]);
        assert_eq!(titles(&rows), [("One", 1), ("Two", 1)]);
    }

    #[test]
    fn charts_fail_only_when_nothing_else_is_there() {
        let _a = fake::answers(|a| match a.url {
            u if u.contains("sessionId=charts2&") => fake::refuse(503, ""),
            u if u.contains("sessionId=charts3&") => fake::ok(json!({ "sorts": [] })),
            "https://apis.roblox.com/discovery-api/omni-recommendation" if a.cookie == Some("charts") => {
                assert_eq!(a.body["sessionId"], "charts2");
                let games = json!([{ "contentType": "Game", "contentId": 7_500_001 }, { "contentType": "Game", "contentId": 7_500_002 }]);
                fake::ok(json!({ "sorts": [{ "topic": "For You", "recommendationList": games }] }))
            }
            "https://games.roblox.com/v1/games?universeIds=7500001,7500002" => {
                fake::ok(json!({ "data": [{ "id": 7_500_002, "rootPlaceId": 5, "name": "Two" }] }))
            }
            _ => None,
        });
        let never = |_| panic!("there is nothing to show early");
        assert_eq!(fetch_sorts("charts2", None, never).unwrap_err(), "HTTP 503");
        assert!(fetch_sorts("charts3", None, never).unwrap().is_empty());
        if !DEMO {
            assert_eq!(titles(&fetch_sorts("charts2", Some("charts"), never).unwrap()), [("For You", 1)]);
        }
    }

    /// Runs `fetch_saved_synced` against a made-up Roblox. Universe ids start at `base`, and
    /// universe `base + n` has the place `base + 500 + n`.
    fn synced(
        base: u64,
        recent: Option<&[u64]>,
        favs: Option<&[u64]>,
        details: bool,
        local: [u64; 2],
    ) -> [Option<Vec<u64>>; 4] {
        let cookie = format!("saved{base}");
        let of = |ids: Option<&[u64]>| ids.map(|ids| ids.iter().map(|n| base + n).collect::<Vec<_>>());
        let (recent, favs, whose) = (of(recent), of(favs), cookie.clone());
        let _a = fake::answers(move |a| match a.url {
            "https://apis.roblox.com/discovery-api/omni-recommendation" if a.cookie == Some(&whose) => {
                let row = recent.as_ref().map(|ids| {
                    let games: Vec<Value> = ids.iter().map(|id| json!({ "contentType": "Game", "contentId": id })).collect();
                    json!({ "topic": "Continue", "recommendationList": games })
                });
                fake::ok(json!({ "sorts": row.into_iter().collect::<Vec<_>>() }))
            }
            "https://users.roblox.com/v1/users/authenticated" if a.cookie == Some(&whose) => fake::ok(json!({ "id": base })),
            u if u == format!("https://games.roblox.com/v2/users/{base}/favorite/games?sortOrder=Desc&limit=25") => match &favs {
                Some(ids) => fake::ok(json!({ "data": ids.iter().map(|id| json!({ "id": id })).collect::<Vec<_>>() })),
                None => fake::refuse(500, ""),
            },
            u => {
                let ids: Vec<u64> = u.strip_prefix("https://games.roblox.com/v1/games?universeIds=")?.split(',').map(|n| n.parse().unwrap()).collect();
                if !details || ids.iter().any(|id| !(base..base + 500).contains(id)) {
                    return None;
                }
                fake::ok(json!({ "data": ids.iter().map(|id| json!({ "id": id, "name": "G" })).collect::<Vec<_>>() }))
            }
        });
        (1..100).for_each(|n| remember_place_universe(base + 500 + n, base + n));
        let places = |from: u64, n: u64| (0..n).map(|i| base + 500 + from + i).collect();
        let out = saved_lists(&cookie, None, places(10, local[0]), places(40, local[1]));
        let ids = |games: Option<Vec<Game>>| games.map(|g| g.iter().map(|g| g.universe - base).collect());
        [out.recent.roblox, out.recent.here, out.favs.roblox, out.favs.here].map(ids)
    }

    #[test]
    fn saved_lists_never_mistake_a_failure_for_an_empty_list() {
        if DEMO {
            return;
        }
        let some = |from: u64, n: u64| Some((from..from + n).collect::<Vec<_>>());
        assert_eq!(synced(7_510_000, Some(&[2, 1]), Some(&[]), true, [12, 0]), [Some(vec![2, 1]), some(10, 8), Some(vec![]), None]);
        assert_eq!(synced(7_520_000, None, None, true, [3, 4]), [None, some(10, 3), None, some(40, 4)]);
        assert_eq!(synced(7_530_000, Some(&[1, 2]), Some(&[3]), false, [0, 0]), [None, None, None, None]);
        assert_eq!(synced(7_540_000, Some(&[]), Some(&[3]), true, [12, 2]), [Some(vec![]), some(10, 12), Some(vec![3]), None]);
    }

    #[test]
    fn offline_nothing_is_known() {
        let out = saved_lists("offline", Some(7_590_000), vec![7_590_001], vec![7_590_002]);
        assert!(out.recent.roblox.is_none() && out.recent.here.is_none());
        assert!(out.favs.roblox.is_none() && out.favs.here.is_none());
    }
}
