// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What the Shop page loads, and the avatar beside its shelves with everything on that is tried.

use std::collections::HashSet;
use std::convert::Infallible;
use std::time::{Duration, Instant};

use eframe::egui;

use super::questions::Ask;
use super::{DxmApp, DEMO};
use crate::api;
use crate::avatar_3d;
use crate::avatar_gpu::AvatarGpu;
use crate::roblox_process::Seat;
use crate::shop::{self, Answer, Inside, Item, Key, Opened, Tried, View, Wish, AVATARS};
use crate::types::*;
use crate::wardrobe;

/// Roblox draws the avatar again once the clicking has ended for this long.
const SETTLED: Duration = Duration::from_millis(450);

impl DxmApp {
    pub(super) fn shop_wants(&mut self, wish: Wish) {
        match wish {
            Wish::Load => self.load_shop(false),
            Wish::Show(query) => {
                self.shop.open.clear();
                self.shop.words.clone_from(&query.words);
                self.shop.query = query;
                self.load_shop(false);
            }
            Wish::More => self.load_shop(true),
            Wish::MoreStyles => self.load_more_styles(),
            Wish::Suggest => {
                let words = self.shop.words.trim().to_owned();
                self.ask(Ask::Suggestions, move || api::suggest_words(&words), |found| Msg::Shop(Answer::Suggestions(found)));
            }
            Wish::SeeRecommended => self.shop.open.push(View::Recommended),
            Wish::Open(key) => self.open_item(key),
            Wish::OpenStyle(id) => {
                if self.shop.tried.style.as_ref().is_none_or(|(on, _)| *on != id) {
                    self.try_style(&id);
                }
                self.shop.open.push(View::Style(id));
            }
            Wish::Checkout => {
                self.shop.open.push(View::Checkout);
                self.check_prices();
            }
            Wish::Adjust(id) => {
                self.shop.fitting.item = Some(id);
                if !matches!(self.shop.open.last(), Some(View::Adjust)) {
                    self.shop.open.push(View::Adjust);
                }
            }
            Wish::Back => self.leave_shop_view(),
            Wish::Buy(keys) => match (self.shop.store, &keys[..]) {
                (_, []) => {}
                (Some(store), _) => self.join(store, None, Seat::Telling(shop::for_the_store(&keys))),
                (None, [key, ..]) => self.open_outside(key.link()),
            },
            Wish::Favorite(key, on) => self.mark_favorite(key, on),
            Wish::Try(item) => self.try_on(item),
            Wish::TryStyle(id) => match &self.shop.tried.style {
                Some((on, _)) if *on == id => self.shop.try_change(|tried| *tried = Tried::default()),
                _ => self.try_style(&id),
            },
            Wish::Keep => self.keep_tried(),
            Wish::Fit(id, fit) => self.shop.fit(id, fit),
            Wish::Undress => self.shop.try_change(|tried| *tried = Tried::default()),
            Wish::Undo => self.shop.step(false),
            Wish::Redo => self.shop.step(true),
            Wish::Redraw => {
                self.shop.stage.problem = None;
                self.shop.changed = Some(Instant::now());
            }
        }
    }

    /// When somebody comes to the page, or is about to. What is there already stays, and so does
    /// what is on its way.
    pub(super) fn load_missing_shop(&mut self) {
        let now = Instant::now();
        if self.shop.departments.is_empty() && !self.asked.running(Ask::Departments, now) {
            self.ask(Ask::Departments, api::fetch_departments, |found| Msg::Shop(Answer::Departments(found)));
        }
        if DEMO {
            // It starts nothing, but the button can be seen.
            self.shop.store = Some(1);
        } else if self.shop.store.is_none() && !self.asked.running(Ask::Store, now) {
            self.ask(Ask::Store, api::fetch_store, |found| Msg::Shop(Answer::Store(found)));
        }
        if !self.shop.answered && !self.asked.running(Ask::Shop, now) {
            self.load_shop(false);
        }
        // It may have been changed on the Avatar page since.
        if !self.asked.running(Ask::Fitting, now) {
            self.shop.changed = Some(now);
        }
        self.shop.wanted = true;
        self.load_missing_look();
        self.show_tried();
    }

    // The shelves

    fn load_shop(&mut self, more: bool) {
        if self.shop.query.department == AVATARS {
            self.load_styles(self.shop.query.words.clone());
            return;
        }
        let cursor = self.shop.next.clone().filter(|_| more);
        if more && (cursor.is_none() || self.shop.loading || self.shop.loading_more) {
            return;
        }
        if !more {
            // The rest of the last search is not wanted any more.
            self.give_up(Ask::MoreShop);
            self.shop.suggestions.clear();
            if self.shop.query.is_front(self.shop.departments.first().map_or("", |d| &d.id)) {
                self.load_shop_front();
            }
        }
        let query = self.shop.query.clone();
        self.ask_and_hear(
            if more { Ask::MoreShop } else { Ask::Shop },
            move |courier| {
                let page = api::search_shop(&query, cursor.as_deref())?;
                let keys: Vec<Key> = page.items.iter().map(|item| item.key).collect();
                courier.tell(Msg::Shop(Answer::Found(more, page)));
                Ok(api::fetch_shop_pictures(&keys))
            },
            move |pictures| Msg::Shop(Answer::Pictures(more, pictures)),
        );
    }

    /// The rows above the shelves, which Roblox fills for this user.
    fn load_shop_front(&mut self) {
        if self.shop.recommended.is_empty() {
            let cookie = self.cookie.clone().filter(|_| !DEMO);
            let job = move || api::fetch_recommended(cookie.as_deref());
            self.ask(Ask::Recommended, job, |found| Msg::Shop(Answer::Recommended(found)));
        }
        self.load_styles(String::new());
    }

    fn load_styles(&mut self, words: String) {
        if self.shop.styles_for.as_ref() == Some(&words) {
            return;
        }
        self.give_up(Ask::MoreStyles);
        self.shop.suggestions.clear();
        (self.shop.styles_for, self.shop.more_styles) = (Some(words.clone()), Vec::new());
        // The one that is tried stays known, whatever comes now.
        let tried = self.shop.tried.style.as_ref().map(|(id, _)| id.clone());
        self.shop.styles.retain(|style| Some(&style.id) == tried.as_ref());
        let cookie = self.cookie.clone();
        self.ask_and_hear(
            Ask::Styles,
            move |courier| {
                let ids = api::fetch_style_list(&words, cookie.as_deref())?;
                let first = ids[..ids.len().min(api::STYLES_AT_ONCE)].to_vec();
                courier.tell(Msg::Shop(Answer::StyleList(ids)));
                if first.is_empty() { Ok(Vec::new()) } else { api::fetch_styles(&first, cookie.as_deref()) }
            },
            |found| Msg::Shop(Answer::Styles(false, found)),
        );
    }

    fn load_more_styles(&mut self) {
        if self.shop.more_styles.is_empty() || self.shop.styles_loading {
            return;
        }
        let ids = self.shop.more_styles.clone();
        let cookie = self.cookie.clone();
        self.ask(
            Ask::MoreStyles,
            move || api::fetch_styles(&ids[..ids.len().min(api::STYLES_AT_ONCE)], cookie.as_deref()),
            |found| Msg::Shop(Answer::Styles(true, found)),
        );
    }

    // What is open instead of them

    fn open_item(&mut self, key: Key) {
        let item = self.shop.known(key).cloned();
        self.shop.open.push(View::Item(Box::new(Opened { key, item, ..Opened::default() })));
        self.ask_about_item(key);
    }

    fn ask_about_item(&mut self, key: Key) {
        let kind = self.shop.known(key).and_then(|item| item.pieces.first()).map(|piece| piece.kind);
        let (cookie, me) = (self.cookie.clone().filter(|_| !DEMO), self.my_id());
        self.ask_and_hear(
            Ask::ShopItem,
            move |courier| {
                let item = api::fetch_shop_item(key, cookie.as_deref(), me)?;
                let kind = kind.or_else(|| Some(item.pieces.first()?.kind)).unwrap_or(0);
                courier.tell(Msg::Shop(Answer::Item(Box::new(item))));
                Ok(api::fetch_similar(key, kind))
            },
            move |similar| Msg::Shop(Answer::Similar(key, similar)),
        );
    }

    fn leave_shop_view(&mut self) {
        self.shop.open.pop();
        self.shop.fitting.item = None;
        self.give_up(Ask::ShopItem);
        // It may have been left before everything about it was there.
        if let Some(View::Item(open)) = self.shop.open.last()
            && open.similar.is_none()
        {
            self.ask_about_item(open.key);
        }
    }

    /// Call this before anything else in the frame looks at the keys: one Escape closes one thing.
    pub(super) fn leave_shop_view_with_escape(&mut self, ctx: &egui::Context) {
        if self.page == Page::Shop
            && (!self.shop.open.is_empty() || self.shop.filters_open)
            && !ctx.egui_wants_keyboard_input()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            if self.shop.open.is_empty() {
                self.shop.filters_open = false;
            } else {
                self.leave_shop_view();
            }
        }
    }

    fn mark_favorite(&mut self, key: Key, on: bool) {
        let (Some(cookie), Some(me)) = (self.cookie.clone(), self.my_id()) else { return };
        let job = move || api::mark_favorite(key, on, me, &cookie);
        if self.ask(Ask::Mark(key), job, move |done| Msg::Shop(Answer::Favorited(key, on, done))) {
            self.shop.everywhere(key).for_each(|item| item.favorited = Some(on));
        }
    }

    /// What is tried may have been bought, or become dearer, since it was put on.
    fn check_prices(&mut self) {
        if self.shop.tried.items.is_empty() || DEMO {
            return;
        }
        let (items, cookie, me) = (self.shop.tried.items.clone(), self.cookie.clone(), self.my_id());
        let job = move || Ok(api::check_items(&items, cookie.as_deref(), me));
        self.ask(Ask::Checkout, job, |found| Msg::Shop(Answer::Checked(found)));
    }

    // The avatar beside them

    fn try_on(&mut self, item: Item) {
        if !item.can_be_tried() {
            self.say(format!("{} can't be seen on an avatar.", item.name));
            return;
        }
        self.shop.try_change(|tried| {
            if tried.has(item.key) {
                tried.items.retain(|other| other.key != item.key);
                tried.fits.retain(|(id, _)| item.pieces.iter().all(|piece| piece.id != *id));
            } else {
                tried.items.push(item);
            }
        });
    }

    /// Puts a whole avatar on, as soon as it is known what it consists of.
    fn try_style(&mut self, id: &str) {
        match self.shop.style(id).and_then(|style| style.inside.clone()) {
            Some(inside) => self.put_on_style(id.to_owned(), inside),
            None => {
                let (id, of) = (id.to_owned(), id.to_owned());
                self.ask(Ask::StyleInside, move || api::fetch_style_inside(&id), |found| {
                    Msg::Shop(Answer::StyleInside(of, found))
                });
            }
        }
    }

    fn put_on_style(&mut self, id: String, inside: Inside) {
        let Inside { items, body, fits } = inside;
        self.shop.try_change(|tried| *tried = Tried { items, style: Some((id, body)), fits });
    }

    /// What is owned by now goes on for good, and is saved like any other change of the avatar.
    fn keep_tried(&mut self) {
        let Some(own) = &self.wardrobe.look else { return };
        if self.shop.tried.to_buy().next().is_some() {
            self.say("Some of it isn't yours yet.");
            return;
        }
        let look = self.shop.tried.dress(own, self.settings.avatar.stack);
        let Ok(()) = self.wardrobe.edit::<Infallible>(u64::MAX, |now| {
            *now = look;
            Ok(())
        });
        self.avatar_edited();
        self.shop.try_change(|tried| *tried = Tried::default());
        self.say("It's on your avatar now.");
    }

    /// The user's avatar with everything on that is tried, in every frame that shows it. What is
    /// stiff moves at once. For the rest Roblox draws it again as soon as the clicking has ended.
    pub fn show_tried(&mut self) -> Option<AvatarLook> {
        let look = self.shop.tried.dress(self.wardrobe.look.as_ref()?, self.settings.avatar.stack);
        if self.shop.stage.gpu.is_none() {
            self.shop.stage.gpu = self.stage.gpu.as_ref().and_then(AvatarGpu::another);
        }
        let missing = self.shop.stage.wear(&look);
        self.fetch_kits(missing);
        if let Some(changed) = self.shop.changed {
            let now = Instant::now();
            let waited = now.saturating_duration_since(changed);
            // Files that are on their way may make a drawing needless.
            let hurry = DEMO || (self.shop.stage.is_empty() && self.shop.tried.is_empty());
            if !hurry && waited < SETTLED {
                self.ctx.request_repaint_after(SETTLED - waited);
            } else if hurry || !self.asked.running(Ask::Kits, now) {
                self.shop.changed = None;
                self.have_tried_drawn(&look);
            }
        }
        Some(look)
    }

    fn have_tried_drawn(&mut self, look: &AvatarLook) {
        let (Some(cookie), Some(me)) = (self.cookie.clone(), self.my_id()) else { return };
        if DEMO {
            self.shop.stage.take_in(me, avatar_3d::demo_figure(look));
            return;
        }
        if !self.shop.stage.is_empty() && !self.shop.stage.lacks(look) {
            self.give_up(Ask::Fitting);
            return;
        }
        let solid = self.shop.stage.gpu.is_some();
        // Nothing tried, and Roblox has a drawing of that already.
        let own = self.shop.tried.is_empty() && self.wardrobe.on_roblox().is_some_and(|own| own.worn == look.worn);
        let own = own && wardrobe::only_here(look).is_empty();
        if own && !solid {
            self.shop.flat = None;
            return;
        }
        let (look, shown) = (look.clone(), self.shop.stage.url().map(str::to_owned));
        self.shop.stage.problem = None;
        self.ask_and_hear(
            Ask::Fitting,
            move |courier| {
                if own {
                    return avatar_3d::load_avatar_3d_data(me, Some(&cookie), Some(&look), shown.as_deref());
                }
                let flat = || avatar_3d::load_flat_look(&look, &cookie).map(|url| courier.tell(Msg::Shop(Answer::Flat(url))));
                if solid {
                    return api::both(flat, || avatar_3d::load_look(&look, &cookie)).1;
                }
                // Without the graphics card the flat picture is all there is.
                flat().map(|()| avatar_3d::Loaded::Same)
            },
            |figure| Msg::Shop(Answer::Figure(figure)),
        );
    }

    // Answers

    pub(super) fn shop_answers(&mut self, answer: Answer) {
        let shop = &mut self.shop;
        match answer {
            Answer::Departments(found) => shop.departments = found.unwrap_or_default(),
            // Without it there is still the item's page on roblox.com.
            Answer::Store(found) => shop.store = found.ok().flatten(),
            Answer::Found(more, page) => {
                shop.answered = true;
                shop.next = page.next;
                if !more {
                    shop.items.clear();
                }
                let known: HashSet<Key> = shop.items.iter().map(|item| item.key).collect();
                shop.items.extend(page.items.into_iter().filter(|item| !known.contains(&item.key)));
            }
            Answer::Pictures(_, pictures) => {
                let mut pictures = pictures.unwrap_or_default();
                for item in &mut shop.items {
                    if let Some(picture) = pictures.remove(&item.key) {
                        item.picture = picture;
                    }
                }
            }
            Answer::Recommended(found) => shop.recommended = found.unwrap_or_default(),
            Answer::StyleList(ids) => shop.more_styles = ids,
            Answer::Styles(_, Ok(found)) => {
                // Asked for were the first ones, and some of them may be gone from Roblox.
                let asked = shop.more_styles.len().min(api::STYLES_AT_ONCE);
                shop.more_styles.drain(..asked);
                let known: HashSet<String> = shop.styles.iter().map(|style| style.id.clone()).collect();
                shop.styles.extend(found.into_iter().filter(|style| !known.contains(&style.id)));
            }
            Answer::Styles(more, Err(_)) => {
                if !more {
                    // The next visit tries again.
                    shop.styles_for = None;
                }
            }
            Answer::StyleInside(id, Ok(inside)) => {
                if let Some(style) = shop.styles.iter_mut().find(|style| style.id == id) {
                    style.inside = Some(inside.clone());
                }
                self.put_on_style(id, inside);
            }
            Answer::StyleInside(_, Err(e)) => self.say(e),
            Answer::Suggestions(found) => shop.suggestions = found.unwrap_or_default(),
            Answer::Checked(found) => {
                for now in found.unwrap_or_default() {
                    for item in shop.everywhere(now.key) {
                        (item.cost, item.owned, item.stock) = (now.cost, now.owned, now.stock);
                    }
                }
            }
            Answer::Favorited(key, on, done) => {
                if let Err(e) = done {
                    shop.everywhere(key).for_each(|item| item.favorited = Some(!on));
                    self.say(e);
                }
            }
            Answer::Item(item) => {
                // What was being tried may turn out to be owned.
                for known in shop.everywhere(item.key) {
                    known.clone_from(&item);
                }
                if let Some(open) = shop.opened(item.key) {
                    open.item = Some(*item);
                }
            }
            Answer::Similar(key, similar) => {
                if let Some(open) = shop.opened(key) {
                    match similar {
                        Ok(similar) => open.similar = Some(similar),
                        Err(e) => open.error = Some(e),
                    }
                }
            }
            Answer::Flat(url) => shop.flat = Some(url),
            Answer::Figure(Ok(figure)) => {
                if let Some(me) = self.my_id() {
                    self.shop.stage.take_in(me, figure);
                }
            }
            Answer::Figure(Err(e)) => shop.stage.problem = Some(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shop::{Cost, Department, Page as Found, Piece, Query, Style};
    use crate::wardrobe::{read_avatar, Fit};

    fn item(id: u64, kind: u64) -> Item {
        let pieces = vec![Piece { id, name: format!("Thing {id}"), kind }];
        Item { key: Key { id, bundle: false }, name: format!("Thing {id}"), cost: Cost::Robux(95), pieces, ..Item::default() }
    }

    fn ids(items: &[Item]) -> Vec<u64> {
        items.iter().map(|item| item.key.id).collect()
    }

    fn hear(app: &mut DxmApp, answer: Answer) {
        app.take_in(Msg::Shop(answer));
    }

    fn look() -> AvatarLook {
        let parts = ["head", "torso", "rightArm", "leftArm", "rightLeg", "leftLeg"];
        let colors: serde_json::Map<_, _> = parts.iter().map(|p| (format!("{p}Color"), "F5CD30".into())).collect();
        let look = serde_json::json!({ "playerAvatarType": "R15", "scales": { "height": 1.0 }, "bodyColors": colors, "assets": [] });
        read_avatar(&look).unwrap()
    }

    fn dressed() -> DxmApp {
        let mut app = DxmApp::for_tests();
        app.wardrobe.load(look());
        app
    }

    #[test]
    fn the_shop_is_loaded_once_and_in_pages() {
        let mut app = DxmApp::for_tests();
        let asked = app.questions(|app| app.go(Page::Shop));
        assert_eq!(asked, 5 + u64::from(!DEMO), "departments, our game, the avatar, two rows and the first page");
        assert!(app.shop.loading);
        hear(&mut app, Answer::Found(false, Found { items: vec![item(1, 8), item(2, 8)], next: Some("p2".to_owned()) }));
        assert_eq!(app.questions(|app| app.shop_wants(Wish::More)), 0, "its pictures are still on the way");
        hear(&mut app, Answer::Pictures(false, Ok([(Key { id: 2, bundle: false }, "https://t.example/2".to_owned())].into())));
        assert_eq!((app.shop.loading, app.shop.items[1].picture.as_str()), (false, "https://t.example/2"));

        assert_eq!(app.questions(|app| app.shop_wants(Wish::More)), 1);
        assert_eq!(app.questions(|app| app.shop_wants(Wish::More)), 0, "once at a time");
        hear(&mut app, Answer::Found(true, Found { items: vec![item(2, 8), item(3, 8)], next: None }));
        hear(&mut app, Answer::Pictures(true, Ok(Default::default())));
        assert_eq!(ids(&app.shop.items), [1, 2, 3]);
        assert_eq!(app.questions(|app| app.shop_wants(Wish::More)), 0, "that was all");
        hear(&mut app, Answer::Departments(Ok(vec![Department::default()])));
        app.wardrobe.load(look());
        let back = |app: &mut DxmApp| {
            app.go(Page::Settings);
            app.go(Page::Shop);
        };
        assert_eq!(app.questions(back), 0, "it is all there still");
    }

    #[test]
    fn a_mouse_on_the_tab_gets_everything_ready() {
        let mut app = DxmApp::for_tests();
        assert!(app.questions(|app| app.prepare(&Page::Shop)) > 4);
        assert_eq!(app.questions(|app| app.go(Page::Shop)), 0, "it is on its way already");
        // The avatar is drawn as soon as it is known what it wears, whatever page is open.
        app.start_at(Page::Home);
        app.take_in_look(Ok((look(), Vec::new())));
        assert!(app.shop.changed.is_none(), "nothing is left to be drawn");
        assert_eq!(app.questions(|app| app.go(Page::Shop)), 0);
        app.cookie = None;
        app.me = None;
        app.shop = crate::shop::Shop::default();
        assert_eq!(app.questions(|app| app.prepare(&Page::Shop)), 0, "nobody is signed in");
    }

    #[test]
    fn a_failure_is_told_and_can_be_repeated() {
        let mut app = DxmApp::for_tests();
        app.go(Page::Shop);
        hear(&mut app, Answer::Pictures(false, Err("No answer.".to_owned())));
        assert_eq!((app.shop.loading, app.shop.answered, app.shop.error.as_deref()), (false, false, Some("No answer.")));
        assert_eq!(app.questions(|app| app.shop_wants(Wish::Load)), 1);
    }

    #[test]
    fn answers_go_to_the_page_they_are_for() {
        let mut app = DxmApp::for_tests();
        app.shop.items = vec![item(1, 8), item(2, 8)];
        app.shop_wants(Wish::Open(Key { id: 1, bundle: false }));
        let open = |app: &DxmApp| match app.shop.open.last() {
            Some(View::Item(open)) => (open.item.as_ref().map(|item| (item.key.id, item.owned)), open.similar.as_ref().map(Vec::len)),
            _ => panic!("no item is open"),
        };
        assert_eq!(open(&app), (Some((1, false)), None));
        hear(&mut app, Answer::Item(Box::new(Item { owned: true, ..item(2, 8) })));
        hear(&mut app, Answer::Similar(Key { id: 2, bundle: false }, Ok(vec![item(9, 8)])));
        assert_eq!(open(&app), (Some((1, false)), None), "about another one");
        hear(&mut app, Answer::Item(Box::new(Item { owned: true, ..item(1, 8) })));
        hear(&mut app, Answer::Similar(Key { id: 1, bundle: false }, Ok(vec![item(9, 8)])));
        assert_eq!(open(&app), (Some((1, true)), Some(1)));
        assert!(app.shop.known(Key { id: 9, bundle: false }).is_some());
        app.shop_wants(Wish::Open(Key { id: 9, bundle: false }));
        assert_eq!((app.shop.open.len(), open(&app).0), (2, Some((9, false))));
        assert_eq!(app.questions(|app| app.shop_wants(Wish::Back)), 0, "all about the first one is there");
        assert_eq!(open(&app).0, Some((1, true)));
        app.shop_wants(Wish::Back);
        assert!(app.shop.open.is_empty() && app.shop.items[0].owned);
    }

    #[test]
    fn buying_happens_in_our_game_or_on_the_site() {
        let mut app = dressed();
        hear(&mut app, Answer::Store(Ok(Some(50))));
        assert_eq!(app.questions(|app| app.shop_wants(Wish::Buy(vec![Key { id: 5, bundle: true }]))), 1);
        assert!(app.launch.as_ref().is_some_and(|launch| launch.place == 50) && app.recent_ids.is_empty());
        hear(&mut app, Answer::Store(Err("offline".to_owned())));
        assert_eq!(app.shop.store, None);
        let mut thing = item(5, 8);
        assert!(thing.sold_in_games());
        thing.stock = Some((100, 0));
        assert!(!thing.sold_in_games(), "only resales are left");
    }

    #[test]
    fn trying_something_changes_nothing_of_the_avatar() {
        let mut app = dressed();
        app.shop_wants(Wish::Try(item(5, 8)));
        app.shop_wants(Wish::Try(item(6, 41)));
        assert_eq!(ids(&app.shop.tried.items), [5, 6]);
        assert!(app.wardrobe.look.as_ref().unwrap().worn.is_empty() && !app.wardrobe.unsaved());
        assert_eq!(app.show_tried().unwrap().worn.len(), 2);
        app.shop_wants(Wish::Try(item(5, 8)));
        assert_eq!(ids(&app.shop.tried.items), [6], "a second click takes it off");
        app.shop_wants(Wish::Try(item(7, 61)));
        assert_eq!(ids(&app.shop.tried.items), [6]);
        assert!(app.status.contains("can't be seen"), "an emote: {}", app.status);
        for id in 10..30 {
            app.shop_wants(Wish::Try(item(id, 8)));
        }
        assert_eq!(app.shop.tried.items.len(), 21, "there is no end to it");
        app.shop_wants(Wish::Undress);
        assert!(app.shop.tried.is_empty());
        app.shop_wants(Wish::Undo);
        assert_eq!(app.shop.tried.items.len(), 21);
    }

    #[test]
    fn roblox_draws_once_the_clicking_has_ended() {
        let mut app = dressed();
        app.shop_wants(Wish::Try(item(5, 8)));
        if !DEMO {
            assert_eq!(app.questions(|app| _ = app.show_tried()), 0, "more may follow");
        }
        app.shop.changed = Instant::now().checked_sub(SETTLED);
        assert_eq!(app.questions(|app| _ = app.show_tried()), u64::from(!DEMO));
        assert_eq!(app.questions(|app| _ = app.show_tried()), 0, "once is enough");
        hear(&mut app, Answer::Figure(Err("Too many.".to_owned())));
        assert_eq!(app.questions(|app| _ = app.show_tried()), 0, "only when the user says so");
        app.shop_wants(Wish::Redraw);
        assert!(app.shop.changed.is_some() && app.shop.stage.problem.is_none());
    }

    #[test]
    fn whole_avatars_come_in_portions_and_take_the_place_of_everything() {
        let mut app = dressed();
        app.shop_wants(Wish::Show(Query { department: AVATARS.to_owned(), ..Query::default() }));
        assert!(app.shop.styles_loading && !app.shop.loading);
        assert_eq!(app.questions(|app| app.shop_wants(Wish::Load)), 0, "it is on its way already");
        let style = |id: usize| Style { id: id.to_string(), ..Style::default() };
        hear(&mut app, Answer::StyleList((0..30).map(|id| id.to_string()).collect()));
        hear(&mut app, Answer::Styles(false, Ok((0..23).map(style).collect())));
        assert_eq!((app.shop.styles.len(), app.shop.more_styles.len()), (23, 6), "one of them was gone");
        assert_eq!(app.questions(|app| app.shop_wants(Wish::MoreStyles)), 1);
        hear(&mut app, Answer::Styles(true, Ok((24..30).map(style).collect())));
        assert_eq!((app.shop.styles.len(), app.shop.more_styles.len()), (29, 0));

        app.shop_wants(Wish::Try(item(5, 8)));
        assert_eq!(app.questions(|app| app.shop_wants(Wish::OpenStyle("3".to_owned()))), 1, "what it consists of");
        let inside = Inside { items: vec![item(7, 41), item(8, 11)], body: look(), fits: Vec::new() };
        hear(&mut app, Answer::StyleInside("3".to_owned(), Ok(inside)));
        assert_eq!(ids(&app.shop.tried.items), [7, 8]);
        assert!(matches!(app.shop.open.last(), Some(View::Style(id)) if id == "3"));
        app.shop_wants(Wish::TryStyle("3".to_owned()));
        assert!(app.shop.tried.is_empty());
        assert_eq!(app.questions(|app| app.shop_wants(Wish::TryStyle("3".to_owned()))), 0, "it is known by now");
        assert!(app.shop.tried.style.is_some());
        for tried in [vec![], vec![7, 8], vec![5]] {
            app.shop_wants(Wish::Undo);
            assert_eq!(ids(&app.shop.tried.items), tried);
        }
    }

    #[test]
    fn what_was_bought_goes_on_for_good_the_way_it_was_moved() {
        let mut app = dressed();
        app.shop_wants(Wish::Try(item(5, 8)));
        let fit = Fit { position: [0.0, 0.1, 0.0], ..Fit::default() };
        app.shop_wants(Wish::Adjust(5));
        app.shop_wants(Wish::Fit(5, fit));
        app.shop_wants(Wish::Keep);
        assert!(!app.wardrobe.unsaved(), "it isn't owned");
        hear(&mut app, Answer::Checked(Ok(vec![Item { owned: true, ..item(5, 8) }])));
        app.shop_wants(Wish::Keep);
        let worn = &app.wardrobe.look.as_ref().unwrap().worn;
        assert_eq!((worn.len(), Fit::of(&worn[0])), (1, fit));
        assert!(app.wardrobe.unsaved() && app.shop.tried.is_empty());
    }

    #[test]
    fn a_favorite_that_roblox_refuses_is_none() {
        let mut app = dressed();
        app.shop.items = vec![Item { favorited: Some(false), ..item(5, 8) }];
        let key = app.shop.items[0].key;
        assert_eq!(app.questions(|app| app.shop_wants(Wish::Favorite(key, true))), 1);
        assert_eq!(app.shop.items[0].favorited, Some(true));
        hear(&mut app, Answer::Favorited(key, true, Err("No.".to_owned())));
        assert_eq!((app.shop.items[0].favorited, app.status.as_str()), (Some(false), "No."));
    }
}
