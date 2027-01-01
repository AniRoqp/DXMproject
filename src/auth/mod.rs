// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What the program keeps on disk between two runs.
//!
//! Everything lies in one folder. Files from version 1.0.0 on must keep loading, so names, keys and
//! formats stay as they are. A file that can't be read counts as empty and is left alone.
//!
//! All of this may be called from any thread. It works on small files, so the UI thread may too.

mod files;
mod history;
mod settings;
mod vault;

pub use files::{data_dir, log};
pub use history::{read_ids, write_ids, Announced};
pub use settings::{load_settings, save_settings};
pub use vault::{
    clear_cookie, keep_account, load_accounts, load_cookie, save_accounts, save_cookie, seal, unseal, SavedAccount,
};
