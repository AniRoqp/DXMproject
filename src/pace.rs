// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Decides how often DXMproject wakes up. egui redraws the whole window on every wake-up, so idle
//! CPU use is set here rather than by how much is on screen.

use std::time::Duration;

/// How present the app is on the user's desktop.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Presence {
    /// The window has keyboard focus.
    Focused,
    /// Visible, or at least open, but the user is in another window.
    Background,
    /// Minimized or in the tray.
    Hidden,
}

impl Presence {
    pub fn of(visible: bool, minimized: bool, focused: bool) -> Self {
        match (visible && !minimized, focused) {
            (false, _) => Self::Hidden,
            (true, true) => Self::Focused,
            (true, false) => Self::Background,
        }
    }
}

/// Time between background refreshes of each kind of data.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SyncPace {
    /// Chart rows.
    pub sorts: Duration,
    /// Recently played and favorites.
    pub saved: Duration,
    /// Profile, Robux and friends' presence.
    pub social: Duration,
    /// Incoming friend requests.
    pub requests: Duration,
}

/// How stale each kind of data may get before it is fetched again.
pub fn sync_pace(presence: Presence, on_discovery: bool) -> SyncPace {
    let secs = Duration::from_secs;
    match presence {
        Presence::Focused => SyncPace {
            sorts: secs(if on_discovery { 300 } else { 900 }),
            saved: secs(if on_discovery { 90 } else { 240 }),
            social: secs(60),
            requests: secs(60),
        },
        Presence::Background => SyncPace {
            sorts: secs(1800),
            saved: secs(600),
            social: secs(180),
            requests: secs(180),
        },
        Presence::Hidden => SyncPace {
            sorts: secs(6 * 3600),
            saved: secs(3600),
            social: secs(900),
            requests: secs(300),
        },
    }
}

/// Coming back to the window refreshes anything older than this.
pub const REFOCUS_STALE: Duration = Duration::from_secs(30);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presence_follows_the_window() {
        assert_eq!(Presence::of(true, false, true), Presence::Focused);
        assert_eq!(Presence::of(true, false, false), Presence::Background);
        assert_eq!(Presence::of(true, true, true), Presence::Hidden);
        assert_eq!(Presence::of(false, false, false), Presence::Hidden);
    }

    #[test]
    fn less_present_never_means_more_work() {
        for on_discovery in [true, false] {
            let [f, b, h] = [Presence::Focused, Presence::Background, Presence::Hidden]
                .map(|p| sync_pace(p, on_discovery));
            for (near, far) in [(f, b), (b, h)] {
                assert!(near.sorts <= far.sorts);
                assert!(near.saved <= far.saved);
                assert!(near.social <= far.social);
                assert!(near.requests <= far.requests);
            }
        }
    }
}
