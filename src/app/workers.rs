// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Work on other threads, and the way its answers come back.
//!
//! Answers travel in an envelope with the number of the account they were asked for. The number
//! goes up whenever somebody signs in or out, and what then still arrives for the old one is thrown
//! away unopened.

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use eframe::egui;

use super::questions::Ask;
use super::DxmApp;
use crate::api;
use crate::types::Msg;

pub(super) type Job = Box<dyn FnOnce() + Send>;

/// What a worker that broke says in place of an answer.
const BROKE: &str = "Something went wrong inside DXMproject.";

/// A thread for this job alone. Nobody waits for it; it ends with the program at the latest.
pub(super) fn on_a_thread(job: Job) {
    // Without a thread there is no answer, and the question counts as lost after a while.
    let _ = thread::Builder::new().spawn(job);
}

/// Brings messages from a worker to the window, and wakes the window for them.
#[derive(Clone)]
pub(super) struct Courier {
    to: Sender<Msg>,
    ctx: egui::Context,
    /// `None`: it counts for whoever is signed in.
    account: Option<u32>,
}

impl Courier {
    pub fn tell(&self, msg: Msg) {
        let msg = match self.account {
            Some(number) => Msg::ForAccount(number, Box::new(msg)),
            None => msg,
        };
        // Nobody is left to hear it once the window is gone or the question was given up.
        if self.to.send(msg).is_ok() {
            self.ctx.request_repaint();
        }
    }
}

pub(super) struct Workers {
    ctx: egui::Context,
    to: Sender<Msg>,
    from: Receiver<Msg>,
    /// Questions of which only the newest counts have a channel of their own. Asking again, or
    /// giving up, throws it away together with whatever is still in it.
    lines: HashMap<Ask, Receiver<Msg>>,
    account: u32,
    /// Tests put something in here that doesn't work.
    start: fn(Job),
}

impl Workers {
    pub fn new(ctx: egui::Context, start: fn(Job)) -> Self {
        let (to, from) = channel();
        Self { ctx, to, from, lines: HashMap::new(), account: 0, start }
    }

    /// For messages that answer no question and count for everybody.
    pub fn reporter(&self) -> Courier {
        Courier { to: self.to.clone(), ctx: self.ctx.clone(), account: None }
    }

    pub fn account(&self) -> u32 {
        self.account
    }

    /// Somebody else from now on, or nobody.
    pub fn new_account(&mut self) {
        self.account += 1;
        self.lines.retain(|what, _| what.for_everybody());
    }

    /// A new channel for this question. What comes through the last one is not heard any more.
    pub fn line(&mut self, what: Ask) -> Sender<Msg> {
        let (to, from) = channel();
        self.lines.insert(what, from);
        to
    }

    pub fn cut(&mut self, what: Ask) {
        self.lines.remove(&what);
    }

    /// For one question, with the right envelope.
    pub fn courier(&mut self, what: Ask) -> Courier {
        let to = if what.newest_counts() { self.line(what) } else { self.to.clone() };
        let account = (!what.for_everybody()).then_some(self.account);
        Courier { to, ctx: self.ctx.clone(), account }
    }

    /// Starts signing in with a code, until what it returns is dropped. The messages of an earlier
    /// try are not heard any more.
    pub fn sign_in(&mut self) -> Arc<()> {
        let news = Courier { to: self.line(Ask::Login), ..self.reporter() };
        // That brings a thread of its own, and tests must not reach Roblox.
        if cfg!(test) { Arc::default() } else { api::sign_in_with_code(move |msg| news.tell(msg)) }
    }

    pub fn run(&self, job: impl FnOnce() + Send + 'static) {
        (self.start)(Box::new(job));
    }

    /// Does the job on another thread and sends the answer, even if the job breaks.
    pub fn question<T: 'static>(
        &mut self,
        what: Ask,
        job: impl FnOnce(&Courier) -> Result<T, String> + Send + 'static,
        answer: impl FnOnce(Result<T, String>) -> Msg + Send + 'static,
    ) {
        let courier = self.courier(what);
        self.run(move || {
            let result = catch_unwind(AssertUnwindSafe(|| job(&courier))).unwrap_or_else(|_| Err(BROKE.to_owned()));
            courier.tell(answer(result));
        });
    }

    /// The next message that still counts.
    pub fn next(&mut self) -> Option<Msg> {
        loop {
            match self.from.try_recv().ok().or_else(|| self.next_from_lines())? {
                Msg::ForAccount(number, msg) if number == self.account => return Some(*msg),
                Msg::ForAccount(..) => {}
                msg => return Some(msg),
            }
        }
    }

    fn next_from_lines(&mut self) -> Option<Msg> {
        let mut found = None;
        // A line whose worker is done goes once it is empty.
        self.lines.retain(|_, line| {
            found.is_some()
                || match line.try_recv() {
                    Ok(msg) => {
                        found = Some(msg);
                        true
                    }
                    Err(e) => e == TryRecvError::Empty,
                }
        });
        found
    }
}

impl DxmApp {
    /// Asks for something on a thread of its own. This is the way to do it: the question gets its
    /// mark, is not asked twice, always gets an answer, and the answer only counts for the account
    /// it was asked for. Returns whether it was asked.
    pub(super) fn ask<T: Send + 'static>(
        &mut self,
        what: Ask,
        job: impl FnOnce() -> Result<T, String> + Send + 'static,
        answer: impl FnOnce(Result<T, String>) -> Msg + Send + 'static,
    ) -> bool {
        self.ask_and_hear(what, |_| job(), answer)
    }

    /// The same for jobs that have something to tell before they are done.
    pub(super) fn ask_and_hear<T: Send + 'static>(
        &mut self,
        what: Ask,
        job: impl FnOnce(&Courier) -> Result<T, String> + Send + 'static,
        answer: impl FnOnce(Result<T, String>) -> Msg + Send + 'static,
    ) -> bool {
        let now = Instant::now();
        if !what.newest_counts() && self.asked.running(what, now) {
            return false;
        }
        self.asked.begin(what, now);
        self.workers.question(what, job, answer);
        self.show_marks();
        true
    }

    /// For small things nobody waits for. `None` if there is nothing to tell. The answer belongs to
    /// the account as well.
    pub(super) fn ask_quietly(&self, job: impl FnOnce() -> Option<Msg> + Send + 'static) {
        let courier = Courier { to: self.workers.to.clone(), ctx: self.ctx.clone(), account: Some(self.workers.account) };
        self.workers.run(move || job().into_iter().for_each(|msg| courier.tell(msg)));
    }

    /// The user doesn't want the answer any more.
    pub(super) fn give_up(&mut self, what: Ask) {
        self.workers.cut(what);
        self.asked.give_up(what);
        self.show_marks();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workers() -> Workers {
        Workers::new(egui::Context::default(), |job| job())
    }

    fn studios(msg: Option<Msg>) -> Option<usize> {
        msg.map(|m| if let Msg::StudioRunning(n) = m { n } else { panic!("another message") })
    }

    #[test]
    fn answers_for_the_last_account_are_thrown_away() {
        let mut w = workers();
        let (old, pc) = (w.courier(Ask::Lists), w.courier(Ask::Pings));
        w.new_account();
        old.tell(Msg::StudioRunning(1));
        w.courier(Ask::Lists).tell(Msg::StudioRunning(2));
        pc.tell(Msg::StudioRunning(3));
        assert_eq!([w.next(), w.next(), w.next()].map(studios), [Some(2), Some(3), None]);
    }

    #[test]
    fn only_the_newest_search_is_heard() {
        let mut w = workers();
        let first = w.courier(Ask::Search);
        first.tell(Msg::StudioRunning(1));
        let second = w.courier(Ask::Search);
        first.tell(Msg::StudioRunning(2));
        second.tell(Msg::StudioRunning(3));
        assert_eq!([w.next(), w.next()].map(studios), [Some(3), None]);
        second.tell(Msg::StudioRunning(4));
        w.cut(Ask::Search);
        assert_eq!(studios(w.next()), None);
    }

    #[test]
    fn a_line_goes_when_its_worker_is_done_and_heard() {
        let mut w = workers();
        w.courier(Ask::Search).tell(Msg::StudioRunning(1));
        let waiting = w.courier(Ask::Players);
        assert_eq!([w.next(), w.next()].map(studios), [Some(1), None]);
        assert_eq!(w.lines.keys().collect::<Vec<_>>(), [&Ask::Players]);
        drop(waiting);
    }
}
