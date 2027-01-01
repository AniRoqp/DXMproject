// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The folder, and the few things done to files in it: read, replace, wipe, add a line.

use std::env;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{self, Path, PathBuf};
use std::process;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::Duration;

use crate::app::DEMO;

const MAX_LOG: u64 = 256 * 1024;

/// Everything the program keeps goes in here. Made when it is first asked for.
pub fn data_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        // No test of any module may reach the folder of the person running it.
        let dir = if cfg!(test) {
            env::temp_dir().join(format!("DXMproject-test-{}", process::id()))
        } else {
            folder(env::var_os("LOCALAPPDATA"), DEMO)
        };
        let _ = fs::create_dir_all(&dir);
        dir
    })
    .clone()
}

/// The demo has a folder of its own, so that trying things out never touches a real session.
fn folder(local: Option<OsString>, demo: bool) -> PathBuf {
    let dir = PathBuf::from(local.unwrap_or_default()).join(if demo { "DXMproject-demo" } else { "DXMproject" });
    path::absolute(&dir).unwrap_or(dir)
}

/// Threads take turns with files. The log does without, see there.
fn turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Our other processes and virus scanners hold on to a file for a moment. Waits for them, not for long.
fn patient<T>(job: impl Fn() -> io::Result<T>) -> io::Result<T> {
    for _ in 0..5 {
        match job() {
            Err(e) if e.kind() != ErrorKind::NotFound => thread::sleep(Duration::from_millis(10)),
            done => return done,
        }
    }
    job()
}

pub(super) fn read(path: &Path) -> Option<Vec<u8>> {
    let _turn = turn();
    patient(|| fs::read(path)).ok()
}

pub(super) fn read_text(path: &Path) -> Option<String> {
    String::from_utf8(read(path)?).ok()
}

/// Puts `content` in the place of the file. Whoever reads meanwhile gets all of the old or all of
/// the new, and if anything goes wrong the old file is still there.
///
/// `durable` also outlasts a power cut in the next seconds. That takes the disk a few milliseconds.
pub(super) fn replace(path: &Path, content: &[u8], durable: bool) -> io::Result<()> {
    let _turn = turn();
    // One name per process is enough, as threads take turns.
    let new = path.with_added_extension(format!("{}.tmp", process::id()));
    let write = || {
        let mut file = File::create(&new)?;
        file.write_all(content)?;
        if durable { file.sync_all() } else { Ok(()) }
    };
    let done = write().and_then(|()| patient(|| fs::rename(&new, path)));
    for file in left_overs(path) {
        let _ = fs::remove_file(file);
    }
    done
}

/// What `replace` didn't get to rename: because that failed, or because of a crash some time ago.
fn left_overs(path: &Path) -> Vec<PathBuf> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else { return Vec::new() };
    let start = format!("{}.", name.display());
    let ours = |name: &str| name.starts_with(&start) && name.ends_with(".tmp");
    let names = fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.file_name());
    names.filter(|name| name.to_str().is_some_and(ours)).map(|name| dir.join(name)).collect()
}

/// Deletes the file for good, and whatever else there is of it.
pub(super) fn wipe(path: &Path) {
    let _turn = turn();
    for file in left_overs(path).into_iter().chain([path.to_owned()]) {
        let _ = blank(&file);
        let _ = patient(|| fs::remove_file(&file));
    }
}

/// Zeros first: should another program keep the file from being deleted, there is nothing left in it.
fn blank(path: &Path) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).open(path)?;
    let length = file.metadata()?.len().min(64 * 1024);
    file.write_all(&vec![0; length as usize])?;
    file.sync_all()
}

/// Adds a line to `log.txt`. Callers say who they are, as in `[startup]`. Never log a session.
pub fn log(msg: &str) {
    static RENAMING: Mutex<()> = Mutex::new(());
    add_line(&data_dir().join("log.txt"), msg, &RENAMING);
}

/// Runs while the program is going down, maybe with another thread stuck in the middle of something:
/// it waits for nobody and doesn't mind if it fails.
fn add_line(path: &Path, text: &str, renaming: &Mutex<()>) {
    if let Ok(_mine) = renaming.try_lock()
        && fs::metadata(path).is_ok_and(|m| m.len() > MAX_LOG)
    {
        let _ = fs::rename(path, path.with_extension("old.txt"));
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        // In one go, so that lines of two threads don't get mixed up.
        let _ = file.write_all(format!("{text}\n").as_bytes());
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::os::windows::fs::OpenOptionsExt;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

    use super::*;

    /// A folder for one test, gone when the test is over.
    pub struct Scratch(PathBuf);

    impl Scratch {
        pub fn new() -> Self {
            static COUNT: AtomicU32 = AtomicU32::new(0);
            let name = format!("DXMproject-scratch-{}-{}", process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
            let dir = env::temp_dir().join(name);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        pub fn file(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }

        pub fn names(&self) -> Vec<String> {
            let mut names: Vec<_> =
                fs::read_dir(&self.0).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
            names.sort();
            names
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Opens the file the way a rude program does, allowing others only what `share` says.
    fn hold(path: &Path, share: u32) -> File {
        OpenOptions::new().read(true).share_mode(share).open(path).unwrap()
    }

    #[test]
    fn the_folder_depends_on_the_user_and_the_demo() {
        let local = || Some(OsString::from(r"C:\Users\x\AppData\Local"));
        assert_eq!(folder(local(), false), Path::new(r"C:\Users\x\AppData\Local\DXMproject"));
        assert_eq!(folder(local(), true), Path::new(r"C:\Users\x\AppData\Local\DXMproject-demo"));
        assert_eq!(folder(None, false), env::current_dir().unwrap().join("DXMproject"));
        assert!(data_dir().starts_with(env::temp_dir()), "tests stay away from the real one");
    }

    #[test]
    fn a_file_is_replaced_whole_and_nothing_else_stays() {
        let dir = Scratch::new();
        let file = dir.file("a.dat");
        assert_eq!(read(&file), None);
        for (content, durable) in [("first, and longer", true), ("second", false), ("", true)] {
            replace(&file, content.as_bytes(), durable).unwrap();
            assert_eq!(read_text(&file).as_deref(), Some(content));
        }
        replace(&file, &[0xff, 0xfe], false).unwrap();
        assert_eq!((read(&file), read_text(&file)), (Some(vec![0xff, 0xfe]), None));
        assert_eq!(dir.names(), ["a.dat"]);
    }

    #[test]
    fn a_failed_write_keeps_the_old_file() {
        let dir = Scratch::new();
        let file = dir.file("a.dat");
        replace(&file, b"old", true).unwrap();
        let held = hold(&file, 1);
        assert!(replace(&file, b"new", true).is_err());
        drop(held);
        assert_eq!(read(&file).unwrap(), b"old");
        assert_eq!(dir.names(), ["a.dat"]);
        assert!(replace(&dir.file("no such folder").join("a.dat"), b"new", true).is_err());
    }

    #[test]
    fn readers_never_meet_a_half_written_file() {
        let dir = Scratch::new();
        let file = dir.file("a.dat");
        let contents: Vec<_> = (1..=4).map(|n| vec![b'0' + n; usize::from(n) * 20_000]).collect();
        replace(&file, &contents[0], false).unwrap();
        let busy = AtomicBool::new(true);
        thread::scope(|s| {
            let reader = s.spawn(|| {
                while busy.load(Ordering::Relaxed) {
                    assert!(contents.contains(&read(&file).expect("always there")));
                }
            });
            let write = |content| for _ in 0..25 { replace(&file, content, false).unwrap() };
            let writers: Vec<_> = contents.iter().map(|content| s.spawn(move || write(content))).collect();
            let results: Vec<_> = writers.into_iter().map(|w| w.join()).collect();
            busy.store(false, Ordering::Relaxed);
            assert!(results.into_iter().all(|r| r.is_ok()) && reader.join().is_ok());
        });
        assert_eq!(dir.names(), ["a.dat"]);
    }

    #[test]
    fn nothing_is_left_over_from_a_crash() {
        let dir = Scratch::new();
        let file = dir.file("a.dat");
        for name in ["a.dat.12.tmp", "a.dat.bak", "b.dat.12.tmp", "ba.dat.12.tmp"] {
            fs::write(dir.file(name), name).unwrap();
        }
        replace(&file, b"new", false).unwrap();
        assert_eq!(dir.names(), ["a.dat", "a.dat.bak", "b.dat.12.tmp", "ba.dat.12.tmp"]);

        fs::write(dir.file("a.dat.345.tmp"), "old").unwrap();
        for _ in 0..2 {
            wipe(&file);
            assert_eq!(dir.names(), ["a.dat.bak", "b.dat.12.tmp", "ba.dat.12.tmp"]);
        }
    }

    #[test]
    fn a_file_that_cannot_be_deleted_is_blank() {
        let dir = Scratch::new();
        for (name, length) in [("small.dat", 300), ("large.dat", 70_000)] {
            let file = dir.file(name);
            fs::write(&file, vec![7; length]).unwrap();
            let held = hold(&file, 3);
            wipe(&file);
            drop(held);
            let left = fs::read(&file).unwrap();
            assert_eq!(left.len(), length);
            assert!(left.iter().take(64 * 1024).all(|b| *b == 0) && left.iter().skip(64 * 1024).all(|b| *b == 7));
        }
    }

    #[test]
    fn the_log_starts_over_when_it_is_full() {
        let dir = Scratch::new();
        let (log, old) = (dir.file("log.txt"), dir.file("log.old.txt"));
        let add_line = |path: &Path, text: &str| super::add_line(path, text, &Mutex::new(()));
        add_line(&log, "[startup] one");
        add_line(&log, "two");
        assert_eq!(fs::read_to_string(&log).unwrap(), "[startup] one\ntwo\n");

        let full = "x".repeat(MAX_LOG as usize);
        fs::write(&log, &full).unwrap();
        add_line(&log, "still fits");
        assert!(!old.exists());
        for round in ["first", "second"] {
            fs::write(&log, format!("{full}{round}")).unwrap();
            add_line(&log, "new");
            assert_eq!(fs::read_to_string(&log).unwrap(), "new\n");
            assert!(fs::read_to_string(&old).unwrap().ends_with(round));
        }
        add_line(&dir.file("no such folder").join("log.txt"), "nobody minds");
        assert_eq!(dir.names(), ["log.old.txt", "log.txt"]);
    }

    #[test]
    fn lines_of_many_threads_stay_whole() {
        let dir = Scratch::new();
        let log = dir.file("log.txt");
        thread::scope(|s| {
            for name in ["aaaaaaaa", "bbbbbbbb", "cccccccc"] {
                let log = &log;
                s.spawn(move || for _ in 0..50 { add_line(log, name, &Mutex::new(())) });
            }
        });
        let text = fs::read_to_string(&log).unwrap();
        assert_eq!(text.lines().count(), 150);
        assert!(text.lines().all(|l| l.len() == 8 && l.bytes().all(|b| b == l.as_bytes()[0])));
    }
}
