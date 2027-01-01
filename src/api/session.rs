// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Who is signed in, with everything about them that stays on screen.

use std::thread;

use super::http::{done, Call, SESSION_EXPIRED};
use super::people::{enrich_users, friends_of, read_user};
use super::pictures::{picture, FULL_BODY};
use super::profile::count;
use crate::types::{Doing, Me, Outcome, Player};

pub(super) fn who_am_i(cookie: &str) -> Outcome<Player> {
    let v = Call::get("users", "v1/users/authenticated").account(cookie).json()?;
    read_user(&v).ok_or_else(|| SESSION_EXPIRED.to_owned())
}

/// The account behind a session, and its friends. Ask `signed_out` about an error before doing
/// anything to the saved session.
///
/// Friends who can't be fetched are an error too, as the app would take an empty list at its word.
pub fn account_behind(cookie: &str) -> Outcome<(Me, Vec<Player>)> {
    let mut player = who_am_i(cookie)?;
    let id = player.id;
    thread::scope(|s| {
        let friends = s.spawn(|| friends_of(id, Some(cookie)));
        let how_many = s.spawn(|| count(id, "friends"));
        let body = s.spawn(|| picture(FULL_BODY, id, "720x720"));
        let robux = s.spawn(|| robux_of(id, cookie));
        enrich_users(std::slice::from_mut(&mut player), None);
        player.now.doing = Doing::Online;
        let me = Me { player, body: done(body), friends: done(how_many), robux: done(robux) };
        Ok((me, done(friends)?))
    })
}

/// Two addresses for the same number, in case Roblox closes one.
fn robux_of(user: u64, cookie: &str) -> Option<u64> {
    let ask = |path: &str| Call::get("economy", path).account(cookie).json().ok()?["robux"].as_u64();
    ask(&format!("v1/users/{user}/currency")).or_else(|| ask("v1/user/currency"))
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::super::http::{fake, signed_out};
    use super::*;
    use crate::app::DEMO;

    #[test]
    fn the_account_comes_with_its_friends() {
        if DEMO {
            return;
        }
        let _a = fake::answers(|a| match (a.url, a.cookie) {
            ("https://users.roblox.com/v1/users/authenticated", Some("mika")) => {
                fake::ok(json!({ "id": 7_900_042, "name": "mika", "displayName": "", "hasVerifiedBadge": true }))
            }
            ("https://users.roblox.com/v1/users", None) if a.body["userIds"] == json!([7_900_042]) => {
                fake::ok(json!({ "data": [{ "id": 7_900_042, "name": "mika", "displayName": "", "hasVerifiedBadge": true }] }))
            }
            ("https://friends.roblox.com/v1/users/7900042/friends", Some("mika")) => {
                fake::ok(json!({ "data": [{ "id": 7_900_043, "name": "tom" }] }))
            }
            ("https://friends.roblox.com/v1/users/7900042/friends/count", None) => fake::ok(json!({ "count": 1 })),
            ("https://economy.roblox.com/v1/user/currency", Some("mika")) => fake::ok(json!({ "robux": 15 })),
            _ => None,
        });
        let (me, friends) = account_behind("mika").unwrap();
        let who = &me.player;
        assert_eq!((who.id, who.names.user.as_str(), who.names.shown.as_str()), (7_900_042, "mika", "mika"));
        assert_eq!((who.verified, who.now.doing, me.friends, me.robux), (true, Doing::Online, 1, Some(15)));
        assert_eq!((friends.len(), friends[0].names.shown.as_str(), me.body.as_str()), (1, "tom", ""));
    }

    #[test]
    fn only_a_refused_session_signs_out() {
        if DEMO {
            assert!(!signed_out(&account_behind("demo").unwrap_err()));
            return;
        }
        let _a = fake::answers(|a| match (a.url, a.cookie?) {
            ("https://users.roblox.com/v1/users/authenticated", who) => match who {
                "old" => fake::refuse(401, ""),
                "empty" => fake::ok(json!({ "errors": [{ "code": 0 }] })),
                "odd" => fake::refuse(403, ""),
                "busy" => fake::refuse(429, ""),
                "friendless" => fake::ok(json!({ "id": 7_900_050, "name": "ann" })),
                _ => None,
            },
            ("https://friends.roblox.com/v1/users/7900050/friends", "friendless") => fake::refuse(500, ""),
            _ => None,
        });
        let says = |cookie| {
            let e = account_behind(cookie).unwrap_err();
            (signed_out(&e), e)
        };
        assert_eq!(says("old"), (true, "HTTP 401".to_owned()));
        assert_eq!(says("empty"), (true, SESSION_EXPIRED.to_owned()));
        assert_eq!(says("odd"), (false, "HTTP 403".to_owned()));
        assert_eq!(says("busy"), (false, "HTTP 429".to_owned()));
        assert_eq!(says("friendless"), (false, "HTTP 500".to_owned()), "a failure is not an empty list");
        assert!(!says("offline").0);
    }

    #[test]
    fn robux_come_from_either_address() {
        if DEMO {
            return;
        }
        let _a = fake::answers(|a| {
            let second = a.url == "https://economy.roblox.com/v1/user/currency";
            let first = a.url == "https://economy.roblox.com/v1/users/7900060/currency";
            (first || second).then_some(())?;
            fake::ok(match (a.cookie?, second) {
                ("none left", false) => json!({ "robux": 0 }),
                ("second only", true) => json!({ "robux": 7 }),
                ("as text", _) => json!({ "robux": "15" }),
                ("second only" | "unknown", _) => json!({ "robux": Value::Null }),
                _ => return None,
            })
        });
        let robux = |cookie| robux_of(7_900_060, cookie);
        assert_eq!([robux("none left"), robux("second only"), robux("as text"), robux("unknown")], [Some(0), Some(7), None, None]);
    }
}
