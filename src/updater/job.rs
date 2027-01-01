// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What the updater window does, without the window: download, swap, open the new version.

use std::fs::File;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::fetch::{fetch, Progress};
use super::launch::{start, Order};
use super::lock;
use super::swap::{beside, go_back, put_back, remove, swap, NEW};

#[derive(Clone, PartialEq, Debug)]
pub(super) enum Stage {
    Downloading,
    Installing,
    Starting,
    /// The new version runs, so the window can go.
    Started,
    Failed(String),
}

pub(super) struct Job {
    pub order: Order,
    pub progress: Progress,
    stage: Mutex<Stage>,
    /// The window is gone: stop where that is safe, and don't open anything.
    closed: AtomicBool,
    /// The new version is in place, and only opening it is left.
    installed: AtomicBool,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Job {
    pub fn new(order: Order) -> Arc<Self> {
        Arc::new(Self {
            progress: Progress::of(order.source.size),
            order,
            stage: Mutex::new(Stage::Downloading),
            closed: false.into(),
            installed: false.into(),
            worker: Mutex::new(None),
        })
    }

    pub fn stage(&self) -> MutexGuard<'_, Stage> {
        lock(&self.stage)
    }

    /// Starts the work, once. The window may be made several times until a graphics mode works.
    pub fn begin(self: &Arc<Self>) {
        let mut worker = lock(&self.worker);
        if worker.is_none() {
            *worker = Some(self.work());
        }
    }

    pub fn try_again(self: &Arc<Self>) {
        *self.stage() = Stage::Downloading;
        *lock(&self.worker) = Some(self.work());
    }

    fn work(self: &Arc<Self>) -> JoinHandle<()> {
        let job = self.clone();
        thread::spawn(move || {
            let go_on = || !job.closed.load(Ordering::SeqCst);
            job.run(|to| fetch(&job.order.source, to, &job.progress, go_on), |program| start(program, &[]));
        })
    }

    fn run(&self, download: impl FnOnce(&Path) -> Result<File, String>, open: impl FnOnce(&Path) -> std::io::Result<()>) {
        if let Err(e) = self.update(download, open) {
            *self.stage() = Stage::Failed(e);
        }
    }

    fn update(
        &self,
        download: impl FnOnce(&Path) -> Result<File, String>,
        open: impl FnOnce(&Path) -> std::io::Result<()>,
    ) -> Result<(), String> {
        let program = &self.order.program;
        // A new version that is there but doesn't start must not be installed a second time: that
        // would replace `.old`, which is the last version that worked.
        if !self.installed.load(Ordering::SeqCst) {
            let new = beside(program, NEW);
            let file = download(&new)?;
            let go_on = self.enter(Stage::Installing);
            // Until here nobody else could touch the file.
            drop(file);
            if !go_on {
                let _ = remove(&new);
                return Ok(());
            }
            swap(program, &new)
                .map_err(|e| format!("The new version could not be put in place, so the old one is still there. Windows says: {e}"))?;
            self.installed.store(true, Ordering::SeqCst);
        }
        if self.enter(Stage::Starting) {
            // Long enough to be read.
            thread::sleep(Duration::from_millis(400));
        }
        if !self.closed.load(Ordering::SeqCst) {
            open(program).map_err(|e| format!("The update is installed, but it could not be opened. Windows says: {e}"))?;
            self.enter(Stage::Started);
        }
        Ok(())
    }

    /// Goes on to the next stage, unless the window was closed.
    fn enter(&self, next: Stage) -> bool {
        let mut stage = self.stage();
        let go_on = !self.closed.load(Ordering::SeqCst);
        if go_on {
            *stage = next;
        }
        go_on
    }

    /// Opens the version before the update, which has to be put back first if the new one is in place.
    /// False when that failed.
    pub fn open_old(&self) -> bool {
        let program = &self.order.program;
        let ready = if self.installed.load(Ordering::SeqCst) { go_back(program) } else { put_back(program) };
        let opened = ready.and_then(|()| {
            self.installed.store(false, Ordering::SeqCst);
            start(program, &[])
        });
        if let Err(e) = &opened {
            *self.stage() = Stage::Failed(format!("The old version could not be opened. Windows says: {e}"));
        }
        opened.is_ok()
    }

    /// Call when the window is gone. A swap that has begun is finished, however long it takes. A
    /// download gets a moment to remove its half file; the next start does it otherwise.
    pub fn close(&self, moment: Duration) {
        self.closed.store(true, Ordering::SeqCst);
        let Some(worker) = lock(&self.worker).take() else { return };
        let since = Instant::now();
        while !worker.is_finished() && (*self.stage() == Stage::Installing || since.elapsed() < moment) {
            thread::sleep(Duration::from_millis(20));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::fs;
    use std::io::{Error, ErrorKind};

    use super::*;
    use crate::updater::{test_folder, Source};

    fn job(name: &str) -> Arc<Job> {
        let program = test_folder(name).join("p.exe");
        fs::write(&program, "V1").unwrap();
        let source = Source { url: "https://example.com/x.exe".into(), size: 2, sha256: String::new() };
        Job::new(Order { program, from: "1.0.0".into(), to: "1.1.0".into(), source })
    }

    fn read(job: &Job, ending: &str) -> Option<String> {
        fs::read_to_string(beside(&job.order.program, ending)).ok()
    }

    fn clear(job: &Job) {
        fs::remove_dir_all(job.order.program.parent().unwrap()).unwrap();
    }

    fn v2(to: &Path) -> Result<File, String> {
        fs::write(to, "V2").unwrap();
        Ok(File::open(to).unwrap())
    }

    #[test]
    fn an_update_ends_with_the_new_version_running() {
        let job = job("job_good");
        let opened = Cell::new(String::new());
        job.run(v2, |p| {
            opened.set(fs::read_to_string(p)?);
            Ok(())
        });
        assert_eq!((job.stage().clone(), opened.take().as_str()), (Stage::Started, "V2"));
        assert_eq!(read(&job, ".old").as_deref(), Some("V1"));
        clear(&job);
    }

    #[test]
    fn a_version_that_does_not_start_never_costs_the_one_that_did() {
        let job = job("job_dead");
        for _ in 0..2 {
            let again = job.installed.load(Ordering::SeqCst);
            let get = |to: &Path| if again { panic!("nothing to download") } else { v2(to) };
            job.run(get, |_| Err(Error::from(ErrorKind::PermissionDenied)));
            assert!(matches!(&*job.stage(), Stage::Failed(e) if e.contains("is installed")));
            assert_eq!((read(&job, "").as_deref(), read(&job, ".old").as_deref()), (Some("V2"), Some("V1")));
        }
        // The file is no real program, so opening fails, but the old version is back.
        assert!(!job.open_old());
        assert_eq!((read(&job, "").as_deref(), read(&job, ".old")), (Some("V1"), None));
        clear(&job);
    }

    #[test]
    fn a_failed_or_refused_download_changes_nothing() {
        let job = job("job_bad");
        job.run(|_| Err("no".into()), |_| panic!("nothing to open"));
        assert_eq!(*job.stage(), Stage::Failed("no".into()));

        // The real one refuses this address before it asks anybody.
        job.try_again();
        job.close(Duration::from_secs(5));
        assert!(matches!(&*job.stage(), Stage::Failed(e) if e.contains("own releases")));
        assert_eq!((read(&job, "").as_deref(), read(&job, ".new"), read(&job, ".old")), (Some("V1"), None, None));
        clear(&job);
    }

    #[test]
    fn closing_the_window_stops_before_the_swap_but_not_during_it() {
        let early = job("job_early");
        early.close(Duration::ZERO);
        early.run(v2, |_| panic!("nobody waits for it"));
        assert_eq!((read(&early, "").as_deref(), read(&early, ".new")), (Some("V1"), None));
        clear(&early);

        let late = job("job_late");
        *late.stage() = Stage::Installing;
        let swapping = Arc::new(AtomicBool::new(true));
        let flag = swapping.clone();
        *lock(&late.worker) = Some(thread::spawn(move || {
            thread::sleep(Duration::from_millis(150));
            flag.store(false, Ordering::SeqCst);
        }));
        late.close(Duration::ZERO);
        assert!(!swapping.load(Ordering::SeqCst), "the process would have ended in the middle");

        // A connection that hangs doesn't keep the process.
        *late.stage() = Stage::Downloading;
        *lock(&late.worker) = Some(thread::spawn(|| thread::sleep(Duration::from_secs(3))));
        let since = Instant::now();
        late.close(Duration::from_millis(50));
        assert!(since.elapsed() < Duration::from_secs(2));
        clear(&late);
    }

    #[test]
    fn the_work_begins_only_once() {
        let job = job("job_once");
        job.begin();
        let first = lock(&job.worker).as_ref().unwrap().thread().id();
        job.begin();
        assert_eq!(lock(&job.worker).as_ref().unwrap().thread().id(), first);
        job.close(Duration::from_secs(5));
        clear(&job);
    }
}
