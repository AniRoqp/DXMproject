// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Where the Roblox player is.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

use super::{end_of_word, links, PLAYER};
use crate::app::DEMO;

/// The program of the last player that was running.
static SEEN: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn remember(player: PathBuf) {
    *SEEN.lock().unwrap_or_else(PoisonError::into_inner) = Some(player);
}

/// The newest player on disk. The folders are asked first because the registered command may belong
/// to another launcher, or to this one, or name a version that is no longer used.
pub fn find_player() -> Option<PathBuf> {
    if DEMO {
        return None;
    }
    let roots = ["LOCALAPPDATA", "ProgramFiles(x86)", "ProgramFiles"];
    let folders = roots.iter().filter_map(std::env::var_os).map(|r| PathBuf::from(r).join("Roblox").join("Versions"));
    let registered = || [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().filter_map(links::command_in);
    newest(folders.flat_map(|f| players_in(&f)))
        .or_else(|| newest(registered().filter_map(|c| player_of_command(&c))))
        .or_else(|| newest(SEEN.lock().unwrap_or_else(PoisonError::into_inner).clone()))
}

/// One player for every version folder.
fn players_in(versions: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(versions).into_iter().flatten().flatten().map(|e| e.path().join(PLAYER)).collect()
}

/// The file changed last, the first of them when there are several. What is not a file is skipped.
fn newest(files: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    let dated = files.into_iter().filter_map(|path| {
        let about = path.metadata().ok().filter(|m| m.is_file())?;
        Some((about.modified().ok()?, path))
    });
    dated.reduce(|a, b| if b.0 > a.0 { b } else { a }).map(|(_, path)| path)
}

pub fn is_player(program: &Path) -> bool {
    program.file_name().is_some_and(|n| n.eq_ignore_ascii_case(PLAYER))
}

/// The player in a registered command, when it is the player itself and still there.
fn player_of_command(command: &str) -> Option<PathBuf> {
    let program = PathBuf::from(split_command(command).0);
    (is_player(&program) && program.is_file()).then_some(program)
}

/// The program in a command, without quotes, and everything behind it.
pub fn split_command(command: &str) -> (&str, &str) {
    let command = command.trim();
    if let Some(quoted) = command.strip_prefix('"') {
        return quoted.split_once('"').unwrap_or((quoted, ""));
    }
    let end = end_of_word(command, ".exe").or_else(|| command.find(char::is_whitespace));
    command.split_at(end.unwrap_or(command.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roblox_process::test_folder;
    use std::fs::{self, File};
    use std::time::{Duration, UNIX_EPOCH};

    fn put(path: &Path, changed: u64) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        File::create(path).unwrap().set_modified(UNIX_EPOCH + Duration::from_secs(changed)).unwrap();
    }

    #[test]
    fn the_newest_version_wins_and_the_first_on_a_tie() {
        let dir = test_folder("versions");
        let player = |folder: &str| dir.join(folder).join(PLAYER);
        put(&player("user/version-old"), 1000);
        put(&player("user/any name"), 3000);
        put(&player("machine/version-same"), 3000);
        put(&player("machine/deeper/version-too-deep"), 9000);
        put(&dir.join("machine/version-studio/RobloxStudioBeta.exe"), 9000);
        // A folder with the name of the player is not the player.
        fs::create_dir_all(player("machine/version-folder")).unwrap();

        let both = |order: [&str; 3]| newest(order.iter().flat_map(|f| players_in(&dir.join(f))));
        assert_eq!(both(["user", "machine", "missing"]), Some(player("user/any name")));
        assert_eq!(both(["missing", "machine", "user"]), Some(player("machine/version-same")));
        assert_eq!(newest(players_in(&dir.join("missing"))), None);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_command_counts_only_when_it_starts_the_player() {
        let dir = test_folder("commands").join("Roblox Player");
        let (player, ours) = (dir.join(PLAYER), dir.join("dxmproject.exe"));
        put(&player, 1000);
        put(&ours, 1000);
        let (player, dir) = (player.to_str().unwrap(), dir.to_str().unwrap());
        for command in [
            format!("\"{player}\" \"%1\""),
            format!("  \"{player}\" %1  "),
            // Blanks in the path and no quotes around it.
            format!("{player} %1"),
            player.to_owned(),
        ] {
            assert_eq!(player_of_command(&command).as_deref(), Some(Path::new(player)), "{command}");
        }
        let odd = format!("\"{dir}\\robloxplayerbeta.EXE\" \"%1\"");
        let found = player_of_command(&odd).unwrap();
        assert!(found.to_str().unwrap().ends_with("robloxplayerbeta.EXE"), "kept as written");
        for command in [
            format!("\"{dir}\\dxmproject.exe\" \"%1\""),
            format!("\"{dir}\\missing\\{PLAYER}\" \"%1\""),
            format!("\"{dir}\\dxmproject.exe\" \"{player}\""),
            String::new(),
            "   ".to_owned(),
            "\"\"".to_owned(),
            "\"\" \"%1\"".to_owned(),
        ] {
            assert_eq!(player_of_command(&command), None, "{command}");
        }
        fs::remove_dir_all(Path::new(dir).parent().unwrap()).unwrap();
    }

    #[test]
    fn commands_are_split_behind_the_program() {
        assert_eq!(split_command(r#" "C:\a b\x.exe" "%1" "#), (r"C:\a b\x.exe", r#" "%1""#));
        assert_eq!(split_command(r"C:\x\y.exe %1"), (r"C:\x\y.exe", " %1"));
        assert_eq!(split_command("rundll32 something"), ("rundll32", " something"));
        assert_eq!(split_command("\"C:\\never closed"), ("C:\\never closed", ""));
    }
}
