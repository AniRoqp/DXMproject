// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Roblox's Marketplace as the Shop page shows it, and the fitting room: the player's own avatar
//! with things on that they don't have to own.
//!
//! Nothing here spends Robux. Buying happens on the item's page on roblox.com.

use std::collections::HashMap;

use crate::api::enc;
use crate::avatar_3d::{self, Stage};
use crate::types::{AvatarLook, ItemKind, Wearable};
use crate::wardrobe;

/// How many things one page of the shop has. Roblox takes 10, 28, 30, 50, 60, 100 and 120.
const PAGE: usize = 60;

/// A department, or a part of one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Department {
    pub name: String,
    /// Roblox's word for it in a search. Not every department has a number.
    pub id: String,
    pub parts: Vec<Department>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    #[default]
    Relevance,
    Bestselling,
    Favorites,
    Newest,
    Cheapest,
    Dearest,
}

impl Order {
    /// With Roblox's number and name for each.
    pub const ALL: [(Self, u8, &str); 6] = [
        (Self::Relevance, 0, "Relevance"),
        (Self::Bestselling, 2, "Bestselling"),
        (Self::Favorites, 1, "Most favorited"),
        (Self::Newest, 3, "Recently published"),
        (Self::Cheapest, 4, "Price, low to high"),
        (Self::Dearest, 5, "Price, high to low"),
    ];

    pub fn label(self) -> &'static str {
        Self::ALL.iter().find(|o| o.0 == self).map_or("", |o| o.2)
    }
}

/// What the user can pay at most. 0 is for what costs nothing.
pub const LIMITS: [Option<u64>; 7] = [None, Some(0), Some(50), Some(100), Some(250), Some(500), Some(1000)];

pub fn limit_label(most: Option<u64>) -> String {
    match most {
        None => "Any price".to_owned(),
        Some(0) => "Free".to_owned(),
        Some(n) => format!("Up to {}", crate::api::format_commas(n)),
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Maker {
    pub id: u64,
    pub name: String,
    pub group: bool,
    pub verified: bool,
}

/// What the page is showing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query {
    pub words: String,
    /// `Department::id`. Empty before the departments are there, which means everything.
    pub department: String,
    pub order: Order,
    pub most: Option<u64>,
    /// Only things of which there is a limited number.
    pub limited: bool,
    pub maker: Option<Maker>,
}

impl Query {
    /// The part of the address behind the `?`.
    pub fn text(&self) -> String {
        let number = Order::ALL.iter().find(|o| o.0 == self.order).map_or(0, |o| o.1);
        let mut text = if self.department.is_empty() {
            "Category=1".to_owned()
        } else {
            format!("taxonomy={}", enc(&self.department))
        };
        text += &format!("&Limit={PAGE}&SortType={number}&salesTypeFilter={}", if self.limited { 2 } else { 1 });
        if !self.words.is_empty() {
            text += &format!("&Keyword={}", enc(&self.words));
        }
        if let Some(most) = self.most {
            text += &format!("&MinPrice={}&MaxPrice={most}", most.min(1));
        }
        if let Some(maker) = &self.maker {
            let kind = if maker.group { "Group" } else { "User" };
            text += &format!("&CreatorTargetId={}&CreatorType={kind}", maker.id);
        }
        text
    }
}

/// Roblox counts bundles on their own, so a number alone is not enough.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Key {
    pub id: u64,
    pub bundle: bool,
}

/// Whose game sells things: AniRoqp's. Roblox pays the owner of a game a share of whatever is bought
/// inside it, and the buyer pays the same as on roblox.com.
pub const SELLER: u64 = 12_360_463_913;
/// That game is the one whose name begins like this. Until there is one, nothing is sold there.
pub const STORE: &str = "DXMproject Shop";

impl Key {
    /// How the game is told what to offer. `shop-game/` reads it.
    pub fn for_the_store(self) -> String {
        format!("{}{}", if self.bundle { 'b' } else { 'a' }, self.id)
    }

    /// From the address of an item's page.
    pub fn in_link(text: &str) -> Option<Self> {
        [("/catalog/", false), ("/bundles/", true)].into_iter().find_map(|(mark, bundle)| {
            let digits = text.split_once(mark)?.1;
            let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
            let id = digits[..end].parse().ok().filter(|id| *id > 0)?;
            Some(Self { id, bundle })
        })
    }

    /// Its page, where it can be bought.
    pub fn link(self) -> String {
        format!("https://www.roblox.com/{}/{}", if self.bundle { "bundles" } else { "catalog" }, self.id)
    }
}

/// What it takes to get something.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cost {
    /// Nobody sells it at the moment.
    #[default]
    NotSold,
    Free,
    Robux(u64),
}

impl Cost {
    pub fn label(self) -> String {
        match self {
            Self::NotSold => "Not for sale".to_owned(),
            Self::Free => "Free".to_owned(),
            Self::Robux(n) => crate::api::format_commas(n),
        }
    }
}

/// One thing in a bundle.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Piece {
    pub id: u64,
    pub name: String,
    /// Roblox's number for the kind of thing, as in `ItemKind`.
    pub kind: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub key: Key,
    pub name: String,
    pub about: String,
    pub maker: Maker,
    pub cost: Cost,
    pub favorites: u64,
    /// How many there are, and how many of them are left. Only for what is limited.
    pub stock: Option<(u64, u64)>,
    /// Sold inside experiences, not on the site.
    pub in_games_only: bool,
    /// What goes on the avatar: the parts of a bundle, or the one thing it is.
    pub pieces: Vec<Piece>,
    /// The number under which a bundle can be worn by who owns it.
    pub outfit: Option<u64>,
    /// Only known once its page was opened, and only for who is signed in.
    pub owned: bool,
    pub picture: String,
}

/// Whether Roblox's drawing of an avatar shows it. Movements and things held in the hand don't.
fn shows(kind: u64) -> bool {
    wardrobe::kind_name(kind).is_some() && !matches!(kind, 19 | 48..=56 | 78)
}

impl Item {
    /// What there is to see on an avatar.
    pub fn wearable(&self) -> impl Iterator<Item = &Piece> {
        self.pieces.iter().filter(|piece| shows(piece.kind))
    }

    /// Whether a game can sell it. Of what is sold out, a game would offer the first resale.
    pub fn sold_in_games(&self) -> bool {
        let left = self.stock.is_none_or(|(_, left)| left > 0);
        matches!(self.cost, Cost::Robux(_)) && left && !self.owned && !self.in_games_only
    }

    pub fn can_be_tried(&self) -> bool {
        self.wearable().next().is_some()
    }

    pub fn kind(&self) -> String {
        match self.pieces.first() {
            _ if self.key.bundle => "Bundle".to_owned(),
            Some(Piece { kind: 61, .. }) => "Emote".to_owned(),
            Some(Piece { kind: 92, .. }) => "Background".to_owned(),
            Some(piece) => wardrobe::kind_name(piece.kind).map_or_else(String::new, wardrobe::kind_label),
            None => String::new(),
        }
    }

    /// The thing as the avatar page knows it. Not for bundles.
    pub fn asset(&self) -> Option<Wearable> {
        let piece = self.pieces.first().filter(|_| !self.key.bundle)?;
        Some(Wearable { picture: self.picture.clone(), ..worn(piece) })
    }
}

fn worn(piece: &Piece) -> Wearable {
    Wearable {
        id: piece.id,
        kind: ItemKind { id: piece.kind, name: wardrobe::kind_name(piece.kind).unwrap_or_default().to_owned() },
        name: piece.name.clone(),
        ..Wearable::default()
    }
}

/// The look with all of these on, in this order.
pub fn dress(mut look: AvatarLook, items: &[Item], stack: bool) -> AvatarLook {
    items.iter().flat_map(Item::wearable).for_each(|piece| wardrobe::wear(&mut look, worn(piece), stack));
    look
}

/// One page of results, and where the next one begins.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub items: Vec<Item>,
    pub next: Option<String>,
}

/// An item whose window is open.
#[derive(Default)]
pub struct Opened {
    pub key: Key,
    /// `None` while nothing is known about it.
    pub item: Option<Item>,
    /// `None` while they are looked for.
    pub similar: Option<Vec<Item>>,
    pub error: Option<String>,
}

/// Which window is open on top of the page.
#[derive(Default)]
pub enum Window {
    #[default]
    None,
    Item(Opened),
    FittingRoom,
}

/// What the user wants from the shop.
#[derive(Clone)]
pub enum Wish {
    /// What `Shop::query` says, from the beginning.
    Load,
    /// Closes the window and looks for this instead.
    Show(Query),
    More,
    Open(Key),
    /// Opens our game on Roblox, which offers it there.
    Buy(Key),
    FittingRoom,
    CloseWindow,
    /// Puts it on the avatar in the fitting room, or takes it off again.
    Try(Item),
    /// Takes everything off that was tried.
    Undress,
    /// The drawing failed, and the user wants another try.
    Redraw,
}

/// What a worker found out for it.
pub enum Answer {
    Departments(Result<Vec<Department>, String>),
    Store(Result<Option<u64>, String>),
    /// True adds to the list. Ahead of `Pictures`.
    Found(bool, Page),
    /// The last word on a page: its pictures, or why there is none.
    Pictures(bool, Result<HashMap<Key, String>, String>),
    /// Everything about the item whose window is open. Ahead of `Similar`.
    Item(Box<Item>),
    Similar(Key, Result<Vec<Item>, String>),
    /// The avatar with what was tried, as a flat picture. Ahead of `Figure`.
    Flat(String),
    Figure(Result<avatar_3d::Loaded, String>),
}

/// Everything of the page that lasts between frames.
#[derive(Default)]
pub struct Shop {
    pub departments: Vec<Department>,
    /// The place of our game that sells things, if there is one.
    pub store: Option<u64>,
    pub query: Query,
    /// What is in the search field. It counts once Enter is pressed.
    pub words: String,
    pub items: Vec<Item>,
    /// Where the next page begins. `None`: this is all.
    pub next: Option<String>,
    /// There was an answer, even if it had nothing in it.
    pub answered: bool,
    pub loading: bool,
    pub loading_more: bool,
    pub error: Option<String>,

    pub window: Window,
    /// What the avatar has on in the fitting room, on top of its own things. Last one last.
    pub tried: Vec<Item>,
    pub stage: Stage,
    /// The same as a flat picture.
    pub flat: Option<String>,
}

impl Shop {
    /// What is known about an item, from wherever it is on screen.
    pub fn known(&self, key: Key) -> Option<&Item> {
        let similar = match &self.window {
            Window::Item(Opened { similar: Some(similar), .. }) => similar.as_slice(),
            _ => &[],
        };
        self.items.iter().chain(similar).chain(&self.tried).find(|item| item.key == key)
    }

    pub fn tries(&self, key: Key) -> bool {
        self.tried.iter().any(|item| item.key == key)
    }

    /// What everything in the fitting room costs together. Nothing if some of it isn't sold.
    pub fn total(&self) -> Option<u64> {
        self.tried.iter().filter(|item| !item.owned).try_fold(0, |sum, item| match item.cost {
            Cost::NotSold => None,
            Cost::Free => Some(sum),
            Cost::Robux(n) => Some(sum + n),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn item(id: u64, kind: u64, cost: Cost) -> Item {
        let pieces = vec![Piece { id, name: format!("Thing {id}"), kind }];
        Item { key: Key { id, bundle: false }, name: format!("Thing {id}"), cost, pieces, ..Item::default() }
    }

    fn look() -> AvatarLook {
        let worn = |id, kind| worn(&Piece { id, name: String::new(), kind });
        AvatarLook::wearing(vec![worn(1, 8), worn(2, 11)])
    }

    #[test]
    fn a_query_becomes_an_address() {
        assert_eq!(Query::default().text(), "Category=1&Limit=60&SortType=0&salesTypeFilter=1");
        let all = Query {
            words: "หมวก & co".to_owned(),
            department: "abc".to_owned(),
            order: Order::Cheapest,
            most: Some(100),
            limited: true,
            maker: Some(Maker { id: 7, group: true, ..Maker::default() }),
        };
        assert_eq!(
            all.text(),
            "taxonomy=abc&Limit=60&SortType=4&salesTypeFilter=2&Keyword=%E0%B8%AB%E0%B8%A1%E0%B8%A7%E0%B8%81%20%26%20co\
             &MinPrice=1&MaxPrice=100&CreatorTargetId=7&CreatorType=Group"
        );
        let free = Query { most: Some(0), ..Query::default() }.text();
        assert!(free.ends_with("&MinPrice=0&MaxPrice=0"), "{free}");
    }

    #[test]
    fn links_lead_to_items_and_back() {
        for (link, key) in [
            ("https://www.roblox.com/catalog/417457461/ROBLOX-R-Baseball-Cap", Some(Key { id: 417_457_461, bundle: false })),
            ("roblox.com/th/bundles/126?x=1", Some(Key { id: 126, bundle: true })),
            ("https://www.roblox.com/catalog/?Category=1", None),
            ("https://www.roblox.com/catalog/0", None),
            ("red hat 2026", None),
        ] {
            assert_eq!(Key::in_link(link), key, "{link}");
            assert_eq!(key.and_then(|key| Key::in_link(&key.link())), key);
        }
    }

    #[test]
    fn things_go_on_over_the_own_look() {
        let bundle = Item {
            key: Key { id: 5, bundle: true },
            pieces: vec![
                Piece { id: 51, name: String::new(), kind: 27 },
                Piece { id: 52, name: String::new(), kind: 12 },
                Piece { id: 53, name: String::new(), kind: 51 },
            ],
            ..Item::default()
        };
        let ids = |look: AvatarLook| look.worn.iter().map(|a| a.id).collect::<Vec<_>>();
        let things = [item(3, 8, Cost::Free), item(4, 11, Cost::Free), bundle];
        assert_eq!(ids(dress(look(), &things, true)), [1, 3, 4, 51, 52], "a shirt takes the place of a shirt");
        assert_eq!(ids(dress(look(), &things[..1], false)), [2, 3], "without stacking a hat is swapped");
        let hats: Vec<Item> = (10..20).map(|id| item(id, 8, Cost::Free)).collect();
        assert_eq!(ids(dress(look(), &hats, true)).len(), 12, "more than Roblox lets anyone wear");
    }

    #[test]
    fn movements_can_not_be_tried() {
        assert!(!item(1, 61, Cost::Free).can_be_tried() && !item(1, 19, Cost::Free).can_be_tried());
        assert!(item(1, 65, Cost::Free).can_be_tried());
        assert_eq!((item(1, 61, Cost::Free).kind(), item(1, 65, Cost::Free).kind()), ("Emote".into(), "Layered shirt".into()));
    }

    #[test]
    fn the_sum_leaves_out_what_is_owned() {
        let owned = Item { owned: true, ..item(3, 8, Cost::Robux(900)) };
        let mut shop = Shop { tried: vec![item(1, 8, Cost::Robux(95)), item(2, 8, Cost::Free), owned], ..Shop::default() };
        assert_eq!(shop.total(), Some(95));
        shop.tried.push(item(4, 8, Cost::NotSold));
        assert_eq!(shop.total(), None);
    }
}
