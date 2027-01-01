// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Everything the app itself puts on disk goes through here. In tests nothing does, because they
//! run side by side with those of `auth`, in the same folder.

use std::fs;

use crate::auth::{self, Announced, SavedAccount};
use crate::types::Settings;

const ON: bool = !cfg!(test);

pub(super) fn settings(settings: &Settings) {
    if ON {
        auth::save_settings(settings);
    }
}

/// The games played last, as places.
pub(super) fn recent(places: &[u64]) {
    if ON {
        auth::write_ids("recent.txt", places);
    }
}

pub(super) fn favourites(places: &[u64]) {
    if ON {
        auth::write_ids("favorites.txt", places);
    }
}

pub(super) fn announced(announced: &Announced) {
    if ON {
        announced.save();
    }
}

pub(super) fn accounts(accounts: &[SavedAccount]) -> Result<(), String> {
    if ON { auth::save_accounts(accounts) } else { Ok(()) }
}

/// The session to start with next time. `None`: nobody is signed in.
pub(super) fn session(cookie: Option<&str>) -> Result<(), String> {
    if !ON {
        return Ok(());
    }
    if let Some(cookie) = cookie {
        return auth::save_cookie(cookie);
    }
    auth::clear_cookie();
    // Version 1.0.0 kept the name in here.
    let _ = fs::remove_file(auth::data_dir().join("username.txt"));
    Ok(())
}
