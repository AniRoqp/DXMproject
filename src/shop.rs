// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Roblox's Marketplace as the Shop page shows it, and what is tried on there: the player's own
//! avatar stands beside the shelves, with things on that they don't have to own.
//!
//! Nothing here spends Robux. Buying happens in Roblox's own windows.

use std::collections::HashMap;
use std::time::Instant;

use crate::api::enc;
use crate::avatar_3d::{self, Fitting, Stage};
use crate::types::{AvatarLook, ItemKind, Wearable};
use crate::wardrobe::{self, Fit};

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
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Maker {
    pub id: u64,
    pub name: String,
    pub group: bool,
    pub verified: bool,
}

/// The department for whole avatars. Roblox's menu doesn't list it, as it isn't about single items.
pub const AVATARS: &str = "avatars";

/// What the page is showing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query {
    pub words: String,
    /// `Department::id`. Empty before the departments are there, which means everything.
    pub department: String,
    pub order: Order,
    /// In Robux. At most 0 is for what costs nothing.
    pub least: Option<u64>,
    pub most: Option<u64>,
    /// Only things of which there is a limited number.
    pub limited: bool,
    /// Also what nobody sells at the moment.
    pub not_sold_too: bool,
    pub maker: Option<Maker>,
}

impl Query {
    /// The part of the address behind the `?`.
    pub fn text(&self) -> String {
        /// Roblox ignores the lower end when there is no upper one.
        const DEAREST: u64 = 1_000_000_000;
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
        if self.least.is_some() || self.most.is_some() {
            let most = self.most.unwrap_or(DEAREST);
            text += &format!("&MinPrice={}&MaxPrice={most}", self.least.unwrap_or(1).min(most));
        }
        if self.not_sold_too {
            text += "&IncludeNotForSale=true";
        }
        match &self.maker {
            Some(Maker { id, group, .. }) if *id > 0 => {
                text += &format!("&CreatorTargetId={id}&CreatorType={}", if *group { "Group" } else { "User" });
            }
            Some(maker) => text += &format!("&CreatorName={}", enc(&maker.name)),
            None => {}
        }
        text
    }

    /// How many filters are set, besides the words and the department.
    pub fn filters(&self) -> usize {
        let set = [self.order != Order::Relevance, self.least.is_some() || self.most.is_some(), self.limited, self.not_sold_too, self.maker.is_some()];
        set.into_iter().filter(|set| *set).count()
    }

    /// Everything in the shop, where the rows with suggestions are.
    pub fn is_front(&self, everything: &str) -> bool {
        self.words.is_empty() && self.filters() == 0 && (self.department.is_empty() || self.department == everything)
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
/// That game, by the number Roblox gave it. Its name can't tell, because Roblox decides which names it
/// accepts. While the game isn't public, nothing is sold there.
pub const STORE: u64 = 10_798_927_894;

/// As many things as Roblox offers in one window, and as fit into what a game can be told.
pub const AT_ONCE: usize = 16;

/// How the game is told what to offer: a letter for the kind, and the number in base 36, as there is
/// not much room. `shop-game/` reads it.
pub fn for_the_store(keys: &[Key]) -> String {
    let one = |key: &Key| {
        let (mut left, mut digits) = (key.id, Vec::new());
        while left > 0 {
            digits.push(char::from_digit((left % 36) as u32, 36).unwrap_or('0'));
            left /= 36;
        }
        let digits: String = digits.iter().rev().collect();
        format!("{}{digits}", if key.bundle { 'b' } else { 'a' })
    };
    format!("~{}", keys.iter().take(AT_ONCE).map(one).collect::<Vec<_>>().join("."))
}

impl Key {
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
    /// The same goes for whether the user has marked it as a favourite.
    pub favorited: Option<bool>,
    pub picture: String,
}

/// A whole avatar somebody put together: Roblox calls it a look.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub id: String,
    pub name: String,
    pub maker: Maker,
    /// For everything in it together.
    pub price: Option<u64>,
    pub favorites: u64,
    /// The number under which Roblox draws it.
    pub outfit: Option<u64>,
    pub picture: String,
    /// What it consists of, and the body below. `None` until somebody wants to know.
    pub inside: Option<Inside>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Inside {
    pub items: Vec<Item>,
    /// Without anything on.
    pub body: AvatarLook,
    /// How its maker moved some of it.
    pub fits: Vec<(u64, Fit)>,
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

/// What the avatar beside the shelves has on, besides the user's own things.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tried {
    /// Last one last.
    pub items: Vec<Item>,
    /// The body of a whole avatar that is tried, and the number of that avatar. The user's own things
    /// are off then.
    pub style: Option<(String, AvatarLook)>,
    /// How accessories were moved, turned and resized, by the number of the piece.
    pub fits: Vec<(u64, Fit)>,
}

impl Tried {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.style.is_none()
    }

    pub fn has(&self, key: Key) -> bool {
        self.items.iter().any(|item| item.key == key)
    }

    /// What everything costs together that isn't owned. Nothing if some of it isn't sold.
    pub fn total(&self) -> Option<u64> {
        self.to_buy().try_fold(0, |sum, item| match item.cost {
            Cost::NotSold => None,
            Cost::Free => Some(sum),
            Cost::Robux(n) => Some(sum + n),
        })
    }

    /// The accessories among it that can be moved, by piece, with the item they belong to.
    pub fn adjustable(&self) -> impl Iterator<Item = (&Piece, &Item)> {
        self.items.iter().flat_map(|item| item.wearable().map(move |piece| (piece, item))).filter(|(piece, _)| wardrobe::is_adjustable(piece.kind))
    }

    pub fn to_buy(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|item| !item.owned)
    }

    /// The user's look with all of it on, in the order it was tried.
    pub fn dress(&self, own: &AvatarLook, stack: bool) -> AvatarLook {
        let mut look = match &self.style {
            Some((_, body)) => body.clone(),
            None => own.clone(),
        };
        for item in &self.items {
            // The parts of a bundle have no pictures of their own.
            let picture = if item.key.bundle { "" } else { &item.picture };
            for piece in item.wearable() {
                let piece = Wearable { picture: picture.to_owned(), ..worn(piece) };
                wardrobe::wear(&mut look, piece, stack || self.style.is_some());
            }
        }
        for (id, fit) in &self.fits {
            wardrobe::fit(&mut look, *id, *fit);
        }
        look
    }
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

/// What is open instead of the shelves.
pub enum View {
    /// Everything Roblox recommends.
    Recommended,
    Item(Box<Opened>),
    /// A whole avatar, by its number.
    Style(String),
    /// Everything that is tried on, to be changed or bought.
    Checkout,
    /// Moving, turning and resizing what is tried. `Shop::fitting` says which.
    Adjust,
}

/// What the user wants from the shop.
#[derive(Clone)]
pub enum Wish {
    /// What `Shop::query` says, from the beginning.
    Load,
    /// Goes back to the shelves and looks for this instead.
    Show(Query),
    More,
    MoreStyles,
    /// What begins like the words in the search field.
    Suggest,
    SeeRecommended,
    Open(Key),
    /// Opens a whole avatar, which also puts it on.
    OpenStyle(String),
    Checkout,
    /// Opens the sliders for an accessory, by the number of the piece.
    Adjust(u64),
    Back,
    /// Opens our game on Roblox, which offers them there.
    Buy(Vec<Key>),
    /// Marks it as a favourite, or takes that back.
    Favorite(Key, bool),
    /// Puts it on the avatar, or takes it off again.
    Try(Item),
    TryStyle(String),
    /// Keeps everything on that is tried, as it is all owned by now.
    Keep,
    Fit(u64, Fit),
    /// Takes everything off that was tried.
    Undress,
    Undo,
    Redo,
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
    Recommended(Result<Vec<Item>, String>),
    /// The numbers of whole avatars for these words, of which the first follow as `Styles`.
    StyleList(Vec<String>),
    /// The numbers they were asked for by. True adds to the list.
    Styles(bool, Result<Vec<Style>, String>),
    StyleInside(String, Result<Inside, String>),
    Suggestions(Result<Vec<String>, String>),
    /// Everything about the item that is open. Ahead of `Similar`.
    Item(Box<Item>),
    Similar(Key, Result<Vec<Item>, String>),
    /// What is being tried on, with today's prices and whether it is owned.
    Checked(Result<Vec<Item>, String>),
    Favorited(Key, bool, Result<(), String>),
    /// The avatar with what was tried, as a flat picture. Ahead of `Figure`.
    Flat(String),
    Figure(Result<avatar_3d::Loaded, String>),
}

/// How many steps can be taken back.
const HISTORY: usize = 40;

/// Everything of the page that lasts between frames.
#[derive(Default)]
pub struct Shop {
    /// Somebody has been there, or is about to.
    pub wanted: bool,
    pub departments: Vec<Department>,
    /// The place of our game that sells things, if there is one.
    pub store: Option<u64>,
    pub query: Query,
    /// What is in the search field. It counts once Enter is pressed.
    pub words: String,
    /// When it was last changed, until suggestions have been asked for.
    pub typed: Option<Instant>,
    pub suggestions: Vec<String>,
    pub filters_open: bool,
    /// What is written there: the lowest price, the highest, and a maker.
    pub filter_words: [String; 3],
    pub items: Vec<Item>,
    /// Where the next page begins. `None`: this is all.
    pub next: Option<String>,
    /// There was an answer, even if it had nothing in it.
    pub answered: bool,
    pub loading: bool,
    pub loading_more: bool,
    pub error: Option<String>,
    /// What Roblox suggests to this user.
    pub recommended: Vec<Item>,
    pub recommended_loading: bool,
    pub styles: Vec<Style>,
    /// Those that were not asked about yet.
    pub more_styles: Vec<String>,
    /// The words they were looked for by, once that was done.
    pub styles_for: Option<String>,
    pub styles_loading: bool,
    /// One of them is being looked into.
    pub opening: bool,
    pub styles_error: Option<String>,

    /// The last one is on screen. None: the shelves are.
    pub open: Vec<View>,
    pub tried: Tried,
    before: Vec<Tried>,
    after: Vec<Tried>,
    /// What is being dragged or slid, since its steps count as one.
    fitted: Option<(u64, Instant)>,
    pub fitting: Fitting,
    /// The drawing has to wait for the clicking to end.
    pub changed: Option<Instant>,
    /// Prices and ownership are being looked up for the checkout.
    pub checking: bool,
    pub stage: Stage,
    /// The same as a flat picture.
    pub flat: Option<String>,
}

impl Shop {
    /// What is known about an item, from wherever it is on screen.
    pub fn known(&self, key: Key) -> Option<&Item> {
        let similar = self.open.iter().filter_map(|view| if let View::Item(open) = view { open.similar.as_deref() } else { None });
        let inside = self.styles.iter().filter_map(|style| Some(style.inside.as_ref()?.items.as_slice()));
        let lists = [&*self.items, &self.recommended, &self.tried.items].into_iter().chain(similar).chain(inside);
        lists.flatten().find(|item| item.key == key)
    }

    pub fn style(&self, id: &str) -> Option<&Style> {
        self.styles.iter().find(|style| style.id == id)
    }

    /// The page of this item, if it is open.
    pub fn opened(&mut self, key: Key) -> Option<&mut Opened> {
        let open = self.open.iter_mut().rev().filter_map(|view| if let View::Item(open) = view { Some(&mut **open) } else { None });
        open.into_iter().find(|open| open.key == key)
    }

    /// Every copy of an item there is.
    pub fn everywhere(&mut self, key: Key) -> impl Iterator<Item = &mut Item> {
        let open = self.open.iter_mut().filter_map(|view| if let View::Item(open) = view { open.item.as_mut() } else { None });
        let lists = [&mut self.items, &mut self.recommended, &mut self.tried.items];
        lists.into_iter().flatten().chain(open).filter(move |item| item.key == key)
    }

    /// Changes what is tried. Can be taken back.
    pub fn try_change(&mut self, change: impl FnOnce(&mut Tried)) {
        let before = self.tried.clone();
        change(&mut self.tried);
        if self.tried == before {
            return;
        }
        self.before.push(before);
        if self.before.len() > HISTORY {
            self.before.remove(0);
        }
        self.after.clear();
        self.fitted = None;
        self.changed = Some(Instant::now());
    }

    /// Moves, turns or resizes an accessory on the avatar. All of it that follows closely is one step.
    pub fn fit(&mut self, id: u64, fit: Fit) {
        let now = Instant::now();
        let same = self.fitted.is_some_and(|(before, at)| before == id && now.duration_since(at).as_millis() < 1000);
        let put = |tried: &mut Tried| {
            tried.fits.retain(|(other, _)| *other != id);
            tried.fits.push((id, fit));
        };
        if same {
            put(&mut self.tried);
            self.changed = Some(now);
        } else {
            self.try_change(put);
        }
        self.fitted = Some((id, now));
    }

    pub fn can_undo(&self) -> bool {
        !self.before.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.after.is_empty()
    }

    /// Tells what is open apart from everything else that can be.
    pub fn view_key(&self) -> u64 {
        let which = match self.open.last() {
            None => return 0,
            Some(View::Recommended) => 1,
            Some(View::Checkout) => 2,
            Some(View::Adjust) => 3,
            Some(View::Item(open)) => open.key.id << 1 | u64::from(open.key.bundle),
            Some(View::Style(id)) => id.parse().unwrap_or(4),
        };
        which.wrapping_mul(64).wrapping_add(self.open.len() as u64)
    }

    pub fn step(&mut self, forward: bool) {
        let (from, to) = if forward { (&mut self.after, &mut self.before) } else { (&mut self.before, &mut self.after) };
        if let Some(next) = from.pop() {
            to.push(std::mem::replace(&mut self.tried, next));
            (self.fitted, self.changed) = (None, Some(Instant::now()));
        }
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
            least: Some(20),
            most: Some(100),
            limited: true,
            not_sold_too: true,
            maker: Some(Maker { id: 7, group: true, ..Maker::default() }),
        };
        assert_eq!(
            all.text(),
            "taxonomy=abc&Limit=60&SortType=4&salesTypeFilter=2&Keyword=%E0%B8%AB%E0%B8%A1%E0%B8%A7%E0%B8%81%20%26%20co\
             &MinPrice=20&MaxPrice=100&IncludeNotForSale=true&CreatorTargetId=7&CreatorType=Group"
        );
        assert_eq!((all.filters(), all.is_front("abc"), Query::default().is_front("")), (5, false, true));
        let named = Query { maker: Some(Maker { name: "A b".to_owned(), ..Maker::default() }), least: Some(300), ..Query::default() };
        assert!(named.text().ends_with("&MinPrice=300&MaxPrice=1000000000&CreatorName=A%20b"), "{}", named.text());
        let cheap = Query { most: Some(50), ..Query::default() }.text();
        assert!(cheap.ends_with("&MinPrice=1&MaxPrice=50"), "what is free is asked for by itself: {cheap}");
        let free = Query { most: Some(0), ..Query::default() }.text();
        assert!(free.ends_with("&MinPrice=0&MaxPrice=0"), "{free}");
    }

    #[test]
    fn the_game_is_told_in_few_letters() {
        let key = |id, bundle| Key { id, bundle };
        assert_eq!(for_the_store(&[key(16_630_147, false), key(182, true)]), "~a9wfwj.b52");
        let many: Vec<Key> = (0..40).map(|i| key(99_999_999_999_990 + i, false)).collect();
        let told = for_the_store(&many);
        assert!(told.len() <= 200 && told.matches('.').count() == AT_ONCE - 1, "{} letters", told.len());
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
        let on = |items: &[Item], stack| Tried { items: items.to_vec(), ..Tried::default() }.dress(&look(), stack);
        assert_eq!(ids(on(&things, true)), [1, 3, 4, 51, 52], "a shirt takes the place of a shirt");
        assert_eq!(ids(on(&things[..1], false)), [2, 3], "without stacking a hat is swapped");
        let hats: Vec<Item> = (10..20).map(|id| item(id, 8, Cost::Free)).collect();
        assert_eq!(ids(on(&hats, true)).len(), 12, "more than Roblox lets anyone wear");

        let fit = Fit { position: [0.1, 0.0, 0.0], ..Fit::default() };
        let style = Some(("7".to_owned(), AvatarLook::wearing(Vec::new())));
        let whole = Tried { items: hats, style, fits: vec![(11, fit), (1, fit)] }.dress(&look(), false);
        assert_eq!(ids(whole.clone()).len(), 10, "nothing of the user's own below a whole avatar");
        assert_eq!((Fit::of(&whole.worn[1]), Fit::of(&whole.worn[0])), (fit, Fit::default()));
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
        let mut tried = Tried { items: vec![item(1, 8, Cost::Robux(95)), item(2, 8, Cost::Free), owned], ..Tried::default() };
        assert_eq!((tried.total(), tried.to_buy().count()), (Some(95), 2));
        tried.items.push(item(4, 8, Cost::NotSold));
        assert_eq!(tried.total(), None);
    }

    #[test]
    fn what_was_tried_can_be_taken_back() {
        let mut shop = Shop::default();
        shop.try_change(|tried| tried.items.push(item(1, 8, Cost::Free)));
        shop.try_change(|_| {});
        for n in 1..=5 {
            // One drag of a slider.
            shop.fit(1, Fit { position: [n as f32 * 0.01, 0.0, 0.0], ..Fit::default() });
        }
        assert_eq!((shop.before.len(), shop.tried.fits.len()), (2, 1));
        shop.step(false);
        assert!(shop.tried.fits.is_empty() && shop.tried.items.len() == 1);
        shop.step(false);
        assert!(shop.tried.is_empty() && !shop.can_undo() && shop.can_redo());
        shop.step(true);
        shop.step(true);
        assert_eq!(shop.tried.fits[0].1.position[0], 5.0 * 0.01, "all of the drag at once");
        shop.step(false);
        shop.try_change(|tried| tried.items.clear());
        assert!(!shop.can_redo(), "that way is gone");
    }
}
