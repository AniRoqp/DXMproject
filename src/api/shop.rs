// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Roblox's Marketplace: its departments, what is in them, and one item with what is like it.
//! Everything but "owned" is public.

use std::collections::{HashMap, HashSet};
use std::thread;
use std::time::Duration;

use serde_json::Value;

use super::http::{both, page, Call, Fail};
use super::pictures::{pictures, BUNDLE, ITEM};
use super::text::{filled, flag, id_of, list, number, str_of};
use crate::shop::{Cost, Department, Item, Key, Maker, Page, Piece, Query, SELLER, STORE};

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
    let found = read_departments(&twice(|| Call::get("catalog", "v1/search/navigation-menu-items").json())?);
    if found.is_empty() { Err("Roblox sent no departments.".to_owned()) } else { Ok(found) }
}

/// The place of the seller's game that sells things. Nothing while it isn't public.
pub fn fetch_store() -> Result<Option<u64>, String> {
    let path = format!("v2/users/{SELLER}/games?accessFilter=Public&limit=50&sortOrder=Asc");
    let v = twice(|| Call::get("games", &path).json())?;
    let store = list(&v, "data").find(|game| str_of(&game["name"]).starts_with(STORE));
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

/// One item by its number, and whether the account has it.
pub fn fetch_shop_item(key: Key, cookie: Option<&str>) -> Result<Item, String> {
    let kind = if key.bundle { "Bundle" } else { "Asset" };
    let ask = || Call::get("catalog", format!("v1/catalog/items/{}/details?itemType={kind}", key.id)).cookie(cookie).json();
    let v = ask().map_err(|e| if matches!(e.code, 400 | 404) { "There is no such item in the shop.".to_owned() } else { e.into() })?;
    let mut item = [read_item(&v).ok_or("Roblox sent nothing about this item.")?];
    with_pictures(&mut item);
    let [item] = item;
    Ok(item)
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
    fn the_store_is_known_by_its_name() {
        let _a = fake::answers(|a| {
            if !a.url.starts_with("https://games.roblox.com/v2/users/12360463913/games?accessFilter=Public") {
                return None;
            }
            let game = |id: u64, name: &str| json!({ "id": id, "name": name, "rootPlace": { "id": id * 10, "type": "Place" } });
            Some(json!({ "data": [game(1, "My Obby"), game(2, "DXMproject Shop [NEW]")] })).and_then(fake::ok)
        });
        assert_eq!(fetch_store(), Ok(Some(20)));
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
            "thumbnails.roblox.com/v1/assets?assetIds=7301&size=250x250&format=Png&isCircular=false" => {
                fake::ok(json!({ "data": [{ "targetId": 7301, "imageUrl": "https://t.example/7301" }] }))
            }
            _ => None,
        });
        let item = fetch_shop_item(Key { id: 7301, bundle: false }, Some("me")).unwrap();
        assert_eq!((item.owned, item.picture.as_str()), (!crate::app::DEMO, "https://t.example/7301"));
        assert!(!fetch_shop_item(Key { id: 7301, bundle: false }, None).unwrap().owned);
        let gone = fetch_shop_item(Key { id: 7302, bundle: true }, None);
        assert_eq!(gone, Err("There is no such item in the shop.".to_owned()));
    }
}
