// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Friends, requests, the search for players, and profiles.

use std::collections::{BTreeSet, HashSet};
use std::time::{Duration, Instant};

use super::questions::Ask;
use super::{keep, DxmApp, DEMO};
use crate::api;
use crate::types::*;

/// The own profile takes a dozen requests, so while it is open it is only renewed this often.
const PROFILE_LASTS: Duration = Duration::from_secs(300);

/// Adds people to a list who aren't in it yet.
fn add_new(list: &mut Vec<Player>, more: Vec<Player>) {
    let known: HashSet<u64> = list.iter().map(|user| user.id).collect();
    list.extend(more.into_iter().filter(|user| !known.contains(&user.id)));
}

/// Who of them hasn't been announced so far. They count as announced from now on.
fn not_announced<'a>(known: &mut BTreeSet<u64>, asking: &'a [Player]) -> Vec<&'a Player> {
    asking.iter().filter(|user| known.insert(user.id)).collect()
}

impl DxmApp {
    // Lists

    pub(super) fn has_people(&self, tab: SocialTab) -> bool {
        match tab {
            SocialTab::Friends => !self.friends.is_empty(),
            _ => self.social_lists.contains_key(&tab),
        }
    }

    /// The first page of a list, or the next one.
    pub fn load_social_tab(&mut self, tab: SocialTab, piece: Piece) {
        let (Some(cookie), Some(me)) = (self.cookie.clone(), self.my_id()) else { return };
        if DEMO {
            self.social_lists.entry(tab).or_default();
            return;
        }
        let (what, after) = match piece {
            Piece::First => {
                // It would continue the old list.
                self.give_up(Ask::MorePeople(tab));
                (Ask::People(tab), None)
            }
            Piece::Next => {
                let (what, now) = (Ask::MorePeople(tab), Instant::now());
                let after = self.social_lists.get(&tab).and_then(|list| list.next.clone());
                if after.is_none() || self.asked.running(what, now) || self.asked.running(Ask::People(tab), now) {
                    return;
                }
                (what, after)
            }
        };
        self.ask(
            what,
            move || match tab {
                SocialTab::Requests => api::friend_requests(after.as_deref(), &cookie),
                SocialTab::Friends => api::friends_of(me, Some(&cookie)).map(|items| Batch { items, next: None }),
                SocialTab::Followers => api::followers_of(me, after.as_deref(), Some(&cookie)),
                SocialTab::Following => api::followed_by(me, after.as_deref(), Some(&cookie)),
            },
            move |people| Msg::People { tab, piece, people },
        );
    }

    fn load_missing_tab(&mut self, tab: SocialTab) {
        if !self.has_people(tab) && tab != SocialTab::Friends && !self.asked.running(Ask::People(tab), Instant::now()) {
            self.load_social_tab(tab, Piece::First);
        }
    }

    /// Friends come with the account.
    pub(super) fn load_missing_people(&mut self) {
        self.load_missing_tab(SocialTab::Requests);
        self.load_missing_tab(self.social_tab);
    }

    pub(super) fn select_social_tab(&mut self, tab: SocialTab) {
        self.social_tab = tab;
        self.load_missing_tab(tab);
    }

    pub(super) fn take_in_people(&mut self, tab: SocialTab, piece: Piece, people: Outcome<Batch<Player>>) {
        let people = match people {
            Ok(people) => people,
            Err(e) => {
                // Without a list the page says it in the list's place.
                if self.page == Page::AddFriend && (piece == Piece::Next || self.has_people(tab)) {
                    self.say(format!("{} could not be loaded: {e}", tab.label()));
                }
                return;
            }
        };
        if tab == SocialTab::Friends {
            self.friends = people.items;
            self.count_friends();
            return;
        }
        let asking = (tab == SocialTab::Requests && piece == Piece::First).then(|| people.items.clone());
        let list = self.social_lists.entry(tab).or_default();
        match piece {
            Piece::Next => {
                add_new(&mut list.items, people.items);
                list.next = people.next;
            }
            // The first piece is renewed by itself, which must not take back those after it.
            Piece::First if people.next.is_some() && list.items.len() > people.items.len() => {
                let old = std::mem::replace(&mut list.items, people.items);
                add_new(&mut list.items, old);
            }
            Piece::First => *list = people,
        }
        // Accepting from a pop-up needs them in the list.
        if let Some(asking) = asking {
            self.announce_requests(&asking);
        }
    }

    fn count_friends(&mut self) {
        let friends = self.friends.len() as u64;
        self.me.iter_mut().for_each(|me| me.friends = friends);
        self.my_profile.iter_mut().for_each(|me| me.circle.friends = friends);
        self.friends_err = None;
        self.home_unsaved = true;
    }

    fn announce_requests(&mut self, asking: &[Player]) {
        let Some(me) = self.my_id() else { return };
        let new = not_announced(self.announced.requests.entry(me).or_default(), asking);
        if new.is_empty() {
            return;
        }
        keep::announced(&self.announced);
        let looking = self.page == Page::AddFriend && self.social_tab == SocialTab::Requests && self.is_looked_at();
        if !looking {
            self.tell_requests(&new);
        }
    }

    // Requests

    pub(super) fn send_request(&mut self, id: u64, name: String) {
        let Some(cookie) = self.cookie.clone() else { return };
        if !self.friend_sent.insert(id) {
            return;
        }
        self.say(format!("Asking @{name} to be friends..."));
        self.ask(
            Ask::Befriend(id),
            move || api::ask_to_be_friends(id, &cookie),
            move |done| Msg::RequestSent { id, name, done },
        );
    }

    pub(super) fn request_sent(&mut self, id: u64, name: &str, done: Outcome<()>) {
        match done {
            Ok(()) => self.say(format!("Friend request sent to @{name}.")),
            Err(e) => {
                self.friend_sent.remove(&id);
                self.say(format!("No friend request was sent to @{name}: {e}"));
            }
        }
    }

    /// Accepts or declines, once per person at a time.
    pub(super) fn answer_request(&mut self, id: u64, name: String, accepted: bool) {
        let Some(cookie) = self.cookie.clone() else { return };
        let text = format!("{} @{name}...", if accepted { "Accepting" } else { "Declining" });
        let asked = self.ask(
            Ask::Reply(id),
            move || api::answer_friend_request(id, accepted, &cookie),
            move |done| Msg::RequestAnswered { id, name, accepted, done },
        );
        if asked {
            self.say(text);
        }
    }

    pub(super) fn request_answered(&mut self, id: u64, name: &str, accepted: bool, done: Outcome<()>) {
        if let Err(e) = done {
            self.say(format!("The request of @{name} could not be answered: {e}"));
            return;
        }
        let asking = &mut self.social_lists.entry(SocialTab::Requests).or_default().items;
        let person = asking.iter().position(|user| user.id == id).map(|at| asking.remove(at));
        // Should the same person ask again, that is news again.
        if let Some(known) = self.my_id().and_then(|me| self.announced.requests.get_mut(&me)) {
            if known.remove(&id) {
                keep::announced(&self.announced);
            }
        }
        if accepted && !self.friends.iter().any(|friend| friend.id == id) {
            let person = person.unwrap_or_else(|| Player { id, names: Names::new(name, ""), ..Player::default() });
            self.friends.insert(0, person);
            self.count_friends();
        }
        self.say(if accepted { format!("You and @{name} are friends now.") } else { format!("You declined @{name}.") });
    }

    // The search

    pub(super) fn search_people(&mut self, text: &str) {
        let text = text.trim().to_owned();
        if text.is_empty() {
            return;
        }
        self.friend_searched = text;
        self.friend_search_results = None;
        self.give_up(Ask::MorePlayers);
        self.ask_players(None);
    }

    pub(super) fn search_more_people(&mut self) {
        let found = self.friend_search_results.as_ref().and_then(|found| found.as_ref().ok());
        let (now, after) = (Instant::now(), found.and_then(|found| found.next.clone()));
        if after.is_some() && !self.asked.running(Ask::MorePlayers, now) && !self.asked.running(Ask::Players, now) {
            self.ask_players(after);
        }
    }

    fn ask_players(&mut self, after: Option<String>) {
        let (words, sid, cookie) = (self.friend_searched.clone(), self.sid.clone(), self.cookie.clone());
        let (what, piece) = if after.is_some() { (Ask::MorePlayers, Piece::Next) } else { (Ask::Players, Piece::First) };
        self.ask(
            what,
            move || api::find_players(&words, after.as_deref(), &sid, cookie.as_deref()),
            move |found| Msg::Players { piece, found },
        );
    }

    pub(super) fn take_in_players(&mut self, piece: Piece, found: Outcome<Batch<Player>>) {
        // The search was ended on the page.
        if self.friend_searched.is_empty() {
            return;
        }
        match found {
            Ok(more) => match &mut self.friend_search_results {
                Some(Ok(list)) if piece == Piece::Next => {
                    add_new(&mut list.items, more.items);
                    list.next = more.next;
                }
                results => *results = Some(Ok(more)),
            },
            Err(e) if piece == Piece::Next => self.say(format!("There may be more players, but they could not be loaded: {e}")),
            Err(e) => self.friend_search_results = Some(Err(e)),
        }
    }

    // Profiles

    pub(super) fn open_person(&mut self, user: Player) {
        self.begin_person(user.id);
        self.load_person(user.clone());
        self.go(Page::Friend(user));
    }

    fn begin_person(&mut self, id: u64) {
        if self.shown_person != id {
            self.shown_person = id;
            self.friend_profile = None;
        }
    }

    pub(super) fn load_missing_person(&mut self, user: &Player) {
        self.begin_person(user.id);
        if self.friend_profile.is_none() {
            self.load_person(user.clone());
        }
    }

    fn load_person(&mut self, user: Player) {
        let (id, cookie) = (user.id, self.cookie.clone());
        if self.my_id() == Some(id) {
            // A search finds the own account as well, and its page is there already.
            return;
        }
        self.ask(
            Ask::Person(id),
            move || api::profile_of(user, cookie),
            move |profile| Msg::Person { id, profile },
        );
    }

    pub(super) fn take_in_person(&mut self, id: u64, profile: Profile) {
        if id == self.shown_person {
            self.request_thumbs_of(&profile);
            self.friend_profile = Some(profile);
        }
    }

    fn request_thumbs_of(&mut self, profile: &Profile) {
        let games = profile.games.made.iter().chain(&profile.games.liked).chain(&profile.games.playing);
        self.request_thumbs(games.map(|game| game.universe).collect::<Vec<_>>());
    }

    /// Loads the own profile if there is none, or if it is a few minutes old. After a failure it
    /// waits, so the page may call this all the time.
    pub fn ensure_my_profile_loaded(&mut self) {
        if self.asked.due(Ask::MyProfile, Instant::now(), PROFILE_LASTS) {
            self.load_my_profile();
        }
    }

    /// The one that is there stays on screen meanwhile.
    pub(super) fn load_my_profile(&mut self) {
        let Some(me) = self.me.as_ref().map(|me| me.player.clone()) else { return };
        let cookie = self.cookie.clone();
        self.ask(Ask::MyProfile, move || api::profile_of(me, cookie), Msg::MyProfile);
    }

    pub(super) fn take_in_my_profile(&mut self, profile: Profile) {
        self.request_thumbs_of(&profile);
        self.my_profile = Some(profile);
    }

    pub(super) fn save_bio(&mut self, text: String) {
        let Some(cookie) = self.cookie.clone() else { return };
        if let Some(draft) = &mut self.bio_draft {
            draft.refused = None;
        }
        self.ask(Ask::Bio, move || api::save_bio(&cookie, &text), Msg::BioSaved);
    }

    pub(super) fn bio_saved(&mut self, answer: Outcome<String>) {
        match answer {
            Ok(text) => {
                self.my_profile.iter_mut().for_each(|profile| profile.bio.clone_from(&text));
                self.bio_draft = None;
                self.say("Your bio is saved.");
            }
            Err(e) => self.bio_draft.iter_mut().for_each(|draft| draft.refused = Some(e.clone())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::game;

    fn person(id: u64) -> Player {
        Player { id, names: Names::new(format!("user{id}"), format!("User {id}")), ..Player::default() }
    }

    fn people(ids: &[u64]) -> Vec<Player> {
        ids.iter().copied().map(person).collect()
    }

    fn batch(ids: &[u64], next: Option<&str>) -> Outcome<Batch<Player>> {
        Ok(Batch { items: people(ids), next: next.map(str::to_owned) })
    }

    fn requests(app: &mut DxmApp, ids: &[u64]) {
        app.take_in(Msg::People { tab: SocialTab::Requests, piece: Piece::First, people: batch(ids, None) });
    }

    fn announced(app: &DxmApp) -> Vec<&str> {
        app.notices.iter().map(|line| line.notice.title.as_str()).collect()
    }

    #[test]
    fn every_request_is_announced_once() {
        let mut app = DxmApp::for_tests();
        app.announced.requests.insert(1, [1, 2].into());
        requests(&mut app, &[1, 2, 3]);
        assert_eq!(announced(&app), ["Friend Request"]);
        requests(&mut app, &[3, 4, 5, 6]);
        assert_eq!(announced(&app), ["Friend Request", "3 Friend Requests"]);
        requests(&mut app, &[3, 4, 5, 6]);
        assert_eq!(announced(&app).len(), 2);
        let declined = Msg::RequestAnswered { id: 3, name: "user3".into(), accepted: false, done: Ok(()) };
        app.take_in(declined);
        assert_eq!(app.social_lists[&SocialTab::Requests].items.len(), 3);
        requests(&mut app, &[3, 4, 5, 6]);
        assert_eq!(announced(&app).len(), 3, "3 has asked again");
    }

    #[test]
    fn renewing_the_first_page_keeps_the_others() {
        let mut app = DxmApp::for_tests();
        let tab = SocialTab::Requests;
        let answer = |piece, ids: &[u64], next| Msg::People { tab, piece, people: batch(ids, next) };
        app.take_in(answer(Piece::First, &[1, 2], Some("b")));
        app.take_in(answer(Piece::Next, &[3, 4], Some("c")));
        app.take_in(answer(Piece::First, &[9, 1], Some("b")));
        assert_eq!(Ok(&app.social_lists[&tab]), batch(&[9, 1, 2, 3, 4], Some("c")).as_ref());
        app.take_in(answer(Piece::First, &[9], None));
        assert_eq!(Ok(&app.social_lists[&tab]), batch(&[9], None).as_ref(), "this is all there is");
    }

    #[test]
    fn nothing_is_announced_to_somebody_who_is_looking() {
        let mut app = DxmApp::for_tests();
        app.page = Page::AddFriend;
        requests(&mut app, &[7]);
        assert!(app.notices.is_empty());
        // In the tray nobody is looking, whatever page is open.
        app.window_visible = false;
        requests(&mut app, &[7, 8]);
        assert_eq!(app.notices.len(), 1);
    }

    #[test]
    fn an_accepted_person_is_a_friend_at_once() {
        let mut app = DxmApp::for_tests();
        app.friends = people(&[5]);
        requests(&mut app, &[7]);
        let msg = |done| Msg::RequestAnswered { id: 7, name: "user7".into(), accepted: true, done };
        app.take_in(msg(Err("No answer.".into())));
        assert_eq!((app.friends.len(), app.social_lists[&SocialTab::Requests].items.len()), (1, 1));
        app.take_in(msg(Ok(())));
        assert_eq!(app.friends, people(&[7, 5]));
        assert_eq!(app.me.as_ref().unwrap().friends, 2);
        assert!(app.social_lists[&SocialTab::Requests].items.is_empty());
    }

    #[test]
    fn a_refused_request_can_be_sent_again() {
        let mut app = DxmApp::for_tests();
        app.send_request(9, "nine".into());
        assert!(app.friend_sent.contains(&9));
        app.take_in(Msg::RequestSent { id: 9, name: "nine".into(), done: Err("Too many requests.".into()) });
        assert!(app.friend_sent.is_empty() && app.status.contains("Too many requests."));
    }

    #[cfg(not(feature = "demo"))]
    #[test]
    fn a_failure_never_empties_a_list() {
        let mut app = DxmApp::for_tests();
        let fail = |tab| Msg::People { tab, piece: Piece::First, people: Err("No answer.".to_owned()) };
        app.take_in(fail(SocialTab::Followers));
        assert!(app.social_errs.contains_key(&SocialTab::Followers));
        app.social_lists.insert(SocialTab::Followers, batch(&[4], None).unwrap());
        app.take_in(fail(SocialTab::Followers));
        assert!(app.social_errs.is_empty() && app.social_lists[&SocialTab::Followers].items.len() == 1);
    }

    #[cfg(not(feature = "demo"))]
    #[test]
    fn pages_of_people_are_joined() {
        let mut app = DxmApp::for_tests();
        let tab = SocialTab::Following;
        let answer = |piece, ids: &[u64], next| Msg::People { tab, piece, people: batch(ids, next) };
        app.select_social_tab(tab);
        assert!(app.social_loading.contains(&tab));
        app.take_in(answer(Piece::First, &[1, 2], Some("next")));
        assert!(app.social_loading.is_empty());
        assert_eq!(app.questions(|app| app.load_social_tab(tab, Piece::Next)), 1);
        assert_eq!(app.questions(|app| app.load_social_tab(tab, Piece::Next)), 0);
        app.take_in(answer(Piece::Next, &[2, 3], None));
        assert_eq!(app.social_lists[&tab].items, people(&[1, 2, 3]));
        assert_eq!(app.questions(|app| app.load_social_tab(tab, Piece::Next)), 0, "that was all");
    }

    #[test]
    fn results_of_an_ended_search_stay_away() {
        let mut app = DxmApp::for_tests();
        app.search_people("  ");
        assert!(!app.friend_searching);
        app.search_people(" bee ");
        assert!(app.friend_searching && app.friend_searched == "bee");
        // What the cross on the page does.
        app.friend_searched.clear();
        app.take_in(Msg::Players { piece: Piece::First, found: batch(&[1], None) });
        assert!(app.friend_search_results.is_none());
    }

    #[test]
    fn more_players_are_added() {
        let mut app = DxmApp::for_tests();
        app.search_people("bee");
        app.take_in(Msg::Players { piece: Piece::First, found: batch(&[1, 2], Some("2")) });
        app.search_more_people();
        assert!(app.friend_search_loading_more);
        app.take_in(Msg::Players { piece: Piece::Next, found: batch(&[2, 3], None) });
        assert_eq!(app.friend_search_results, Some(batch(&[1, 2, 3], None)));
        assert_eq!(app.questions(DxmApp::search_more_people), 0);
    }

    #[test]
    fn a_profile_that_fails_is_not_asked_for_in_every_frame() {
        let mut app = DxmApp::for_tests();
        app.ensure_my_profile_loaded();
        app.take_in(Msg::MyProfile(Ok(Profile { bio: "Hi".into(), ..Default::default() })));
        app.load_my_profile();
        app.take_in(Msg::MyProfile(Err("No answer.".into())));
        assert_eq!(app.questions(DxmApp::ensure_my_profile_loaded), 0);
        assert!(app.my_profile.is_some(), "the old one stays");
        assert_eq!(app.my_profile_err.as_deref(), Some("No answer."));
        assert_eq!(app.questions(DxmApp::load_my_profile), 1, "the user may try again");
    }

    #[test]
    fn a_profile_left_while_loading_is_there_on_coming_back() {
        let mut app = DxmApp::for_tests();
        app.open_person(person(5));
        assert!(app.friend_loading);
        app.open_game(game(1));
        let profile = |id| Ok(Profile { player: person(id), ..Default::default() });
        app.take_in(Msg::Person { id: 5, profile: profile(5) });
        app.go(app.back.clone());
        assert!(!app.friend_loading && app.friend_profile.is_some());
        app.take_in(Msg::Person { id: 6, profile: profile(6) });
        assert_eq!(app.friend_profile.as_ref().unwrap().player.id, 5);
    }

    #[test]
    fn a_bio_closes_the_editor_only_when_it_is_saved() {
        let mut app = DxmApp::for_tests();
        app.my_profile = Some(Profile::default());
        app.bio_draft = Some(BioDraft { text: "Hello".into(), refused: None });
        app.save_bio("Hello".into());
        assert_eq!(app.questions(|app| app.save_bio("Hello".into())), 0);
        app.take_in(Msg::BioSaved(Err("Too long.".into())));
        assert!(app.bio_draft.as_ref().unwrap().refused.is_some() && !app.bio_is_sent);
        app.take_in(Msg::BioSaved(Ok("Hello".into())));
        assert!(app.bio_draft.is_none());
        assert_eq!(app.my_profile.as_ref().unwrap().bio, "Hello");
    }
}
