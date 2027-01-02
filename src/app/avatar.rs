// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Loading, changing and saving the avatar. `wardrobe` has the rules and the draft; this carries
//! things between it, Roblox and the page.

use std::convert::Infallible;
use std::time::{Duration, Instant};

use super::questions::Ask;
use super::workers::Job;
use super::{DxmApp, DEMO};
use crate::api;
use crate::avatar_3d::{self, Loaded};
use crate::images;
use crate::types::*;
use crate::wardrobe::{self, OutfitLook};

/// Longer than the draft waits for the clicking to end.
const SETTLED: Duration = Duration::from_secs(1);
const NOT_LOADED: &str = "Your avatar is still loading.";

impl DxmApp {
    // The look

    pub(super) fn load_missing_avatar(&mut self) {
        self.load_missing_look();
        if self.stage.is_empty() && !self.asked.running(Ask::Figure, Instant::now()) {
            self.load_avatar_3d();
        }
        self.load_missing_items();
    }

    pub(super) fn load_missing_look(&mut self) {
        if self.wardrobe.look.is_none() && !self.asked.running(Ask::Look, Instant::now()) {
            self.load_avatar();
        }
    }

    pub fn load_avatar(&mut self) {
        let Some(cookie) = self.cookie.clone() else { return };
        self.ask(Ask::Look, move || api::look_and_skin_tones(&cookie), Msg::Look);
    }

    pub(super) fn take_in_look(&mut self, answer: Outcome<(AvatarLook, Vec<SkinTone>)>) {
        match answer {
            Ok((look, palette)) => {
                self.wardrobe.load(look);
                if !palette.is_empty() {
                    self.avatar_palette = palette;
                }
                self.avatar_err = None;
                if DEMO {
                    self.load_avatar_3d();
                }
            }
            Err(e) => {
                self.shop.stage.problem = Some(e.clone());
                self.avatar_err = Some(e);
                return;
            }
        }
        self.shop.changed = Some(Instant::now());
        if self.shop.wanted {
            self.show_tried();
        }
    }

    pub(super) fn refresh_avatar(&mut self) {
        self.say("Reading your avatar again...");
        avatar_3d::forget_lost_kits();
        self.load_avatar();
        if let Some(cookie) = self.cookie.clone().filter(|_| !DEMO) {
            self.ask_quietly(move || {
                // Roblox refuses when this is asked for too often, and its last drawing will do.
                let _ = wardrobe::redraw(&cookie);
                None
            });
        }
        self.load_avatar_3d();
        self.load_flat_pictures();
    }

    // Pictures of it

    /// The figure. A change while it loads means that it has to load once more.
    pub fn load_avatar_3d(&mut self) {
        let Some(me) = self.my_id() else { return };
        if DEMO {
            if let Some(look) = &self.wardrobe.look {
                self.stage.take_in(me, avatar_3d::demo_figure(look));
            }
            return;
        }
        // Without the graphics card there is only the flat picture.
        if self.stage.gpu.is_none() {
            return;
        }
        if self.asked.running(Ask::Figure, Instant::now()) {
            self.stage.outdated = true;
            return;
        }
        self.stage.problem = None;
        let (cookie, shown) = (self.cookie.clone(), self.stage.url().map(str::to_owned));
        // Roblox's own picture of the avatar lacks what is worn beyond its limits.
        let beyond = self.wardrobe.look.clone().filter(|look| !wardrobe::only_here(look).is_empty());
        let worn = self.wardrobe.on_roblox().cloned();
        self.ask(
            Ask::Figure,
            move || match (&beyond, &cookie) {
                (Some(look), Some(cookie)) => avatar_3d::load_look(look, cookie),
                _ => avatar_3d::load_avatar_3d_data(me, cookie.as_deref(), worn.as_ref(), shown.as_deref()),
            },
            move |figure| Msg::Figure { of: me, figure },
        );
    }

    pub(super) fn take_in_figure(&mut self, id: u64, figure: Outcome<Loaded>) {
        if self.my_id() == Some(id) {
            match figure {
                Ok(figure) => self.stage.take_in(id, figure),
                Err(e) => self.stage.problem = Some(e),
            }
        }
        if std::mem::take(&mut self.stage.outdated) {
            self.load_avatar_3d();
        }
    }

    /// Shows the look of this moment on the avatar, as far as that is possible without Roblox.
    pub fn show_look(&mut self) {
        if let Some(look) = &self.wardrobe.look {
            let missing = self.stage.wear(look);
            self.fetch_kits(missing);
        }
    }

    /// Gets what is needed to move these accessories here. Whatever can't be asked for now comes up
    /// again when the ones under way are there.
    pub(super) fn fetch_kits(&mut self, ids: Vec<u64>) {
        if ids.is_empty() || DEMO || self.asked.running(Ask::Kits, Instant::now()) {
            return;
        }
        let (cookie, ctx) = (self.cookie.clone(), self.ctx.clone());
        self.ask(
            Ask::Kits,
            move || {
                avatar_3d::fetch_kits(&ids, cookie.as_deref(), || ctx.request_repaint());
                Ok(())
            },
            |_| Msg::Kits,
        );
    }

    fn load_flat_pictures(&mut self) {
        if let Some(me) = self.me.as_ref().filter(|_| !DEMO) {
            let (id, body, face) = (me.player.id, me.body.clone(), me.player.face.clone());
            self.ask_quietly(move || Some(Msg::FlatPictures(api::fetch_user_renders(id, [&body, &face]))));
        }
    }

    pub(super) fn take_in_flat_pictures(&mut self, [body, face]: [String; 2]) {
        let Some(me) = &mut self.me else { return };
        for (shown, new) in [(&mut me.body, body), (&mut me.player.face, face)] {
            if !new.is_empty() && *shown != new {
                self.ctx.forget_image(shown);
                *shown = new;
            }
        }
        self.home_unsaved = true;
    }

    // Changing it

    /// Has to follow every change of the draft: saving begins with the next frame.
    pub fn avatar_edited(&mut self) {
        if DEMO {
            self.load_avatar_3d();
        }
        self.ctx.request_repaint();
    }

    pub(super) fn toggle_worn(&mut self, item: Wearable) {
        let Some(look) = &self.wardrobe.look else {
            self.say(NOT_LOADED);
            return;
        };
        let (id, name, on) = (item.id, item.name.clone(), !wardrobe::wears(look, item.id));
        let stack = self.settings.avatar.stack;
        let Ok(()) = self.wardrobe.edit::<Infallible>(id, |look| {
            if on {
                wardrobe::wear(look, item, stack);
            } else {
                wardrobe::take_off(look, id);
            }
            Ok(())
        });
        self.avatar_err = None;
        let beyond = self.wardrobe.look.as_ref().is_some_and(|look| wardrobe::only_here(look).iter().any(|a| a.id == id));
        self.say(match (on, beyond) {
            (true, true) => format!("Put on {name}. Only you see it: Roblox's limit is reached."),
            (true, false) => format!("Put on {name}."),
            (false, _) => format!("Took off {name}."),
        });
        self.avatar_edited();
    }

    /// For a number the user typed in.
    pub(super) fn find_item(&mut self, id: u64) {
        self.avatar_err = None;
        self.ask(Ask::Item, move || wardrobe::find_asset(id), Msg::Item);
    }

    pub(super) fn item_found(&mut self, found: Outcome<Wearable>) {
        match found {
            Ok(item) => {
                self.avatar_item_id.clear();
                if self.wardrobe.look.as_ref().is_some_and(|look| wardrobe::wears(look, item.id)) {
                    self.say(format!("You are wearing {} already.", item.name));
                } else {
                    self.toggle_worn(item);
                }
            }
            Err(e) => self.avatar_err = Some(e),
        }
    }

    // Saving it

    /// Sends the draft once the clicking has ended. `asked`: the user pressed the button, so there
    /// is nothing to wait for, and it doesn't matter whether saving by itself is on.
    pub fn save_avatar(&mut self, asked: bool) {
        if !asked && !self.settings.avatar.autosave {
            return;
        }
        let Some(cookie) = self.cookie.clone() else { return };
        let now = Instant::now() + if asked { SETTLED } else { Duration::ZERO };
        let busy = self.wardrobe.busy();
        match self.wardrobe.next_save(now) {
            Ok(Some((from, to))) => {
                let sent = Box::new(to.clone());
                self.ask(
                    Ask::SaveLook,
                    move || wardrobe::save(&cookie, &from, &to),
                    move |refused| Msg::LookSaved { sent, refused },
                );
            }
            // Something changed that Roblox doesn't keep, but the user sees it.
            Ok(None) if busy && !self.wardrobe.busy() => {
                self.home_unsaved = true;
                if self.wardrobe.look.as_ref().is_none_or(|look| self.stage.lacks(look)) {
                    self.load_avatar_3d();
                }
            }
            Ok(None) => {}
            Err(wait) => self.ctx.request_repaint_after(wait),
        }
    }

    pub(super) fn avatar_saved(&mut self, sent: AvatarLook, answer: Outcome<Vec<u64>>) {
        if self.wardrobe.saved(sent, answer) {
            // Roblox may still have refused some of it.
            self.say(self.wardrobe.problem.clone().unwrap_or_else(|| "Avatar saved.".to_owned()));
            // What was only moved is on screen already, and Roblox would draw the very same.
            if self.wardrobe.look.as_ref().is_none_or(|look| self.stage.lacks(look)) {
                self.load_avatar_3d();
            }
            self.load_flat_pictures();
        } else if let Some(problem) = self.wardrobe.problem.clone() {
            self.say(problem);
        }
    }

    /// What is still to be sent before the program closes or somebody else signs in. Without saving
    /// by itself, the user left it unsaved on purpose.
    pub(super) fn last_avatar_change(&mut self) -> Option<Job> {
        let cookie = self.cookie.clone().filter(|_| self.settings.avatar.autosave && !DEMO)?;
        let (from, to) = self.wardrobe.next_save(Instant::now() + SETTLED).ok().flatten()?;
        Some(Box::new(move || drop(wardrobe::save(&cookie, &from, &to))))
    }

    // Items

    pub(super) fn select_avatar_tab(&mut self, tab: AvatarTab) {
        self.avatar_tab = tab;
        self.load_missing_items();
    }

    fn load_missing_items(&mut self) {
        let (tab, now) = (self.avatar_tab, Instant::now());
        if tab == AvatarTab::Outfits {
            if self.avatar_outfits.is_none() && !self.asked.running(Ask::Outfits, now) {
                self.load_outfits(Piece::First);
            }
        } else if !self.avatar_items.contains_key(&tab) && !self.asked.running(Ask::Items(tab), now) {
            self.load_items(tab, Piece::First);
        }
    }

    /// Everything of a tab from the start. What is there stays until the new list has come.
    pub(super) fn refresh_avatar_tab(&mut self, tab: AvatarTab) {
        match tab {
            AvatarTab::Outfits => self.load_outfits(Piece::First),
            AvatarTab::Wearing | AvatarTab::Body => self.load_avatar(),
            _ => self.load_items(tab, Piece::First),
        }
    }

    pub(super) fn load_more_of_avatar_tab(&mut self, tab: AvatarTab) {
        if tab == AvatarTab::Outfits {
            self.load_outfits(Piece::Next);
        } else {
            self.load_items(tab, Piece::Next);
        }
    }

    fn load_items(&mut self, tab: AvatarTab, piece: Piece) {
        let (Some(cookie), Some(me)) = (self.cookie.clone(), self.my_id()) else { return };
        let more = piece == Piece::Next;
        let after = self.avatar_items.get(&tab).filter(|_| more).and_then(|known| known.next.clone());
        let busy = || self.asked.running(Ask::Items(tab), Instant::now());
        if tab.inventory_query().is_none() || (more && (after.is_none() || busy())) {
            return;
        }
        self.ask(
            Ask::Items(tab),
            move || api::owned_items(me, tab, after.as_deref(), &cookie),
            move |items| Msg::Items { tab, piece, items },
        );
    }

    pub(super) fn take_in_items(&mut self, tab: AvatarTab, piece: Piece, items: Batch<Wearable>) {
        let known = self.avatar_items.entry(tab).or_default();
        match piece {
            Piece::First => *known = items,
            Piece::Next => known.join(items, |item| item.id),
        }
    }

    // Outfits

    fn load_outfits(&mut self, piece: Piece) {
        let (Some(cookie), Some(me)) = (self.cookie.clone(), self.my_id()) else { return };
        let more = piece == Piece::Next;
        let after = self.avatar_outfits.as_ref().filter(|_| more).and_then(|known| known.next.clone());
        if more && (after.is_none() || self.asked.running(Ask::Outfits, Instant::now())) {
            return;
        }
        self.ask(
            Ask::Outfits,
            move || api::outfits_of(me, after.as_deref(), &cookie),
            move |outfits| Msg::Outfits { piece, outfits },
        );
    }

    /// Roblox repeats the own outfits on later pages, so those that are there are skipped.
    pub(super) fn take_in_outfits(&mut self, piece: Piece, outfits: Batch<Outfit>) {
        match &mut self.avatar_outfits {
            Some(known) if piece == Piece::Next => known.join(outfits, |outfit| outfit.id),
            all => *all = Some(outfits),
        }
    }

    pub(super) fn wear_outfit(&mut self, outfit: Outfit) {
        let Some(cookie) = self.cookie.clone() else { return };
        self.avatar_err = None;
        let (id, name) = (outfit.id, outfit.name);
        let text = format!("Putting on {name}...");
        let asked = self.ask(
            Ask::OutfitChange,
            move || OutfitLook::fetch(id, &cookie),
            move |look| Msg::OutfitOpened { name, look },
        );
        if asked {
            self.say(text);
        }
    }

    pub(super) fn wear_opened_outfit(&mut self, name: &str, found: Outcome<OutfitLook>) {
        if self.wardrobe.look.is_none() {
            self.say(NOT_LOADED);
            return;
        }
        let stack = self.settings.avatar.stack;
        let done = found.and_then(|outfit| {
            self.wardrobe.edit(images::fnv1a(name, 0), |look| outfit.put_on(look, stack))
        });
        self.avatar_err = done.err();
        if self.avatar_err.is_none() {
            self.say(format!("You are wearing {name} now."));
            self.avatar_edited();
        }
    }

    /// Creates, replaces, renames or deletes one. Only one of these at a time.
    fn change_outfits(&mut self, change: impl FnOnce(&str) -> Outcome<String> + Send + 'static) {
        let Some(cookie) = self.cookie.clone() else { return };
        self.avatar_err = None;
        self.ask(Ask::OutfitChange, move || change(&cookie), Msg::OutfitsChanged);
    }

    pub(super) fn save_outfit(&mut self, name: &str) {
        let name = name.trim().to_owned();
        if let Some(look) = self.wardrobe.look.clone().filter(|_| !name.is_empty()) {
            self.change_outfits(move |cookie| wardrobe::create_outfit(cookie, &name, &look));
        }
    }

    pub(super) fn overwrite_outfit(&mut self, outfit: Outfit) {
        if let Some(look) = self.wardrobe.look.clone() {
            self.change_outfits(move |cookie| wardrobe::overwrite_outfit(cookie, outfit.id, &outfit.name, &look));
        }
    }

    pub(super) fn rename_outfit(&mut self, outfit: Outfit, name: String) {
        self.change_outfits(move |cookie| wardrobe::rename_outfit(cookie, outfit.id, &name));
    }

    pub(super) fn delete_outfit(&mut self, outfit: Outfit) {
        self.change_outfits(move |cookie| wardrobe::delete_outfit(cookie, outfit.id, &outfit.name));
    }

    pub(super) fn outfits_changed(&mut self, answer: Outcome<String>) {
        match answer {
            Ok(text) => {
                self.say(text);
                self.avatar_save_outfit_open = false;
                self.avatar_save_outfit_name.clear();
                self.load_outfits(Piece::First);
            }
            Err(e) => self.avatar_err = Some(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hat(id: u64) -> Wearable {
        Wearable { id, name: format!("Hat {id}"), kind: ItemKind { id: 8, name: "Hat".into() }, ..Default::default() }
    }

    fn look(hats: &[u64]) -> AvatarLook {
        AvatarLook::wearing(hats.iter().copied().map(hat).collect())
    }

    fn dressed(hats: &[u64]) -> DxmApp {
        let mut app = DxmApp::for_tests();
        app.take_in(Msg::Look(Ok((look(hats), Vec::new()))));
        app
    }

    fn worn(app: &DxmApp) -> Vec<u64> {
        app.wardrobe.look.as_ref().unwrap().worn.iter().map(|item| item.id).collect()
    }

    fn outfit(id: u64) -> Outfit {
        Outfit { id, name: format!("Outfit {id}"), picture: String::new(), own: true }
    }

    fn batch<T>(items: Vec<T>, next: Option<&str>) -> Outcome<Batch<T>> {
        Ok(Batch { items, next: next.map(str::to_owned) })
    }

    #[test]
    fn nothing_is_put_on_before_the_avatar_is_there() {
        let mut app = DxmApp::for_tests();
        app.toggle_worn(hat(1));
        assert_eq!(app.status, NOT_LOADED);
    }

    #[test]
    fn a_click_puts_on_and_takes_off() {
        let mut app = dressed(&[]);
        app.toggle_worn(hat(1));
        assert_eq!((worn(&app), app.status.as_str()), (vec![1], "Put on Hat 1."));
        app.toggle_worn(hat(1));
        assert_eq!((worn(&app), app.status.as_str()), (vec![], "Took off Hat 1."));
    }

    #[test]
    fn more_than_roblox_allows_is_drawn_but_not_sent() {
        let ten: Vec<u64> = (1..=10).collect();
        let mut app = dressed(&ten);
        app.toggle_worn(hat(11));
        assert!(worn(&app).len() == 11 && app.status.contains("Only you see it"), "{}", app.status);
        assert!(!app.wardrobe.unsaved());
        app.stage.gpu = None;
        assert_eq!(app.questions(|app| app.save_avatar(true)), 0);
        assert!(!app.wardrobe.busy() && app.home_unsaved);
        app.toggle_worn(hat(1));
        assert_eq!(app.questions(|app| app.save_avatar(true)), 1, "now there is room for the eleventh");
    }

    #[test]
    fn an_item_found_by_number_stays_on() {
        let mut app = dressed(&[1]);
        app.avatar_item_id = "1".into();
        app.take_in(Msg::Item(Ok(hat(1))));
        assert_eq!((worn(&app), app.avatar_item_id.as_str()), (vec![1], ""));
        assert_eq!(app.status, "You are wearing Hat 1 already.");
    }

    #[test]
    fn a_draft_is_saved_when_the_clicking_ends() {
        let mut app = dressed(&[]);
        app.toggle_worn(hat(1));
        assert_eq!(app.questions(|app| app.save_avatar(false)), 0, "the user may still be clicking");
        app.settings.avatar.autosave = false;
        assert_eq!(app.questions(|app| app.save_avatar(false)), 0);
        assert_eq!(app.questions(|app| app.save_avatar(true)), 1);
        app.take_in(Msg::LookSaved { sent: Box::new(look(&[1])), refused: Ok(Vec::new()) });
        assert_eq!(app.status, "Avatar saved.");
        assert!(!app.wardrobe.unsaved());
    }

    #[cfg(not(feature = "demo"))]
    #[test]
    fn the_last_change_is_not_lost_at_the_end() {
        let mut app = dressed(&[]);
        assert!(app.last_avatar_change().is_none());
        app.toggle_worn(hat(1));
        app.settings.avatar.autosave = false;
        assert!(app.last_avatar_change().is_none(), "left unsaved on purpose");
        app.settings.avatar.autosave = true;
        assert!(app.last_avatar_change().is_some());
    }

    #[test]
    fn every_tab_has_its_own_items_and_pages() {
        let mut app = DxmApp::for_tests();
        app.select_avatar_tab(AvatarTab::Accessories);
        app.select_avatar_tab(AvatarTab::Hair);
        assert_eq!(app.questions(|app| app.select_avatar_tab(AvatarTab::Accessories)), 0, "on its way already");
        let items = |piece, items| Msg::Items { tab: AvatarTab::Accessories, piece, items };
        app.take_in(items(Piece::First, batch(vec![hat(1), hat(2)], Some("2"))));
        assert_eq!(app.avatar_items_loading, None);
        assert_eq!(app.questions(|app| app.load_more_of_avatar_tab(AvatarTab::Accessories)), 1);
        assert_eq!(app.questions(|app| app.load_more_of_avatar_tab(AvatarTab::Accessories)), 0);
        app.take_in(items(Piece::Next, batch(vec![hat(2), hat(3)], None)));
        assert_eq!(app.avatar_items[&AvatarTab::Accessories], batch(vec![hat(1), hat(2), hat(3)], None).unwrap());
        app.do_action(Action::SelectAvatarTab(AvatarTab::Hair));
        assert_eq!(app.avatar_items_loading, Some(AvatarTab::Hair));
        assert_eq!(app.questions(|app| app.refresh_avatar_tab(AvatarTab::Body)), 1, "the look");
    }

    #[test]
    fn outfits_that_come_again_are_skipped() {
        let mut app = DxmApp::for_tests();
        app.select_avatar_tab(AvatarTab::Outfits);
        let outfits = batch(vec![outfit(1), outfit(2)], Some("2"));
        app.take_in(Msg::Outfits { piece: Piece::First, outfits });
        app.load_more_of_avatar_tab(AvatarTab::Outfits);
        let outfits = batch(vec![outfit(2), outfit(3)], None);
        app.take_in(Msg::Outfits { piece: Piece::Next, outfits });
        let known = app.avatar_outfits.as_ref().unwrap();
        assert_eq!((known.items.iter().map(|outfit| outfit.id).collect::<Vec<_>>(), &known.next), (vec![1, 2, 3], &None));
        app.take_in(Msg::Outfits { piece: Piece::First, outfits: Err("No answer.".into()) });
        assert_eq!(app.avatar_outfits.as_ref().unwrap().items.len(), 3);
    }

    #[test]
    fn outfits_are_changed_one_at_a_time() {
        let mut app = dressed(&[1]);
        assert_eq!(app.questions(|app| app.save_outfit("  ")), 0);
        assert_eq!(app.questions(|app| app.save_outfit(" Beach ")), 1);
        assert!(app.avatar_outfit_saving);
        assert_eq!(app.questions(|app| app.delete_outfit(outfit(1))), 0);
        app.avatar_save_outfit_open = true;
        app.take_in(Msg::OutfitsChanged(Err("You have too many outfits.".into())));
        assert!(app.avatar_err.is_some() && app.avatar_save_outfit_open && !app.avatar_outfit_saving);
        assert_eq!(app.questions(|app| app.take_in(Msg::OutfitsChanged(Ok("Saved Beach.".into())))), 1, "the list");
        assert!(!app.avatar_save_outfit_open && app.status == "Saved Beach.");
    }

    #[test]
    fn new_pictures_take_the_place_of_old_ones() {
        let mut app = DxmApp::for_tests();
        app.take_in(Msg::FlatPictures(["body".into(), "face".into()]));
        app.take_in(Msg::FlatPictures([String::new(), "newer".into()]));
        let me = app.me.as_ref().unwrap();
        assert_eq!((me.body.as_str(), me.player.face.as_str()), ("body", "newer"));
    }
}
