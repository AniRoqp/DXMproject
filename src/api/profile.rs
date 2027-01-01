// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! A player's profile page, the own one included.

use std::thread;

use serde_json::{json, Value};

use super::avatar::worn_by;
use super::games::{favourites, games_by_places, games_by_universe, universes};
use super::http::{Call, SITE, done, session};
use super::people::add_faces;
use super::pictures::{picture, pictures, BADGE, FULL_BODY, HEADSHOT};
use super::text::{day_of, filled, flag, id_of, list, number, str_of};
use crate::types::{Badge, Circle, Outcome, Player, Profile, TheirGames};

/// How many `friends`, `followers` or `followings` a player has; 0 when Roblox doesn't say.
pub(super) fn count(user: u64, of: &str) -> u64 {
    let v = Call::get("friends", format!("v1/users/{user}/{of}/count")).json();
    number(&v.unwrap_or_default()["count"])
}

/// Everything a profile page shows. Only the player themself is needed; what else fails is empty.
pub fn profile_of(mut player: Player, cookie: Option<String>) -> Outcome<Profile> {
    let (id, cookie) = (player.id, session(cookie.as_deref()));
    let about = Call::get("users", format!("v1/users/{id}")).json()?;
    let profile = read_about(&about, &mut player);

    Ok(thread::scope(|s| {
        let [friends, followers, following] =
            ["friends", "followers", "followings"].map(|of| s.spawn(move || count(id, of)));
        let large = s.spawn(|| picture(HEADSHOT, id, "420x420"));
        let body = s.spawn(|| picture(FULL_BODY, id, "720x720"));
        let made = s.spawn(|| {
            let made = universes(&format!("v2/users/{id}/games?accessFilter=2&limit=12"), None);
            games_by_universe(&made.unwrap_or_default())
        });
        let liked = s.spawn(|| {
            let ask = |cookie| favourites(id, "accessFilter=2&sortOrder=Desc&limit=12", cookie);
            // Most players' favourites are public, so a session that is refused is no reason to stop.
            let liked = ask(cookie).or_else(|e| if cookie.is_some() { ask(None) } else { Err(e) });
            games_by_universe(&liked.unwrap_or_default())
        });
        let badges = s.spawn(|| badges_of(id));
        let worn = s.spawn(|| worn_by(id, cookie));

        add_faces(std::slice::from_mut(&mut player), cookie);
        let playing = player.now.place.and_then(|place| games_by_places(&[place]).pop());
        let large = done(large);
        if !large.is_empty() {
            player.face = large;
        }
        Profile {
            player,
            circle: Circle { friends: done(friends), followers: done(followers), following: done(following) },
            body: done(body),
            games: TheirGames { playing, made: done(made), liked: done(liked) },
            worn: done(worn),
            badges: done(badges),
            ..profile
        }
    }))
}

/// The player's own words and dates. Names Roblox sends replace those the caller knew.
fn read_about(v: &Value, player: &mut Player) -> Profile {
    let names = &mut player.names;
    for (slot, key) in [(&mut names.user, "name"), (&mut names.shown, "displayName")] {
        if let Some(text) = filled(&v[key]) {
            *slot = text;
        }
    }
    if names.shown.is_empty() {
        names.shown.clone_from(&names.user);
    }
    player.verified = flag(&v["hasVerifiedBadge"]);
    Profile { bio: str_of(&v["description"]), joined: day_of(&v["created"]), ..Default::default() }
}

fn badges_of(user: u64) -> Vec<Badge> {
    let v = Call::get("badges", format!("v1/users/{user}/badges?limit=12&sortOrder=Desc")).json();
    let mut badges = read_badges(&v.unwrap_or_default());
    let mut icons = pictures(BADGE, &badges.iter().map(|b| b.id).collect::<Vec<_>>(), "150x150");
    for b in &mut badges {
        b.picture = icons.remove(&b.id).unwrap_or_default();
    }
    badges
}

fn read_badges(v: &Value) -> Vec<Badge> {
    let one = |b: &Value| {
        Some(Badge {
            id: id_of(&b["id"])?,
            name: str_of(&b["name"]),
            about: str_of(&b["description"]),
            picture: String::new(),
            earned: day_of(&b["awardedDate"]),
        })
    };
    list(v, "data").filter_map(one).take(12).collect()
}

/// Saves the "About" text and returns it. Roblox may censor it, which shows after the next visit.
pub fn save_bio(cookie: &str, text: &str) -> Outcome<String> {
    let body = json!({ "description": text });
    match Call::post("users", "v1/users/description", body).account(cookie).from_page(SITE).send()?.status() {
        200 => Ok(text.to_owned()),
        other => Err(format!("HTTP {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::super::http::fake;
    use super::*;
    use crate::app::DEMO;
    use crate::types::Names;

    #[test]
    fn the_head_of_a_profile_is_read() {
        let v = json!({ "id": 7, "name": "lea", "displayName": "Lea!", "description": "hi",
            "created": "2017-05-30T08:00:00Z", "hasVerifiedBadge": true });
        let mut user = Player { id: 7, names: Names::new("old", ""), ..Default::default() };
        let p = read_about(&v, &mut user);
        assert_eq!((p.joined.as_str(), p.bio.as_str()), ("2017-05-30", "hi"));
        assert_eq!((&user.names, user.verified), (&Names::new("lea", "Lea!"), true));

        read_about(&json!({}), &mut user);
        assert_eq!((user.names.user.as_str(), user.verified), ("lea", false), "a missing name is not taken over");
    }

    #[test]
    fn badges_are_read() {
        let v = json!({ "data": [
            { "id": 5, "name": "First", "description": "Won", "awardedDate": "2026-01-02T03:04:05Z" },
            { "name": "broken" }, { "id": 6, "name": "Second" },
        ] });
        let badges = read_badges(&v);
        let text = |b: &Badge| format!("{} {} {}", b.id, b.name, b.earned);
        assert_eq!(badges.iter().map(text).collect::<Vec<_>>(), ["5 First 2026-01-02", "6 Second "]);
    }

    #[test]
    fn only_the_player_is_needed_for_a_profile() {
        let _a = fake::answers(|a| match a.url {
            "https://users.roblox.com/v1/users/7300001" => fake::ok(json!({ "name": "lea" })),
            "https://users.roblox.com/v1/users/7300002" => fake::refuse(404, ""),
            "https://friends.roblox.com/v1/users/7300001/followers/count" => fake::ok(json!({ "count": 9 })),
            "https://thumbnails.roblox.com/v1/users/avatar-headshot?userIds=7300001&size=150x150&format=Png&isCircular=false" => {
                fake::ok(json!({ "data": [{ "targetId": 7_300_001, "imageUrl": "small" }] }))
            }
            _ => None,
        });
        let ask = |id| profile_of(Player { id, names: Names::new("lea", ""), ..Default::default() }, None);
        let p = ask(7_300_001).unwrap();
        assert_eq!((p.circle.followers, p.circle.friends, p.player.face.as_str(), p.badges.len()), (9, 0, "small", 0));
        assert_eq!(ask(7_300_002).unwrap_err(), "HTTP 404");
    }

    #[test]
    fn a_saved_bio_comes_back_as_it_was_sent() {
        if DEMO {
            return;
        }
        let _a = fake::answers(|a| {
            (a.url == "https://users.roblox.com/v1/users/description").then(|| {
                assert_eq!((a.method, a.cookie), ("POST", Some("bio")));
                match a.body["description"].as_str() {
                    Some("fine") => fake::ok(json!({})),
                    Some("odd") => Some(ureq::Response::new(204, "No content", "")),
                    _ => fake::refuse(400, r#"{"message":"Too long."}"#),
                }
                .unwrap()
            })
        });
        assert_eq!(save_bio("bio", "fine").unwrap(), "fine");
        assert_eq!(save_bio("bio", "odd").unwrap_err(), "HTTP 204");
        assert_eq!(save_bio("bio", "long").unwrap_err(), "Too long.");
    }
}
