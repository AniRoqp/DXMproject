// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What players wear and own. Changing the own avatar is `wardrobe`'s work.

use std::collections::HashMap;

use serde_json::{json, Value};

use super::http::{Call, SITE, both, page};
use super::pictures::{fetch_asset_thumbs, pictures, OUTFIT};
use super::text::{filled, first_text, flag, id_of, list, number, str_of};
use crate::app::DEMO;
use crate::types::{AvatarLook, AvatarTab, Batch, Creator, ItemKind, Outcome, Outfit, SkinTone, Wearable};
use crate::wardrobe::{self, kind_name, parse_hex};

const EMOTE: u64 = 61;

/// Roblox's number for a kind of item, which it also writes as `T-Shirt` or `Right Arm`. 0 is
/// unknown.
pub fn kind_by_name(name: &str) -> u64 {
    let name = name.replace([' ', '-'], "");
    if name == "EmoteAnimation" {
        return EMOTE; // The wardrobe has no place for emotes, so it doesn't know them.
    }
    (1..100).find(|kind| kind_name(*kind) == Some(&name)).unwrap_or(0)
}

fn is_animation(kind: &ItemKind) -> bool {
    kind.name.ends_with("Animation")
}

/// Adds makers, prices and current names from the catalogue.
pub fn add_catalogue_details(items: &mut [Wearable], cookie: Option<&str>) {
    // One after the other: the catalogue is quick to refuse.
    for some in items.chunks_mut(30) {
        let items: Vec<Value> = some.iter().map(|a| json!({ "itemType": 1, "id": a.id })).collect();
        let call = Call::ask("catalog", "v1/catalog/items/details", json!({ "items": items }));
        add_details(some, &call.cookie(cookie).from_page(SITE).json().unwrap_or_default());
    }
}

fn add_details(items: &mut [Wearable], v: &Value) {
    let found: HashMap<u64, &Value> = list(v, "data").filter_map(|d| Some((id_of(&d["id"])?, d))).collect();
    for a in items {
        let Some(d) = found.get(&a.id) else { continue };
        if let Some(maker) = filled(&d["creatorName"]) {
            a.creator.name = maker;
        }
        a.creator.verified = flag(&d["creatorHasVerifiedBadge"]);
        a.price = d["price"].as_u64().or_else(|| d["lowestPrice"].as_u64());
        // The name of an animation was shortened to that of its set.
        if let Some(name) = filled(&d["name"]).filter(|_| !is_animation(&a.kind)) {
            a.name = name;
        }
    }
}

fn add_pictures_and_details(items: &mut [Wearable], cookie: Option<&str>) {
    let ids: Vec<u64> = items.iter().map(|a| a.id).collect();
    let (mut pictures, ()) = both(|| fetch_asset_thumbs(&ids), || add_catalogue_details(items, cookie));
    for a in items {
        a.picture = pictures.remove(&a.id).unwrap_or_default();
    }
}

/// What somebody wears right now; nothing if Roblox doesn't say.
pub(super) fn worn_by(user: u64, cookie: Option<&str>) -> Vec<Wearable> {
    let v = Call::get("avatar", format!("v1/users/{user}/avatar")).json();
    let mut worn = read_worn(&v.unwrap_or_default());
    add_pictures_and_details(&mut worn, cookie);
    worn
}

fn read_worn(v: &Value) -> Vec<Wearable> {
    let item = |id: &Value, name, kind| Some(Wearable { id: id_of(id)?, name: str_of(name), kind, ..Default::default() });
    let items = list(v, "assets").filter_map(|a| {
        let kind = &a["assetType"];
        item(&a["id"], &a["name"], ItemKind { id: number(&kind["id"]), name: str_of(&kind["name"]) })
    });
    let emotes = list(v, "emotes")
        .filter_map(|e| item(&e["assetId"], &e["assetName"], ItemKind { id: EMOTE, name: "Emote".to_owned() }));

    let mut worn: Vec<Wearable> = Vec::new();
    for mut a in items.chain(emotes) {
        let moves = is_animation(&a.kind);
        // A set has about seven animations, "Ninja - Walk" and so on. One card is enough.
        if let (true, Some((set, _))) = (moves, a.name.split_once(" - ")) {
            a.name = set.to_owned();
        }
        let known = |b: &Wearable| b.id == a.id || moves && is_animation(&b.kind) && b.name == a.name;
        if !worn.iter().any(known) {
            worn.push(a);
        }
    }
    worn
}

/// What a player has for one tab, newest first.
pub fn owned_items(user: u64, tab: AvatarTab, after: Option<&str>, cookie: &str) -> Outcome<Batch<Wearable>> {
    if DEMO {
        return Ok(Batch { items: demo_items(tab)?, next: None });
    }
    let Some(kinds) = tab.inventory_query() else { return Ok(Batch::default()) };
    let path = format!("v2/users/{user}/inventory?assetTypes={kinds}&limit=50&sortOrder=Desc");
    let mut owned = read_inventory(&Call::get("inventory", page(path, "cursor", after)).account(cookie).json()?);
    add_pictures_and_details(&mut owned.items, Some(cookie));
    Ok(owned)
}

fn read_inventory(v: &Value) -> Batch<Wearable> {
    let one = |a: &Value| {
        let kind = str_of(&a["assetType"]);
        Some(Wearable {
            id: id_of(&a["assetId"])?,
            kind: ItemKind { id: kind_by_name(&kind), name: kind },
            name: str_of(&a["name"]),
            ..Default::default()
        })
    };
    Batch { items: list(v, "data").filter_map(one).collect(), next: filled(&v["nextPageCursor"]) }
}

/// The demo owns nothing, so its tabs show real items from Roblox's public catalogue.
fn demo_items(tab: AvatarTab) -> Outcome<Vec<Wearable>> {
    let filter = match tab {
        AvatarTab::Accessories => "Category=11&CreatorName=Roblox",
        AvatarTab::Hair => "Category=4&Subcategory=20&CreatorName=Roblox",
        AvatarTab::Shirts => "Category=3&Subcategory=12&CreatorName=Roblox",
        AvatarTab::Pants => "Category=3&Subcategory=14&CreatorName=Roblox",
        AvatarTab::TShirts => "Category=3&Subcategory=13&CreatorName=Roblox",
        AvatarTab::Layered => "category=Clothing&subcategory=JacketAccessories",
        AvatarTab::Animations => "Category=12&CreatorName=Roblox",
        _ => return Ok(Vec::new()),
    };
    let mut items = read_catalogue(&Call::get("catalog", format!("v1/search/items/details?{filter}&Limit=30")).json()?);
    wardrobe::add_pictures(&mut items);
    Ok(items)
}

fn read_catalogue(v: &Value) -> Vec<Wearable> {
    let one = |a: &Value| {
        Some(Wearable {
            id: id_of(&a["id"])?,
            kind: wardrobe::kind(a["assetType"].as_u64()?)?,
            name: str_of(&a["name"]),
            creator: Creator { name: str_of(&a["creatorName"]), verified: flag(&a["creatorHasVerifiedBadge"]) },
            ..Default::default()
        })
    };
    list(v, "data").filter_map(one).collect()
}

/// One page of outfits as Roblox sent it. Some of its entries can't be read.
#[derive(Clone, Default)]
struct OutfitPage {
    outfits: Vec<Outfit>,
    /// It has as many entries as fit, so another page follows.
    full: bool,
}

const OUTFITS_PER_PAGE: usize = 50;

/// Saved outfits and bought characters.
///
/// The first page begins with the player's own outfits, which can otherwise be far behind the
/// bought characters. They come again at their usual place on a later page, so whoever joins the
/// pages has to skip what is there already.
pub fn outfits_of(user: u64, after: Option<&str>, cookie: &str) -> Outcome<Batch<Outfit>> {
    let ask = |which: String| -> Outcome<OutfitPage> {
        let path = format!("v1/users/{user}/outfits?{which}&itemsPerPage={OUTFITS_PER_PAGE}");
        Ok(read_outfits(&Call::get("avatar", path).account(cookie).json()?))
    };
    // Roblox counts these pages instead of handing out tokens.
    let nth: u32 = after.and_then(|nth| nth.parse().ok()).unwrap_or(1);
    let all = || ask(format!("page={nth}"));
    let page = if nth == 1 {
        let (own, all) = both(|| ask("isEditable=true&page=1".to_owned()), all);
        own_first(own.map_or(Vec::new(), |page| page.outfits), all)?
    } else {
        all()?
    };
    let mut items = page.outfits;
    let mut pictures = pictures(OUTFIT, &items.iter().map(|o| o.id).collect::<Vec<_>>(), "150x150");
    for o in &mut items {
        o.picture = pictures.remove(&o.id).unwrap_or_default();
    }
    Ok(Batch { items, next: page.full.then(|| (nth + 1).to_string()) })
}

fn read_outfits(v: &Value) -> OutfitPage {
    let one = |o: &Value| {
        let (id, own) = (id_of(&o["id"])?, flag(&o["isEditable"]));
        Some(Outfit { id, name: str_of(&o["name"]), picture: String::new(), own })
    };
    OutfitPage { outfits: list(v, "data").filter_map(one).collect(), full: list(v, "data").count() == OUTFITS_PER_PAGE }
}

/// Puts `own` before the rest, and nothing twice. It makes up for a page that could not be had.
fn own_first(own: Vec<Outfit>, all: Outcome<OutfitPage>) -> Outcome<OutfitPage> {
    let OutfitPage { outfits, full } = match all {
        Err(e) if own.is_empty() => return Err(e),
        all => all.unwrap_or_default(),
    };
    let mut joined = Batch { items: own, next: None };
    joined.add(outfits, |o| o.id);
    Ok(OutfitPage { outfits: joined.items, full })
}

/// What the player wears and the skin colours Roblox offers. Without the colours the list is empty.
pub fn look_and_skin_tones(cookie: &str) -> Outcome<(AvatarLook, Vec<SkinTone>)> {
    let (look, rules) = both(|| wardrobe::fetch(cookie), || Call::get("avatar", "v1/avatar-rules").json());
    Ok((look?, read_palette(&rules.unwrap_or_default())))
}

fn read_palette(v: &Value) -> Vec<SkinTone> {
    let one = |c: &Value| Some(SkinTone { name: first_text([&c["name"]]), color: parse_hex(c["hexColor"].as_str()?)? });
    list(v, "bodyColorsPalette").filter_map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::super::http::fake;
    use super::*;

    #[test]
    fn kinds_are_known_by_name() {
        for (name, kind) in [
            ("TShirt", 2), ("Hat", 8), ("RightArm", 28), ("LeftLeg", 30), ("HairAccessory", 41), ("WaistAccessory", 47),
            ("PoseAnimation", 56), ("EmoteAnimation", 61), ("DressSkirtAccessory", 72), ("DynamicHead", 79), ("EyeMakeup", 90),
            ("T-Shirt", 2), ("Right Arm", 28), ("Left Arm", 29), ("Left Leg", 30), ("Right Leg", 31), ("Waist Accessory", 47),
            ("hat", 0), ("Something", 0), ("", 0),
        ] {
            assert_eq!(kind_by_name(name), kind, "{name}");
        }
    }

    #[test]
    fn a_set_of_animations_is_one_card() {
        let v = json!({ "assets": [
            { "id": 1, "name": "Red Cap", "assetType": { "id": 8, "name": "Hat" } },
            { "id": 2, "name": "Ninja - Walk", "assetType": { "id": 55, "name": "WalkAnimation" } },
            { "id": 3, "name": "Ninja - Run", "assetType": { "id": 53, "name": "RunAnimation" } },
            { "id": 4, "name": "Robot", "assetType": { "id": 52, "name": "JumpAnimation" } },
            { "id": 1, "name": "Red Cap" },
        ], "emotes": [{ "assetId": 9, "assetName": "Wave" }] });
        let text = |a: &Wearable| format!("{} {} {} {}", a.id, a.name, a.kind.id, a.kind.name);
        assert_eq!(
            read_worn(&v).iter().map(text).collect::<Vec<_>>(),
            ["1 Red Cap 8 Hat", "2 Ninja 55 WalkAnimation", "4 Robot 52 JumpAnimation", "9 Wave 61 Emote"]
        );
    }

    fn item(id: u64, name: &str, kind: &str) -> Wearable {
        Wearable { id, name: name.to_owned(), kind: ItemKind { id: 0, name: kind.to_owned() }, ..Default::default() }
    }

    #[test]
    fn the_catalogue_adds_makers_and_prices() {
        let mut worn = [item(1, "Red Cap", "Hat"), item(2, "Ninja", "WalkAnimation"), item(3, "Left alone", "Hat")];
        add_details(&mut worn, &json!({ "data": [
            { "id": 1, "name": "Crimson Cap", "creatorName": "Ann", "creatorHasVerifiedBadge": true, "price": 50 },
            { "id": 2, "name": "Ninja - Walk", "creatorName": "", "lowestPrice": 80 },
        ] }));
        let creator = Creator { name: "Ann".to_owned(), verified: true };
        let cap = Wearable { creator, price: Some(50), ..item(1, "Crimson Cap", "Hat") };
        let ninja = Wearable { price: Some(80), ..item(2, "Ninja", "WalkAnimation") };
        assert_eq!(worn, [cap, ninja, item(3, "Left alone", "Hat")]);
    }

    #[test]
    fn the_catalogue_is_asked_in_batches_and_without_an_account() {
        let _a = fake::answers(|a| {
            let items = a.body["items"].as_array()?;
            let first = items.first()?["id"].as_u64().filter(|id| (8_100_000..8_100_100).contains(id))?;
            assert!(a.url == "https://catalog.roblox.com/v1/catalog/items/details" && a.cookie.is_none() && items.len() <= 30);
            fake::ok(json!({ "data": [{ "id": first, "price": items.len() }] }))
        });
        let mut items: Vec<Wearable> = (8_100_000..8_100_070).map(|id| item(id, "x", "Hat")).collect();
        add_catalogue_details(&mut items, None);
        assert_eq!([0, 1, 30, 60].map(|i| items[i].price), [Some(30), None, Some(30), Some(10)]);
    }

    #[test]
    fn the_inventory_is_read() {
        let v = json!({ "data": [
            { "assetId": 1, "name": "Red Cap", "assetType": "Hat" }, { "assetId": 2, "name": "?", "assetType": "Something" }, { "name": "broken" },
        ], "nextPageCursor": null });
        let Batch { items, next } = read_inventory(&v);
        assert_eq!((items.iter().map(|a| a.kind.id).collect::<Vec<_>>(), next), (vec![8, 0], None));
    }

    #[test]
    fn the_demo_shows_wearable_things_from_the_catalogue() {
        let v = json!({ "data": [
            { "id": 1, "assetType": 8, "name": "Red Cap", "creatorName": "Roblox", "creatorHasVerifiedBadge": true },
            { "id": 2, "assetType": 9999, "name": "?" }, { "id": 3, "itemType": "Bundle", "name": "Set" },
        ] });
        let creator = Creator { name: "Roblox".to_owned(), verified: true };
        let cap = Wearable { kind: ItemKind { id: 8, name: "Hat".to_owned() }, creator, ..item(1, "Red Cap", "Hat") };
        assert_eq!(read_catalogue(&v), [cap]);

        let _a = fake::answers(|a| {
            (a.url == "https://catalog.roblox.com/v1/search/items/details?Category=4&Subcategory=20&CreatorName=Roblox&Limit=30")
                .then(|| fake::ok(json!({ "data": [{ "id": 8_100_200, "assetType": 41 }] })).unwrap())
        });
        assert_eq!(demo_items(AvatarTab::Hair).unwrap()[0].kind.name, "HairAccessory");
        assert!(demo_items(AvatarTab::Shirts).is_err());
        assert!(demo_items(AvatarTab::Outfits).unwrap().is_empty());
    }

    #[test]
    fn own_outfits_come_first_and_only_once() {
        let own = read_outfits(&json!({ "data": [{ "id": 5, "name": "Mine", "isEditable": true }] })).outfits;
        let all = read_outfits(&json!({ "data": [
            { "id": 4, "name": "Knight", "isEditable": false }, { "id": 5, "name": "Mine", "isEditable": true }] }));
        let names = |r: Outcome<OutfitPage>| r.map(|p| (p.outfits.into_iter().map(|o| o.name).collect::<Vec<_>>(), p.full));
        let list = |names: &[&str], full| Ok((names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>(), full));
        let no = || Err("HTTP 500".to_owned());

        assert_eq!(names(own_first(own.clone(), Ok(all.clone()))), list(&["Mine", "Knight"], false));
        assert_eq!(names(own_first(vec![], Ok(all.clone()))), list(&["Knight", "Mine"], false));
        assert_eq!(names(own_first(own, no())), list(&["Mine"], false));
        assert_eq!(names(own_first(vec![], no())), Err("HTTP 500".to_owned()));
        assert_eq!(names(own_first(vec![], Ok(OutfitPage { full: true, ..all }))), list(&["Knight", "Mine"], true));
        let full = json!({ "data": vec![json!({ "name": "broken" }); OUTFITS_PER_PAGE] });
        assert!(read_outfits(&full).full, "what can't be read counts as well");
    }

    #[test]
    fn unreadable_skin_colours_are_skipped() {
        let v = json!({ "bodyColorsPalette": [
            { "brickColorId": 1, "name": "Snow", "hexColor": "#F2F3F3" }, { "name": "Odd", "hexColor": "white" }] });
        let palette = read_palette(&v);
        assert_eq!((palette.len(), palette[0].name.as_str(), palette[0].color), (1, "Snow", [242, 243, 243]));
    }
}
