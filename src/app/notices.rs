// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Making notifications: a line in the list, and a pop-up for whoever looks at the window.

use std::rc::Rc;
use std::time::{Duration, Instant};

use super::DxmApp;
use crate::types::*;
use crate::ui::notifications::clock;
use crate::updater::{self, Release};

const MOST_TOASTS: usize = 4;
const MOST_LINES: usize = 50;
/// Messages about Roblox in the background come this often at most.
const PLAYER_PAUSE: Duration = Duration::from_secs(30);

pub const ROBLOX_DOWNLOAD: &str = "https://www.roblox.com/download/client";

fn push_within<T>(list: &mut Vec<T>, item: T, most: usize) {
    list.push(item);
    list.drain(..list.len().saturating_sub(most));
}

impl Notice {
    fn new(source: NoticeSource, kind: NoticeKind, title: impl Into<String>, body: String) -> Self {
        Self { id: 0, source, kind, title: title.into(), body, picture: None, buttons: Vec::new() }
    }

    fn button(mut self, label: &'static str, action: Action) -> Self {
        self.buttons.push(NoticeButton { label, action });
        self
    }
}

impl DxmApp {
    fn announce(&mut self, mut notice: Notice) {
        notice.id = self.next_notice;
        self.next_notice += 1;
        let notice = Rc::new(notice);
        let read = self.page == Page::Notifications && self.is_looked_at();
        push_within(&mut self.notices, NoticeLine { notice: notice.clone(), came: clock(), read }, MOST_LINES);
        if !self.settings.silent {
            push_within(&mut self.toasts, notice, MOST_TOASTS);
        }
        self.ctx.request_repaint();
    }

    pub(super) fn tell_requests(&mut self, new: &[&Player]) {
        let Some(first) = new.first() else { return };
        let request = |title: String, body| Notice::new(NoticeSource::Roblox, NoticeKind::FriendRequest, title, body);
        let mut notice = if new.len() == 1 {
            let body = format!("{} (@{}) wants to be friends.", first.names.best(), first.names.user);
            request("Friend Request".to_owned(), body)
                .button("Accept", Action::AcceptFriendRequest(first.id, first.names.user.clone()))
                .button("View", Action::OpenRequests)
        } else {
            let body = format!("@{} and {} more are waiting for an answer.", first.names.user, new.len() - 1);
            request(format!("{} Friend Requests", new.len()), body).button("View Requests", Action::OpenRequests)
        };
        notice.picture = Some(first.face.clone()).filter(|address| !address.is_empty());
        self.announce(notice);
    }

    pub(super) fn tell_roblox_update(&mut self, version: &str) {
        let body = format!("Roblox {version} is newer than the one on this PC.");
        let notice = Notice::new(NoticeSource::Roblox, NoticeKind::Update, "Roblox Update Available", body);
        self.announce(notice.button("Download Update", Action::OpenUrl(ROBLOX_DOWNLOAD.to_owned())));
    }

    pub(super) fn tell_app_update(&mut self, release: &Release) {
        let title = format!("DXMproject v{} Available", release.version);
        let body = updater::headline(&release.notes)
            .unwrap_or_else(|| "DXMproject closes, updates itself and opens again.".to_owned());
        let notice = Notice::new(NoticeSource::App, NoticeKind::Update, title, body);
        self.announce(notice.button("Update now", Action::UpdateApp));
    }

    /// Once per process, and not one message right after the other. One that comes too soon isn't
    /// counted, so it has another chance should the watcher report it again.
    fn may_tell_player(&mut self, pid: u32) -> bool {
        let quiet = self.told_player_at.is_none_or(|at| at.elapsed() >= PLAYER_PAUSE);
        if !quiet || !self.told_players.insert(pid) {
            return false;
        }
        self.told_player_at = Some(Instant::now());
        true
    }

    pub(super) fn player_stays(&mut self, pid: u32) {
        if self.settings.close_roblox || !self.may_tell_player(pid) {
            return;
        }
        let body = format!("RobloxPlayerBeta.exe (process {pid}) is still open without a game.");
        let notice = Notice::new(NoticeSource::Process, NoticeKind::Trouble, "Roblox Running in Background", body);
        self.announce(notice.button("Kill Process", Action::KillRobloxProcesses));
    }

    pub(super) fn player_ended(&mut self, pid: u32) {
        self.say("Closed Roblox in the background.");
        if self.may_tell_player(pid) {
            let body = format!("Process {pid} was left over and took up memory.");
            self.announce(Notice::new(NoticeSource::Process, NoticeKind::Good, "Closed Background Roblox", body));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_pop_ups_and_fifty_lines_are_kept() {
        let mut app = DxmApp::for_tests();
        for _ in 0..60 {
            app.tell_roblox_update("0.700");
        }
        assert_eq!(app.toasts.iter().map(|toast| toast.id).collect::<Vec<_>>(), [57, 58, 59, 60]);
        assert_eq!((app.notices.len(), app.notices[0].notice.id), (50, 11));
    }

    #[test]
    fn an_answered_request_can_only_be_looked_at() {
        let mut app = DxmApp::for_tests();
        let who = Player { id: 5, names: Names::new("bee", ""), ..Player::default() };
        app.tell_requests(&[&who]);
        let notice = app.toasts[0].clone();
        let labels = |app: &DxmApp| app.open_buttons(&notice).iter().map(|(b, main)| (b.label, *main)).collect::<Vec<_>>();
        assert_eq!(labels(&app), [("View", false)]);
        app.social_lists.insert(SocialTab::Requests, Batch { items: vec![who], next: None });
        assert_eq!(labels(&app), [("Accept", true), ("View", false)]);
        app.do_action(Action::OpenRequests);
        assert!(app.page == Page::AddFriend && app.social_tab == SocialTab::Requests);
    }

    #[test]
    fn silent_mode_only_fills_the_list() {
        let mut app = DxmApp::for_tests();
        app.settings.silent = true;
        app.tell_roblox_update("0.700");
        assert!(app.toasts.is_empty() && !app.notices[0].read);
        app.page = Page::Notifications;
        app.tell_roblox_update("0.700");
        assert!(app.notices[1].read, "the list is open");
    }

    #[test]
    fn a_process_is_mentioned_once_and_not_too_often() {
        let closed = |pid| Msg::PlayerEnded { pid };
        let mut app = DxmApp::for_tests();
        app.take_in(closed(1));
        app.take_in(closed(2));
        assert_eq!(app.notices.len(), 1, "too soon");
        app.told_player_at = None;
        app.take_in(closed(1));
        assert_eq!(app.notices.len(), 1, "known");
        app.take_in(closed(2));
        assert_eq!(app.notices.len(), 2);
        // Windows uses the numbers again.
        app.told_player_at = None;
        app.take_in(Msg::RobloxClosed);
        app.take_in(closed(1));
        assert_eq!(app.notices.len(), 3);
    }

    #[test]
    fn a_player_is_only_mentioned_if_it_is_left_alone() {
        let mut app = DxmApp::for_tests();
        app.settings.close_roblox = true;
        app.take_in(Msg::PlayerStays { pid: 5 });
        assert!(app.notices.is_empty());
        app.settings.close_roblox = false;
        app.take_in(Msg::PlayerStays { pid: 5 });
        assert_eq!(app.notices.len(), 1);
    }
}
