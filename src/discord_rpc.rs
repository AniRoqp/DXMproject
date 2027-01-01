// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Shows in the user's Discord profile what they are doing here ("Rich Presence").
//!
//! Discord's desktop program listens on a named pipe of this PC and takes JSON with a small header
//! in front (discord.com/developers/docs/topics/rpc). It shows the activity for as long as the pipe
//! stays open. No internet and no account are involved. One background thread owns the pipe; the
//! rest of the app only leaves a note with what should be shown.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::ptr::null_mut;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use windows_sys::Win32::System::Pipes::PeekNamedPipe;

/// The Discord application whose name stands above the activity.
pub const OUR_APP_ID: &str = "1005469189907173486";

/// More than one of them exists when several kinds of Discord are running.
const PIPES: u32 = 10;
/// Between looks for a Discord that is not there.
const RETRY: Duration = Duration::from_secs(4);
/// The same after a refusal, which asking again soon would not change.
const RETRY_REFUSED: Duration = Duration::from_secs(60);
/// While connected, to notice that Discord was closed.
const CHECK_EVERY: Duration = Duration::from_secs(30);
/// Discord takes about five updates in 20 seconds.
const GAP: Duration = Duration::from_secs(4);
/// Discord answers in milliseconds, unless it hangs or is still starting.
const ANSWER_WITHIN: Duration = Duration::from_secs(10);
const MAX_FRAME: usize = 1 << 20;

// What a frame is, the first number in it.
const HELLO: u32 = 0;
const MESSAGE: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;

/// What the rest of the app wants from Discord.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wish {
    Off,
    On {
        /// The user's own Discord application, or empty.
        app_id: String,
        /// `None`: stay connected, but show nothing.
        card: Option<Card>,
    },
}

/// What the profile shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Card {
    pub lines: [String; 2],
    /// When the timer started, in Unix time. 0 shows none.
    pub since: u64,
    pub picture: Option<Picture>,
    pub button: Option<Button>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// A web address, or the name of a picture that was uploaded to the Discord application.
    pub source: String,
    /// What it says under the mouse.
    pub hover: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Button {
    pub label: String,
    pub url: String,
}

/// For the settings page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub connected: bool,
    pub text: String,
}

fn status(connected: bool, text: impl Into<String>) -> Status {
    Status { connected, text: text.into() }
}

// ---- What is sent ----

/// The user's own application ID when it can be one, else ours.
fn resolve_app_id(custom: &str) -> &str {
    let id = custom.trim();
    if id.len() >= 15 && id.bytes().all(|b| b.is_ascii_digit()) { id } else { OUR_APP_ID }
}

/// Discord refuses the whole activity when one of its texts is shorter than 2 characters or longer
/// than 128.
fn text(raw: &str, max: usize) -> Option<String> {
    let raw = raw.trim();
    raw.chars().nth(1).is_some().then(|| raw.chars().take(max).collect())
}

fn line(raw: &str, or: &str) -> String {
    text(raw, 120).unwrap_or_else(|| or.to_owned())
}

impl Card {
    /// The line that the settings page repeats.
    fn title(&self) -> String {
        line(&self.lines[0], "DXMproject")
    }

    /// As Discord wants it, without everything it would object to.
    fn json(&self) -> Value {
        let mut out = json!({ "details": self.title(), "state": line(&self.lines[1], "Active") });
        if self.since > 0 {
            out["timestamps"] = json!({ "start": self.since });
        }
        if let Some(picture) = self.picture.as_ref().filter(|picture| !picture.source.trim().is_empty()) {
            out["assets"] = json!({ "large_image": picture.source.trim() });
            if let Some(hover) = text(&picture.hover, 120) {
                out["assets"]["large_text"] = hover.into();
            }
        }
        if let Some(button) = self.button.as_ref().and_then(Button::json) {
            out["buttons"] = json!([button]);
        }
        out
    }
}

impl Button {
    fn json(&self) -> Option<Value> {
        let url = Some(self.url.trim()).filter(|url| url.starts_with("https://") || url.starts_with("http://"))?;
        Some(json!({ "label": text(&self.label, 32)?, "url": url }))
    }
}

/// No card clears what was shown before. Discord wants another `nonce` in every message.
fn set_activity(pid: u32, card: Option<&Card>, nonce: u64) -> Value {
    json!({
        "cmd": "SET_ACTIVITY",
        "args": { "pid": pid, "activity": card.map(Card::json) },
        "nonce": nonce.to_string(),
    })
}

fn frame(kind: u32, payload: &[u8]) -> Vec<u8> {
    [&kind.to_le_bytes(), &(payload.len() as u32).to_le_bytes(), payload].concat()
}

/// The kind of a frame and the length of what follows.
fn header(raw: [u8; 8]) -> (u32, usize) {
    let both = u64::from_le_bytes(raw);
    (both as u32, (both >> 32) as usize)
}

fn read_frame(pipe: &mut impl Read) -> io::Result<(u32, Vec<u8>)> {
    let mut head = [0; 8];
    pipe.read_exact(&mut head)?;
    let (kind, len) = header(head);
    if len > MAX_FRAME {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut payload = vec![0; len];
    pipe.read_exact(&mut payload)?;
    Ok((kind, payload))
}

// ---- The pipe ----

trait Pipe: Read + Write {
    /// Whether something came in. An error means that the other end is gone.
    fn waiting(&self) -> io::Result<bool>;
}

struct DiscordPipe(File);

impl DiscordPipe {
    fn open(number: u32) -> io::Result<Self> {
        // Any program can make a pipe of this name. With this flag it learns who we are, but cannot
        // act as us.
        const SECURITY_IDENTIFICATION: u32 = 0x10000;
        OpenOptions::new()
            .read(true)
            .write(true)
            .security_qos_flags(SECURITY_IDENTIFICATION)
            .open(format!(r"\\.\pipe\discord-ipc-{number}"))
            .map(Self)
    }
}

impl Pipe for DiscordPipe {
    fn waiting(&self) -> io::Result<bool> {
        let mut bytes = 0;
        let alive = unsafe { PeekNamedPipe(self.0.as_raw_handle(), null_mut(), 0, null_mut(), &mut bytes, null_mut()) };
        if alive == 0 { Err(io::Error::last_os_error()) } else { Ok(bytes > 0) }
    }
}

impl Read for DiscordPipe {
    /// A plain read would wait forever for a Discord that hangs.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let (since, mut nap) = (Instant::now(), Duration::from_millis(1));
        while !self.waiting()? {
            if since.elapsed() > ANSWER_WITHIN {
                return Err(io::ErrorKind::TimedOut.into());
            }
            thread::sleep(nap);
            nap = (nap * 2).min(Duration::from_millis(250));
        }
        self.0.read(buf)
    }
}

impl Write for DiscordPipe {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

// ---- The conversation ----

#[derive(Debug, PartialEq)]
enum Fault {
    Gone,
    /// Discord does not want to talk to us, in its own words.
    Refused(String),
}

impl From<io::Error> for Fault {
    fn from(_: io::Error) -> Self {
        Self::Gone
    }
}

fn reason(message: &Value) -> String {
    line(message.as_str().unwrap_or_default(), "no reason given")
}

/// What Discord says is wrong with a message of ours.
fn objection(answer: &Value) -> Option<String> {
    (answer["evt"] == "ERROR").then(|| reason(&answer["data"]["message"]))
}

struct Link<P> {
    pipe: P,
    app_id: String,
    shown: Option<Card>,
    objection: Option<String>,
    sent: u64,
    sent_at: Instant,
}

impl<P: Pipe> Link<P> {
    fn open(pipe: P, app_id: &str, now: Instant) -> Result<Self, Fault> {
        let mut link = Self { pipe, app_id: app_id.to_owned(), shown: None, objection: None, sent: 0, sent_at: now };
        let answer = link.ask(HELLO, &json!({ "v": 1, "client_id": app_id }))?;
        objection(&answer).map_or(Ok(link), |why| Err(Fault::Refused(why)))
    }

    fn ask(&mut self, kind: u32, message: &Value) -> Result<Value, Fault> {
        self.pipe.write_all(&frame(kind, message.to_string().as_bytes()))?;
        loop {
            if let Some(answer) = self.hear()? {
                return Ok(answer);
            }
        }
    }

    /// Takes the next frame, and returns it when it is an answer.
    fn hear(&mut self) -> Result<Option<Value>, Fault> {
        let (kind, payload) = read_frame(&mut self.pipe)?;
        let value = || serde_json::from_str::<Value>(&String::from_utf8_lossy(&payload)).unwrap_or_default();
        match kind {
            // This is also how Discord turns down an application ID it does not know.
            CLOSE => Err(Fault::Refused(reason(&value()["message"]))),
            PING => {
                self.pipe.write_all(&frame(PONG, &payload))?;
                Ok(None)
            }
            MESSAGE => Ok(Some(value())),
            _ => Ok(None),
        }
    }

    fn show(&mut self, card: Option<&Card>, now: Instant) -> Result<(), Fault> {
        self.sent += 1;
        self.sent_at = now;
        self.shown = card.cloned();
        let answer = self.ask(MESSAGE, &set_activity(std::process::id(), card, self.sent))?;
        self.objection = objection(&answer);
        Ok(())
    }

    /// Answers what came in meanwhile, and fails if Discord is gone.
    fn check(&mut self) -> Result<(), Fault> {
        while self.pipe.waiting()? {
            self.hear()?;
        }
        Ok(())
    }

    fn describe(&self) -> String {
        match (&self.objection, &self.shown) {
            (Some(why), _) => format!("Discord did not accept the activity: {why}"),
            (None, Some(card)) => format!("Showing {}", card.title()),
            (None, None) => "Connected, nothing to show right now".to_owned(),
        }
    }
}

// ---- The background thread ----

struct Worker<P, F: Fn(u32) -> io::Result<P>> {
    open: F,
    link: Option<Link<P>>,
}

impl<P: Pipe, F: Fn(u32) -> io::Result<P>> Worker<P, F> {
    /// Brings Discord in line with the wish. Returns how it went and after which time to come back
    /// if nothing new is wished for until then.
    fn tend(&mut self, wish: &Wish, now: Instant) -> (Status, Option<Duration>) {
        let Wish::On { app_id, card } = wish else {
            self.leave(now);
            return (switched_off(), None);
        };
        let app_id = resolve_app_id(app_id);
        self.link = self.link.take().filter(|l| l.app_id == app_id);
        let was_connected = self.link.is_some();
        match self.deliver(app_id, card.as_ref(), now) {
            Ok((text, nap)) => (status(true, text), Some(nap)),
            Err(fault) => {
                self.link = None;
                let (text, nap) = match fault {
                    Fault::Refused(why) if was_connected => (format!("Discord ended the connection: {why}"), RETRY_REFUSED),
                    Fault::Refused(why) => (format!("Discord refused the application ID: {why}"), RETRY_REFUSED),
                    Fault::Gone if was_connected => ("Lost Discord, trying again".to_owned(), RETRY),
                    Fault::Gone => (NOT_FOUND.to_owned(), RETRY),
                };
                (status(false, text), Some(nap))
            }
        }
    }

    fn deliver(&mut self, app_id: &str, card: Option<&Card>, now: Instant) -> Result<(String, Duration), Fault> {
        let link = match &mut self.link {
            Some(link) => link,
            none => none.insert(connect(&self.open, app_id, now)?),
        };
        if link.sent > 0 {
            if link.shown.as_ref() == card {
                link.check()?;
                return Ok((link.describe(), CHECK_EVERY));
            }
            // Whatever is wished for when the gap is over gets sent, so the newest always arrives.
            let early = GAP.saturating_sub(now.saturating_duration_since(link.sent_at));
            if !early.is_zero() {
                return Ok((link.describe(), early));
            }
        }
        link.show(card, now)?;
        Ok((link.describe(), CHECK_EVERY))
    }

    fn leave(&mut self, now: Instant) {
        if let Some(mut link) = self.link.take() {
            // Discord forgets the activity when the pipe closes, so this may fail.
            let _ = link.show(None, now);
        }
    }
}

/// Talks to the first Discord that takes us. A refusal is only reported when none does.
fn connect<P: Pipe>(open: impl Fn(u32) -> io::Result<P>, app_id: &str, now: Instant) -> Result<Link<P>, Fault> {
    let mut fault = Fault::Gone;
    for pipe in (0..PIPES).filter_map(|n| open(n).ok()) {
        match Link::open(pipe, app_id, now) {
            Ok(link) => return Ok(link),
            Err(Fault::Gone) => {}
            Err(refused) => fault = refused,
        }
    }
    Err(fault)
}

const NOT_FOUND: &str = "Looking for Discord on this PC";

fn switched_off() -> Status {
    status(false, "Switched off")
}

struct Note {
    wish: Option<Wish>,
    /// Set by everything the thread should wake up for.
    news: bool,
    over: bool,
    status: Status,
}

struct Desk {
    note: Mutex<Note>,
    bell: Condvar,
}

impl Desk {
    /// Only ever held for a moment, never while talking to Discord.
    fn note(&self) -> MutexGuard<'_, Note> {
        self.note.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn work<P: Pipe>(&self, mut worker: Worker<P, impl Fn(u32) -> io::Result<P>>) {
        let mut note = self.note();
        while !note.over {
            note.news = false;
            let mut nap = None;
            if let Some(wish) = note.wish.clone() {
                drop(note);
                let (status, wait) = worker.tend(&wish, Instant::now());
                note = self.note();
                if !note.over {
                    note.status = status;
                }
                nap = wait;
            }
            let quiet = |n: &mut Note| !n.news;
            note = match nap {
                Some(nap) => self.bell.wait_timeout_while(note, nap, quiet).unwrap_or_else(PoisonError::into_inner).0,
                None => self.bell.wait_while(note, quiet).unwrap_or_else(PoisonError::into_inner),
            };
        }
        drop(note);
        worker.leave(Instant::now());
    }
}

pub struct Client {
    desk: Arc<Desk>,
}

impl Client {
    /// Returns at once. Nothing is looked for before the first wish.
    pub fn new() -> Self {
        let note = Note { wish: None, news: false, over: false, status: status(false, NOT_FOUND) };
        let desk = Arc::new(Desk { note: Mutex::new(note), bell: Condvar::new() });
        // The made-up account has no place in a real profile.
        if !crate::app::DEMO {
            let desk = desk.clone();
            // Without the thread there is no Rich Presence, and nothing else is missing.
            let _ = thread::Builder::new()
                .name("discord".into())
                .spawn(move || desk.work(Worker { open: DiscordPipe::open, link: None }));
        }
        Self { desk }
    }

    /// Costs nothing when the wish is the same as before, so this can be called all the time.
    pub fn wish(&self, wish: Wish) {
        let wish = Some(wish);
        let mut note = self.desk.note();
        if !note.over && note.wish != wish {
            note.wish = wish;
            note.news = true;
            self.desk.bell.notify_one();
        }
    }

    pub fn status(&self) -> Status {
        self.desk.note().status.clone()
    }

    /// Takes the activity down and ends the thread, without waiting for either.
    pub fn shutdown(&self) {
        let mut note = self.desk.note();
        note.over = true;
        note.news = true;
        note.status = switched_off();
        self.desk.bell.notify_one();
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::os::windows::io::OwnedHandle;

    use super::*;

    fn card(first: &str, second: &str) -> Card {
        Card { lines: [first.into(), second.into()], since: 5, ..Card::default() }
    }

    fn wish(app_id: &str, first: Option<&str>) -> Wish {
        Wish::On { app_id: app_id.into(), card: first.map(|first| card(first, "Building")) }
    }

    #[test]
    fn only_a_long_number_is_an_application_id() {
        for bad in ["", "not-an-id", "12345", "12345678901234", "12345678901234567a"] {
            assert_eq!(resolve_app_id(bad), OUR_APP_ID);
        }
        assert_eq!(resolve_app_id(" 123456789012345678 "), "123456789012345678");
        assert_eq!(resolve_app_id("123456789012345"), "123456789012345");
    }

    #[test]
    fn texts_are_trimmed_cut_and_never_too_short() {
        assert_eq!(line("  Blox Fruits ", "x"), "Blox Fruits");
        assert_eq!(line("a", "Roblox"), "Roblox");
        assert_eq!(line("", "Active"), "Active");
        assert_eq!(line(&"é".repeat(300), "x"), "é".repeat(120));
        assert_eq!(line("เกม", "x"), "เกม");
    }

    #[test]
    fn frames_count_bytes_and_survive_the_way_back() {
        assert_eq!(frame(1, br#"{"ok":true}"#), [&[1, 0, 0, 0, 11, 0, 0, 0], &br#"{"ok":true}"#[..]].concat());
        assert_eq!(header([1, 0, 0, 0, 11, 0, 0, 0]), (1, 11));
        assert_eq!(frame(0, b""), [0; 8]);
        let raw = frame(4, r#"{"a":"é"}"#.as_bytes());
        assert_eq!(raw[4], 10);
        assert_eq!(read_frame(&mut &raw[..]).unwrap(), (4, r#"{"a":"é"}"#.as_bytes().to_vec()));
    }

    #[test]
    fn too_long_or_cut_off_frames_are_errors() {
        let huge = [1u32.to_le_bytes(), (MAX_FRAME as u32 + 1).to_le_bytes()].concat();
        assert_eq!(read_frame(&mut &huge[..]).unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert!(read_frame(&mut &frame(1, b"{}")[..9]).is_err());
    }

    #[test]
    fn a_real_pipe_waits_for_words_and_tells_when_it_closed() {
        let (from, mut to) = io::pipe().unwrap();
        let mut pipe = DiscordPipe(OwnedHandle::from(from).into());
        assert!(!pipe.waiting().unwrap());
        let other_end = thread::spawn(move || {
            thread::sleep(Duration::from_millis(20));
            to.write_all(&frame(MESSAGE, b"{}")).unwrap();
        });
        assert_eq!(read_frame(&mut pipe).unwrap(), (MESSAGE, b"{}".to_vec()));
        other_end.join().unwrap();
        assert!(pipe.waiting().is_err());
        assert!(read_frame(&mut pipe).is_err());
    }

    #[test]
    fn a_full_activity_has_everything_it_was_given() {
        let image = "https://tr.rbxcdn.com/example.png";
        let page = "https://www.roblox.com/games/2753915549";
        let full = Card {
            since: 1_700_000_000,
            picture: Some(Picture { source: image.into(), hover: "Blox Fruits".into() }),
            button: Some(Button { label: "Open on Roblox".into(), url: page.into() }),
            ..card("Blox Fruits", "By Gamer Robot")
        };
        let expected = json!({
            "cmd": "SET_ACTIVITY",
            "args": { "pid": 42, "activity": {
                "details": "Blox Fruits",
                "state": "By Gamer Robot",
                "timestamps": { "start": 1_700_000_000 },
                "assets": { "large_image": image, "large_text": "Blox Fruits" },
                "buttons": [{ "label": "Open on Roblox", "url": page }],
            } },
            "nonce": "7",
        });
        assert_eq!(set_activity(42, Some(&full), 7), expected);
    }

    #[test]
    fn what_is_missing_or_useless_is_left_out() {
        let none = set_activity(42, None, 1);
        assert_eq!(none["args"], json!({ "pid": 42, "activity": null }));
        assert_eq!(
            card("Roblox Studio", "Building").json(),
            json!({ "details": "Roblox Studio", "state": "Building", "timestamps": { "start": 5 } })
        );
        let picture = |source: &str| Some(Picture { source: source.into(), hover: "x".into() });
        let blank = Card { since: 0, picture: picture("  "), ..card("", "x") };
        assert_eq!(blank.json(), json!({ "details": "DXMproject", "state": "Active" }));
        let silent = Card { picture: picture(" logo "), ..blank };
        assert_eq!(silent.json()["assets"], json!({ "large_image": "logo" }));
    }

    #[test]
    fn a_button_needs_a_label_and_a_web_address() {
        let buttons = |label: &str, url: &str| {
            let button = Some(Button { label: label.into(), url: url.into() });
            Card { button, ..card("Roblox", "Playing") }.json().get("buttons").cloned()
        };
        let got = buttons(&"b".repeat(40), " http://x ").unwrap();
        assert_eq!(got, json!([{ "label": "b".repeat(32), "url": "http://x" }]));
        for (label, url) in [("Go", "ftp://x"), ("Go", ""), ("", "https://x"), ("G", "https://x")] {
            assert_eq!(buttons(label, url), None);
        }
    }

    /// Stands in for one Discord. Takes everything unless told what to answer.
    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<FakeState>>);

    #[derive(Default)]
    struct FakeState {
        heard: Vec<(u32, Value)>,
        answers: VecDeque<Vec<u8>>,
        out: VecDeque<u8>,
        gone: bool,
    }

    impl Fake {
        fn answering(answers: &[(u32, Value)]) -> Self {
            let fake = Self::default();
            fake.0.lock().unwrap().answers = answers.iter().map(|(k, v)| frame(*k, v.to_string().as_bytes())).collect();
            fake
        }

        /// The activities that arrived since the last look. A greeting shows up as its ID.
        fn heard(&self) -> Vec<Value> {
            let heard = std::mem::take(&mut self.0.lock().unwrap().heard);
            heard
                .into_iter()
                .map(|(kind, v)| match kind {
                    HELLO => v["client_id"].clone(),
                    MESSAGE => v["args"]["activity"]["details"].clone(),
                    _ => v,
                })
                .collect()
        }
    }

    impl Read for Fake {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.0.lock().unwrap().out.read(buf)
        }
    }

    impl Write for Fake {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            let mut s = self.0.lock().unwrap();
            if s.gone {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            let (kind, payload) = read_frame(&mut &*buf)?;
            s.heard.push((kind, serde_json::from_slice(&payload)?));
            if kind != PONG {
                let answer = s.answers.pop_front().unwrap_or_else(|| frame(MESSAGE, br#"{"evt":null}"#));
                s.out.extend(answer);
            }
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Pipe for Fake {
        fn waiting(&self) -> io::Result<bool> {
            let s = self.0.lock().unwrap();
            if s.gone { Err(io::ErrorKind::BrokenPipe.into()) } else { Ok(!s.out.is_empty()) }
        }
    }

    /// A worker that finds these on the first pipes.
    fn worker<const N: usize>(fakes: [Fake; N]) -> Worker<Fake, impl Fn(u32) -> io::Result<Fake>> {
        let open = move |n: u32| {
            let fake = fakes.get(n as usize).filter(|f| !f.0.lock().unwrap().gone);
            fake.cloned().ok_or_else(|| io::ErrorKind::NotFound.into())
        };
        Worker { open, link: None }
    }

    #[test]
    fn only_changes_are_sent_and_the_newest_wins() {
        let discord = Fake::default();
        let mut w = worker([discord.clone()]);
        let start = Instant::now();
        let at = |secs| start + Duration::from_secs(secs);

        let (s, nap) = w.tend(&wish("", Some("One")), at(0));
        assert_eq!((s, nap), (status(true, "Showing One"), Some(CHECK_EVERY)));
        assert_eq!(discord.heard(), [json!(OUR_APP_ID), json!("One")]);

        w.tend(&wish("", Some("One")), at(1));
        let (s, nap) = w.tend(&wish("", Some("Two")), at(1));
        assert_eq!((s, nap), (status(true, "Showing One"), Some(Duration::from_secs(3))));
        assert!(discord.heard().is_empty());

        let (s, _) = w.tend(&wish("", Some("Three")), at(4));
        assert_eq!(s, status(true, "Showing Three"));
        assert_eq!(discord.heard(), [json!("Three")]);
    }

    #[test]
    fn nothing_to_show_is_sent_too_and_so_is_switching_off() {
        let discord = Fake::default();
        let mut w = worker([discord.clone()]);
        let now = Instant::now();
        assert!(w.tend(&wish("", None), now).0.connected);
        assert_eq!(discord.heard(), [json!(OUR_APP_ID), Value::Null]);

        assert_eq!(w.tend(&Wish::Off, now), (switched_off(), None));
        assert_eq!(discord.heard(), [Value::Null]);
        assert!(w.link.is_none());
        assert_eq!(w.tend(&Wish::Off, now), (switched_off(), None));
        assert!(discord.heard().is_empty());
    }

    #[test]
    fn another_application_id_starts_over_but_the_same_one_does_not() {
        let discord = Fake::default();
        let mut w = worker([discord.clone()]);
        let now = Instant::now();
        let own = "123456789012345678";
        w.tend(&wish("", Some("Hi")), now);
        w.tend(&wish("nonsense", Some("Hi")), now);
        w.tend(&wish(own, Some("Hi")), now);
        assert_eq!(discord.heard(), [json!(OUR_APP_ID), json!("Hi"), json!(own), json!("Hi")]);
    }

    #[test]
    fn a_refused_id_is_a_problem_either_way_it_is_said() {
        let said = [
            (MESSAGE, json!({ "evt": "ERROR", "data": { "code": 4000, "message": "Invalid Client ID" } })),
            (CLOSE, json!({ "code": 4000, "message": "Invalid Client ID" })),
        ];
        for answer in said {
            let discord = Fake::answering(&[answer]);
            let got = worker([discord.clone()]).tend(&wish("", Some("Hi")), Instant::now());
            assert_eq!(got, (status(false, "Discord refused the application ID: Invalid Client ID"), Some(RETRY_REFUSED)));
            assert_eq!(discord.heard().len(), 1);

            let other = Fake::default();
            let mut w = worker([Fake::answering(&[(CLOSE, json!({}))]), other.clone()]);
            assert!(w.tend(&wish("", Some("Hi")), Instant::now()).0.connected);
            assert_eq!(other.heard().len(), 2);
        }
    }

    #[test]
    fn a_refused_activity_is_mentioned_but_keeps_the_connection() {
        let no = json!({ "evt": "ERROR", "data": { "message": "child \"activity\" fails" } });
        let discord = Fake::answering(&[(MESSAGE, json!({ "evt": "READY" })), (MESSAGE, no)]);
        let mut w = worker([discord]);
        let (s, _) = w.tend(&wish("", Some("Hi")), Instant::now());
        assert_eq!(s, status(true, "Discord did not accept the activity: child \"activity\" fails"));
    }

    #[test]
    fn a_restarted_discord_gets_the_activity_again() {
        let old = Fake::default();
        let new = Fake::default();
        new.0.lock().unwrap().gone = true;
        let mut w = worker([old.clone(), new.clone()]);
        let now = Instant::now();
        w.tend(&wish("", Some("Hi")), now);

        old.0.lock().unwrap().gone = true;
        let (s, nap) = w.tend(&wish("", Some("Hi")), now);
        assert_eq!((s, nap), (status(false, "Lost Discord, trying again"), Some(RETRY)));
        assert_eq!(w.tend(&wish("", Some("Hi")), now), (status(false, NOT_FOUND), Some(RETRY)));

        new.0.lock().unwrap().gone = false;
        assert!(w.tend(&wish("", Some("Hi")), now).0.connected);
        assert_eq!(new.heard(), [json!(OUR_APP_ID), json!("Hi")]);
    }

    #[test]
    fn pings_are_answered_and_not_taken_for_the_answer() {
        let discord = Fake::answering(&[(PING, json!({ "n": 1 }))]);
        discord.0.lock().unwrap().answers[0].extend(frame(MESSAGE, b"{}"));
        let mut w = worker([discord.clone()]);
        let now = Instant::now();
        w.tend(&wish("", Some("Hi")), now);
        assert_eq!(discord.heard(), [json!(OUR_APP_ID), json!({ "n": 1 }), json!("Hi")]);

        discord.0.lock().unwrap().out.extend(frame(PING, br#"{"n":2}"#));
        assert!(w.tend(&wish("", Some("Hi")), now).0.connected);
        assert_eq!(discord.heard(), [json!({ "n": 2 })]);
    }

    #[test]
    fn the_thread_takes_notes_until_it_is_over() {
        let discord = Fake::default();
        let note = Note { wish: None, news: false, over: false, status: status(false, NOT_FOUND) };
        let desk = Arc::new(Desk { note: Mutex::new(note), bell: Condvar::new() });
        let client = Client { desk: desk.clone() };
        let w = worker([discord.clone()]);
        let thread = thread::spawn(move || desk.work(w));

        client.wish(wish("", Some("Hi")));
        let since = Instant::now();
        while !client.status().connected && since.elapsed() < Duration::from_secs(5) {
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(client.status(), status(true, "Showing Hi"));

        client.shutdown();
        client.wish(wish("", None));
        thread.join().unwrap();
        assert_eq!(client.status(), switched_off());
        assert_eq!(discord.heard(), [json!(OUR_APP_ID), json!("Hi"), Value::Null]);
    }
}
