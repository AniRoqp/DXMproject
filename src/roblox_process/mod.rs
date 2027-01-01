// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The Roblox client on this PC: finding it, starting a game with it, seeing what it is doing,
//! closing it when that is wanted, and the `roblox-player:` links of Windows.
//!
//! Roblox itself is left alone. What is known about it comes from the process list, its command
//! line and the log it writes, and the only thing ever done to it is ending it.

mod closing;
mod find;
mod launch;
mod links;
mod logs;
mod processes;
mod watcher;

use std::time::{SystemTime, UNIX_EPOCH};

pub use closing::{close_tray_roblox_processes, kill_all_roblox_processes};
pub use find::find_player;
pub use launch::{apply_fps_setting, launch_from_uri, start_game, Seat};
pub use links::{handler_status, register, restore};
pub use logs::roblox_logs_dir;
pub use processes::recent_roblox_processes;
pub use watcher::Watcher;

const PLAYER: &str = "RobloxPlayerBeta.exe";

/// Milliseconds since 1970, UTC.
pub fn now_unix_ms() -> u64 {
    unix_ms(SystemTime::now())
}

fn unix_ms(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Where the first word with this ending is over. Paths in command lines are not always quoted, and
/// the same letters can occur inside a folder name.
fn end_of_word(text: &str, ending: &str) -> Option<usize> {
    // Changing only ASCII letters keeps every position the same.
    let lower = text.to_ascii_lowercase();
    let mut ends = lower.match_indices(ending).map(|(at, found)| at + found.len());
    ends.find(|&end| text[end..].chars().next().is_none_or(|c| c == '"' || c.is_whitespace()))
}

/// A new, empty folder for one test.
#[cfg(test)]
fn test_folder(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("dxm_roblox_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn times_are_counted_from_1970() {
        assert_eq!(unix_ms(UNIX_EPOCH + Duration::from_millis(1_767_225_600_000)), 1_767_225_600_000);
        assert_eq!(unix_ms(UNIX_EPOCH - Duration::from_secs(5)), 0);
    }

    #[test]
    fn a_word_ends_at_a_blank_a_quote_or_the_end() {
        assert_eq!(end_of_word("a.EXE b.exe", ".exe"), Some(5));
        assert_eq!(end_of_word(r"C:\my.exe.old\b.exe", ".exe"), Some(19));
        assert_eq!(end_of_word("b.exe\" x", ".exe"), Some(5));
        assert_eq!(end_of_word("งาน.exe", ".exe"), Some(13));
        assert_eq!(end_of_word("b.exes", ".exe"), None);
    }
}
