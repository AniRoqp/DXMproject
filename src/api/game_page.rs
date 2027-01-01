// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The page of one game: its facts, pictures and preview video, and the player's own vote.

use std::thread;

use serde_json::{json, Value};

use super::http::{Call, SITE, done, session};
use super::pictures::{pictures, ITEM};
use super::text::{first_text, flag, id_of, list, loose_number, number, short_date, str_of};
use crate::types::{Chat, Dates, Gallery, GameFacts, Genre, Maturity, Opinion, Outcome, Vote};
use crate::video_preview::{decode_webm, DecodedPreviewVideo};

/// Previews play on a card about this wide, so more pixels would only cost memory.
pub const PREVIEW_WIDTH: usize = 320;
/// Whole clips have 10 to 40 MB. Only the first five seconds are played, and they fit in this.
const PREVIEW_MAX_BYTES: u64 = 4 << 20;

/// Everything about a game but its passes and servers. What Roblox doesn't answer stays unknown.
pub fn game_facts(universe: u64, cookie: Option<&str>) -> GameFacts {
    let cookie = session(cookie);
    // Only an account has a vote, and only to an account Roblox says whether voice chat is on.
    let own = |host: &str, path: String| {
        cookie.and_then(|c| Call::get(host, path).account(c).json().ok()).unwrap_or_default()
    };
    thread::scope(|s| {
        let facts = s.spawn(|| Call::get("games", format!("v1/games?universeIds={universe}")).cookie(cookie).json());
        let age = s.spawn(|| {
            let path = "experience-guidelines-api/experience-guidelines/get-age-recommendation";
            Call::ask("apis", path, json!({ "universeId": universe })).json()
        });
        let voice = s.spawn(|| own("voice", format!("v1/settings/universe/{universe}")));
        let vote = s.spawn(|| own("games", format!("v1/games/{universe}/votes/user")));
        let gallery = s.spawn(|| {
            let (clip, images) = media_of(universe);
            let mut found = pictures(ITEM, &images, "768x432");
            Gallery { pictures: images.iter().filter_map(|id| found.remove(id)).collect(), clip }
        });

        let (facts, voice, vote) = (done(facts).unwrap_or_default(), done(voice), done(vote));
        let game = &facts["data"][0];
        GameFacts {
            chat: read_chat(&voice),
            maturity: read_age(&done(age).unwrap_or_default()),
            mine: Opinion {
                // Without an account this is no for everybody, which says nothing.
                favorite: cookie.and_then(|_| game["isFavoritedByUser"].as_bool()),
                vote: read_vote(&vote["userVote"]),
                may_vote: flag(&vote["canVote"]),
            },
            gallery: done(gallery),
            ..read_facts(universe, game)
        }
    })
}

fn read_facts(universe: u64, game: &Value) -> GameFacts {
    let date = |key: &str| short_date(&str_of(&game[key]));
    GameFacts {
        universe,
        creator_verified: flag(&game["creator"]["hasVerifiedBadge"]),
        genre: Genre {
            main: first_text([&game["genre_l1"], &game["genre"], &json!("All")]),
            sub: str_of(&game["genre_l2"]),
        },
        dates: Dates { created: date("created"), updated: date("updated") },
        visits: number(&game["visits"]),
        favorites: number(&game["favoritedCount"]),
        server_size: number(&game["maxPlayers"]),
        ..Default::default()
    }
}

fn read_chat(v: &Value) -> Chat {
    Chat { voice: v["isUniverseEnabledForVoice"].as_bool(), camera: v["isUniverseEnabledForCamera"].as_bool() }
}

fn read_vote(v: &Value) -> Option<Vote> {
    v.as_bool().map(|up| if up { Vote::Up } else { Vote::Down })
}

fn read_age(v: &Value) -> Maturity {
    let details = &v["ageRecommendationDetails"];
    let name = &details["summary"]["ageRecommendation"];
    let label = match (first_text([&name["displayNameWithHeaderShort"]]), name["displayName"].as_str()) {
        (none, Some(name)) if none.is_empty() && !name.is_empty() => format!("Maturity: {name}"),
        (label, _) => label,
    };
    let contains = list(details, "descriptorUsages").filter(|d| flag(&d["contains"]));
    let reasons: Vec<&str> = contains.filter_map(|d| d["descriptor"]["displayName"].as_str()).collect();
    Maturity { label, reasons: reasons.join(", ") }
}

/// The id of the preview video and of the first pictures.
fn media_of(universe: u64) -> (Option<u64>, Vec<u64>) {
    read_media(&Call::get("games", format!("v2/games/{universe}/media")).json().unwrap_or_default())
}

fn read_media(v: &Value) -> (Option<u64>, Vec<u64>) {
    let approved = || list(v, "data").filter(|m| m["approved"] != false);
    let is_video = |m: &&Value| m["assetTypeId"] == 86 || m["assetType"] == "GamePreviewVideo";
    let video = approved().filter(is_video).find_map(|m| loose_number(&m["videoId"]).filter(|id| *id > 0));
    (video, approved().filter_map(|m| id_of(&m["imageId"])).take(8).collect())
}

pub fn clip_of(universe: u64) -> Option<u64> {
    media_of(universe).0
}

/// Downloads a preview video and unpacks it, never wider than `PREVIEW_WIDTH`.
pub fn load_clip(clip: u64, max_width: usize, cookie: Option<&str>) -> Outcome<DecodedPreviewVideo> {
    let wherever = Call::get("assetdelivery", format!("v2/assetId/{clip}")).cookie(cookie).json().unwrap_or_default();
    let file = match first_text([&wherever["locations"][0]["location"]]) {
        none if none.is_empty() => Call::get("assetdelivery", format!("v1/asset/?id={clip}")),
        // A signed address on another host, so the session stays out of it.
        address => Call::read(address),
    };
    let bytes = file.beginning(PREVIEW_MAX_BYTES).map_err(|e| format!("The preview could not be downloaded. {}", e.text))?;
    decode_webm(bytes, max_width.min(PREVIEW_WIDTH))
}

/// `None` takes the vote back.
pub fn send_vote(universe: u64, vote: Option<Vote>, cookie: &str) -> Outcome<()> {
    let body = json!({ "vote": vote.map(|way| way == Vote::Up) });
    let call = Call::post("games", format!("v1/games/{universe}/user-votes"), body).patch();
    call.account(cookie).from_page(SITE).send()?;
    Ok(())
}

pub fn send_favourite(universe: u64, on: bool, cookie: &str) -> Outcome<()> {
    let call = Call::post("games", format!("v1/games/{universe}/favorites"), json!({ "isFavorited": on }));
    call.account(cookie).from_page(SITE).send()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::super::http::{fake, lock};
    use super::*;
    use crate::app::DEMO;

    #[test]
    fn facts_are_read() {
        let read = |v: Value| read_facts(8, &v);
        let e = read(json!({ "id": 8, "creator": { "hasVerifiedBadge": true }, "favoritedCount": 12, "visits": 9000,
            "maxPlayers": 30, "created": "2021-07-04T00:00:00Z", "updated": "bad", "genre": "All", "genre_l1": "Adventure",
            "genre_l2": "Exploration", "isFavoritedByUser": true }));
        let text = |text: &str| text.to_owned();
        assert_eq!(e.dates, Dates { created: Some(text("7/4/2021")), updated: None });
        assert_eq!(e.genre, Genre { main: text("Adventure"), sub: text("Exploration") });
        assert_eq!((e.universe, e.creator_verified, e.favorites, e.visits, e.server_size), (8, true, 12, 9000, 30));

        assert_eq!(read(json!({ "genre_l1": "", "genre": "Comedy" })).genre.main, "Comedy");
        let all = Genre { main: text("All"), ..Default::default() };
        assert_eq!(read(json!({ "data": [] })["data"][0].clone()), GameFacts { universe: 8, genre: all, ..Default::default() });
    }

    #[test]
    fn the_age_label_is_read() {
        let mut v = json!({ "ageRecommendationDetails": { "summary": { "ageRecommendation": { "displayName": "Mild" } }, "descriptorUsages": [
            { "contains": true, "descriptor": { "displayName": "Mild violence" } },
            { "contains": false, "descriptor": { "displayName": "Blood" } },
            { "contains": true, "descriptor": { "displayName": "Crude humour" } }] } });
        let says = |v: &Value| {
            let Maturity { label, reasons } = read_age(v);
            [label, reasons]
        };
        assert_eq!(says(&v), ["Maturity: Mild", "Mild violence, Crude humour"]);
        v["ageRecommendationDetails"]["summary"]["ageRecommendation"]["displayNameWithHeaderShort"] = json!("Content: Mild");
        assert_eq!(says(&v)[0], "Content: Mild");
        assert_eq!(says(&Value::Null), ["", ""]);
    }

    #[test]
    fn a_vote_is_up_down_or_nothing() {
        let votes = [json!(true), json!(false), Value::Null].map(|v| read_vote(&v));
        assert_eq!(votes, [Some(Vote::Up), Some(Vote::Down), None]);
    }

    #[test]
    fn pictures_and_video_are_told_apart() {
        let v = json!({ "data": [
            { "assetTypeId": 1, "assetType": "Image", "imageId": 31, "approved": true },
            { "assetTypeId": 1, "imageId": 32, "approved": false },
            { "assetTypeId": 86, "videoId": "77", "imageId": null, "approved": true },
            { "assetTypeId": 1, "imageId": 33 },
        ] });
        assert_eq!(read_media(&v), (Some(77), vec![31, 33]));
        assert_eq!(read_media(&json!({ "data": [{ "assetTypeId": 86, "videoId": 0 }] })), (None, vec![]));
        assert_eq!(read_media(&json!({ "data": [{ "assetType": "GamePreviewVideo", "videoId": 5 }] })), (Some(5), vec![]));
        let many: Vec<Value> = (1..20).map(|id| json!({ "imageId": id })).collect();
        assert_eq!(read_media(&json!({ "data": many })).1.len(), 8);
    }

    #[test]
    fn a_game_page_comes_together() {
        let _a = fake::answers(|a| match a.url {
            "https://games.roblox.com/v1/games?universeIds=7700001" => fake::ok(json!({ "data": [{ "visits": 5, "isFavoritedByUser": false }] })),
            "https://games.roblox.com/v2/games/7700001/media" => {
                fake::ok(json!({ "data": [{ "imageId": 7_700_011 }, { "imageId": 7_700_012 }, { "imageId": 7_700_013 }] }))
            }
            "https://thumbnails.roblox.com/v1/assets?assetIds=7700011,7700012,7700013&size=768x432&format=Png&isCircular=false" => {
                fake::ok(json!({ "data": [{ "targetId": 7_700_013, "imageUrl": "c" }, { "targetId": 7_700_011, "imageUrl": "a" }] }))
            }
            "https://games.roblox.com/v1/games/7700001/votes/user" => {
                assert_eq!(a.cookie, Some("page"));
                fake::ok(json!({ "canVote": true, "userVote": null }))
            }
            "https://voice.roblox.com/v1/settings/universe/7700001" => fake::ok(json!({ "isUniverseEnabledForVoice": true })),
            _ => None,
        });
        let e = game_facts(7_700_001, None);
        assert_eq!((e.visits, e.mine, e.chat), (5, Opinion::default(), Chat::default()));
        assert_eq!(e.gallery.pictures, ["a", "c"], "in the order of the page");
        if !DEMO {
            let e = game_facts(7_700_001, Some("page"));
            assert_eq!(e.mine, Opinion { favorite: Some(false), vote: None, may_vote: true });
            assert_eq!(e.chat, Chat { voice: Some(true), camera: None });
        }
    }

    #[test]
    fn a_video_that_is_nowhere_is_an_error() {
        let _a = fake::answers(|a| match a.url {
            "https://assetdelivery.roblox.com/v2/assetId/7700021" => fake::ok(json!({ "locations": [{ "location": "https://v.example/7700021" }] })),
            "https://v.example/7700021" => {
                assert_eq!(a.cookie, None, "the session must not leave Roblox");
                fake::refuse(410, "")
            }
            "https://assetdelivery.roblox.com/v1/asset/?id=7700022" => fake::refuse(404, ""),
            _ => None,
        });
        let says = |id| load_clip(id, 360, Some("video")).err().unwrap();
        assert!(says(7_700_021).ends_with("HTTP 410"));
        assert!(says(7_700_022).ends_with("HTTP 404"));
    }

    #[test]
    fn votes_and_favourites_are_sent() {
        if DEMO {
            return;
        }
        static SENT: Mutex<Vec<String>> = Mutex::new(Vec::new());
        let _a = fake::answers(|a| {
            let what = a.url.strip_prefix("https://games.roblox.com/v1/games/7700031/")?;
            lock(&SENT).push(format!("{} {what} {}", a.method, a.body));
            if a.body["vote"] == false { fake::refuse(403, r#"{"errors":[{"message":"Play it first."}]}"#) } else { fake::ok(json!({})) }
        });
        send_vote(7_700_031, Some(Vote::Up), "me").unwrap();
        send_vote(7_700_031, None, "me").unwrap();
        assert_eq!(send_vote(7_700_031, Some(Vote::Down), "me").unwrap_err(), "Play it first.");
        send_favourite(7_700_031, true, "me").unwrap();
        assert_eq!(*lock(&SENT), [
            r#"PATCH user-votes {"vote":true}"#, r#"PATCH user-votes {"vote":null}"#, r#"PATCH user-votes {"vote":false}"#,
            r#"POST favorites {"isFavorited":true}"#,
        ]);
    }
}
