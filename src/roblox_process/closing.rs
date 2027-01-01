// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Which players may be closed, and when.
//!
//! Closing one in the middle of a game is the worst this app could do, so a player is left alone
//! unless its log says for certain that it is not in a game.

use super::logs::{self, Doing};
use super::processes::{end, list, How};

/// What is known about a player at one moment. Times are in milliseconds.
#[derive(Clone, Copy, Debug)]
pub struct Clues {
    pub how: How,
    pub doing: Doing,
    pub handing_over: bool,
    /// Since this app last started a game.
    pub since_launch: u64,
    /// Since the player was started, 0 when that is not known.
    pub age: u64,
}

/// How long all of this has to stay true before the player may be closed. `None`: leave it alone.
///
/// A start and a teleport both pass through the Roblox app for a moment, which is what the waiting
/// is for.
pub fn patience(c: &Clues) -> Option<u64> {
    let launch_is_over = c.since_launch >= 15_000;
    let as_app = c.how == How::AsApp;
    match c.doing {
        Doing::Playing | Doing::Unknown => None,
        _ if c.how == How::ToTray => Some(0),
        Doing::AppAfterPlay => Some(800),
        Doing::TrayOnly => (c.age >= 2000).then_some(0),
        Doing::AppOnly if c.handing_over => {
            let idle = as_app || c.how == How::Unreadable && launch_is_over;
            (idle && c.age >= 3000).then_some(2000)
        }
        Doing::AppOnly => (as_app || launch_is_over).then_some(2500),
    }
}

/// Only waiting in the tray, with no window the user could be looking at.
fn only_in_tray(how: How, doing: Doing) -> bool {
    match how {
        How::ToTray => !matches!(doing, Doing::Playing | Doing::Unknown),
        How::Unreadable => doing == Doing::TrayOnly,
        How::AsApp | How::Otherwise => false,
    }
}

/// Ends the players that only wait in the tray, and tells how many.
pub fn close_tray_roblox_processes() -> usize {
    let Some(running) = list() else { return 0 };
    let reports = logs::read(&running);
    let waiting = running.players.iter().zip(reports).filter(|(p, r)| only_in_tray(p.how, r.doing));
    waiting.filter(|(p, _)| end(p)).count()
}

/// Ends every player, also in the middle of a game: for the button that says so.
pub fn kill_all_roblox_processes() -> usize {
    list().map_or(0, |running| running.players.iter().filter(|p| end(p)).count())
}

#[cfg(test)]
mod tests {
    use super::*;
    use Doing::*;
    use How::*;

    const HOUR: u64 = 3_600_000;
    const EVERY_HOW: [How; 4] = [Unreadable, ToTray, AsApp, Otherwise];

    fn wait(how: How, doing: Doing, since_launch: u64, age: u64) -> Option<u64> {
        patience(&Clues { how, doing, handing_over: false, since_launch, age })
    }

    #[test]
    fn a_game_or_an_uncertain_player_is_never_closed() {
        for how in EVERY_HOW {
            for doing in [Playing, Unknown] {
                for handing_over in [false, true] {
                    let clues = Clues { how, doing, handing_over, since_launch: HOUR, age: HOUR };
                    assert_eq!(patience(&clues), None, "{clues:?}");
                }
                assert!(!only_in_tray(how, doing));
            }
        }
    }

    #[test]
    fn everybody_else_gets_the_time_a_start_needs() {
        for doing in [TrayOnly, AppOnly, AppAfterPlay] {
            assert_eq!(wait(ToTray, doing, 0, 0), Some(0));
        }
        assert_eq!(wait(Otherwise, AppAfterPlay, 5000, 20 * 60_000), Some(800));
        assert_eq!(wait(Otherwise, AppOnly, 14_999, 14_000), None);
        assert_eq!(wait(Otherwise, AppOnly, 15_000, 15_000), Some(2500));
        assert_eq!(wait(AsApp, AppOnly, 2000, 5000), Some(2500));
        assert_eq!(wait(Unreadable, TrayOnly, 0, 1999), None);
        assert_eq!(wait(Unreadable, TrayOnly, 0, 2000), Some(0));
    }

    #[test]
    fn handing_over_to_another_player_takes_longer() {
        let wait = |how, since_launch, age| {
            patience(&Clues { how, doing: AppOnly, handing_over: true, since_launch, age })
        };
        assert_eq!(wait(AsApp, 2000, 2999), None);
        assert_eq!(wait(AsApp, 2000, 5000), Some(2000));
        assert_eq!(wait(Otherwise, HOUR, HOUR), None);
        assert_eq!(wait(Unreadable, 15_000, 3000), Some(2000));
        assert_eq!(wait(Unreadable, 10_000, 10_000), None);
        assert_eq!(wait(Unreadable, HOUR, 0), None, "age not known");
    }

    #[test]
    fn a_player_with_a_window_is_not_only_in_the_tray() {
        assert!(only_in_tray(ToTray, TrayOnly) && only_in_tray(Unreadable, TrayOnly));
        assert!(!only_in_tray(Unreadable, AppOnly) && !only_in_tray(Unreadable, AppAfterPlay));
        // The command line is known and says otherwise, so the log is not asked.
        assert!(!only_in_tray(Otherwise, TrayOnly) && !only_in_tray(AsApp, TrayOnly));
    }
}
