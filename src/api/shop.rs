// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Roblox's Marketplace: its departments, what is in them, and one item with what is like it.
//! Everything but "owned" is public.

use std::collections::{HashMap, HashSet};
use std::thread;
use std::time::Duration;

use serde_json::{json, Value};

use super::http::{both, page, Call, Fail};
use super::pictures::{pictures, BUNDLE, ITEM, OUTFIT};
use super::text::{enc, filled, flag, id_of, list, new_session_id, number, str_of};
use super::{kind_by_name, par_map};
use crate::shop::{Cost, Department, Inside, Item, Key, Maker, Page, Piece, Query, Style, AVATARS, SELLER, STORE};
use crate::types::Wearable;
use crate::wardrobe::{read_avatar, Fit};

const SALE: &str = "ShopAndAllExperiences";

fn read_departments(v: &Value) -> Vec<Department> {
    fn read(v: &Value, key: &str) -> Vec<Department> {
        list(v, key)
            .filter_map(|d| Some(Department { name: filled(&d["name"])?, id: filled(&d["taxonomy"])?, parts: read(d, "subcategories") }))
            .collect()
    }
    read(v, "categories")
}

fn read_cost(v: &Value) -> Cost {
    let price = [&v["lowestPrice"], &v["price"]].into_iter().find_map(Value::as_u64);
    match v["priceStatus"].as_str() {
        Some("Free") => Cost::Free,
        // Any other word is a reason why it can't be had: off sale, or nobody resells it.
        Some(_) => Cost::NotSold,
        None => price.map_or(Cost::NotSold, |n| if n == 0 { Cost::Free } else { Cost::Robux(n) }),
    }
}

fn read_item(v: &Value) -> Option<Item> {
    let key = Key { id: id_of(&v["id"])?, bundle: v["itemType"] == "Bundle" };
    let name = str_of(&v["name"]);
    let piece = |p: &Value| Some(Piece { id: id_of(&p["id"])?, name: str_of(&p["name"]), kind: number(&p["assetType"]) });
    let parts = || list(v, "bundledItems");
    let pieces = if key.bundle {
        parts().filter(|p| p["type"] == "Asset").filter_map(piece).collect()
    } else {
        vec![Piece { id: key.id, name: name.clone(), kind: number(&v["assetType"]) }]
    };
    let total = number(&v["totalQuantity"]);
    Some(Item {
        key,
        about: filled(&v["description"]).unwrap_or_default(),
        maker: Maker {
            id: number(&v["creatorTargetId"]),
            name: str_of(&v["creatorName"]),
            group: v["creatorType"] == "Group",
            verified: flag(&v["creatorHasVerifiedBadge"]),
        },
        cost: read_cost(v),
        favorites: number(&v["favoriteCount"]),
        stock: (total > 0).then(|| (total, number(&v["unitsAvailableForConsumption"]))),
        in_games_only: v["saleLocationType"].as_str().is_some_and(|place| place != SALE && place != "ShopOnly"),
        pieces,
        outfit: parts().find(|p| p["type"] == "UserOutfit").and_then(|p| id_of(&p["id"])),
        owned: flag(&v["owned"]),
        favorited: None,
        name,
        picture: String::new(),
    })
}

/// Every item once: a page sometimes begins with what the last one ended with.
fn read_items(v: &Value) -> Vec<Item> {
    let mut seen = HashSet::new();
    list(v, "data").filter_map(read_item).filter(|item| seen.insert(item.key)).collect()
}

/// Roblox drops a question now and then instead of answering it.
fn twice<T>(ask: impl Fn() -> Result<T, Fail>) -> Result<T, Fail> {
    ask().or_else(|_| {
        thread::sleep(Duration::from_millis(600));
        ask()
    })
}

pub fn fetch_departments() -> Result<Vec<Department>, String> {
    let mut found = read_departments(&twice(|| Call::get("catalog", "v1/search/navigation-menu-items").json())?);
    if found.is_empty() {
        return Err("Roblox sent no departments.".to_owned());
    }
    // Roblox's own program has it there. Its menu is only about single items.
    found.insert(1, Department { name: "Avatars".to_owned(), id: AVATARS.to_owned(), parts: Vec::new() });
    Ok(found)
}

/// The place of the seller's game that sells things. Nothing while it isn't public.
pub fn fetch_store() -> Result<Option<u64>, String> {
    let path = format!("v2/users/{SELLER}/games?accessFilter=Public&limit=50&sortOrder=Asc");
    let v = twice(|| Call::get("games", &path).json())?;
    let store = list(&v, "data").find(|game| id_of(&game["id"]) == Some(STORE));
    Ok(store.and_then(|game| id_of(&game["rootPlace"]["id"])))
}

/// One page of the shop. The pictures come from `fetch_shop_pictures`.
pub fn search_shop(query: &Query, cursor: Option<&str>) -> Result<Page, String> {
    let path = page(format!("v2/search/items/details?{}", query.text()), "cursor", cursor);
    let v = twice(|| Call::get("catalog", &path).json())?;
    Ok(Page { items: read_items(&v), next: filled(&v["nextPageCursor"]) })
}

/// Where the pictures of these are. What is new is still being drawn, so some are asked for again.
pub fn fetch_shop_pictures(keys: &[Key]) -> HashMap<Key, String> {
    let of = |bundle: bool, missing: &[Key]| {
        let ids: Vec<u64> = missing.iter().filter(|key| key.bundle == bundle).map(|key| key.id).collect();
        let (what, size) = if bundle { (BUNDLE, "420x420") } else { (ITEM, "250x250") };
        pictures(what, &ids, size).into_iter().map(move |(id, url)| (Key { id, bundle }, url)).collect::<Vec<_>>()
    };
    let mut found = HashMap::new();
    let mut missing = keys.to_vec();
    for round in 0..3 {
        if round > 0 {
            thread::sleep(Duration::from_millis(1200));
        }
        let (items, bundles) = both(|| of(false, &missing), || of(true, &missing));
        found.extend(items.into_iter().chain(bundles));
        missing.retain(|key| !found.contains_key(key));
        if missing.is_empty() {
            break;
        }
    }
    found
}

fn with_pictures(items: &mut [Item]) {
    let keys: Vec<Key> = items.iter().map(|item| item.key).collect();
    let mut found = fetch_shop_pictures(&keys);
    for item in items {
        item.picture = found.remove(&item.key).unwrap_or_default();
    }
}

/// One item by its number, and whether the account has it or marked it. `me` is its number.
pub fn fetch_shop_item(key: Key, cookie: Option<&str>, me: Option<u64>) -> Result<Item, String> {
    let kind = if key.bundle { "Bundle" } else { "Asset" };
    let ask = || Call::get("catalog", format!("v1/catalog/items/{}/details?itemType={kind}", key.id)).cookie(cookie).json();
    let marked = || {
        let v = Call::get("catalog", favorite(me?, key)).cookie(Some(cookie?)).json().ok()?;
        Some(v.is_object())
    };
    let (answer, favorited) = both(ask, marked);
    let v = answer.map_err(|e| if matches!(e.code, 400 | 404) { "There is no such item in the shop.".to_owned() } else { e.into() })?;
    let mut item = [read_item(&v).ok_or("Roblox sent nothing about this item.")?];
    with_pictures(&mut item);
    let [item] = item;
    Ok(Item { favorited, ..item })
}

fn favorite(me: u64, key: Key) -> String {
    format!("v1/favorites/users/{me}/{}/{}/favorite", if key.bundle { "bundles" } else { "assets" }, key.id)
}

/// Marks an item as a favourite of the account, or takes that back.
pub fn mark_favorite(key: Key, on: bool, me: u64, cookie: &str) -> Result<(), String> {
    let call = Call::post("catalog", favorite(me, key), json!({})).account(cookie);
    if on { call } else { call.delete() }.send()?;
    Ok(())
}

/// The same items with today's prices, and whether they are owned. What can't be had stays as it is.
pub fn check_items(items: &[Item], cookie: Option<&str>, me: Option<u64>) -> Vec<Item> {
    par_map(items, 6, |item| fetch_shop_item(item.key, cookie, me).unwrap_or_else(|_| item.clone()))
}

/// What people look for that begins like this.
pub fn suggest_words(start: &str) -> Result<Vec<String>, String> {
    let path = format!("autocomplete-avatar/v2/suggest?prefix={}&limit=8&lang=en", enc(start));
    Ok(list(&Call::get("apis", path).json()?, "Data").filter_map(|word| filled(&word["Query"])).collect())
}

/// What is on the shelves of Roblox's own front page. With a session it is chosen for the account.
fn widgets(path: &str, cookie: Option<&str>) -> Result<Vec<Value>, Fail> {
    let id: String = new_session_id().chars().filter(char::is_ascii_hexdigit).take(8).collect();
    let sign = if path.contains('?') { '&' } else { '?' };
    let v = twice(|| Call::get("apis", format!("marketplace-widgets/v1/widgets{path}{sign}requestId={id}")).cookie(cookie).json())?;
    let all = v["widgets"].as_object().into_iter().flat_map(|all| all.values());
    Ok(all.flat_map(|widget| list(widget, "content")).cloned().collect())
}

/// What Roblox recommends, with pictures.
pub fn fetch_recommended(cookie: Option<&str>) -> Result<Vec<Item>, String> {
    const MOST: usize = 60;
    let mut wanted: Vec<Value> = Vec::new();
    for v in widgets("/web", cookie)? {
        let Some(id) = id_of(&v["id"]) else { continue };
        let item = json!({ "itemType": v["type"], "id": id });
        if matches!(v["type"].as_str(), Some("Asset" | "Bundle")) && !wanted.contains(&item) {
            wanted.push(item);
        }
    }
    wanted.truncate(MOST);
    let call = || Call::ask("catalog", "v1/catalog/items/details", json!({ "items": wanted })).cookie(cookie).json();
    let mut items = read_items(&twice(call)?);
    // They come back in another order than they were recommended in.
    let place = |item: &Item| wanted.iter().position(|v| v["id"] == item.key.id && (v["itemType"] == "Bundle") == item.key.bundle);
    items.sort_by_key(place);
    with_pictures(&mut items);
    Ok(items)
}

/// Whole avatars that Roblox shows in its own program, by their numbers. Needs a session.
pub fn fetch_style_list(words: &str, cookie: Option<&str>) -> Result<Vec<String>, String> {
    if crate::app::DEMO {
        return Ok(SHOWN_IN_THE_DEMO.map(str::to_owned).to_vec());
    }
    let words = if words.is_empty() { String::new() } else { format!("&query={}", enc(words)) };
    let mut seen = HashSet::new();
    let looks = widgets(&format!("?context=avatarTab{words}"), cookie)?;
    let ids = looks.iter().filter(|v| v["type"] == "Look").filter_map(|v| look_id(&v["id"]));
    Ok(ids.filter(|id| seen.insert(id.clone())).collect())
}

/// Some that anybody can look at.
const SHOWN_IN_THE_DEMO: [&str; 10] = [
    "7359707666660327633", "4588521113444417685", "8285472455309132061", "6339650504620114140", "8765389771028693344",
    "6993193865457041779", "8334678481518199003", "5254104787271680298", "4357478908543369442", "4561655588831625426",
];

/// As many at once as Roblox's own program asks for.
pub const STYLES_AT_ONCE: usize = 24;

/// What there is to say about these, with pictures. In the order of the numbers.
pub fn fetch_styles(ids: &[String], cookie: Option<&str>) -> Result<Vec<Style>, String> {
    let content: Vec<Value> = ids.iter().map(|id| json!({ "type": "Look", "id": id })).collect();
    let ask = || Call::ask("apis", "marketplace-widgets/v1/widgets/hydrate", json!({ "content": content })).cookie(cookie).json();
    let answer = if crate::app::DEMO || cookie.is_none() { None } else { ask().ok() };
    let mut styles: Vec<Style> = match answer {
        Some(v) => list(&v, "hydratedContent").filter_map(read_style).collect(),
        // One by one it also works without a session, but Roblox allows only 50 of them a minute.
        None => par_map(&ids[..ids.len().min(10)], 5, |id| fetch_look(id).ok().map(|(style, _)| style)).into_iter().flatten().collect(),
    };
    if styles.is_empty() && !ids.is_empty() {
        return Err("Roblox sent no avatars.".to_owned());
    }
    styles.sort_by_key(|style| ids.iter().position(|id| *id == style.id));
    let outfits: Vec<u64> = styles.iter().filter_map(|style| style.outfit).collect();
    let mut found = pictures(OUTFIT, &outfits, "420x420");
    for style in &mut styles {
        style.picture = style.outfit.and_then(|id| found.remove(&id)).unwrap_or_default();
    }
    Ok(styles)
}

/// They are too long for some programs to count with, so they are mostly sent as text.
fn look_id(v: &Value) -> Option<String> {
    filled(v).or_else(|| id_of(v).map(|id| id.to_string()))
}

fn read_style(v: &Value) -> Option<Style> {
    let by = &v["curator"];
    Some(Style {
        id: look_id(&v["id"]).or_else(|| look_id(&v["lookId"]))?,
        name: filled(&v["name"]).unwrap_or_else(|| "Avatar".to_owned()),
        maker: read_maker(by),
        price: v["totalPrice"].as_u64(),
        favorites: number(&v["favoriteCount"]),
        outfit: id_of(&v["outfitId"]),
        picture: String::new(),
        inside: None,
    })
}

fn read_maker(v: &Value) -> Maker {
    Maker { id: number(&v["id"]), name: str_of(&v["name"]), group: v["type"] == "Group", verified: flag(&v["hasVerifiedBadge"]) }
}

fn fetch_look(id: &str) -> Result<(Style, Value), Fail> {
    let mut v = twice(|| Call::get("apis", format!("look-api/v2/looks/{id}")).json())?;
    let look = v["look"].take();
    let style = read_style(&look).ok_or(Fail { code: 0, text: "Roblox sent nothing about this avatar.".to_owned() })?;
    Ok((style, look))
}

/// What a whole avatar consists of, with pictures.
pub fn fetch_style_inside(id: &str) -> Result<Inside, String> {
    let mut inside = read_inside(&fetch_look(id)?.1)?;
    with_pictures(&mut inside.items);
    Ok(inside)
}

fn read_inside(look: &Value) -> Result<Inside, String> {
    let body = &look["avatarProperties"];
    let body = json!({
        "playerAvatarType": body["playerAvatarType"], "scales": body["scale"], "bodyColor3s": body["bodyColor3s"], "assets": [],
    });
    let fit = |v: &Value| {
        let moved = ["position", "rotation", "scale"].iter().any(|key| v["meta"][key].is_object());
        let item = Wearable { meta: Some(v["meta"].clone()), ..Wearable::default() };
        moved.then(|| Some((id_of(&v["id"])?, Fit::of(&item))))?
    };
    Ok(Inside {
        items: list(look, "items").filter_map(read_look_item).collect(),
        body: read_avatar(&body)?,
        fits: list(look, "items").filter_map(fit).collect(),
    })
}

/// The service for whole avatars has words of its own for the same things.
fn read_look_item(v: &Value) -> Option<Item> {
    let key = Key { id: id_of(&v["id"])?, bundle: v["itemType"] == "Bundle" };
    let name = str_of(&v["name"]);
    let kind = |v: &Value| v.as_u64().unwrap_or_else(|| v.as_str().map_or(0, kind_by_name));
    let part = |p: &Value| Some(Piece { id: id_of(&p["id"])?, name: str_of(&p["name"]), kind: kind(&p["assetType"]) });
    let parts = list(v, "assetsInBundle").filter(|p| p["isIncluded"] != false);
    let pieces = if key.bundle { parts.filter_map(part).collect() } else { vec![Piece { id: key.id, name: name.clone(), kind: kind(&v["assetType"]) }] };
    Some(Item {
        key,
        about: filled(&v["description"]).unwrap_or_default(),
        maker: read_maker(&v["creator"]),
        cost: match v["priceInRobux"].as_u64() {
            _ if v["isPurchasable"] == false => Cost::NotSold,
            None => Cost::NotSold,
            Some(0) => Cost::Free,
            Some(n) => Cost::Robux(n),
        },
        pieces,
        owned: number(&v["quantityOwned"]) > 0,
        name,
        ..Item::default()
    })
}

/// What Roblox shows next to an item. Nothing if it can't be had: it is only an extra.
pub fn fetch_similar(key: Key, kind: u64) -> Vec<Item> {
    let path = match key.bundle {
        true => format!("v2/recommendations/bundles?bundleId={}&numItems=14&details=true", key.id),
        false => format!("v2/recommendations/assets?assetId={}&assetTypeId={kind}&numItems=14&details=true", key.id),
    };
    let mut items = read_items(&Call::get("catalog", path).json().unwrap_or_default());
    items.retain(|item| item.key != key);
    with_pictures(&mut items);
    items
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::http::fake;
    use super::*;

    #[test]
    fn departments_and_their_parts_are_read() {
        let v = json!({ "categories": [
            { "name": "All", "taxonomy": "a", "subcategories": [] },
            { "name": "Clothing", "taxonomy": "c", "subcategories": [
                { "name": "Shirts", "taxonomy": "s", "subcategoryId": 59 }, { "name": "Bodysuits", "taxonomy": "b" }, { "name": "Old" }] },
            { "name": "", "taxonomy": "x" }] });
        let found = read_departments(&v);
        let names = |list: &[Department]| list.iter().map(|d| format!("{}={}", d.name, d.id)).collect::<Vec<_>>();
        assert_eq!(names(&found), ["All=a", "Clothing=c"]);
        assert_eq!(names(&found[1].parts), ["Shirts=s", "Bodysuits=b"]);
    }

    #[test]
    fn the_store_is_known_by_its_number() {
        // One after the other: both ask for the same address, and the answers are shared by all tests.
        for (number, place) in [(STORE, Some(STORE * 10)), (2, None)] {
            let _a = fake::answers(move |a| {
                if !a.url.starts_with("https://games.roblox.com/v2/users/12360463913/games?accessFilter=Public") {
                    return None;
                }
                let game = |id: u64, name: &str| json!({ "id": id, "name": name, "rootPlace": { "id": id * 10, "type": "Place" } });
                fake::ok(json!({ "data": [game(1, "DXMproject Shop"), game(number, "Any name")] }))
            });
            assert_eq!(fetch_store(), Ok(place));
        }
    }

    #[test]
    fn prices_are_what_has_to_be_paid() {
        for (v, cost) in [
            (json!({ "price": 95, "lowestPrice": 95 }), Cost::Robux(95)),
            (json!({ "price": 0, "lowestPrice": 55, "lowestResalePrice": 55 }), Cost::Robux(55)),
            (json!({ "price": 0, "lowestPrice": 0, "priceStatus": "Free" }), Cost::Free),
            (json!({ "price": 0, "priceStatus": "No Resellers" }), Cost::NotSold),
            (json!({ "price": 10, "priceStatus": "Off Sale" }), Cost::NotSold),
            (json!({}), Cost::NotSold),
        ] {
            assert_eq!(read_cost(&v), cost, "{v}");
        }
    }

    #[test]
    fn a_page_of_the_shop_is_read() {
        let _a = fake::answers(|a| match a.url.strip_prefix("https://catalog.roblox.com/v2/search/items/details?taxonomy=shop1&")? {
            "Limit=60&SortType=0&salesTypeFilter=1" => fake::ok(json!({ "nextPageCursor": "2 x", "data": [
                { "id": 71, "itemType": "Asset", "assetType": 8, "name": "Cap", "creatorName": "Maker", "creatorTargetId": 4,
                  "creatorType": "Group", "creatorHasVerifiedBadge": true, "price": 95, "lowestPrice": 95, "favoriteCount": 12,
                  "totalQuantity": 300, "unitsAvailableForConsumption": 3, "saleLocationType": "ExperiencesDevApiOnly" },
                { "id": 71, "itemType": "Bundle", "name": "Set", "priceStatus": "Free", "saleLocationType": "ShopAndAllExperiences",
                  "bundledItems": [{ "id": 5, "name": "Leg", "type": "Asset", "assetType": 30 }, { "id": 6, "name": "Set", "type": "UserOutfit" }] },
                { "id": 71, "itemType": "Asset", "name": "Again" }, { "name": "No number" }] })),
            "Limit=60&SortType=0&salesTypeFilter=1&cursor=2%20x" => fake::ok(json!({ "data": [], "nextPageCursor": "" })),
            _ => None,
        });
        let query = Query { department: "shop1".to_owned(), ..Query::default() };
        let page = search_shop(&query, None).unwrap();
        let [cap, set] = &page.items[..] else { panic!("{:?}", page.items) };
        assert_eq!((cap.key, cap.cost, cap.stock), (Key { id: 71, bundle: false }, Cost::Robux(95), Some((300, 3))));
        assert!(cap.in_games_only && cap.maker.group && cap.maker.verified && cap.pieces[0].kind == 8);
        assert_eq!((set.key, set.cost, set.outfit), (Key { id: 71, bundle: true }, Cost::Free, Some(6)));
        assert_eq!(set.pieces, [Piece { id: 5, name: "Leg".to_owned(), kind: 30 }]);
        assert!(!set.in_games_only && set.stock.is_none());
        assert_eq!(page.next.as_deref(), Some("2 x"));
        assert_eq!(search_shop(&query, Some("2 x")), Ok(Page::default()));
    }

    #[test]
    fn an_item_says_whether_it_is_owned() {
        let _a = fake::answers(|a| match a.url.strip_prefix("https://")? {
            "catalog.roblox.com/v1/catalog/items/7301/details?itemType=Asset" => {
                fake::ok(json!({ "id": 7301, "itemType": "Asset", "assetType": 8, "name": "Cap", "owned": a.cookie == Some("me") }))
            }
            "catalog.roblox.com/v1/catalog/items/7302/details?itemType=Bundle" => fake::refuse(404, ""),
            "catalog.roblox.com/v1/favorites/users/4/assets/7301/favorite" => {
                fake::ok(if a.cookie == Some("me") { json!({ "assetId": 7301, "created": "2026" }) } else { Value::Null })
            }
            "thumbnails.roblox.com/v1/assets?assetIds=7301&size=250x250&format=Png&isCircular=false" => {
                fake::ok(json!({ "data": [{ "targetId": 7301, "imageUrl": "https://t.example/7301" }] }))
            }
            _ => None,
        });
        let item = fetch_shop_item(Key { id: 7301, bundle: false }, Some("me"), Some(4)).unwrap();
        assert_eq!((item.owned, item.picture.as_str()), (!crate::app::DEMO, "https://t.example/7301"));
        assert_eq!(item.favorited, Some(!crate::app::DEMO));
        let stranger = fetch_shop_item(Key { id: 7301, bundle: false }, None, None).unwrap();
        assert!(!stranger.owned && stranger.favorited.is_none());
        let gone = fetch_shop_item(Key { id: 7302, bundle: true }, None, None);
        assert_eq!(gone, Err("There is no such item in the shop.".to_owned()));
    }

    #[test]
    fn what_roblox_recommends_keeps_its_order() {
        if crate::app::DEMO {
            return; // It has no session, which is what tells this test's questions from others.
        }
        const ME: &str = "recommended";
        let _a = fake::answers(|a| match a.url.strip_prefix("https://")?.split_once("requestId=").map_or(a.url, |(url, _)| url) {
            "apis.roblox.com/marketplace-widgets/v1/widgets/web?" if a.cookie == Some(ME) => {
                let content = json!([{ "type": "Bundle", "id": 82 }, { "type": "Asset", "id": 81 }, { "type": "Look", "id": "5" }, { "type": "Bundle", "id": 82 }]);
                fake::ok(json!({ "widgets": { "a": { "content": content } } }))
            }
            "https://catalog.roblox.com/v1/catalog/items/details" if a.cookie == Some(ME) => {
                assert_eq!(a.body, json!({ "items": [{ "itemType": "Bundle", "id": 82 }, { "itemType": "Asset", "id": 81 }] }));
                fake::ok(json!({ "data": [{ "id": 81, "itemType": "Asset", "assetType": 8, "name": "Cap" }, { "id": 82, "itemType": "Bundle", "name": "Set" }] }))
            }
            _ => None,
        });
        let found = fetch_recommended(Some(ME)).unwrap();
        assert_eq!(found.iter().map(|item| item.name.as_str()).collect::<Vec<_>>(), ["Set", "Cap"]);
    }

    #[test]
    fn whole_avatars_are_listed_and_then_described() {
        if crate::app::DEMO {
            return; // It has a list of its own.
        }
        const ME: &str = "styles";
        let _a = fake::answers(|a| {
            if a.cookie != Some(ME) {
                return None;
            }
            if a.url.starts_with("https://apis.roblox.com/marketplace-widgets/v1/widgets?context=avatarTab&query=blue%20cat&requestId=") {
                let looks = json!([{ "type": "Look", "id": "902" }, { "type": "Asset", "id": "1" }, { "type": "Look", "id": 901 }, { "type": "Look", "id": "902" }]);
                return fake::ok(json!({ "widgets": { "x": { "content": looks } } }));
            }
            (a.url == "https://apis.roblox.com/marketplace-widgets/v1/widgets/hydrate").then(|| {
                fake::ok(json!({ "hydratedContent": [
                    { "id": "901", "name": "One", "totalPrice": 40, "outfitId": 7401 },
                    { "id": "902", "name": "Two", "favoriteCount": 9, "curator": { "id": 3, "name": "Ann", "type": "User" } },
                ] }))
            })?
        });
        let ids = fetch_style_list("blue cat", Some(ME)).unwrap();
        assert_eq!(ids, ["902", "901"]);
        let [two, one] = &fetch_styles(&ids, Some(ME)).unwrap()[..] else { panic!("two were asked for") };
        assert_eq!((two.name.as_str(), two.price, two.favorites, two.maker.name.as_str()), ("Two", None, 9, "Ann"));
        assert_eq!((one.price, one.outfit), (Some(40), Some(7401)));
    }

    #[test]
    fn a_whole_avatar_is_taken_apart() {
        let parts = ["head", "torso", "leftArm", "rightArm", "leftLeg", "rightLeg"];
        let colors: serde_json::Map<String, Value> = parts.iter().map(|part| (format!("{part}Color3"), json!("F9F9F9"))).collect();
        let inside = read_inside(&json!({
            "avatarProperties": { "playerAvatarType": "R15", "scale": { "height": 0.95 }, "bodyColor3s": colors },
            "items": [
                { "id": 11, "itemType": "Asset", "name": "Hat", "assetType": "Hat", "priceInRobux": 60, "isPurchasable": true,
                  "meta": { "position": { "X": 0.1, "Y": 0.0, "Z": 0.0 } } },
                { "id": 12, "itemType": "Bundle", "name": "Body", "priceInRobux": 0, "quantityOwned": 1,
                  "assetsInBundle": [{ "id": 13, "assetType": 27, "name": "Torso" }, { "id": 14, "assetType": 28, "isIncluded": false }] },
                { "id": 15, "itemType": "Asset", "assetType": 11, "priceInRobux": 5, "isPurchasable": false },
            ],
        }))
        .unwrap();
        let [hat, body, shirt] = &inside.items[..] else { panic!("{:?}", inside.items) };
        assert_eq!((hat.cost, hat.pieces[0].kind, hat.owned), (Cost::Robux(60), 8, false));
        assert_eq!((body.cost, body.owned), (Cost::Free, true));
        assert_eq!(body.pieces, [Piece { id: 13, name: "Torso".to_owned(), kind: 27 }]);
        assert_eq!(shirt.cost, Cost::NotSold);
        assert_eq!(inside.fits.len(), 1);
        assert_eq!((inside.fits[0].0, inside.fits[0].1.position), (11, [0.1, 0.0, 0.0]));
        assert!((inside.body.build.height - 0.95).abs() < 1e-4);
    }

    #[test]
    fn a_favourite_is_marked_and_unmarked() {
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = asked.clone();
        let _a = fake::answers(move |a| {
            (a.url == "https://catalog.roblox.com/v1/favorites/users/4/bundles/7501/favorite").then(|| {
                log.lock().unwrap().push(a.method.to_owned());
                fake::ok(json!({}))
            })?
        });
        let key = Key { id: 7501, bundle: true };
        for on in [true, false] {
            assert_eq!(mark_favorite(key, on, 4, "me").is_ok(), !crate::app::DEMO);
        }
        if !crate::app::DEMO {
            assert_eq!(*asked.lock().unwrap(), ["POST", "DELETE"]);
        }
    }

    #[test]
    fn words_are_suggested() {
        let _a = fake::answers(|a| {
            (a.url == "https://apis.roblox.com/autocomplete-avatar/v2/suggest?prefix=zebra%20t&limit=8&lang=en")
                .then(|| fake::ok(json!({ "Data": [{ "Query": "zebra tail" }, { "Query": "" }, { "Query": "zebra top" }] })))?
        });
        assert_eq!(suggest_words("zebra t").unwrap(), ["zebra tail", "zebra top"]);
    }
}
