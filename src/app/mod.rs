// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The running program: what the pages show, and everything that changes it.
//!
//! One thread owns [`DxmApp`]. A page reads its fields and pushes an [`Action`](crate::types::Action)
//! for what the user wants; `actions` carries those out once the page is drawn. Slow work goes to
//! another thread with `ask` (`workers`), under a name that says what is being asked (`questions`),
//! and comes back as a [`Msg`](crate::types::Msg), which `answers` takes in. What happens by itself
//! is started in `syncs`. When nothing changes, nothing runs: no frame is drawn before the next
//! thing is due.

mod accounts;
mod actions;
mod answers;
mod avatar;
mod demo;
mod dialogs;
mod games;
mod joining;
mod keep;
mod link_window;
mod lists;
mod notices;
mod people;
mod pictures;
mod presence;
mod previews;
mod questions;
mod routes;
mod shop;
mod start;
mod syncs;
mod updates;
mod window;
mod workers;
mod workshop;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use eframe::egui;

use crate::api::RobloxBuild;
use crate::auth::{Announced, SavedAccount};
use crate::avatar_3d::{Fitting, Stage};
use crate::discord_rpc;
use crate::fastflags::FastFlagsConfig;
use crate::images::RemoteImages;
use crate::overlay::Overlay;
use crate::roblox_process::Watcher;
use crate::robux::Shelf;
use crate::servers::Atlas;
use crate::shop::Shop;
use crate::studio::Workshop;
use crate::tray::Tray;
use crate::types::*;
use crate::ui::customize::Editor;
use crate::ui::shell::Shell;
use crate::wardrobe::Wardrobe;

use joining::Launch;
use link_window::LinkWindow;
use lists::FreshFav;
use presence::Known;
use previews::Previews;
use questions::Ask;
pub use notices::ROBLOX_DOWNLOAD;
pub use pictures::Wallpaper;
pub use start::StartupArt;
pub use updates::{AppUpdate, Patch};

/// A build for working on the looks and for measuring: a made-up account, a folder of its own, and
/// nothing it does reaches anybody's account or PC. Never in a release.
pub const DEMO: bool = cfg!(feature = "demo");

/// Writes down the fields of `DxmApp` once, each with what it starts as. Those under `account` can
/// all be put back to that together, so nothing of one account is left for the next.
macro_rules! state {
    (
        made from $parts:ident: $type:ty;
        account { $($(#[$a_note:meta])* $a_vis:vis $a:ident: $a_type:ty = $a_start:expr,)+ }
        kept { $($(#[$k_note:meta])* $k_vis:vis $k:ident: $k_type:ty = $k_start:expr,)+ }
    ) => {
        /// The whole program. What no comment explains is explained by the page that shows it.
        pub struct DxmApp {
            $($(#[$a_note])* $a_vis $a: $a_type,)+
            $($(#[$k_note])* $k_vis $k: $k_type,)+
        }

        impl DxmApp {
            fn assemble($parts: $type) -> Self {
                Self { $($a: $a_start,)+ $($k: $k_start,)+ }
            }

            fn empty_account_fields(&mut self) {
                $(self.$a = $a_start;)+
            }
        }
    };
}

state! {
    made from parts: start::Parts;

    account {
        /// The signed-in person, once Roblox said who that is.
        pub me: Option<Me> = None,
        /// Only while there is nobody to show.
        pub me_err: Option<String> = None,
        pub friends: Vec<Player> = Vec::new(),
        pub friends_err: Option<String> = None,

        /// The pages Back goes through, the last one first to go.
        earlier: Vec<Page> = Vec::new(),

        /// What is in the search field, and the last thing looked for.
        pub search: String = String::new(),
        pub searched: String = String::new(),
        pub searching: bool = false,
        pub results: Option<Outcome<Vec<Game>>> = None,
        /// The "add by link" window.
        pub manual_game_open: bool = false,
        link: LinkWindow = LinkWindow::default(),
        /// Universe, place and code of a link to a private server, for the page of that game.
        pub active_private_server: Option<(u64, u64, String)> = None,

        /// The rows of the charts. An error only while there are none.
        pub sorts: Option<Outcome<Vec<Sort>>> = None,
        /// How often "show more" was pressed in the grid of the home page.
        pub home_grid: usize = 0,
        /// What this PC remembers, as places, and the games that go with them. Newest first.
        pub recent_ids: Vec<u64> = Vec::new(),
        pub recent: Vec<Game> = Vec::new(),
        pub fav_ids: Vec<u64> = Vec::new(),
        pub favs: Vec<Game> = Vec::new(),
        /// Places started from here in the last minutes. Roblox needs a while to list them.
        pub just_launched: Vec<(u64, Instant)> = Vec::new(),
        /// The same for favourites, by universe.
        fresh_favs: HashMap<u64, FreshFav> = HashMap::new(),
        pub covers: Covers = Covers::default(),

        /// The universe of the game opened last. What is known about it stays when the user goes
        /// on to another page.
        shown_game: u64 = 0,
        pub game_tab: GameTab = GameTab::About,
        pub game_facts: Option<GameFacts> = None,
        /// `None` until they were read.
        pub game_passes: Option<Vec<GamePass>> = None,
        pub game_servers: Option<Batch<Server>> = None,
        /// The votes before those that Roblox hasn't confirmed, by universe.
        votes_before: HashMap<u64, Option<Vote>> = HashMap::new(),
        pub game_media_idx: usize = 0,
        pub game_passes_loading: bool = false,
        pub game_passes_err: Option<String> = None,
        pub game_servers_loading: bool = false,
        pub game_servers_err: Option<String> = None,
        /// The place whose nearest server is being looked for.
        pub joining_nearest: Option<u64> = None,
        /// A game started from here that hasn't shown up yet.
        launch: Option<Launch> = None,
        previews: Previews = Previews::default(),

        pub new_friend: String = String::new(),
        pub friend_searched: String = String::new(),
        pub friend_searching: bool = false,
        pub friend_search_loading_more: bool = false,
        pub friend_search_results: Option<Outcome<Batch<Player>>> = None,
        /// Who got a request in this run.
        pub friend_sent: HashSet<u64> = HashSet::new(),
        pub social_tab: SocialTab = SocialTab::Requests,
        pub social_lists: HashMap<SocialTab, Batch<Player>> = HashMap::new(),
        pub social_loading: HashSet<SocialTab> = HashSet::new(),
        pub social_loading_more: HashSet<SocialTab> = HashSet::new(),
        pub social_errs: HashMap<SocialTab, String> = HashMap::new(),
        /// Requests being answered.
        pub social_responding: HashSet<u64> = HashSet::new(),

        /// The same as `shown_game`, for somebody's page.
        shown_person: u64 = 0,
        pub friend_profile: Option<Profile> = None,
        pub friend_loading: bool = false,
        pub friend_err: Option<String> = None,
        pub my_profile: Option<Profile> = None,
        pub my_profile_loading: bool = false,
        pub my_profile_err: Option<String> = None,
        pub bio_draft: Option<BioDraft> = None,
        pub bio_is_sent: bool = false,

        pub wardrobe: Wardrobe = Wardrobe::default(),
        pub avatar_palette: Vec<SkinTone> = Vec::new(),
        pub avatar_err: Option<String> = None,
        pub avatar_tab: AvatarTab = AvatarTab::Wearing,
        pub avatar_search: String = String::new(),
        /// `None`: the whole body.
        pub avatar_part: Option<usize> = None,
        pub avatar_hex: String = String::new(),
        pub avatar_item_id: String = String::new(),
        pub avatar_item_loading: bool = false,
        pub avatar_fitting: Fitting = Fitting::default(),
        pub avatar_renaming: Option<(u64, String)> = None,
        pub avatar_items: HashMap<AvatarTab, Batch<Wearable>> = HashMap::new(),
        /// The open tab, if it is loading. So is the error one about the open tab.
        pub avatar_items_loading: Option<AvatarTab> = None,
        pub avatar_items_err: Option<String> = None,
        pub avatar_outfits: Option<Batch<Outfit>> = None,
        pub avatar_outfits_loading: bool = false,
        pub avatar_outfits_err: Option<String> = None,
        pub avatar_body_part_filter: BodyPartFilter = BodyPartFilter::All,
        pub avatar_outfit_filter: OutfitFilter = OutfitFilter::All,
        pub avatar_save_outfit_open: bool = false,
        pub avatar_save_outfit_name: String = String::new(),
        pub avatar_outfit_saving: bool = false,

        pub shop: Shop = Shop::default(),

        /// Pop-ups, oldest first. Their time only passes while they can be seen.
        pub toasts: Vec<Rc<Notice>> = Vec::new(),
        /// Newest last.
        pub notices: Vec<NoticeLine> = Vec::new(),

        /// The home page has changed since it was written down for the next start.
        home_unsaved: bool = false,
    }

    kept {
        pub ctx: egui::Context = parts.ctx.clone(),
        workers: workers::Workers = workers::Workers::new(parts.ctx, parts.start),
        asked: questions::Asked = questions::Asked::default(),
        /// Roblox wants one with every chart and search.
        sid: String = crate::api::new_session_id(),
        /// Only missing in tests, like the tray.
        images: Option<RemoteImages> = None,
        pub shell: Shell = Shell::default(),
        pub page: Page = if parts.cookie.is_some() { Page::Home } else { Page::Login },
        /// Where Back leads.
        pub back: Page = Page::Login,
        /// What the pill at the bottom says. Use `say`.
        pub status: String = String::new(),
        /// The same words again, which the pill would not notice by itself.
        say_again: Option<String> = None,
        pub settings: Settings = parts.settings,

        /// The session. Having one counts as being signed in, even before Roblox confirmed it.
        pub cookie: Option<String> = parts.cookie,
        pub saved_accounts: Vec<SavedAccount> = parts.accounts,
        pub sign_in: Option<SignIn> = None,
        logins: u32 = 0,

        pub chart: usize = 0,
        pub atlas: Atlas = Atlas::default(),
        /// The number of the newest search for servers. An older one stops when it moves on.
        server_search: Arc<AtomicU64> = Arc::default(),
        pub show_all_regions: bool = false,
        pub stage: Stage = Stage::with(parts.gpu),
        pub shelf: Shelf = Shelf::default(),
        pub workshop: Workshop = Workshop::default(),
        pub editor: Editor = Editor::default(),

        next_notice: u64 = 1,
        announced: Announced = parts.announced,
        /// Players in the background that were mentioned already, and when the last one was.
        told_players: HashSet<u32> = HashSet::new(),
        told_player_at: Option<Instant> = None,
        /// The version as people know it, and the name of its upload.
        pub roblox_update_available: Option<RobloxBuild> = None,
        pub update: AppUpdate = AppUpdate::default(),
        /// Answers the user wants to hear, whoever asked first.
        wanted: HashSet<Ask> = HashSet::new(),

        pub wallpaper: Wallpaper = Wallpaper::default(),
        /// When memory was looked at, and how long to leave it alone after that.
        ram_checked: (Instant, u32) = (Instant::now(), 0),

        /// `None`: Roblox is not installed, or this isn't known yet.
        pub player_path: Option<PathBuf> = None,
        pub handler: String = "Checking...".to_owned(),
        pub startup_err: Option<String> = None,
        pub watcher: Watcher = Watcher::default(),

        pub discord_rpc: discord_rpc::Client = discord_rpc::Client::new(),
        began: u64 = presence::unix_now(),
        /// The place being played, 0 if it can't be told, and since when.
        playing: Option<(u64, u64)> = None,
        /// Games by place, for Discord.
        known_places: HashMap<u64, Known> = HashMap::new(),
        tray: Option<Tray> = None,
        pub overlay: Overlay = Overlay::new(&parts.overlay),
        /// Not in the tray. Minimised counts as visible.
        window_visible: bool = parts.visible,
        was_focused: bool = true,
        pub tray_minimize_balloon_shown: bool = false,
        quitting: bool = false,
        /// Frames still to be drawn before the window goes to the tray.
        frames_to_tray: u8 = if parts.visible { 0 } else { 2 },

        /// Whose home page may be written down, and when that was last done.
        home_file: Arc<Mutex<u32>> = Arc::default(),
        home_saved: Instant = Instant::now(),

        // These belong to the settings page.
        pub settings_part: usize = 0,
        pub settings_advanced_open: bool = false,
        pub fastflags: FastFlagsConfig = parts.fastflags,
        pub ff_new_key: String = String::new(),
        pub ff_new_val: String = String::new(),
        pub ff_json_buf: String = String::new(),
        pub ff_json_open: bool = false,
        pub ff_err: Option<String> = None,

        /// For the charts and friends pages, and for the loading screen.
        pub sorts_sync_started: Option<Instant> = None,
        pub auth_sync_started: Option<Instant> = None,
        pub last_saved_sync: Option<Instant> = None,
        pub last_auth_sync: Option<Instant> = None,
    }
}

impl DxmApp {
    /// Brings the marks and errors on the pages in line with what is under way.
    fn show_marks(&mut self) {
        let now = Instant::now();
        let asked = &self.asked;
        let on = |what| asked.running(what, now);
        let error = |what| asked.error(what).cloned();

        self.sorts_sync_started = asked.since(Ask::Charts, now);
        self.auth_sync_started = asked.since(Ask::Account, now);
        self.last_saved_sync = asked.ended(Ask::Lists);
        self.last_auth_sync = asked.ended(Ask::Account);
        self.searching = on(Ask::Search);

        let game = self.shown_game;
        self.game_passes_loading = on(Ask::Passes(game));
        self.game_passes_err = error(Ask::Passes(game));
        self.game_servers_loading = on(Ask::Servers(game));
        self.game_servers_err = error(Ask::Servers(game));
        self.atlas.measuring = on(Ask::Pings);

        // The page empties the words when the user ends the search.
        self.friend_searching = on(Ask::Players) && !self.friend_searched.is_empty();
        self.friend_search_loading_more = on(Ask::MorePlayers);
        let tabs = || SocialTab::ALL.into_iter();
        self.social_loading = tabs().filter(|tab| on(Ask::People(*tab))).collect();
        self.social_loading_more = tabs().filter(|tab| on(Ask::MorePeople(*tab))).collect();
        // A list that is there is worth more than the news that it could not be renewed.
        self.social_errs = tabs()
            .filter(|tab| !self.has_people(*tab))
            .filter_map(|tab| Some((tab, error(Ask::People(tab))?)))
            .collect();
        self.social_responding =
            asked.all_running(now).filter_map(|what| if let Ask::Reply(id) = what { Some(id) } else { None }).collect();
        self.friend_loading = on(Ask::Person(self.shown_person));
        self.friend_err = error(Ask::Person(self.shown_person));
        self.my_profile_loading = on(Ask::MyProfile);
        self.my_profile_err = error(Ask::MyProfile);
        self.bio_is_sent = on(Ask::Bio);

        let tab = self.avatar_tab;
        self.avatar_item_loading = on(Ask::Item);
        self.avatar_items_loading = on(Ask::Items(tab)).then_some(tab);
        self.avatar_items_err = error(Ask::Items(tab));
        self.avatar_outfits_loading = on(Ask::Outfits);
        self.avatar_outfits_err = error(Ask::Outfits);
        self.avatar_outfit_saving = on(Ask::OutfitChange);
        self.stage.loading = on(Ask::Figure);

        self.shop.loading = on(Ask::Shop);
        self.shop.loading_more = on(Ask::MoreShop);
        self.shop.error = error(Ask::Shop).or_else(|| error(Ask::MoreShop));
        self.shop.stage.loading = on(Ask::Fitting) || (self.shop.stage.is_empty() && on(Ask::Look));
        self.shop.styles_loading = on(Ask::Styles) || on(Ask::MoreStyles);
        self.shop.styles_error = error(Ask::Styles).or_else(|| error(Ask::MoreStyles)).or_else(|| error(Ask::StyleInside));
        self.shop.recommended_loading = on(Ask::Recommended);
        self.shop.opening = on(Ask::StyleInside);
        self.shop.checking = on(Ask::Checkout);

        self.shelf.loading = on(Ask::Packs);
        self.shelf.reading_stores = on(Ask::Stores);
        self.workshop.loading = on(Ask::Studio);
        self.workshop.choosing = on(Ask::Dialog);
        self.update.checking = on(Ask::AppUpdate);
        self.update.loading.take_if(|_| !on(Ask::Patch));
    }

    /// Says something in the pill at the bottom.
    pub(crate) fn say(&mut self, text: impl Into<String>) {
        let text = text.into();
        if text == self.status && !text.is_empty() {
            self.status.clear();
            self.say_again = Some(text);
        } else {
            self.status = text;
            self.say_again = None;
        }
        self.ctx.request_repaint();
    }

    fn is_signed_in(&self) -> bool {
        self.cookie.is_some()
    }

    fn my_id(&self) -> Option<u64> {
        self.me.as_ref().map(|me| me.player.id)
    }

    fn save_settings(&self) {
        keep::settings(&self.settings);
    }
}

#[cfg(test)]
impl DxmApp {
    /// A signed-in program without a window, whose workers never do anything.
    pub(crate) fn for_tests() -> Self {
        let mut app = Self::assemble(start::Parts::for_tests());
        app.me = Some(Me {
            player: Player { id: 1, names: Names::new("builder", "Builder"), ..Player::default() },
            body: String::new(),
            friends: 0,
            robux: None,
        });
        app
    }

    /// How many questions this asks.
    fn questions(&mut self, act: impl FnOnce(&mut Self)) -> u64 {
        let before = self.asked.begun;
        act(self);
        self.asked.begun - before
    }
}

#[cfg(test)]
fn game(id: u64) -> Game {
    Game { universe: id, place: id * 10, name: format!("Game {id}"), ..Game::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_words_are_shown_again() {
        let mut app = DxmApp::for_tests();
        app.say("No answer.");
        assert_eq!((app.status.as_str(), &app.say_again), ("No answer.", &None));
        app.say("No answer.");
        assert_eq!((app.status.as_str(), app.say_again.as_deref()), ("", Some("No answer.")));
        app.say("Done.");
        assert_eq!((app.status.as_str(), &app.say_again), ("Done.", &None));
    }

    #[test]
    fn marks_and_errors_belong_to_what_is_open() {
        let mut app = DxmApp::for_tests();
        app.avatar_tab = AvatarTab::Hair;
        app.asked.begin(Ask::Items(AvatarTab::Hair), Instant::now());
        app.asked.end(Ask::Items(AvatarTab::Accessories), Instant::now(), Some("No answer."));
        app.asked.end(Ask::People(SocialTab::Followers), Instant::now(), Some("No answer."));
        app.show_marks();
        assert_eq!((app.avatar_items_loading, &app.avatar_items_err), (Some(AvatarTab::Hair), &None));
        assert!(app.social_errs.contains_key(&SocialTab::Followers));
        app.avatar_tab = AvatarTab::Accessories;
        app.social_lists.insert(SocialTab::Followers, Batch { items: vec![Player::default()], next: None });
        app.show_marks();
        assert_eq!((app.avatar_items_loading, app.avatar_items_err.as_deref()), (None, Some("No answer.")));
        assert!(app.social_errs.is_empty(), "the list is there");
    }
}
