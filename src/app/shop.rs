// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What the Shop page loads, and the fitting room.

use eframe::egui;

use super::questions::Ask;
use super::{DxmApp, DEMO};
use crate::api;
use crate::avatar_3d;
use crate::avatar_gpu::AvatarGpu;
use crate::shop::{self, Answer, Item, Key, Opened, Window, Wish};
use crate::roblox_process::Seat;
use crate::types::*;

impl DxmApp {
    pub(super) fn shop_wants(&mut self, wish: Wish) {
        match wish {
            Wish::Load => self.load_shop(false),
            Wish::Show(query) => {
                self.close_shop_window();
                self.shop.words.clone_from(&query.words);
                self.shop.query = query;
                self.load_shop(false);
            }
            Wish::More => self.load_shop(true),
            Wish::Open(key) => self.open_item(key),
            Wish::Buy(key) => match self.shop.store {
                Some(store) => self.join(store, None, Seat::Telling(key.for_the_store())),
                None => self.open_outside(key.link()),
            },
            Wish::FittingRoom => self.shop.window = Window::FittingRoom,
            Wish::CloseWindow => self.close_shop_window(),
            Wish::Try(item) => self.try_on(item),
            Wish::Undress => {
                self.shop.tried.clear();
                self.draw_tried();
            }
            Wish::Redraw => self.draw_tried(),
        }
    }

    /// When somebody comes to the page. What is there already stays.
    pub(super) fn load_missing_shop(&mut self) {
        if self.shop.departments.is_empty() {
            self.ask(Ask::Departments, api::fetch_departments, |found| Msg::Shop(Answer::Departments(found)));
        }
        if DEMO {
            // It starts nothing, but the button can be seen.
            self.shop.store = Some(1);
        } else if self.shop.store.is_none() {
            self.ask(Ask::Store, api::fetch_store, |found| Msg::Shop(Answer::Store(found)));
        }
        if !self.shop.answered {
            self.load_shop(false);
        }
    }

    fn load_shop(&mut self, more: bool) {
        let cursor = self.shop.next.clone().filter(|_| more);
        if more && (cursor.is_none() || self.shop.loading || self.shop.loading_more) {
            return;
        }
        if !more {
            // The rest of the last search is not wanted any more.
            self.give_up(Ask::MoreShop);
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

    fn open_item(&mut self, key: Key) {
        let item = self.shop.known(key).cloned();
        let kind = item.as_ref().and_then(|item| item.pieces.first()).map(|piece| piece.kind);
        self.shop.window = Window::Item(Opened { key, item, ..Opened::default() });
        let cookie = self.cookie.clone();
        self.ask_and_hear(
            Ask::ShopItem,
            move |courier| {
                let item = api::fetch_shop_item(key, cookie.as_deref())?;
                let kind = kind.or_else(|| Some(item.pieces.first()?.kind)).unwrap_or(0);
                courier.tell(Msg::Shop(Answer::Item(Box::new(item))));
                Ok(api::fetch_similar(key, kind))
            },
            move |similar| Msg::Shop(Answer::Similar(key, similar)),
        );
    }

    fn close_shop_window(&mut self) {
        self.shop.window = Window::None;
        self.give_up(Ask::ShopItem);
    }

    /// Call this before anything else in the frame looks at the keys: one Escape closes one thing.
    pub(super) fn close_shop_window_with_escape(&mut self, ctx: &egui::Context) {
        if self.page == Page::Shop
            && !matches!(self.shop.window, Window::None)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.close_shop_window();
        }
    }

    // The fitting room

    fn try_on(&mut self, item: Item) {
        if self.shop.tries(item.key) {
            self.shop.tried.retain(|tried| tried.key != item.key);
        } else if let Some(nothing) = Some(&item).filter(|item| !item.can_be_tried()) {
            self.say(format!("{} can't be seen on an avatar.", nothing.name));
            return;
        } else {
            self.shop.tried.push(item);
        }
        self.draw_tried();
    }

    /// Has the avatar drawn with what was tried. Nothing of it is put on or saved.
    pub(super) fn draw_tried(&mut self) {
        if self.shop.tried.is_empty() {
            self.give_up(Ask::Fitting);
            self.shop.stage.clear();
            self.shop.flat = None;
            return;
        }
        let (Some(cookie), Some(me)) = (self.cookie.clone(), self.my_id()) else { return };
        let Some(look) = self.wardrobe.look.clone() else {
            // `take_in_look` comes back here.
            self.load_avatar();
            return;
        };
        let look = shop::dress(look, &self.shop.tried, self.settings.avatar.stack);
        if self.shop.stage.gpu.is_none() {
            self.shop.stage.gpu = self.stage.gpu.as_ref().and_then(AvatarGpu::another);
        }
        if DEMO {
            self.shop.stage.take_in(me, avatar_3d::demo_figure(&look));
            return;
        }
        let solid = self.shop.stage.gpu.is_some();
        self.shop.stage.problem = None;
        self.ask_and_hear(
            Ask::Fitting,
            move |courier| {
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
        match answer {
            Answer::Departments(found) => self.shop.departments = found.unwrap_or_default(),
            // Without it there is still the item's page on roblox.com.
            Answer::Store(found) => self.shop.store = found.ok().flatten(),
            Answer::Found(more, page) => {
                self.shop.answered = true;
                self.shop.next = page.next;
                if !more {
                    self.shop.items.clear();
                }
                let known: std::collections::HashSet<Key> = self.shop.items.iter().map(|item| item.key).collect();
                self.shop.items.extend(page.items.into_iter().filter(|item| !known.contains(&item.key)));
            }
            Answer::Pictures(_, pictures) => {
                let mut pictures = pictures.unwrap_or_default();
                for item in &mut self.shop.items {
                    if let Some(picture) = pictures.remove(&item.key) {
                        item.picture = picture;
                    }
                }
            }
            Answer::Item(item) => {
                // What was being tried may turn out to be owned.
                if let Some(tried) = self.shop.tried.iter_mut().find(|tried| tried.key == item.key) {
                    tried.clone_from(&item);
                }
                if let Window::Item(open) = &mut self.shop.window
                    && open.key == item.key
                {
                    open.item = Some(*item);
                }
            }
            Answer::Similar(key, similar) => {
                if let Window::Item(open) = &mut self.shop.window
                    && open.key == key
                {
                    match similar {
                        Ok(similar) => open.similar = Some(similar),
                        Err(e) => open.error = Some(e),
                    }
                }
            }
            Answer::Flat(url) => self.shop.flat = Some(url),
            Answer::Figure(Ok(figure)) => {
                if let Some(me) = self.my_id() {
                    self.shop.stage.take_in(me, figure);
                }
            }
            Answer::Figure(Err(e)) => self.shop.stage.problem = Some(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shop::{Cost, Department, Page as Found, Piece};
    use crate::wardrobe::read_avatar;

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

    fn dressed() -> DxmApp {
        let mut app = DxmApp::for_tests();
        app.cookie = Some("secret".to_owned());
        let parts = ["head", "torso", "rightArm", "leftArm", "rightLeg", "leftLeg"];
        let colors: serde_json::Map<_, _> = parts.iter().map(|p| (format!("{p}Color"), "F5CD30".into())).collect();
        let look = serde_json::json!({ "playerAvatarType": "R15", "scales": { "height": 1.0 }, "bodyColors": colors, "assets": [] });
        app.wardrobe.load(read_avatar(&look).unwrap());
        app
    }

    #[test]
    fn the_shop_is_loaded_once_and_in_pages() {
        let mut app = DxmApp::for_tests();
        let asked = app.questions(|app| app.go(Page::Shop));
        assert_eq!(asked, 2 + u64::from(!DEMO), "departments, our game and the first page");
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
        let back = |app: &mut DxmApp| {
            app.go(Page::Settings);
            app.go(Page::Shop);
        };
        assert_eq!(app.questions(back), 0, "it is all there still");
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
    fn answers_go_to_the_window_they_are_for() {
        let mut app = DxmApp::for_tests();
        app.shop.items = vec![item(1, 8), item(2, 8)];
        app.shop_wants(Wish::Open(Key { id: 1, bundle: false }));
        let open = |app: &DxmApp| match &app.shop.window {
            Window::Item(open) => (open.item.as_ref().map(|item| (item.key.id, item.owned)), open.similar.as_ref().map(Vec::len)),
            _ => panic!("no window"),
        };
        assert_eq!(open(&app), (Some((1, false)), None));
        hear(&mut app, Answer::Item(Box::new(Item { owned: true, ..item(2, 8) })));
        hear(&mut app, Answer::Similar(Key { id: 2, bundle: false }, Ok(vec![item(9, 8)])));
        assert_eq!(open(&app), (Some((1, false)), None), "about another one");
        hear(&mut app, Answer::Item(Box::new(Item { owned: true, ..item(1, 8) })));
        hear(&mut app, Answer::Similar(Key { id: 1, bundle: false }, Ok(vec![item(9, 8)])));
        assert_eq!(open(&app), (Some((1, true)), Some(1)));
        assert!(app.shop.known(Key { id: 9, bundle: false }).is_some());
        app.shop_wants(Wish::CloseWindow);
        assert!(matches!(app.shop.window, Window::None));
    }

    #[test]
    fn buying_happens_in_our_game_or_on_the_site() {
        let mut app = dressed();
        hear(&mut app, Answer::Store(Ok(Some(50))));
        assert_eq!(app.questions(|app| app.shop_wants(Wish::Buy(Key { id: 5, bundle: true }))), 1);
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
        let asked = app.questions(|app| app.shop_wants(Wish::Try(item(5, 8))));
        assert_eq!((asked, ids(&app.shop.tried)), (u64::from(!DEMO), vec![5]));
        app.shop_wants(Wish::Try(item(6, 41)));
        assert!(app.wardrobe.look.as_ref().unwrap().worn.is_empty() && !app.wardrobe.unsaved());
        app.shop_wants(Wish::Try(item(5, 8)));
        assert_eq!(ids(&app.shop.tried), [6], "a second click takes it off");
        app.shop_wants(Wish::Try(item(7, 61)));
        assert_eq!(ids(&app.shop.tried), [6]);
        assert!(app.status.contains("can't be seen"), "an emote: {}", app.status);
        for id in 10..30 {
            app.shop_wants(Wish::Try(item(id, 8)));
        }
        assert_eq!(app.shop.tried.len(), 21, "there is no end to it");
        app.shop_wants(Wish::Undress);
        assert!(app.shop.tried.is_empty() && app.shop.flat.is_none() && !app.shop.stage.loading);
    }

    #[test]
    fn what_was_tried_waits_for_the_avatar() {
        let mut app = dressed();
        let look = app.wardrobe.look.take().unwrap();
        assert_eq!(app.questions(|app| app.shop_wants(Wish::Try(item(5, 8)))), 1, "the avatar");
        let asked = app.questions(|app| app.take_in(Msg::Look(Ok((look, Vec::new())))));
        assert!(DEMO || asked == 1, "the drawing");
    }
}
