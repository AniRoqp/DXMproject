// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Addresses of pictures: faces, items, badges and game cards. The pictures themselves are loaded
//! by `images`.

use std::collections::HashMap;
use std::thread;
use std::time::Duration;

use serde_json::Value;

use super::http::{Call, Fail};
use super::text::{first_text, id_of, joined, list};

/// How many games one request for card pictures may name.
pub const THUMB_BATCH: usize = 50;

/// What to draw, as the thumbnail service calls it, with the name of the list of ids.
pub(super) const HEADSHOT: &str = "users/avatar-headshot?userIds";
pub(super) const FULL_BODY: &str = "users/avatar?userIds";
pub(super) const OUTFIT: &str = "users/outfits?userOutfitIds";
pub(super) const ITEM: &str = "assets?assetIds";
pub(super) const BUNDLE: &str = "bundles/thumbnails?bundleIds";
pub(super) const BADGE: &str = "badges/icons?badgeIds";

fn ask(what: &str, ids: &[u64], size: &str) -> Result<Value, Fail> {
    Call::get("thumbnails", format!("v1/{what}={}&size={size}&format=Png&isCircular=false", joined(ids))).json()
}

/// Id to address. Pictures that are still being drawn have no address and are left out.
fn read(v: &Value) -> HashMap<u64, String> {
    let one = |p: &Value| Some((id_of(&p["targetId"])?, first_text([&p["imageUrl"]])));
    list(v, "data").filter_map(one).filter(|(_, url)| !url.is_empty()).collect()
}

/// Any number of pictures of one kind. Those that can't be had are missing.
pub(super) fn pictures(what: &str, ids: &[u64], size: &str) -> HashMap<u64, String> {
    ids.chunks(50).flat_map(|ids| read(&ask(what, ids, size).unwrap_or_default())).collect()
}

/// One picture, or an empty text.
pub(super) fn picture(what: &str, id: u64, size: &str) -> String {
    pictures(what, &[id], size).remove(&id).unwrap_or_default()
}

/// Square pictures of items.
pub fn fetch_asset_thumbs(ids: &[u64]) -> HashMap<u64, String> {
    pictures(ITEM, ids, "150x150")
}

fn of_games(path: &str, ids: &[u64], more: &str) -> Result<Value, Fail> {
    Call::get("thumbnails", format!("v1/games/{path}?universeIds={}&{more}&format=Webp&isCircular=false", joined(ids))).json()
}

pub(super) fn game_icons(ids: &[u64]) -> Result<HashMap<u64, String>, Fail> {
    of_games("icons", ids, "returnPolicy=PlaceHolder&size=256x256").map(|v| read(&v))
}

fn game_scenes(ids: &[u64]) -> Result<HashMap<u64, String>, Fail> {
    of_games("multiget/thumbnails", ids, "countPerUniverse=1&defaults=true&size=480x270").map(|v| read_scenes(&v))
}

fn read_scenes(v: &Value) -> HashMap<u64, String> {
    let one = |g: &Value| Some((id_of(&g["universeId"])?, first_text([&g["thumbnails"][0]["imageUrl"]])));
    list(v, "data").filter_map(one).filter(|(_, url)| !url.is_empty()).collect()
}

/// Nothing else asks for these soon, and a failure leaves up to 50 cards empty.
fn insist(ask: fn(&[u64]) -> Result<HashMap<u64, String>, Fail>, ids: &[u64]) -> HashMap<u64, String> {
    ask(ids)
        .or_else(|_| {
            thread::sleep(Duration::from_millis(700));
            ask(ids)
        })
    .unwrap_or_default()
}

/// The wide pictures of up to `THUMB_BATCH` games.
pub fn wide_covers(ids: &[u64]) -> HashMap<u64, String> {
    insist(game_scenes, ids)
}

/// The square pictures of up to `THUMB_BATCH` games.
pub fn icon_covers(ids: &[u64]) -> HashMap<u64, String> {
    insist(game_icons, ids)
}

/// The new full-body picture and headshot after the avatar changed. `shown` has the addresses on
/// screen in the same order.
pub fn fetch_user_renders(user: u64, shown: [&str; 2]) -> [String; 2] {
    let kinds = [(FULL_BODY, "720x720"), (HEADSHOT, "150x150")];
    let ask = |i: usize| read_finished(&ask(kinds[i].0, &[user], kinds[i].1).unwrap_or_default());
    until_new(shown, Duration::from_millis(1200), ask)
}

fn read_finished(v: &Value) -> Option<String> {
    let first = &v["data"][0];
    (first["state"] == "Completed").then(|| first_text([&first["imageUrl"]])).filter(|url| !url.is_empty())
}

/// Roblox needs some seconds to draw and hands out the old pictures meanwhile, as if nothing had
/// happened. Only a new address tells that there is a new picture.
fn until_new(shown: [&str; 2], pause: Duration, mut ask: impl FnMut(usize) -> Option<String>) -> [String; 2] {
    let mut latest = [String::new(), String::new()];
    for round in 0..10 {
        if round > 0 {
            thread::sleep(pause);
        }
        let mut waiting = false;
        for (i, url) in latest.iter_mut().enumerate() {
            let is_old = |url: &str| url.is_empty() || url == shown[i];
            if is_old(url) {
                *url = ask(i).unwrap_or(std::mem::take(url));
                waiting |= is_old(url);
            }
        }
        if !waiting {
            break;
        }
    }
    latest
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::http::fake;
    use super::*;

    #[test]
    fn pictures_without_an_address_are_left_out() {
        let v = json!({ "data": [
            { "targetId": 8, "state": "Completed", "imageUrl": "https://t.example/8" },
            { "targetId": 7, "state": "Pending", "imageUrl": null },
            { "targetId": 6, "imageUrl": "" }, { "imageUrl": "https://t.example/0" }, 5,
        ] });
        assert_eq!(read(&v), HashMap::from([(8, "https://t.example/8".to_owned())]));

        let scenes = json!({ "data": [
            { "universeId": 8, "thumbnails": [{ "state": "Completed", "imageUrl": "https://t.example/w8" }] },
            { "universeId": 9, "thumbnails": [] },
            { "universeId": 10, "thumbnails": [{ "state": "Pending", "imageUrl": null }] },
            { "universeId": 11, "thumbnails": [{ "state": "Completed", "imageUrl": "" }] },
        ] });
        assert_eq!(read_scenes(&scenes), HashMap::from([(8, "https://t.example/w8".to_owned())]));
    }

    #[test]
    fn many_pictures_are_asked_for_in_batches() {
        let _a = fake::answers(|a| {
            let ids = a.url.strip_prefix("https://thumbnails.roblox.com/v1/assets?assetIds=")?;
            let ids: Vec<u64> = ids.strip_suffix("&size=150x150&format=Png&isCircular=false")?.split(',').map(|n| n.parse().unwrap()).collect();
            if !ids.iter().all(|id| (7_000_000..7_000_120).contains(id)) {
                return None;
            }
            assert!(ids.len() <= 50);
            // The second batch fails, and only that one is missing.
            if ids.contains(&7_000_050) {
                return fake::refuse(500, "");
            }
            fake::ok(json!({ "data": ids.iter().map(|id| json!({ "targetId": id, "imageUrl": format!("u{id}") })).collect::<Vec<_>>() }))
        });
        let ids: Vec<u64> = (7_000_000..7_000_120).collect();
        let found = fetch_asset_thumbs(&ids);
        assert_eq!(found.len(), 70);
        assert_eq!(found[&7_000_110], "u7000110");
        assert!(fetch_asset_thumbs(&[]).is_empty());
    }

    #[test]
    fn card_pictures_get_a_second_chance() {
        let tries = std::sync::atomic::AtomicUsize::new(0);
        let _a = fake::answers(move |a| {
            let wanted = "https://thumbnails.roblox.com/v1/games/icons?universeIds=7100001&returnPolicy=PlaceHolder&size=256x256&format=Webp&isCircular=false";
            (a.url == wanted).then(|| match tries.fetch_add(1, std::sync::atomic::Ordering::SeqCst) {
                0 => fake::lost(),
                _ => fake::ok(json!({ "data": [{ "targetId": 7_100_001, "imageUrl": "i" }] })).unwrap(),
            })
        });
        assert_eq!(icon_covers(&[7_100_001]), HashMap::from([(7_100_001, "i".to_owned())]));
    }

    #[test]
    fn new_renders_are_waited_for() {
        let answers = [[Some("A"), None], [Some("B"), Some("H")], [None, Some("H2")]];
        let mut asked = Vec::new();
        let mut round = [0, 0];
        let out = until_new(["A", "H"], Duration::ZERO, |i| {
            asked.push(i);
            round[i] += 1;
            answers[round[i] - 1][i].map(str::to_owned)
        });
        assert_eq!(out, ["B", "H2"]);
        assert_eq!(asked, [0, 1, 0, 1, 1], "a new picture is not asked for again");

        let mut asked = 0;
        let same = until_new(["A", "H"], Duration::ZERO, |i| {
            asked += 1;
            Some(["A", "H"][i].to_owned())
        });
        assert_eq!((same, asked), (["A".to_owned(), "H".to_owned()], 20));
        assert_eq!(until_new(["A", "H"], Duration::ZERO, |_| None), ["", ""]);
    }

    #[test]
    fn only_finished_renders_count() {
        let v = |state: &str| json!({ "data": [{ "targetId": 1, "state": state, "imageUrl": "x" }] });
        assert_eq!(read_finished(&v("Completed")).as_deref(), Some("x"));
        assert_eq!(read_finished(&v("Pending")), None);
        assert_eq!(read_finished(&Value::Null), None);
    }
}
