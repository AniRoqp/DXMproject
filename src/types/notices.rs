// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Notifications. One `Notice` is both a pop-up at the top of the window and a line in the list
//! that keeps them.

use std::rc::Rc;

use super::Action;

/// Where the news came from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NoticeSource {
    Roblox,
    App,
    Process,
}

/// Decides how it looks and how long the pop-up stays. `ui::notifications` has the table.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NoticeKind {
    FriendRequest,
    Update,
    Good,
    /// Something needs a look. Not always a failure: Roblox still running is one too.
    Trouble,
}

/// What is said, and what can be done about it.
pub struct Notice {
    pub id: u64,
    pub source: NoticeSource,
    pub kind: NoticeKind,
    pub title: String,
    pub body: String,
    /// A person's picture. `None`: the sign of the kind.
    pub picture: Option<String>,
    /// The first one stands out.
    pub buttons: Vec<NoticeButton>,
}

pub struct NoticeButton {
    pub label: &'static str,
    pub action: Action,
}

/// A line of the list.
pub struct NoticeLine {
    pub notice: Rc<Notice>,
    /// Seconds on `ui::notifications::clock`, which starts with the program.
    pub came: f64,
    pub read: bool,
}
