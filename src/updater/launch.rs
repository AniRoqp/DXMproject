// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The copy of the program that does the work, and the two command lines it is started with.
//!
//! ```text
//! dxmproject_updater.exe --updater <program> <from version> <to version> <address> <size> <sha256>
//! dxmproject_updater.exe --quiet-apply <program> <staged file>
//! ```

use std::ffi::OsString;
use std::fs::{self, File};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use std::{env, io};

use eframe::egui;

use super::fetch::{fetch, Progress, Source};
use super::release::Release;
use super::swap::{beside, swap, STAGED};
use super::{lock, VERSION};

const WINDOW: &str = "--updater";
const QUIET: &str = "--quiet-apply";

/// What the updater window is to do.
#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    /// The file to replace, and to open afterwards.
    pub program: PathBuf,
    /// The two versions, as they are shown.
    pub from: String,
    pub to: String,
    pub source: Source,
}

impl Order {
    /// The same words in the same order since 1.0.0: one version starts the updater of another.
    fn command_line(&self) -> Vec<OsString> {
        let size = self.source.size.to_string();
        let texts = [&self.from, &self.to, &self.source.url, &size, &self.source.sha256];
        let begin = [WINDOW.into(), self.program.clone().into()];
        begin.into_iter().chain(texts.map(|text| text.into())).collect()
    }

    pub fn read(args: &[String]) -> Option<Self> {
        let [_, mode, program, rest @ ..] = args else { return None };
        let [from, to, url, size, sha256, ..] = rest else { return None };
        let source = || Source { url: url.clone(), size: size.parse().unwrap_or(0), sha256: sha256.clone() };
        (mode == WINDOW).then(|| Self { program: program.into(), from: from.clone(), to: to.clone(), source: source() })
    }
}

/// Swaps the files when this process was started to do only that. The program is not opened again,
/// because the user has just closed it, and a failure leaves the version that was there.
pub fn swap_if_told(args: &[String]) -> bool {
    let [_, mode, program, staged, ..] = args else { return false };
    if mode != QUIET {
        return false;
    }
    let staged = Path::new(staged);
    if staged.is_file() {
        let _ = swap(Path::new(program), staged);
    }
    true
}

pub(super) fn helper_path() -> PathBuf {
    env::temp_dir().join("dxmproject_updater.exe")
}

/// Starts a program and leaves it alone.
pub(super) fn start(program: &Path, args: &[OsString]) -> io::Result<()> {
    const NO_CONSOLE: u32 = 0x0800_0000;
    // Without this it would inherit the lower priority of a DXMproject with a CPU limit.
    const NORMAL_PRIORITY: u32 = 0x20;
    Command::new(program).args(args).creation_flags(NO_CONSOLE | NORMAL_PRIORITY).spawn().map(|_| ())
}

fn start_helper(args: &[OsString]) -> Result<(), String> {
    let helper = helper_path();
    fs::copy(own_path()?, &helper)
        .and_then(|_| start(&helper, args))
        .map_err(|e| format!("The updater could not start. Is it open already? Windows says: {e}"))
}

fn own_path() -> Result<PathBuf, String> {
    env::current_exe().map_err(|e| format!("DXMproject could not find its own file: {e}"))
}

/// Opens the updater window. It expects the caller to close this program.
pub fn open_updater(release: &Release) -> Result<(), String> {
    let (program, source) = (own_path()?, release.source()?.clone());
    let order = Order { program, from: VERSION.into(), to: release.version.clone(), source };
    start_helper(&order.command_line())
}

/// The downloaded patch. Open, so that another start of the program doesn't tidy it away.
static WAITING: Mutex<Option<File>> = Mutex::new(None);

/// Downloads a new version next to the program, to be put in place when it closes.
pub fn stage_patch(release: &Release, progress: &Progress, ctx: &egui::Context) -> Result<PathBuf, String> {
    let source = release.source()?;
    let staged = beside(&own_path()?, STAGED);
    // An earlier patch makes room.
    *lock(&WAITING) = None;
    let mut drawn = Instant::now();
    let file = fetch(source, &staged, progress, || {
        // A piece arrives every few milliseconds, which is far more often than the bar needs.
        if drawn.elapsed() > Duration::from_millis(200) {
            drawn = Instant::now();
            ctx.request_repaint();
        }
        true
    })?;
    *lock(&WAITING) = Some(file);
    Ok(staged)
}

/// Lets the hidden helper put a downloaded patch in place while this program closes.
pub fn swap_after_exit(staged: &Path) {
    let Ok(program) = own_path() else { return };
    if staged.is_file() {
        *lock(&WAITING) = None;
        let _ = start_helper(&[QUIET.into(), program.into(), staged.into()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updater::test_folder;

    fn line(args: &[&str]) -> Vec<String> {
        args.iter().map(|a| a.to_string()).collect()
    }

    #[test]
    fn both_ends_of_the_window_command_line_agree() {
        let source = Source { url: "https://github.com/x".into(), size: 9_000_000, sha256: "ab".repeat(32) };
        let program = PathBuf::from(r"C:\A b\งาน\DXMproject.exe");
        let order = Order { program, from: "1.0.0".into(), to: "1.1.0".into(), source };
        let sent = order.command_line().into_iter().map(|a| a.into_string().unwrap());
        let mut all: Vec<String> = std::iter::once("exe".to_owned()).chain(sent).collect();
        // Word for word what 1.0.0 sends and expects.
        let sha256 = "ab".repeat(32);
        let program = r"C:\A b\งาน\DXMproject.exe";
        let want = ["exe", "--updater", program, "1.0.0", "1.1.0", "https://github.com/x", "9000000", &sha256];
        assert_eq!(all, want);
        assert_eq!(Order::read(&all).as_ref(), Some(&order));
        all.push("more".into());
        assert_eq!(Order::read(&all), Some(order));
    }

    #[test]
    fn odd_values_are_taken_and_odd_lines_are_not() {
        let full = ["exe", "--updater", "p.exe", "1.0.0", "1.1.0", "https://x", "abc", ""];
        let order = Order::read(&line(&full)).unwrap();
        assert_eq!((order.source.size, order.source.sha256.as_str()), (0, ""));
        let mut blank = full;
        blank[6] = "";
        assert_eq!(Order::read(&line(&blank)).unwrap().source.size, 0);

        let mut big = full;
        big[1] = "--Updater";
        let moved = ["exe", "p.exe", "--updater", "1.0.0", "1.1.0", "https://x", "1", "", ""];
        for bad in [&full[..7], &big, &moved, &["exe"], &[], &["exe", "--tray"], &["exe", "roblox-player:1+launchmode:play"]] {
            assert_eq!(Order::read(&line(bad)), None, "{bad:?}");
            assert!(!swap_if_told(&line(bad)), "{bad:?}");
        }
    }

    #[test]
    fn the_hidden_helper_puts_the_patch_in_place() {
        let dir = test_folder("quiet");
        let (program, staged) = (dir.join("My Launcher.exe"), dir.join("My Launcher.exe.staged"));
        let old = beside(&program, ".old");
        let (p, s) = (program.to_str().unwrap(), staged.to_str().unwrap());
        fs::write(&program, "OLD").unwrap();

        assert!(swap_if_told(&line(&["exe", "--quiet-apply", p, s])), "nothing staged");
        assert_eq!((fs::read_to_string(&program).unwrap().as_str(), old.exists()), ("OLD", false));

        fs::write(&staged, "MZ new").unwrap();
        assert!(!swap_if_told(&line(&["exe", "--quiet-apply", p])));
        assert!(!swap_if_told(&line(&["exe", "--quiet", p, s])));
        assert!(swap_if_told(&line(&["exe", "--quiet-apply", p, s])));
        assert_eq!(fs::read_to_string(&program).unwrap(), "MZ new");
        assert_eq!(fs::read_to_string(&old).unwrap(), "OLD");
        assert!(!staged.exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
