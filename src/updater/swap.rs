// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Puts a new program file in the place of the old one.
//!
//! Whatever happens in between, be it an error, the end of this process or a power cut, there has
//! to be a working program under the usual name. So the old one is never moved out of the way. It
//! gets a second name, `<program>.old`, and then the new file takes over the usual name in a single
//! step. That second name is also what lets Windows do this while the program is still running.

use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{env, fs, thread};

use super::launch::helper_path;

/// The endings of the files an update makes next to the program. Version 1.0.0 uses them too.
pub(super) const NEW: &str = ".new";
pub(super) const STAGED: &str = ".staged";
const OLD: &str = ".old";

/// `C:\A\DXMproject.exe` with `.old` is `C:\A\DXMproject.exe.old`.
pub(super) fn beside(program: &Path, ending: &str) -> PathBuf {
    let mut name = program.as_os_str().to_owned();
    name.push(ending);
    name.into()
}

struct Files<'a> {
    program: &'a Path,
    old: PathBuf,
    new: &'a Path,
}

type Step = fn(&Files<'_>) -> io::Result<()>;

/// The order matters: what a step removes is no longer needed thanks to the one before it.
const STEPS: [Step; 4] = [
    |f| put_back(f.program),
    |f| remove(&f.old),
    keep_old,
    // In one go: nobody ever sees the name missing.
    |f| fs::rename(f.new, f.program),
];

/// Installs `new` as `program` and keeps the version before as `<program>.old`. On failure the
/// program is what it was, and `new` is gone.
pub(super) fn swap(program: &Path, new: &Path) -> io::Result<()> {
    run(&STEPS, program, new, Duration::from_millis(140))
}

/// The closing program or a virus scanner can hold a file for a moment, so a step that fails is
/// tried again. All of them together get 45 tries, a bit over six seconds.
fn run(steps: &[Step], program: &Path, new: &Path, pause: Duration) -> io::Result<()> {
    let files = Files { program, old: beside(program, OLD), new };
    let mut tries = 45;
    for step in steps {
        while let Err(e) = step(&files) {
            tries -= 1;
            if tries == 0 {
                let _ = remove(new);
                return Err(e);
            }
            thread::sleep(pause);
        }
    }
    Ok(())
}

/// Version 1.0.0 renames the program away before it moves the new one in. If it was stopped between
/// the two, `.old` is the only working copy, and it belongs back under its usual name.
pub(super) fn put_back(program: &Path) -> io::Result<()> {
    if program.try_exists()? || !beside(program, OLD).try_exists()? { Ok(()) } else { go_back(program) }
}

/// Makes the version before the update the program again.
pub(super) fn go_back(program: &Path) -> io::Result<()> {
    fs::rename(beside(program, OLD), program)
}

/// Gives the program its second name. A USB stick may not know second names; then it is a copy.
fn keep_old(f: &Files<'_>) -> io::Result<()> {
    if !f.program.try_exists()? {
        return Ok(());
    }
    fs::hard_link(f.program, &f.old).or_else(|_| fs::copy(f.program, &f.old).map(|_| ()))
}

pub(super) fn remove(file: &Path) -> io::Result<()> {
    fs::remove_file(file).or_else(|e| if e.kind() == ErrorKind::NotFound { Ok(()) } else { Err(e) })
}

/// Deletes what an update left behind. Runs at every start, so it has to be quick and silent.
///
/// A file that is being downloaded, or waits for a running DXMproject to close, is held open by that
/// process (see `fetch`) and therefore stays.
pub fn cleanup_old_binary() {
    let Ok(me) = env::current_exe() else { return };
    let mut left = leftovers(&me);
    // Somebody may have started the copy itself.
    let helper = helper_path();
    if !matches!((me.canonicalize(), helper.canonicalize()), (Ok(a), Ok(b)) if a == b) {
        left.push(helper);
    }
    left.retain(|file| remove(file).is_err());
    if !left.is_empty() {
        // The copy that started this version is still closing.
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(600));
            left.iter().for_each(|file| drop(remove(file)));
        });
    }
}

/// What can be deleted next to the program, which is nothing as long as the program itself is missing.
fn leftovers(program: &Path) -> Vec<PathBuf> {
    match put_back(program) {
        Ok(()) if program.exists() => [OLD, NEW, STAGED].map(|ending| beside(program, ending)).into(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::fs::OpenOptions;
    use std::os::windows::fs::OpenOptionsExt;
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;
    use crate::updater::test_folder;

    const NOW: Duration = Duration::ZERO;

    /// What the folder can look like when an update begins: the program and its `.old`.
    const BEFORE: [(Option<&str>, Option<&str>); 4] = [
        (Some("V1"), None),
        (Some("V1"), Some("V0")),
        // Version 1.0.0 was stopped in the middle of its swap.
        (None, Some("V1")),
        // The user moved the program away.
        (None, None),
    ];

    struct Folder {
        dir: PathBuf,
        program: PathBuf,
    }

    impl Folder {
        fn new(name: &str, (program, old): (Option<&str>, Option<&str>)) -> Self {
            let dir = test_folder(name);
            let f = Self { program: dir.join("My Launcher ก.exe"), dir };
            for (ending, text) in [("", program), (OLD, old), (NEW, Some("V2"))] {
                if let Some(text) = text {
                    fs::write(beside(&f.program, ending), text).unwrap();
                }
            }
            f
        }

        fn read(&self, ending: &str) -> Option<String> {
            fs::read_to_string(beside(&self.program, ending)).ok()
        }

        fn run(&self, steps: &[Step]) -> io::Result<()> {
            run(steps, &self.program, &beside(&self.program, NEW), NOW)
        }

        /// What `cleanup_old_binary` does, without the copy in the real temp folder.
        fn next_start(&self) {
            leftovers(&self.program).iter().for_each(|file| remove(file).unwrap());
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn a_swap_keeps_the_version_before() {
        for (i, before) in BEFORE.into_iter().enumerate() {
            let f = Folder::new(&format!("swap{i}"), before);
            f.run(&STEPS).unwrap();
            assert_eq!(f.read("").as_deref(), Some("V2"));
            assert_eq!(f.read(OLD).as_deref(), before.0.or(before.1));
            assert_eq!(f.read(NEW), None);
            f.next_start();
            assert_eq!((f.read("").as_deref(), f.read(OLD)), (Some("V2"), None));
        }
    }

    #[test]
    fn a_failure_at_any_step_leaves_a_working_program() {
        for (i, before) in BEFORE.into_iter().enumerate() {
            for broken in 0..STEPS.len() {
                let f = Folder::new(&format!("fail{i}{broken}"), before);
                let mut steps = STEPS;
                steps[broken] = |_| Err(ErrorKind::PermissionDenied.into());
                f.run(&steps).unwrap_err();
                let was = before.0.or(before.1);
                let case = format!("{before:?}, step {broken}");
                // Only the step that puts it back can leave it where it was.
                let now = if broken == 0 { f.read("").or_else(|| f.read(OLD)) } else { f.read("") };
                assert_eq!(now.as_deref(), was, "{case}");
                assert_eq!(f.read(NEW), None, "{case}");

                // "Try again", failing once more in the same place, then the next start.
                fs::write(beside(&f.program, NEW), "V2").unwrap();
                f.run(&steps).unwrap_err();
                f.next_start();
                assert_eq!(f.read("").as_deref(), was, "{case}");

                fs::write(beside(&f.program, NEW), "V2").unwrap();
                f.run(&STEPS).unwrap();
                assert_eq!((f.read("").as_deref(), f.read(OLD).as_deref()), (Some("V2"), was), "{case}");
            }
        }
    }

    #[test]
    fn being_stopped_after_any_step_leaves_a_working_program() {
        for (i, before) in BEFORE.into_iter().enumerate() {
            for done in 0..=STEPS.len() {
                let case = format!("{before:?}, {done} steps");
                let want = if done == STEPS.len() { Some("V2") } else { before.0.or(before.1) };
                let stopped = |name: &str| {
                    let f = Folder::new(&format!("{name}{i}{done}"), before);
                    f.run(&STEPS[..done]).unwrap();
                    if done > 0 {
                        assert_eq!(f.read("").as_deref(), want, "{case}");
                    }
                    f
                };
                let f = stopped("start");
                f.next_start();
                assert_eq!(f.read("").as_deref(), want, "{case}");
                assert!(want.is_none() || (f.read(OLD), f.read(NEW)) == (None, None), "{case}");

                let f = stopped("again");
                fs::write(beside(&f.program, NEW), "V3").unwrap();
                f.run(&STEPS).unwrap();
                assert_eq!((f.read("").as_deref(), f.read(OLD).as_deref()), (Some("V3"), want), "{case}");
            }
        }
    }

    #[test]
    fn a_file_held_by_another_program_is_waited_for() {
        static CALLS: AtomicU32 = AtomicU32::new(0);
        let f = Folder::new("busy", BEFORE[0]);
        let mut steps = STEPS;
        steps[2] = |f| match CALLS.fetch_add(1, Ordering::Relaxed) {
            ..20 => Err(ErrorKind::PermissionDenied.into()),
            _ => keep_old(f),
        };
        f.run(&steps).unwrap();
        assert_eq!((f.read("").as_deref(), f.read(OLD).as_deref()), (Some("V2"), Some("V1")));
    }

    #[test]
    fn real_locks_change_nothing_either() {
        for held in ["", NEW] {
            let f = Folder::new(&format!("lock{}", held.len()), BEFORE[0]);
            let lock = OpenOptions::new().read(true).share_mode(0).open(beside(&f.program, held)).unwrap();
            f.run(&STEPS).unwrap_err();
            drop(lock);
            assert_eq!(f.read("").as_deref(), Some("V1"), "{held}");
        }
    }

    #[test]
    fn the_version_before_can_come_back() {
        let f = Folder::new("back", BEFORE[0]);
        f.run(&STEPS).unwrap();
        go_back(&f.program).unwrap();
        assert_eq!((f.read("").as_deref(), f.read(OLD)), (Some("V1"), None));
        assert!(go_back(&f.program).is_err());
        assert_eq!(f.read("").as_deref(), Some("V1"));
    }

    #[test]
    fn a_waiting_patch_survives_a_second_start() {
        let f = Folder::new("held", BEFORE[0]);
        let staged = beside(&f.program, STAGED);
        fs::write(&staged, "V2").unwrap();
        let held = OpenOptions::new().write(true).share_mode(1).open(&staged).unwrap();
        leftovers(&f.program).iter().for_each(|file| drop(remove(file)));
        assert_eq!(f.read(STAGED).as_deref(), Some("V2"));
        drop(held);
        f.next_start();
        assert!(!staged.exists());
    }
}
