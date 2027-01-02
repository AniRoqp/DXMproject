// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Carries out what the user wants.

use std::ffi::OsStr;
use std::time::Instant;

use super::questions::Ask;
use super::{demo, DxmApp};
use crate::roblox_process::{kill_all_roblox_processes, Seat};
use crate::types::*;

/// What can be done without being signed in.
fn needs_nobody(action: &Action) -> bool {
    use Action::*;
    matches!(
        action,
        SignIn | SwitchAccount(_) | RemoveAccount(_) | SignOut | KillRobloxProcesses | OpenUrl(_) | UpdateApp
    )
}

impl DxmApp {
    /// Runs after everything is drawn, so that nothing changes under a page while it draws.
    pub(super) fn carry_out(&mut self, acts: Vec<Action>, search: bool) {
        let mut under_mouse = None;
        for action in acts {
            match action {
                Action::HoverGame(id) => under_mouse = Some(id),
                action => self.do_action(action),
            }
        }
        if search {
            self.start_search();
            self.ctx.request_repaint();
        }
        self.follow_mouse(under_mouse, Instant::now());
    }

    pub(super) fn do_action(&mut self, action: Action) {
        use Action::*;
        if !self.is_signed_in() && !needs_nobody(&action) {
            return;
        }
        if demo::refused(&action) {
            self.demo_refuses();
            return;
        }
        // Pages send these in every frame for as long as they have nothing to show, so a frame for
        // each would never end.
        if !matches!(action, LoadStudio | LoadRobux) {
            self.ctx.request_repaint();
        }
        match action {
            Go(page) => self.go(page),
            Prepare(page) => self.prepare(&page),
            GoChart(row) => self.open_chart(row),
            Open(game) => self.open_game(game),
            OpenFriend(user) => self.open_person(user),
            OpenAddFriend => self.go(Page::AddFriend),
            OpenRequests => {
                self.social_tab = SocialTab::Requests;
                self.close_friend_search();
                self.go(Page::AddFriend);
            }
            Customize => {
                self.editor.open = true;
                self.go(Page::Home);
            }
            OpenUrl(address) => self.open_outside(address),
            ShowFolder(folder) => self.open_outside(folder),

            SignIn => self.begin_sign_in(),
            SwitchAccount(id) => self.switch_account(id),
            RemoveAccount(id) => self.remove_account(id),
            SignOut => self.sign_out(),

            RefreshGames => self.force_refresh_games(),
            HoverGame(_) => {}
            OpenManualGame => self.open_link_window(),
            ToggleFav(game) => self.toggle_fav(&game),
            Vote(id, vote) => self.vote(id, vote),
            SelectGameTab(tab) => self.select_game_tab(tab),
            GameMediaStep(by) => self.step_media(by),
            GameMediaSelect(nth) => self.game_media_idx = nth,

            Play(game) => self.play(game),
            JoinPlace(place) => self.join(place, None, Seat::Any),
            JoinPrivateServer(place, code) => self.join(place, None, Seat::Private(code)),
            JoinServer(place, job) => self.join(place, None, Seat::Server(job)),
            JoinNearest(place) => self.join_nearest(place, None),
            StopSearching => self.stop_searching(),

            RefreshServers(id, place) => self.load_servers(id, place, Piece::First),
            LoadMoreServers(id, place) => self.load_servers(id, place, Piece::Next),
            LocateServers(place) => self.locate_servers(place),
            MeasurePings => self.measure_pings(true),

            SearchUsers(text) => self.search_people(&text),
            LoadMoreUsers => self.search_more_people(),
            SendFriendRequest(id, name) => self.send_request(id, name),
            AcceptFriendRequest(id, name) => self.answer_request(id, name, true),
            DeclineFriendRequest(id, name) => self.answer_request(id, name, false),
            SelectSocialTab(tab) => self.select_social_tab(tab),
            RefreshSocialTab(tab) => self.load_social_tab(tab, Piece::First),
            LoadMoreSocialTab(tab) => self.load_social_tab(tab, Piece::Next),
            RefreshMyProfile => self.load_my_profile(),
            SaveBio(text) => self.save_bio(text),

            RefreshAvatar => self.refresh_avatar(),
            SelectAvatarTab(tab) => self.select_avatar_tab(tab),
            RefreshAvatarTab(tab) => self.refresh_avatar_tab(tab),
            LoadMoreAvatarTab(tab) => self.load_more_of_avatar_tab(tab),
            ToggleWorn(item) => self.toggle_worn(item),
            WearItem(id) => self.find_item(id),
            WearOutfit(outfit) => self.wear_outfit(outfit),
            SaveOutfit(name) => self.save_outfit(&name),
            OverwriteOutfit(outfit) => self.overwrite_outfit(outfit),
            RenameOutfit(outfit, name) => self.rename_outfit(outfit, name),
            DeleteOutfit(outfit) => self.delete_outfit(outfit),
            DismissAvatarErr => self.avatar_err = None,

            Shop(wish) => self.shop_wants(wish),
            LoadStudio => self.load_studio(),
            OpenInStudio(target) => self.open_in_studio(target),
            ChoosePlaceFile => self.pick_place_file(),
            LoadRobux => self.load_robux(),
            ReadStores => self.read_stores(),
            KillRobloxProcesses => self.close_roblox(),
            ApplyLimits => {
                self.save_settings();
                self.apply_runtime_resource_limits(false);
            }
            FreeMemory => self.apply_runtime_resource_limits(true),
            UpdateApp => self.start_app_update_download(true),
        }
        self.show_marks();
    }

    /// Opens an address in the browser, or a folder in Explorer. Either may take its time.
    pub(super) fn open_outside(&mut self, what: impl AsRef<OsStr> + Send + 'static) {
        let courier = self.workers.courier(Ask::Errand);
        self.workers.run(move || {
            if let Err(e) = open::that(&what) {
                courier.tell(Msg::Launched(Err(format!("Windows could not open that: {e}"))));
            }
        });
    }

    fn close_roblox(&mut self) {
        self.workers.question(
            Ask::Errand,
            |_| {
                Ok(match kill_all_roblox_processes() {
                    0 => "Roblox is not running.".to_owned(),
                    1 => "Roblox was closed.".to_owned(),
                    n => format!("{n} Roblox programs were closed."),
                })
            },
            Msg::Launched,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::game;

    #[test]
    fn without_an_account_most_things_do_nothing() {
        let mut app = DxmApp::for_tests();
        app.cookie = None;
        app.page = Page::Login;
        for action in [
            Action::Go(Page::Home),
            Action::Play(game(5)),
            Action::ToggleFav(game(5)),
            Action::OpenManualGame,
            Action::RefreshGames,
        ] {
            assert_eq!(app.questions(|app| app.do_action(action)), 0);
        }
        assert!(app.page == Page::Login && app.fav_ids.is_empty() && app.just_launched.is_empty());
        assert!(!app.manual_game_open);
    }

    #[cfg(not(feature = "demo"))]
    #[test]
    fn signing_in_needs_no_account() {
        let mut app = DxmApp::for_tests();
        app.cookie = None;
        app.page = Page::Login;
        app.do_action(Action::SignIn);
        assert!(app.sign_in.is_some());
    }

    #[test]
    fn rearranging_happens_on_the_home_page() {
        let mut app = DxmApp::for_tests();
        app.go(Page::Settings);
        app.do_action(Action::Customize);
        assert!(app.editor.open && app.page == Page::Home);
    }

    #[test]
    fn the_last_game_under_the_mouse_is_the_one() {
        let mut app = DxmApp::for_tests();
        app.previews.learn(3, Some(70));
        app.previews.learn(4, Some(71));
        app.carry_out(vec![Action::HoverGame(3), Action::HoverGame(4)], false);
        assert_eq!(app.previews.clip_under_mouse(), Some(71));
        app.carry_out(Vec::new(), false);
        assert_eq!(app.previews.clip_under_mouse(), None);
    }
}
