// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What the Store and Servers tabs of a game page list.

use serde_json::Value;

use super::http::{page, Call};
use super::pictures::fetch_asset_thumbs;
use super::text::{distinct, filled, first_text, flag, id_of, list, number, str_of};
use crate::types::{Batch, GamePass, Offer, Outcome, Seats, Server};

pub fn passes_of(universe: u64, cookie: Option<&str>) -> Outcome<Vec<GamePass>> {
    let path = format!("game-passes/v1/universes/{universe}/game-passes?passView=Full&pageSize=50");
    let passes = read_passes(&Call::get("apis", path).cookie(cookie).json()?);
    let pictures = fetch_asset_thumbs(&distinct(passes.iter().map(|(_, icon)| *icon)));
    let with_picture = |(pass, icon)| GamePass { picture: pictures.get(&icon).cloned().unwrap_or_default(), ..pass };
    Ok(passes.into_iter().map(with_picture).collect())
}

/// Passes, each with the id of its picture, 0 if it has none.
fn read_passes(v: &Value) -> Vec<(GamePass, u64)> {
    let one = |p: &Value| {
        let pass = GamePass {
            id: id_of(&p["id"])?,
            name: first_text([&p["displayName"], &p["name"]]),
            about: str_of(&p["displayDescription"]),
            picture: String::new(),
            offer: read_offer(p),
        };
        Some((pass, number(&p["displayIconImageAssetId"])))
    };
    list(v, "gamePasses").filter_map(one).collect()
}

fn read_offer(p: &Value) -> Offer {
    match p["price"].as_u64() {
        _ if flag(&p["isOwned"]) => Offer::Owned,
        Some(price) if flag(&p["isForSale"]) => Offer::ForSale(price),
        _ => Offer::NotForSale,
    }
}

/// Public servers of a place, the fullest first. Roblox allows few of these requests.
pub fn servers_of(place: u64, after: Option<&str>, cookie: Option<&str>, hide_full: bool) -> Outcome<Batch<Server>> {
    let path = format!("v1/games/{place}/servers/Public?sortOrder=Desc&limit=100&excludeFullGames={hide_full}");
    Ok(read_servers(&Call::get("games", page(path, "cursor", after)).cookie(cookie).json()?))
}

fn read_servers(v: &Value) -> Batch<Server> {
    let one = |s: &Value| {
        let seats = Seats { taken: number(&s["playing"]), all: number(&s["maxPlayers"]) };
        Some(Server { job: filled(&s["id"])?, seats, ping: s["ping"].as_u64(), fps: s["fps"].as_f64() })
    };
    Batch { items: list(v, "data").filter_map(one).collect(), next: filled(&v["nextPageCursor"]) }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::http::fake;
    use super::*;

    #[test]
    fn passes_are_listed_with_their_pictures() {
        let _a = fake::answers(|a| match a.url {
            "https://apis.roblox.com/game-passes/v1/universes/7800001/game-passes?passView=Full&pageSize=50" => fake::ok(json!({ "gamePasses": [
                { "id": 5, "name": "vip_old", "displayName": "VIP", "displayDescription": "Gold name", "price": 250, "isForSale": true, "isOwned": false, "displayIconImageAssetId": 7_800_700 },
                { "id": 6, "name": "Trail", "displayName": "", "price": null, "isForSale": false },
                { "name": "broken" },
            ] })),
            "https://thumbnails.roblox.com/v1/assets?assetIds=7800700&size=150x150&format=Png&isCircular=false" => {
                fake::ok(json!({ "data": [{ "targetId": 7_800_700, "imageUrl": "vip" }] }))
            }
            _ => None,
        });
        let text = |p: &GamePass| format!("{} {} {:?} {}", p.name, p.about, p.offer, p.picture);
        let passes = passes_of(7_800_001, None).unwrap();
        assert_eq!(passes.iter().map(text).collect::<Vec<_>>(), ["VIP Gold name ForSale(250) vip", "Trail  NotForSale "]);
        assert!(passes_of(7_800_002, None).is_err());
    }

    #[test]
    fn a_pass_is_owned_for_sale_or_neither() {
        for (price, for_sale, owned, offer) in [
            (Some(50), true, true, Offer::Owned),
            (Some(50), false, false, Offer::NotForSale),
            (Some(1234), true, false, Offer::ForSale(1234)),
            (None, true, false, Offer::NotForSale),
            (Some(0), true, false, Offer::ForSale(0)),
        ] {
            let pass = json!({ "price": price, "isForSale": for_sale, "isOwned": owned });
            assert_eq!(read_offer(&pass), offer, "{pass}");
        }
    }

    #[test]
    fn servers_are_listed() {
        let _a = fake::answers(|a| match a.url {
            "https://games.roblox.com/v1/games/7800010/servers/Public?sortOrder=Desc&limit=100&excludeFullGames=true&cursor=n%202" => fake::ok(json!({
                "data": [
                    { "id": "a-1", "playing": 8, "maxPlayers": 10, "ping": 64, "fps": 59.9 },
                    { "id": "b-2", "playing": 3, "maxPlayers": 10 },
                    { "playing": 1 },
                ],
                "nextPageCursor": " n3 ",
            })),
            "https://games.roblox.com/v1/games/7800010/servers/Public?sortOrder=Desc&limit=100&excludeFullGames=false" => fake::refuse(429, ""),
            _ => None,
        });
        let servers = servers_of(7_800_010, Some("n 2"), None, true).unwrap();
        let text = |s: &Server| format!("{} {}/{} {:?} {:?}", s.job, s.seats.taken, s.seats.all, s.ping, s.fps);
        assert_eq!(servers.items.iter().map(text).collect::<Vec<_>>(), ["a-1 8/10 Some(64) Some(59.9)", "b-2 3/10 None None"]);
        assert_eq!(servers.next.as_deref(), Some("n3"));
        assert_eq!(servers_of(7_800_010, None, None, false).unwrap_err(), "HTTP 429");
    }
}
