// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What a player is doing, told by the log it writes.
//!
//! A log is followed from its first line on and only the new lines are read each time. The line that
//! says "in a game" can be hours old, so what was learned stays true until a newer line changes it.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use super::processes::{RbxProc, Running};
use super::unix_ms;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Doing {
    /// Nothing certain is known.
    #[default]
    Unknown,
    /// Waits in the tray and was never opened.
    TrayOnly,
    /// Shows the Roblox app. No game was played yet.
    AppOnly,
    /// Shows the Roblox app again after a game.
    AppAfterPlay,
    Playing,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Report {
    pub doing: Doing,
    /// It waits for another player to take its place.
    pub handing_over: bool,
    /// The place joined last.
    pub place: Option<u64>,
}

pub fn roblox_logs_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Roblox").join("logs"))
}

// ---------------------------------------------------------------- what it says

#[derive(Clone, Copy)]
enum Sign {
    Game,
    App,
    Played,
    Tray,
    Opened,
    HandingOver,
}

#[rustfmt::skip]
const SIGNS: [(&str, Sign); 10] = [
    ("[FLog::SessionTransitionFSM] Entered play session.", Sign::Game),
    ("[FLog::SingleSurfaceApp] setStage: (stage:UGCGame)", Sign::Game),
    // Already while it loads.
    ("[FLog::SingleSurfaceApp] launchUGCGame:", Sign::Game),
    ("[FLog::SessionTransitionFSM] Teleported.", Sign::Game),
    ("[FLog::SessionTransitionFSM] Entered app session.", Sign::App),
    ("[FLog::SingleSurfaceApp] setStage: (stage:LuaApp)", Sign::App),
    ("returnToLuaApp: (stage:UGCGame)", Sign::Played),
    ("AppState/TrayMode", Sign::Tray),
    ("User open main window", Sign::Opened),
    ("waitForNewPlayerProcess", Sign::HandingOver),
];
const JOINING: &str = "! Joining game ";

/// What a log has told so far.
#[derive(Clone, Copy, Default)]
struct Story {
    /// In a game or in the Roblox app, whichever was said last.
    in_game: Option<bool>,
    played: bool,
    tray: bool,
    opened: bool,
    handing_over: bool,
    place: Option<u64>,
    /// The beginning was not read, so there may have been a game.
    cut: bool,
}

impl Story {
    fn add(&mut self, line: &str) {
        for (_, sign) in SIGNS.iter().filter(|(piece, _)| line.contains(piece)) {
            match sign {
                Sign::Game => (self.in_game, self.played) = (Some(true), true),
                Sign::App => self.in_game = Some(false),
                Sign::Played => self.played = true,
                Sign::Tray => self.tray = true,
                Sign::Opened => self.opened = true,
                Sign::HandingOver => self.handing_over = true,
            }
        }
        if let Some((_, game)) = line.rsplit_once(JOINING) {
            self.place = place_of(game);
        }
    }

    fn doing(&self) -> Doing {
        match self.in_game {
            Some(true) => Doing::Playing,
            Some(false) if self.played || self.cut => Doing::AppAfterPlay,
            Some(false) => Doing::AppOnly,
            None if self.tray && !self.opened => Doing::TrayOnly,
            None => Doing::Unknown,
        }
    }

    /// A log that may belong to another player can still say that somebody plays, but nothing that
    /// could get a player closed.
    fn report(&self, certain: bool) -> Report {
        let doing = self.doing();
        let doing = if certain || doing == Doing::Playing { doing } else { Doing::Unknown };
        Report { doing, handing_over: self.handing_over, place: self.place }
    }
}

/// The number in `'cf9da149-3ee6' place 1818 at 128.116.1.1`.
fn place_of(game: &str) -> Option<u64> {
    let (_, place) = game.split_once(" place ")?;
    let digits = place.trim_start().split(|c: char| !c.is_ascii_digit()).next()?;
    digits.parse().ok().filter(|id| *id > 0)
}

// ---------------------------------------------------------------- following it

#[derive(Default)]
struct Followed {
    read_to: u64,
    story: Story,
}

impl Followed {
    /// Reads what was added since the last time. A line still being written is left for the next.
    fn catch_up(&mut self, path: &Path) -> io::Result<()> {
        /// Reading this much takes a moment, and no more is read of a log that is already longer.
        const MOST: u64 = 32 << 20;
        let mut file = File::open(path)?;
        let size = file.metadata()?.len();
        if size < self.read_to {
            // Another log with the same name.
            *self = Self::default();
        }
        if self.read_to == 0 && size > MOST {
            self.read_to = size - MOST;
            self.story.cut = true;
        }
        if size == self.read_to {
            return Ok(());
        }
        file.seek(SeekFrom::Start(self.read_to))?;
        let (mut file, mut line) = (BufReader::with_capacity(64 * 1024, file), Vec::new());
        loop {
            line.clear();
            let read = file.read_until(b'\n', &mut line)?;
            if !line.ends_with(b"\n") {
                return Ok(());
            }
            self.story.add(&String::from_utf8_lossy(&line));
            self.read_to += read as u64;
        }
    }
}

/// Every log that belongs to a running player. Shared, so that whoever asks knows all of it.
static FOLLOWED: Mutex<BTreeMap<PathBuf, Followed>> = Mutex::new(BTreeMap::new());

/// What each of the players is doing, in their order.
pub fn read(running: &Running) -> Vec<Report> {
    let logs = logs_of(running);
    let mut followed = FOLLOWED.lock().unwrap_or_else(PoisonError::into_inner);
    followed.retain(|path, _| logs.iter().flatten().any(|log| log.path == *path));
    let report = |log: Option<Log>| {
        let Some(Log { path, certain }) = log else { return Report::default() };
        let known = followed.entry(path.clone()).or_default();
        // When it cannot be read right now, what was known stays.
        let _ = known.catch_up(&path);
        known.story.report(certain)
    };
    logs.into_iter().map(report).collect()
}

// ---------------------------------------------------------------- whose log it is

#[derive(Clone, PartialEq, Debug)]
struct Log {
    path: PathBuf,
    certain: bool,
}

/// A log in Roblox's folder. Times are in Unix milliseconds.
#[derive(Clone, Debug)]
struct Candidate {
    path: PathBuf,
    created: u64,
    written: u64,
}

/// A log can be this much older than its player: clocks and starting are not that exact.
const CREATED_BEFORE: u64 = 4000;
const WRITTEN_BEFORE: u64 = 2000;
/// A log made later than this is probably not the one the player writes to.
const CREATED_NEAR: u64 = 15_000;

fn logs_of(running: &Running) -> Vec<Option<Log>> {
    let named: HashMap<u32, PathBuf> =
        running.logs.iter().filter(|(_, log)| log.is_file()).map(|(pid, log)| (*pid, log.clone())).collect();
    // The folder can hold hundreds of files, so it is only searched when somebody needs it.
    let oldest = running.players.iter().filter(|p| !named.contains_key(&p.pid)).map(|p| p.started).min();
    let found = oldest.zip(roblox_logs_dir()).map(|(oldest, dir)| candidates(&dir, oldest));
    assign(&running.players, &named, found.unwrap_or_default())
}

fn is_player_log(name: &str) -> bool {
    name.contains("_Player_") && name.ends_with("_last.log") && !name.contains("CrashHandler")
}

/// The logs a player started at `oldest` or later could be writing to.
fn candidates(dir: &Path, oldest: u64) -> Vec<Candidate> {
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    let logs = entries.filter(|e| is_player_log(&e.file_name().to_string_lossy())).filter_map(|e| {
        let created = e.metadata().ok()?.created().ok().map(unix_ms);
        if created.is_some_and(|c| c + CREATED_BEFORE < oldest) {
            return None;
        }
        // The folder learns late that a file which is still open was written to, so ask the file.
        let path = e.path();
        let written = unix_ms(fs::metadata(&path).ok()?.modified().ok()?);
        Some(Candidate { path, created: created.unwrap_or(written), written })
    });
    logs.collect()
}

/// The log that was made closest to the start of a player. 0: its start is not known.
fn best(started: u64, logs: &[Candidate]) -> Option<&Candidate> {
    let fits = |l: &&Candidate| {
        started == 0 || l.created + CREATED_BEFORE >= started && l.written + WRITTEN_BEFORE >= started
    };
    let distance = |l: &Candidate| if started == 0 { 0 } else { l.created.abs_diff(started) };
    logs.iter().filter(fits).min_by_key(|l| (distance(l), Reverse(l.written)))
}

/// Gives every player its log. What a crash handler names is certain. The rest is found by time, and
/// that is only certain when the times are close and no other player has an equal claim.
fn assign(players: &[RbxProc], named: &HashMap<u32, PathBuf>, mut logs: Vec<Candidate>) -> Vec<Option<Log>> {
    logs.retain(|l| !named.values().any(|n| n.file_name() == l.path.file_name()));
    let guess = |p: &RbxProc| if named.contains_key(&p.pid) { None } else { best(p.started, &logs) };
    let guesses: Vec<Option<&Candidate>> = players.iter().map(guess).collect();
    let claims = |log: &Candidate| guesses.iter().flatten().filter(|g| g.path == log.path).count();
    let found = players.iter().zip(&guesses).map(|(player, guess)| match (named.get(&player.pid), guess) {
        (Some(path), _) => Some(Log { path: path.clone(), certain: true }),
        (None, Some(log)) => {
            let near = player.started != 0 && log.created.abs_diff(player.started) <= CREATED_NEAR;
            Some(Log { path: log.path.clone(), certain: near && claims(log) == 1 })
        }
        (None, None) => None,
    });
    found.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roblox_process::processes::How;
    use crate::roblox_process::test_folder;
    use std::io::Write;

    const P: &str = "[FLog::SessionTransitionFSM] Entered play session.";
    const S: &str = "[FLog::SingleSurfaceApp] setStage: (stage:UGCGame)";
    const L: &str = "[FLog::SingleSurfaceApp] launchUGCGame: (stage:Native).";
    const T: &str = "[FLog::SessionTransitionFSM] Teleported.";
    const A: &str = "[FLog::SessionTransitionFSM] Entered app session.";
    const H: &str = "[FLog::SingleSurfaceApp] setStage: (stage:LuaApp)";
    const BACK: &str = "[FLog::SingleSurfaceApp] returnToLuaApp: (stage:UGCGame).";
    const TRAY: &str = "AppState/TrayMode";
    const OPENED: &str = "User open main window";
    const WAITS: &str = "Info [FLog::WndProcessCheck] waitForNewPlayerProcess";

    fn told(lines: &[&str], cut: bool) -> Story {
        let mut story = Story { cut, ..Default::default() };
        lines.iter().for_each(|l| story.add(l));
        story
    }

    #[test]
    fn the_last_word_decides_what_a_player_is_doing() {
        use Doing::*;
        let tray = "Info [FLog::Systray] Systray initialized in sync mode";
        let cases: &[(&[&str], Doing, bool)] = &[
            (&[], Unknown, false),
            (&["hello"], Unknown, false),
            (&[TRAY], TrayOnly, false),
            (&[TRAY, tray, WAITS], TrayOnly, true),
            (&[TRAY, OPENED], Unknown, false),
            (&[TRAY, OPENED, H], AppOnly, false),
            (&[TRAY, P], Playing, false),
            (&["waitForNewPlayerProcess"], Unknown, true),
            (&[L], Playing, false),
            (&[S], Playing, false),
            (&[T], Playing, false),
            (&[P], Playing, false),
            (&[L, P, S, T, P], Playing, false),
            (&[L, P, S, T, P, BACK, H, A], AppAfterPlay, false),
            (&[L, P, S, T, P, BACK, H, A, P], Playing, false),
            (&[H, A], AppOnly, false),
            (&[H, A, "[FLog::SingleSurfaceApp] launchUGCGame: (stage:LuaApp)."], Playing, false),
            (&[P, A], AppAfterPlay, false),
            (&[A, WAITS], AppOnly, true),
            (&[BACK], Unknown, false),
            (&[BACK, H], AppAfterPlay, false),
            (&["[FLog::SessionTransitionFSM] entered play session."], Unknown, false),
            (&["[FLog::SessionTransitionFSM] Entered play session"], Unknown, false),
            (&["[FLog::SingleSurfaceApp] setStage: (stage:Native)"], Unknown, false),
            (&["2026-06-16T12:28:19Z,28.4,a9,6 [FLog::SessionTransitionFSM] Entered play session. x"], Playing, false),
        ];
        for (lines, doing, handing_over) in cases {
            let report = told(lines, false).report(true);
            assert_eq!((report.doing, report.handing_over), (*doing, *handing_over), "{lines:?}");
        }
    }

    #[test]
    fn a_log_without_its_beginning_may_have_had_a_game() {
        for (line, doing) in [(A, Doing::AppAfterPlay), ("hello", Doing::Unknown), (TRAY, Doing::TrayOnly), (P, Doing::Playing)] {
            assert_eq!(told(&[line], true).doing(), doing, "{line}");
        }
    }

    #[test]
    fn a_doubtful_log_only_says_that_somebody_plays() {
        assert_eq!(told(&[P], false).report(false).doing, Doing::Playing);
        for lines in [&[P, A][..], &[A], &[TRAY]] {
            assert_eq!(told(lines, false).report(false).doing, Doing::Unknown, "{lines:?}");
        }
    }

    #[test]
    fn the_place_joined_last_counts() {
        let first = "2026-06-16T12:28:19Z,28.4,a9,6 [FLog::Output] ! Joining game 'cf9da149-3ee6' place 1818 at 128.116.1.1";
        let second = "2026-06-16T12:35:00Z,42.1,b1,6 [FLog::Output] ! Joining game '11111111-2222' place 2753915549 at 128.116.2.2";
        let cases: &[(&[&str], Option<u64>)] = &[
            (&[first, second], Some(2753915549)),
            (&[first, "random text"], Some(1818)),
            (&["random text"], None),
            (&[], None),
            (&["! Joining game 'a' place 0 at 1.2.3.4"], None),
            (&["! Joining game 'a' place 1818"], Some(1818)),
            (&["! Joining game 'a' place   77x"], Some(77)),
            (&["! Joining game 'a' at 1.2.3.4", " place 5"], None),
            (&["! Joining game 'a' place 12 at x", "! Joining game 'b' at y"], None),
            (&["! Joining game 'a' place 99999999999999999999999"], None),
        ];
        for (lines, place) in cases {
            assert_eq!(told(lines, false).place, *place, "{lines:?}");
        }
    }

    #[test]
    fn a_long_game_is_remembered_while_new_lines_come() {
        let dir = test_folder("follow");
        let path = dir.join("0.747.0_Player_E6E63_last.log");
        // Opened the way the client does it, for the whole time.
        let mut log = File::create(&path).unwrap();
        let mut followed = Followed::default();
        let mut look = |log: &mut File, text: &[u8]| {
            log.write_all(text).unwrap();
            followed.catch_up(&path).unwrap();
            (followed.story.doing(), followed.story.place)
        };
        let joined = format!("{L}\r\n! Joining game 'a' place 1818 at x\r\n{P}\r\n");
        assert_eq!(look(&mut log, joined.as_bytes()), (Doing::Playing, Some(1818)));
        let chatter = "2026-06-16T12:28:19Z [FLog::Output] nothing to see here\r\n".repeat(20_000);
        assert!(chatter.len() > 1 << 20);
        assert_eq!(look(&mut log, chatter.as_bytes()), (Doing::Playing, Some(1818)));
        // Not text, and then half a line.
        assert_eq!(look(&mut log, b"\xFF\xFE\n[FLog::SessionTransitionFSM] Entered app"), (Doing::Playing, Some(1818)));
        assert_eq!(look(&mut log, b""), (Doing::Playing, Some(1818)));
        assert_eq!(look(&mut log, b" session.\r\n").0, Doing::AppAfterPlay);

        // A new log under the old name starts from nothing.
        fs::write(&path, format!("{H}\n")).unwrap();
        followed.catch_up(&path).unwrap();
        assert_eq!((followed.story.doing(), followed.story.place), (Doing::AppOnly, None));
        drop(log);
        fs::remove_file(&path).unwrap();
        assert!(followed.catch_up(&path).is_err());
        assert_eq!(followed.story.doing(), Doing::AppOnly, "what was known stays");
        fs::remove_dir_all(&dir).unwrap();
    }

    const START: i64 = 1_767_225_600_000;

    /// Times relative to the start of the player.
    fn log(name: &str, created: i64, written: i64) -> Candidate {
        Candidate { path: name.into(), created: (START + created) as u64, written: (START + written) as u64 }
    }

    fn player(pid: u32, started: i64) -> RbxProc {
        RbxProc { pid, started: started as u64, how: How::Otherwise }
    }

    #[test]
    fn the_log_made_closest_to_the_start_is_chosen() {
        let cases = [
            (vec![log("A", 300, 9000), log("B", 5000, 20_000)], Some("A")),
            (vec![log("A", -3000, 100), log("B", 3500, 3500)], Some("A")),
            (vec![log("A", -4001, 60_000)], None),
            (vec![log("A", -4000, 10)], Some("A")),
            (vec![log("A", -1000, -2001)], None),
            (vec![log("A", -500, 10), log("B", 500, 900)], Some("B")),
            (vec![], None),
        ];
        for (logs, chosen) in cases {
            assert_eq!(best(START as u64, &logs).map(|l| l.path.to_str().unwrap()), chosen, "{logs:?}");
        }
        let unknown = [log("B", 0, 300_000), log("A", 200_000, 1000)];
        assert_eq!(best(0, &unknown).unwrap().path, Path::new("B"), "written last");
    }

    #[test]
    fn a_crash_handler_knows_better_than_the_clock() {
        let logs = || vec![log("near", 10, 900), log("named", 9000, 9000)];
        let (nobody, named) = (HashMap::new(), HashMap::from([(1, PathBuf::from("named"))]));
        let found = |players: &[RbxProc], named| assign(players, named, logs());
        let certain = |path: &str| Some(Log { path: path.into(), certain: true });
        assert_eq!(found(&[player(1, START)], &named), [certain("named")]);
        assert_eq!(found(&[player(1, START)], &nobody), [certain("near")]);
        // The log of one player is not a guess for another.
        assert_eq!(found(&[player(1, START), player(2, START + 9000)], &named), [certain("named"), None]);
    }

    #[test]
    fn a_guess_is_only_certain_when_nothing_speaks_against_it() {
        let one = |started, logs| assign(&[player(1, started)], &HashMap::new(), logs).remove(0).map(|l| l.certain);
        assert_eq!(one(START, vec![log("A", 15_000, 20_000)]), Some(true));
        assert_eq!(one(START, vec![log("A", 15_001, 20_000)]), Some(false), "made long after the start");
        assert_eq!(one(0, vec![log("A", 0, 0)]), Some(false), "start not known");
        assert_eq!(one(START, vec![]), None);
        let two = assign(&[player(1, START), player(2, START + 900)], &HashMap::new(), vec![log("A", 100, 900)]);
        assert!(two.iter().all(|l| l.as_ref().is_some_and(|l| !l.certain)), "two claim it");
    }

    #[test]
    fn only_logs_of_players_are_looked_at() {
        let dir = test_folder("logs");
        let good = "0.747.0_Player_E6E63_last.log";
        let others = [
            "0.747.0_Studio_E6E63_last.log",
            "0.747.0_Player_E6E63_CrashHandler_last.log",
            "0.747.0_Player_E6E63.log",
            "0.747.0_player_E6E63_last.log.txt",
        ];
        for name in others.iter().chain([&good]) {
            fs::write(dir.join(name), b"x").unwrap();
        }
        let now = crate::roblox_process::now_unix_ms();
        let found = |oldest| candidates(&dir, oldest).into_iter().map(|c| c.path).collect::<Vec<_>>();
        assert_eq!(found(0), [dir.join(good)]);
        assert_eq!(found(now), [dir.join(good)]);
        assert!(found(now + 60_000).is_empty(), "too old for that player");
        assert!(candidates(&dir.join("missing"), 0).is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }
}
