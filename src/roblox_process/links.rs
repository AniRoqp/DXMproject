// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Who opens the `roblox-player:` links of the browser. This app can take them over, and give them
//! back to whoever had them before.

use std::path::{Path, PathBuf};
use std::{fs, io};

use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE};
use winreg::{RegKey, HKEY};

use super::find::{find_player, split_command};
use crate::app::DEMO;
use crate::auth::data_dir;

const COMMAND: &str = r"Software\Classes\roblox-player\shell\open\command";
const IN_DEMO: &str = "The demo leaves the links of Windows alone";

/// It has to be there already: without it Roblox is not installed.
fn open(root: HKEY, rights: u32) -> io::Result<RegKey> {
    RegKey::predef(root).open_subkey_with_flags(COMMAND, rights)
}

pub fn command_in(root: HKEY) -> Option<String> {
    open(root, KEY_READ).ok()?.get_value("").ok()
}

/// Our own command, with the place this program runs from now.
fn own_command() -> io::Result<String> {
    Ok(format!("\"{}\" \"%1\"", std::env::current_exe()?.display()))
}

/// This app, also when it was registered from another folder.
fn is_ours(command: &str, own: &str) -> bool {
    command.eq_ignore_ascii_case(own) || command.to_ascii_lowercase().contains("dxmproject")
}

/// Whether Windows would give a Roblox link to this app. The user's own choice comes before that of
/// the whole PC.
pub fn lead_here() -> bool {
    let command = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().find_map(command_in);
    command.is_some_and(|c| is_ours(&c, &own_command().unwrap_or_default()))
}

pub fn handler_status() -> String {
    let key = if DEMO { None } else { open(HKEY_CURRENT_USER, KEY_READ).ok() };
    let status = match key {
        Some(key) => label(key.get_value("").ok(), &own_command().unwrap_or_default()),
        None => "Not registered (Roblox not installed)",
    };
    status.to_owned()
}

fn label(command: Option<String>, own: &str) -> &'static str {
    match command {
        None => "Unknown",
        Some(c) if c.eq_ignore_ascii_case(own) => "DXMproject (this app)",
        Some(c) if is_ours(&c, own) => "DXMproject (another path)",
        Some(_) => "Default Roblox launcher",
    }
}

fn backup() -> PathBuf {
    data_dir().join("original_command.txt")
}

pub fn register() -> Result<String, String> {
    if DEMO {
        return Err(IN_DEMO.to_owned());
    }
    let own = own_command().map_err(|e| format!("Windows does not say where DXMproject is ({e})"))?;
    let key = open(HKEY_CURRENT_USER, KEY_READ | KEY_WRITE)
        .map_err(|e| format!("No program for Roblox links was found. Install Roblox first ({e})"))?;
    let present: String = key.get_value("").unwrap_or_default();
    if present == own {
        return Ok("DXMproject already opens Roblox links".to_owned());
    }
    // First the backup: when that fails, nothing has changed yet.
    let backup = backup();
    if worth_keeping(&present, &own, backup.exists()) {
        fs::create_dir_all(data_dir())
            .and_then(|()| fs::write(&backup, &present))
            .map_err(|e| format!("The present command could not be saved, so nothing was changed ({e})"))?;
    }
    key.set_value("", &own).map_err(|e| format!("Windows did not accept the change ({e})"))?;
    Ok("DXMproject opens Roblox links now".to_owned())
}

/// Roblox puts its own command back when it updates, so the newest one of somebody else is kept. Our
/// own from an older folder must not replace it.
fn worth_keeping(present: &str, own: &str, have_backup: bool) -> bool {
    !present.trim().is_empty() && (!have_backup || !is_ours(present, own))
}

pub fn restore() -> Result<String, String> {
    if DEMO {
        return Err(IN_DEMO.to_owned());
    }
    let saved = fs::read_to_string(backup()).ok().filter(|c| !c.trim().is_empty());
    let saved = saved.ok_or("There is no saved command to go back to")?;
    open(HKEY_CURRENT_USER, KEY_WRITE)
        .and_then(|key| key.set_value("", &up_to_date(saved, find_player)))
        .map_err(|e| format!("Windows did not accept the change ({e})"))?;
    Ok("Roblox links open the way they did before".to_owned())
}

/// The saved command, with the player of today when its program was removed by an update since.
fn up_to_date(saved: String, player: impl FnOnce() -> Option<PathBuf>) -> String {
    let (program, arguments) = split_command(&saved);
    if Path::new(program).is_file() {
        return saved;
    }
    match player() {
        Some(player) => format!("\"{}\"{arguments}", player.display()),
        None => saved,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roblox_process::test_folder;

    const OWN: &str = r#""C:\Apps\DXMproject.exe" "%1""#;
    const ROBLOX: &str = r#""C:\Roblox\Versions\version-1\RobloxPlayerBeta.exe" %1"#;

    #[test]
    fn the_status_names_who_opens_links() {
        let status = |c: &str| label(Some(c.to_owned()), OWN);
        assert_eq!(status(OWN), "DXMproject (this app)");
        assert_eq!(status(&OWN.to_uppercase()), "DXMproject (this app)");
        assert_eq!(status(r#""D:\old\dxmPROJECT.exe" "%1""#), "DXMproject (another path)");
        assert_eq!(status(ROBLOX), "Default Roblox launcher");
        assert_eq!(status(""), "Default Roblox launcher");
        assert_eq!(label(None, OWN), "Unknown");
    }

    #[test]
    fn links_that_would_come_back_are_noticed() {
        assert!(is_ours(OWN, OWN) && is_ours(r#""D:\DXMproject\app.exe" "%1""#, OWN));
        // Renamed, so only the exact command gives it away.
        let renamed = r#""C:\Apps\launcher.exe" "%1""#;
        assert!(is_ours(renamed, renamed) && !is_ours(renamed, OWN));
        assert!(!is_ours(ROBLOX, OWN));
    }

    #[test]
    fn the_backup_never_loses_the_command_of_somebody_else() {
        let older = r#""D:\old\dxmproject.exe" "%1""#;
        assert!(worth_keeping(ROBLOX, OWN, false) && worth_keeping(ROBLOX, OWN, true));
        assert!(worth_keeping(older, OWN, false) && !worth_keeping(older, OWN, true));
        assert!(!worth_keeping("", OWN, false), "nothing was there");
    }

    #[test]
    fn a_saved_command_follows_an_update_of_roblox() {
        let player = || Some(PathBuf::from(r"C:\Roblox\new\RobloxPlayerBeta.exe"));
        assert_eq!(up_to_date(ROBLOX.to_owned(), player), r#""C:\Roblox\new\RobloxPlayerBeta.exe" %1"#);
        assert_eq!(up_to_date(ROBLOX.to_owned(), || None), ROBLOX);

        let dir = test_folder("restore");
        let program = dir.join("Other launcher.exe");
        fs::write(&program, b"x").unwrap();
        let there = format!("\"{}\" \"%1\" ", program.display());
        assert_eq!(up_to_date(there.clone(), || panic!("not needed")), there, "exactly as it was");
        fs::remove_dir_all(&dir).unwrap();
    }
}
