// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Players: who they are, what they are doing, friends and followers.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

use super::http::{Call, SITE, both, page, par_map, session};
use super::pictures::{pictures, HEADSHOT};
use super::text::{distinct, enc, filled, first_text, flag, id_of, list, str_of};
use crate::types::{Batch, Doing, Names, Now, Outcome, Player};

/// One player, whichever service describes them. Without a shown name the user name is shown.
pub(super) fn read_user(v: &Value) -> Option<Player> {
    Some(Player {
        id: [&v["contentId"], &v["id"]].into_iter().find_map(id_of)?,
        names: Names {
            user: first_text([&v["name"], &v["username"]]),
            shown: first_text([&v["displayName"], &v["name"], &v["username"]]),
        },
        verified: flag(&v["hasVerifiedBadge"]),
        ..Default::default()
    })
}

fn each_once(users: impl Iterator<Item = Player>) -> Vec<Player> {
    let mut seen = HashSet::new();
    users.filter(|u| seen.insert(u.id)).collect()
}

fn read_people(v: &Value) -> Vec<Player> {
    each_once(list(v, "data").filter_map(read_user))
}

/// Roblox's numbers for it. 4 is somebody who chose to look offline.
fn read_doing(v: &Value) -> Doing {
    match v.as_u64() {
        Some(1) => Doing::Online,
        Some(2) => Doing::Playing,
        Some(3) => Doing::Building,
        _ => Doing::Offline,
    }
}

fn read_presence(v: &Value) -> HashMap<u64, Now> {
    let one = |p: &Value| {
        let now = Now {
            doing: read_doing(&p["userPresenceType"]),
            at: str_of(&p["lastLocation"]),
            place: id_of(&p["placeId"]).or_else(|| id_of(&p["rootPlaceId"])),
        };
        Some((id_of(&p["userId"])?, now))
    };
    list(v, "userPresences").filter_map(one).collect()
}

/// Puts the answers together. Whatever an answer doesn't mention stays as it was.
fn fill_in(
    users: &mut [Player],
    names: &HashMap<u64, Player>,
    faces: &HashMap<u64, String>,
    presence: &HashMap<u64, Now>,
) {
    for u in users {
        if let Some(known) = names.get(&u.id) {
            u.verified = known.verified;
            if u.names.user.is_empty() {
                u.names.user.clone_from(&known.names.user);
            }
            if u.names.shown.is_empty() {
                u.names.shown.clone_from(&known.names.shown);
            }
        }
        if let Some(face) = faces.get(&u.id) {
            u.face.clone_from(face);
        }
        if let Some(now) = presence.get(&u.id) {
            u.now.clone_from(now);
        }
    }
}

fn ask_names(ids: &[u64], without_banned: bool) -> Outcome<Value> {
    let body = json!({ "userIds": ids, "excludeBannedUsers": without_banned });
    Ok(Call::ask("users", "v1/users", body).json()?)
}

/// Looks up faces and presence, and names where they are needed.
fn look_up(users: &mut [Player], with_names: bool, cookie: Option<&str>) {
    let ids = distinct(users.iter().map(|u| u.id));
    let found = par_map(&ids.chunks(50).collect::<Vec<_>>(), 4, |ids| {
        let names = || if with_names { ask_names(ids, false).unwrap_or_default() } else { Value::Null };
        let presence = || {
            let ask = |c| Call::ask("presence", "v1/presence/users", json!({ "userIds": ids })).account(c).json();
            session(cookie).and_then(|c| ask(c).ok()).unwrap_or_default()
        };
        both(|| both(names, || pictures(HEADSHOT, ids, "150x150")), presence)
    });
    for ((names, faces), presence) in found {
        let names = read_people(&names).into_iter().map(|u| (u.id, u)).collect();
        fill_in(users, &names, &faces, &read_presence(&presence));
    }
}

/// Fills in names, headshots and, with a session, what everybody is doing.
pub fn enrich_users(users: &mut [Player], cookie: Option<&str>) {
    look_up(users, true, cookie);
}

/// The same for players whose names are known.
pub(super) fn add_faces(users: &mut [Player], cookie: Option<&str>) {
    look_up(users, false, cookie);
}

/// Players by id, without those who are banned or don't exist.
pub fn players_by_ids(ids: &[u64], cookie: Option<&str>) -> Outcome<Vec<Player>> {
    let mut users = Vec::new();
    for ids in ids.chunks(100) {
        users.extend(read_people(&ask_names(ids, true)?));
    }
    add_faces(&mut users, cookie);
    Ok(users)
}

/// Looks for players by name. `after` is where the last piece ended.
pub fn find_players(words: &str, after: Option<&str>, sid: &str, cookie: Option<&str>) -> Outcome<Batch<Player>> {
    let query = enc(words.trim());
    if query.is_empty() {
        return Ok(Batch::default());
    }
    let path = format!("search-api/omni-search?searchQuery={query}&sessionId={sid}&verticalType=user");
    let found = Call::get("apis", page(path, "pageToken", after)).cookie(cookie).json();
    let first_page = after.is_none_or(str::is_empty);
    let mut batch = match found.map(|v| read_search(&v)) {
        Ok(found) if !found.items.is_empty() || !first_page => found,
        Err(e) if !first_page => return Err(e.into()),
        // The older service allows few requests, so it is only the reserve.
        _ => {
            let path = format!("v1/users/search?keyword={query}&limit=25");
            let items = read_people(&Call::get("users", path).cookie(cookie).from_page(SITE).json()?);
            Batch { items, next: None }
        }
    };
    enrich_users(&mut batch.items, cookie);
    Ok(batch)
}

fn read_search(v: &Value) -> Batch<Player> {
    let groups = list(v, "searchResults").filter(|g| g["contentGroupType"] == "User");
    Batch {
        items: each_once(groups.flat_map(|g| list(g, "contents")).filter_map(read_user)),
        next: filled(&v["nextPageToken"]),
    }
}

/// Everybody's friends in one list: those in a game first, then online, in Studio, and the rest.
pub fn friends_of(id: u64, cookie: Option<&str>) -> Outcome<Vec<Player>> {
    let mut friends = read_people(&Call::get("friends", format!("v1/users/{id}/friends")).cookie(cookie).json()?);
    if friends.is_empty() {
        // The list can be empty for somebody who does have friends. This one is shorter.
        let more = Call::get("friends", format!("v1/users/{id}/friends/find?limit=50")).cookie(cookie).json();
        let ids = distinct(list(&more.unwrap_or_default(), "PageItems").filter_map(|f| id_of(&f["id"])));
        friends = players_by_ids(&ids, cookie).unwrap_or_default();
    } else {
        enrich_users(&mut friends, cookie);
    }
    busiest_first(&mut friends);
    Ok(friends)
}

fn busiest_first(friends: &mut [Player]) {
    friends.sort_by_key(|u| match u.now.doing {
        Doing::Playing => 0,
        Doing::Online => 1,
        Doing::Building => 2,
        Doing::Offline => 3,
    });
}

fn read_batch(v: &Value) -> Batch<Player> {
    Batch { items: read_people(v), next: filled(&v["nextPageCursor"]) }
}

fn people_batch(list: Call, cookie: Option<&str>) -> Outcome<Batch<Player>> {
    let mut batch = read_batch(&list.json()?);
    enrich_users(&mut batch.items, cookie);
    Ok(batch)
}

/// Who wants to be friends, newest first.
pub fn friend_requests(after: Option<&str>, cookie: &str) -> Outcome<Batch<Player>> {
    let path = page("v1/my/friends/requests?sortOrder=Desc&limit=100".to_owned(), "cursor", after);
    people_batch(Call::get("friends", path).account(cookie), Some(cookie))
}

pub fn followers_of(user: u64, after: Option<&str>, cookie: Option<&str>) -> Outcome<Batch<Player>> {
    follows(format!("v1/users/{user}/followers"), after, cookie)
}

pub fn followed_by(user: u64, after: Option<&str>, cookie: Option<&str>) -> Outcome<Batch<Player>> {
    follows(format!("v1/users/{user}/followings"), after, cookie)
}

/// Newest first.
fn follows(path: String, after: Option<&str>, cookie: Option<&str>) -> Outcome<Batch<Player>> {
    let path = page(path + "?limit=100&sortOrder=Desc", "cursor", after);
    people_batch(Call::get("friends", path).cookie(cookie), cookie)
}

fn befriend(user: u64, what: &str, body: Value, cookie: &str) -> Outcome<()> {
    Call::post("friends", format!("v1/users/{user}/{what}"), body).account(cookie).from_page(SITE).send()?;
    Ok(())
}

pub fn ask_to_be_friends(user: u64, cookie: &str) -> Outcome<()> {
    befriend(user, "request-friendship", json!({ "friendshipOriginSourceType": 0 }), cookie)
}

pub fn answer_friend_request(user: u64, accept: bool, cookie: &str) -> Outcome<()> {
    let what = if accept { "accept-friend-request" } else { "decline-friend-request" };
    befriend(user, what, json!({}), cookie)
}

#[cfg(test)]
mod tests {
    use super::super::http::fake;
    use super::*;
    use crate::app::DEMO;

    fn user(id: u64, name: &str, display: &str) -> Player {
        Player { id, names: Names::new(name, display), ..Default::default() }
    }

    fn names(users: &[Player]) -> Vec<(u64, &str, &str)> {
        users.iter().map(|u| (u.id, u.names.user.as_str(), u.names.shown.as_str())).collect()
    }

    #[test]
    fn answers_are_put_together_by_id() {
        let names = json!({ "data": [
            { "id": 7, "name": "lea", "displayName": "Lea!", "hasVerifiedBadge": true },
            { "id": 8, "name": "tom2", "displayName": "T" },
        ] });
        let presence = json!({ "userPresences": [
            { "userId": 7, "userPresenceType": 2, "lastLocation": "Kite Hill", "placeId": null, "rootPlaceId": 21 },
            { "userId": 8, "userPresenceType": 4, "lastLocation": "Website" },
        ] });
        let faces = HashMap::from([(8, "https://t.example/8".to_owned())]);
        let names: HashMap<u64, Player> = read_people(&names).into_iter().map(|u| (u.id, u)).collect();

        let mut users = [user(7, "", ""), user(8, "tom", "Tommy"), user(9, "", "")];
        users[0].face = "known".to_owned();
        fill_in(&mut users, &names, &faces, &read_presence(&presence));
        let lea = Player {
            face: "known".to_owned(), // Still being drawn is no reason to forget the old one.
            now: Now { doing: Doing::Playing, at: "Kite Hill".to_owned(), place: Some(21) },
            verified: true,
            ..user(7, "lea", "Lea!")
        };
        let tom = Player {
            face: "https://t.example/8".to_owned(),
            now: Now { at: "Website".to_owned(), ..Default::default() },
            ..user(8, "tom", "Tommy")
        };
        assert_eq!(users, [lea, tom, user(9, "", "")]);

        let before = users.clone();
        fill_in(&mut users, &HashMap::new(), &HashMap::new(), &HashMap::new());
        assert_eq!(users, before, "failed requests change nothing");
    }

    #[test]
    fn search_results_are_read() {
        let v = json!({ "searchResults": [
            { "contentGroupType": "Game", "contents": [{ "contentId": 1 }] },
            { "contentGroupType": "User", "contents": [
                { "contentId": 7, "username": "lea", "displayName": "", "hasVerifiedBadge": true },
                { "id": 8, "username": "tom", "displayName": "Tommy" },
                { "contentId": 7, "username": "lea" },
            ] },
        ], "nextPageToken": "n2" });
        let found = read_search(&v);
        assert_eq!(names(&found.items), [(7, "lea", "lea"), (8, "tom", "Tommy")]);
        assert_eq!((found.items[0].verified, found.items[1].verified, found.next.as_deref()), (true, false, Some("n2")));
    }

    #[test]
    fn pages_of_people_are_read() {
        let v = json!({ "data": [
            { "id": 7, "name": "", "displayName": "" }, { "id": 8, "name": "tom", "displayName": "Tommy" }, { "id": 7 },
        ], "nextPageCursor": "c2" });
        let people = read_batch(&v);
        assert_eq!((names(&people.items), people.next.as_deref()), (vec![(7, "", ""), (8, "tom", "Tommy")], Some("c2")));
        for none in [json!({ "nextPageCursor": null }), json!({ "nextPageCursor": "" }), json!({})] {
            assert_eq!(read_batch(&none), Batch::default());
        }
    }

    #[test]
    fn whoever_hides_looks_offline() {
        for (code, doing) in [
            (json!(0), Doing::Offline), (json!(1), Doing::Online), (json!(2), Doing::Playing), (json!(3), Doing::Building),
            (json!(4), Doing::Offline), (json!(255), Doing::Offline), (json!(null), Doing::Offline),
        ] {
            assert_eq!(read_doing(&code), doing, "{code}");
        }
    }

    #[test]
    fn the_busiest_friends_come_first() {
        let doing = [Doing::Offline, Doing::Building, Doing::Playing, Doing::Online, Doing::Playing];
        let friend = |(doing, id)| Player { now: Now { doing, ..Default::default() }, ..user(id, "", "") };
        let mut friends: Vec<Player> = doing.into_iter().zip(1..).map(friend).collect();
        busiest_first(&mut friends);
        assert_eq!(friends.iter().map(|u| u.id).collect::<Vec<_>>(), [3, 5, 4, 2, 1]);
    }

    #[test]
    fn a_failed_later_page_is_an_error_but_a_first_one_has_a_reserve() {
        let _a = fake::answers(|a| match a.url {
            u if !u.contains("find%20me%20") => None,
            u if u.contains("omni-search") => fake::refuse(429, ""),
            "https://users.roblox.com/v1/users/search?keyword=find%20me%2071&limit=25" => {
                fake::ok(json!({ "data": [{ "id": 7_200_001, "name": "me", "displayName": "Me" }] }))
            }
            _ => None,
        });
        let first = find_players(" find me 71 ", None, "s", None).unwrap();
        assert_eq!((names(&first.items), first.next), (vec![(7_200_001, "me", "Me")], None));
        assert_eq!(find_players("find me 71", Some("c"), "s", None).unwrap_err(), "HTTP 429");
        assert!(find_players("  ", None, "s", None).unwrap().items.is_empty());
        assert_ne!(find_players("find me 72", None, "s", None).unwrap_err(), "HTTP 429", "the reserve's own error");
    }

    #[test]
    fn a_failed_friends_request_is_an_error() {
        let _a = fake::answers(|a| match a.url {
            "https://friends.roblox.com/v1/users/7200010/friends" => fake::refuse(500, ""),
            "https://friends.roblox.com/v1/users/7200011/friends" => fake::ok(json!({ "data": [] })),
            "https://friends.roblox.com/v1/users/7200012/friends" => fake::ok(json!({ "data": [] })),
            "https://friends.roblox.com/v1/users/7200012/friends/find?limit=50" => {
                fake::ok(json!({ "PageItems": [{ "id": 7_200_013 }, { "id": 7_200_014 }] }))
            }
            "https://users.roblox.com/v1/users" if a.body == json!({ "userIds": [7_200_013, 7_200_014], "excludeBannedUsers": true }) => {
                fake::ok(json!({ "data": [{ "id": 7_200_014, "name": "ann" }] }))
            }
            _ => None,
        });
        assert_eq!(friends_of(7_200_010, None).unwrap_err(), "HTTP 500");
        assert_eq!(friends_of(7_200_011, None).unwrap(), [], "nobody has to have friends");
        assert_eq!(names(&friends_of(7_200_012, None).unwrap()), [(7_200_014, "ann", "ann")]);
    }

    #[test]
    fn nobody_ends_up_nameless_and_nothing_is_asked_twice() {
        if DEMO {
            return;
        }
        let _a = fake::answers(|a| match a.url {
            "https://friends.roblox.com/v1/my/friends/requests?sortOrder=Desc&limit=100&cursor=c1" if a.cookie == Some("requests") => {
                fake::ok(json!({ "data": [{ "id": 7_200_020, "name": "" }], "nextPageCursor": " c2 " }))
            }
            "https://users.roblox.com/v1/users" if a.body["userIds"] == json!([7_200_020]) => {
                assert_eq!((a.cookie, &a.body["excludeBannedUsers"]), (None, &json!(false)));
                fake::ok(json!({ "data": [{ "id": 7_200_020, "name": "lea", "displayName": "Lea!" }] }))
            }
            "https://presence.roblox.com/v1/presence/users" if a.cookie == Some("requests") => {
                fake::ok(json!({ "userPresences": [{ "userId": 7_200_020, "userPresenceType": 1 }] }))
            }
            _ => None,
        });
        let people = friend_requests(Some("c1"), "requests").unwrap();
        assert_eq!((names(&people.items), people.items[0].now.doing), (vec![(7_200_020, "lea", "Lea!")], Doing::Online));
        assert_eq!(people.next.as_deref(), Some("c2"));
    }

    #[test]
    fn friendships_are_asked_for_and_answered() {
        if DEMO {
            return;
        }
        let _a = fake::answers(|a| {
            let what = a.url.strip_prefix("https://friends.roblox.com/v1/users/7200030/")?;
            assert_eq!((a.method, a.cookie), ("POST", Some("me")));
            match what {
                "request-friendship" => {
                    assert_eq!(a.body, json!({ "friendshipOriginSourceType": 0 }));
                    fake::refuse(400, r#"{"errors":[{"message":"Already friends."}]}"#)
                }
                "accept-friend-request" | "decline-friend-request" => fake::ok(json!({})),
                _ => None,
            }
        });
        assert_eq!(ask_to_be_friends(7_200_030, "me").unwrap_err(), "Already friends.");
        assert!([true, false].iter().all(|yes| answer_friend_request(7_200_030, *yes, "me").is_ok()));
    }
}
