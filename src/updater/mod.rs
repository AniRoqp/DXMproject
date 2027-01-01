// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! New versions of DXMproject itself: asking GitHub, downloading, checking, and putting them in place.
//!
//! The app is one portable `.exe` without an installer, so an update is one file taking the place
//! of another, under the same name: the Windows start entry and the Roblox links point at it. A
//! program can't do that well while it is the one running, so a copy of it in the temp folder does,
//! either with a small window (`window`) or silently when the app closes (`launch`).

mod fetch;
mod job;
mod launch;
mod release;
mod swap;
mod window;

use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

pub use fetch::Progress;
#[cfg(test)]
pub use fetch::Source;
pub use launch::{open_updater, stage_patch, swap_after_exit, swap_if_told, Order};
#[cfg(test)]
pub use release::Program;
pub use release::{headline, newer_release, Release, Way};
pub use swap::cleanup_old_binary;
pub use window::run_updater_window;

/// Where releases come from. Change this in a fork; `None` switches updates off.
pub const RELEASES_REPO: Option<&str> = Some("AniRoqp/DXMproject");

/// GitHub allows 60 questions an hour from one address. This makes six.
pub const CHECK_EVERY: Duration = Duration::from_secs(10 * 60);

const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn releases_url() -> Option<String> {
    RELEASES_REPO.map(|repo| format!("https://github.com/{repo}/releases"))
}

/// Follows redirects, but never to an address without encryption.
fn agent(connect_secs: u64, read_secs: u64) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .user_agent(&format!("dxmproject/{VERSION}"))
        .timeout_connect(Duration::from_secs(connect_secs))
        .timeout_read(Duration::from_secs(read_secs))
        .https_only(true)
        .build()
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// An empty folder of its own for one test.
#[cfg(test)]
fn test_folder(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("dxm_updater_{}_{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_copies_only_know_this_repository() {
        assert_eq!(RELEASES_REPO, Some("AniRoqp/DXMproject"));
        assert_eq!(releases_url().as_deref(), Some("https://github.com/AniRoqp/DXMproject/releases"));
    }
}
