// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Signing in and out, and going from one account to another.

use serde_json::json;

use super::questions::Ask;
use super::{keep, DxmApp, DEMO};
use crate::api::{Call, SITE};
use crate::auth::SavedAccount;
use crate::roblox_process::now_unix_ms;
use crate::studio::Workshop;
use crate::types::*;

impl DxmApp {
    // With a code

    pub(super) fn begin_sign_in(&mut self) {
        self.stop_sign_in();
        self.go(Page::Login);
        self.sign_in = Some(SignIn { step: SignInStep::Asking, _wanted: self.workers.sign_in() });
    }

    pub fn stop_sign_in(&mut self) {
        self.workers.cut(Ask::Login);
        self.sign_in_at(SignInStep::Asking);
        self.sign_in = None;
    }

    /// Goes on to this step, if somebody is signing in. The picture of an old code is let go.
    fn sign_in_at(&mut self, step: SignInStep) {
        let Some(login) = &mut self.sign_in else { return };
        let before = std::mem::replace(&mut login.step, step);
        if let SignInStep::Code(LoginCode { picture: Some(picture), .. }) = before {
            self.ctx.forget_image(&picture.uri);
        }
    }

    pub(super) fn login_code(&mut self, text: String, png: Option<Vec<u8>>) {
        self.logins += 1;
        let uri = format!("bytes://quick_login_{}.png", self.logins);
        let picture = png.map(|png| CodePicture { uri, png });
        self.sign_in_at(SignInStep::Code(LoginCode { text, picture, typed: Typed::NotYet }));
    }

    pub(super) fn code_typed(&mut self, text: &str, by: Option<String>) {
        if let Some(SignIn { step: SignInStep::Code(code), .. }) = &mut self.sign_in {
            if code.text == text {
                code.typed = by.map_or(Typed::BySomebody, Typed::By);
            }
        }
    }

    pub(super) fn signed_in(&mut self, answer: Outcome<String>) {
        if self.sign_in.is_none() {
            return;
        }
        match answer {
            Ok(cookie) => {
                let saved = self.begin_session(cookie);
                self.say(match saved {
                    Ok(()) => "Signed in. Loading your profile...".to_owned(),
                    Err(e) => format!("Signed in, but only until DXMproject closes: {e}"),
                });
            }
            Err(e) => self.sign_in_at(SignInStep::Failed(e)),
        }
    }

    // From one to the other

    /// Somebody new, with this session. Returns whether it is kept for the next start.
    fn begin_session(&mut self, cookie: String) -> Result<(), String> {
        self.forget_account();
        let saved = keep::session(Some(&cookie));
        self.cookie = Some(cookie);
        // These show the same to everybody.
        if matches!(self.page, Page::Charts | Page::Robux | Page::Settings) {
            self.update_back();
        } else {
            self.start_at(Page::Home);
        }
        self.sync_everything();
        self.sync_discord_presence();
        saved
    }

    /// Everything that belongs to the account goes, here and on disk. What belongs to this PC stays.
    pub(super) fn forget_account(&mut self) {
        // The last click on the avatar page still has the old session.
        if let Some(save) = self.last_avatar_change() {
            self.workers.run(save);
        }
        self.stop_sign_in();
        self.stop_server_search();
        self.atlas.note = None;
        self.workers.new_account();
        self.asked.forget(|what| !what.for_everybody());
        self.wanted.retain(|what| what.for_everybody());
        self.empty_account_fields();
        self.stage.clear();
        let old = std::mem::take(&mut self.workshop);
        self.workshop = Workshop {
            installed: old.installed,
            newest: old.newest,
            opening: old.opening,
            running: old.running,
            since: old.since,
            ..Workshop::default()
        };
        // Roblox has the real lists, and the next one must not see these.
        keep::recent(&[]);
        keep::favourites(&[]);
        self.delete_saved_home();
        self.ctx.forget_all_images();
        self.show_marks();
    }

    pub(super) fn switch_account(&mut self, id: u64) {
        let Some(account) = self.saved_accounts.iter_mut().find(|account| account.player.id == id) else { return };
        let (name, cookie) = (account.player.names.user.clone(), account.cookie.clone());
        if self.cookie.as_deref() == Some(cookie.as_str()) {
            if self.me.is_none() {
                self.sync(Ask::Account);
            }
            return;
        }
        account.used = now_unix_ms();
        // Only the time has changed, so nothing is lost if this fails.
        let _ = keep::accounts(&self.saved_accounts);
        let saved = self.begin_session(cookie);
        self.say(now_as(&name, saved));
    }

    /// Takes an account off the list of this PC. Roblox isn't told, so its session stays valid.
    pub(super) fn remove_account(&mut self, id: u64) {
        let Some(gone) = self.take_account(|account| account.player.id == id) else { return };
        let text = format!("Removed @{}.", gone.player.names.user);
        if self.cookie.as_deref() == Some(gone.cookie.as_str()) {
            self.go_on_without(&text);
        } else {
            self.say(text);
        }
    }

    pub(super) fn sign_out(&mut self) {
        let Some(cookie) = self.cookie.clone().filter(|_| !DEMO) else { return };
        // After the session has ended nothing can be saved any more.
        let save = self.last_avatar_change();
        let gone = self.take_current_account();
        let session = cookie.clone();
        self.workers.question(
            Ask::Errand,
            move |_| {
                if let Some(save) = save {
                    save();
                }
                let goodbye = Call::post("auth", "v2/logout", json!({})).account(&session).from_page(SITE);
                Ok(goodbye.send().map(drop)?)
            },
            Msg::SignedOut,
        );
        self.go_on_without(&format!("Signed out{}.", of(gone.as_deref())));
    }

    pub(super) fn signed_out_everywhere(&mut self, answer: Result<(), String>) {
        // With another account in use, the status has said enough.
        if !self.is_signed_in() {
            self.say(match answer {
                Ok(()) => "Signed out.",
                Err(_) => "Signed out on this PC. Roblox could not be told, so the session may still be valid there.",
            });
        }
    }

    /// Roblox doesn't know the session any more.
    pub(super) fn session_ended(&mut self) {
        if DEMO {
            return;
        }
        let gone = self.take_current_account();
        let end = if self.saved_accounts.is_empty() { " Please sign in again." } else { "" };
        self.go_on_without(&format!("The session{} has ended.{end}", of(gone.as_deref())));
    }

    fn take_account(&mut self, which: impl Fn(&SavedAccount) -> bool) -> Option<SavedAccount> {
        let at = self.saved_accounts.iter().position(which)?;
        let gone = self.saved_accounts.remove(at);
        if let Err(e) = keep::accounts(&self.saved_accounts) {
            crate::auth::log(&format!("[accounts] The list was not saved: {e}"));
        }
        Some(gone)
    }

    /// Takes the account in use off the list, and returns its name.
    fn take_current_account(&mut self) -> Option<String> {
        let cookie = self.cookie.clone()?;
        let gone = self.take_account(|account| account.cookie == cookie).map(|account| account.player.names.user);
        gone.or_else(|| self.me.as_ref().map(|me| me.player.names.user.clone()))
    }

    /// The account in use is gone. The first of the others takes over, if there is one.
    fn go_on_without(&mut self, what_happened: &str) {
        if let Some(next) = self.saved_accounts.first().cloned() {
            let saved = self.begin_session(next.cookie);
            self.say(format!("{what_happened} {}", now_as(&next.player.names.user, saved)));
            return;
        }
        self.forget_account();
        self.cookie = None;
        let _ = keep::session(None);
        self.start_at(Page::Login);
        self.sync_discord_presence();
        self.say(what_happened);
    }
}

fn of(name: Option<&str>) -> String {
    name.map_or_else(String::new, |name| format!(" of @{name}"))
}

fn now_as(name: &str, saved: Result<(), String>) -> String {
    match saved {
        Ok(()) => format!("You are @{name} now."),
        Err(e) => format!("You are @{name} now, but only until DXMproject closes: {e}"),
    }
}

#[cfg(all(test, not(feature = "demo")))]
mod tests {
    use super::*;
    use crate::app::game;

    fn stored(id: u64, name: &str) -> SavedAccount {
        SavedAccount {
            player: Player { id, names: Names::new(name, name), ..Player::default() },
            cookie: format!("session of {id}"),
            used: 0,
        }
    }

    fn with_accounts() -> DxmApp {
        let mut app = DxmApp::for_tests();
        app.saved_accounts = vec![stored(1, "builder"), stored(2, "mika"), stored(3, "rio")];
        app
    }

    fn names(app: &DxmApp) -> Vec<&str> {
        app.saved_accounts.iter().map(|account| account.player.names.user.as_str()).collect()
    }

    #[test]
    fn nothing_is_left_for_the_next_account() {
        let mut app = with_accounts();
        app.recent_ids = vec![50];
        app.recent = vec![game(5)];
        app.fav_ids = vec![60];
        app.search = "obby".into();
        app.covers.wide.insert(5, "https://a".into());
        app.social_lists.insert(SocialTab::Requests, Batch { items: vec![Player::default()], next: None });
        app.tell_roblox_update("0.700");
        app.sorts = Some(Ok(vec![Sort { title: "Top".into(), games: vec![game(5)], ..Sort::default() }]));
        app.go(Page::Game(game(5)));
        app.chart = 3;
        app.workshop.running = 1;
        app.workshop.find = "castle".into();
        let number = app.workers.account();

        app.do_action(Action::SwitchAccount(2));
        assert_eq!((app.cookie.as_deref(), app.workers.account()), (Some("session of 2"), number + 1));
        assert!(app.me.is_none() && app.sorts.is_none() && app.game_facts.is_none());
        assert!(app.recent_ids.is_empty() && app.recent.is_empty() && app.fav_ids.is_empty() && app.covers.wide.is_empty());
        assert!(app.search.is_empty() && app.social_lists.is_empty());
        assert!(app.toasts.is_empty() && app.notices.is_empty());
        assert_eq!((&app.page, &app.back), (&Page::Home, &Page::Home));
        assert_eq!((app.chart, app.workshop.running, app.workshop.find.as_str()), (3, 1, ""));
        assert_eq!(app.status, "You are @mika now.");
        assert!(app.sorts_sync_started.is_some() && app.auth_sync_started.is_some());
    }

    #[test]
    fn answers_for_the_last_account_are_thrown_away() {
        let mut app = with_accounts();
        let old = app.workers.account();
        app.do_action(Action::SwitchAccount(2));
        let late = Msg::Account(Err("Session expired".into()));
        app.workers.reporter().tell(Msg::ForAccount(old, Box::new(late)));
        assert!(app.workers.next().is_none());
        assert_eq!((app.cookie.as_deref(), app.saved_accounts.len()), (Some("session of 2"), 3));
    }

    #[test]
    fn some_pages_stay_open_during_a_switch() {
        let mut app = with_accounts();
        app.go(Page::Settings);
        app.do_action(Action::SwitchAccount(2));
        assert_eq!((&app.page, &app.back), (&Page::Settings, &Page::Home));
        app.do_action(Action::SwitchAccount(99));
        let number = app.workers.account();
        app.do_action(Action::SwitchAccount(2));
        assert_eq!((app.cookie.as_deref(), app.workers.account()), (Some("session of 2"), number), "nothing to do");
    }

    #[test]
    fn an_ended_session_hands_over_to_the_next_account() {
        let mut app = with_accounts();
        app.take_in(Msg::Account(Err("Session expired".into())));
        assert_eq!(names(&app), ["mika", "rio"]);
        assert_eq!(app.cookie.as_deref(), Some("session of 2"));
        assert_eq!(app.status, "The session of @builder has ended. You are @mika now.");
        app.take_in(Msg::SignedOut(Ok(())));
        assert!(app.status.starts_with("The session"), "somebody is signed in");
        app.take_in(Msg::Account(Err("Session expired".into())));
        app.take_in(Msg::Account(Err("Session expired".into())));
        assert!(app.cookie.is_none() && app.saved_accounts.is_empty());
        assert_eq!((&app.page, &app.back), (&Page::Login, &Page::Login));
        assert_eq!(app.status, "The session of @rio has ended. Please sign in again.");
    }

    #[test]
    fn signing_out_goes_by_the_session() {
        let mut app = with_accounts();
        app.cookie = Some("session of 2".into());
        // Still the person from before, which must not decide.
        app.do_action(Action::SignOut);
        assert_eq!(names(&app), ["builder", "rio"]);
        assert_eq!(app.status, "Signed out of @mika. You are @builder now.");
    }

    #[test]
    fn removing_another_account_changes_nothing_else() {
        let mut app = with_accounts();
        app.do_action(Action::RemoveAccount(9));
        assert_eq!(names(&app), ["builder", "mika", "rio"], "nobody has that number");
        app.do_action(Action::RemoveAccount(2));
        assert_eq!((names(&app), app.cookie.as_deref()), (vec!["builder", "rio"], Some("session of 1")));
        app.do_action(Action::RemoveAccount(1));
        assert_eq!(app.cookie.as_deref(), Some("session of 3"));
        app.do_action(Action::RemoveAccount(3));
        assert!(app.cookie.is_none() && app.page == Page::Login);
    }

    #[test]
    fn a_code_leads_to_a_session() {
        let step = |app: &DxmApp| match &app.sign_in.as_ref().unwrap().step {
            SignInStep::Asking => "asking".to_owned(),
            SignInStep::Code(code) => format!("{} {}", code.text, code.status()),
            SignInStep::Failed(why) => why.clone(),
        };
        let uri = |app: &DxmApp| match &app.sign_in.as_ref().unwrap().step {
            SignInStep::Code(LoginCode { picture: Some(picture), .. }) => picture.uri.clone(),
            _ => panic!("no picture"),
        };
        let mut app = DxmApp::for_tests();
        app.do_action(Action::SignIn);
        assert_eq!((&app.page, step(&app).as_str()), (&Page::Login, "asking"));
        app.take_in(Msg::LoginCode { code: "ABC123".into(), picture: Some(vec![1]) });
        let first = uri(&app);
        let typed = |code: &str| Msg::CodeTyped { code: code.into(), by: Some("mika".into()) };
        app.take_in(typed("OLD000"));
        assert_eq!(step(&app), "ABC123 Waiting for the code to be typed", "another code");
        app.take_in(typed("ABC123"));
        assert_eq!(step(&app), "ABC123 Code entered by @mika. Confirm it on that device.");

        app.take_in(Msg::SignedIn(Err("This code has run out.".into())));
        assert_eq!(step(&app), "This code has run out.");
        app.do_action(Action::SignIn);
        app.take_in(Msg::LoginCode { code: "DEF456".into(), picture: Some(vec![2]) });
        assert_ne!(uri(&app), first, "or the old picture stays");
        app.take_in(Msg::SignedIn(Ok("session of 2".into())));
        assert!(app.sign_in.is_none());
        assert_eq!((app.cookie.as_deref(), &app.page), (Some("session of 2"), &Page::Home));
    }

    #[test]
    fn nobody_is_signed_in_after_giving_up() {
        let mut app = DxmApp::for_tests();
        app.do_action(Action::SignIn);
        let thread = std::sync::Arc::downgrade(&app.sign_in.as_ref().unwrap()._wanted);
        app.do_action(Action::Go(Page::Home));
        assert!(thread.upgrade().is_none() && app.sign_in.is_none());
        app.take_in(Msg::SignedIn(Ok("session of 2".into())));
        assert_eq!(app.cookie.as_deref(), Some("session of 1"));
    }
}
