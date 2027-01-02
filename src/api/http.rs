// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! How questions reach Roblox: the shared connection pool, the token that writes need, what a
//! failure is called, and working through many things at once.

use std::error::Error;
use std::fmt::Display;
use std::io::{self, Read};
use std::net::{SocketAddr, ToSocketAddrs};
use std::panic::resume_unwind;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::thread::{self, ScopedJoinHandle};
use std::time::Duration;

use serde_json::Value;
use ureq::Response;

use super::text::{enc, first_text};
use crate::app::DEMO;
use crate::images::fnv1a;

pub const SITE: &str = "https://www.roblox.com/";
const DEMO_SAYS: &str = "This is the demo, so nothing was sent to Roblox.";
pub(super) const SESSION_EXPIRED: &str = "Session expired. Please sign in again.";

/// The connections of the whole program, except for the updater's.
pub static WEB: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::builder()
        .user_agent(concat!("dxmproject/", env!("CARGO_PKG_VERSION")))
        .resolver(|host: &str| Ok(dial_list(host.to_socket_addrs()?.collect())))
        // The same few hosts are asked many times in parallel. With ureq's single kept connection
        // per host most of that would begin with a new TLS handshake.
        .max_idle_connections_per_host(16)
        .max_idle_connections(48)
        .timeout_connect(Duration::from_secs(2))
        .timeout(Duration::from_secs(15))
        .build()
});

/// Makes at least four tries out of the addresses of a host.
///
/// Some networks now and then lose the first packet of a connection. Windows takes 7 seconds to
/// send it again, while connecting anew works almost always. ureq gives each address half of the
/// time that is left, so four tries fit into the two seconds.
fn dial_list(mut found: Vec<SocketAddr>) -> Vec<SocketAddr> {
    let known = found.len();
    if known > 0 {
        found.extend((known..4).map(|i| found[i % known]).collect::<Vec<_>>());
    }
    found
}

/// Waits for a thread and passes its panic on, so that nothing is ever silently missing.
pub(super) fn done<T>(thread: ScopedJoinHandle<'_, T>) -> T {
    thread.join().unwrap_or_else(|panic| resume_unwind(panic))
}

/// Runs two jobs at the same time.
pub fn both<A: Send, B: Send>(a: impl FnOnce() -> A + Send, b: impl FnOnce() -> B + Send) -> (A, B) {
    thread::scope(|s| {
        let a = s.spawn(a);
        let b = b();
        (done(a), b)
    })
}

/// Applies `f` to every item, at most `width` at a time, and keeps the order.
pub fn par_map<T: Sync, R: Send>(items: &[T], width: usize, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    // Everybody takes the next free item, so a slow one doesn't hold up the rest.
    let work = || {
        let mut out = Vec::new();
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            let Some(item) = items.get(i) else { return out };
            out.push((i, f(item)));
        }
    };
    let mut all = thread::scope(|s| {
        let helpers: Vec<_> = (1..width.min(items.len())).map(|_| s.spawn(work)).collect();
        let mut all = work();
        helpers.into_iter().for_each(|t| all.extend(done(t)));
        all
    });
    all.sort_unstable_by_key(|(i, _)| *i);
    all.into_iter().map(|(_, r)| r).collect()
}

/// Locks even after another thread panicked; nothing kept here can be left half written.
pub(super) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The session to ask with. The demo has none, whatever it is given.
pub(super) fn session(cookie: Option<&str>) -> Option<&str> {
    cookie.filter(|c| !DEMO && !c.is_empty())
}

/// Tells sessions apart without keeping the cookie around.
pub(super) fn mark(cookie: Option<&str>) -> u64 {
    fnv1a(cookie.unwrap_or_default(), 0)
}

/// Adds a page token to an address, if there is one.
pub(super) fn page(path: String, name: &str, token: Option<&str>) -> String {
    match token.filter(|t| !t.is_empty()) {
        Some(t) => format!("{path}&{name}={}", enc(t)),
        None => path,
    }
}

/// Why a request didn't work out.
#[derive(Debug)]
pub struct Fail {
    /// The HTTP status, or 0 when there was no answer.
    pub code: u16,
    /// For the user, except that `wardrobe` and `signed_out` look for some of these words.
    pub text: String,
}

impl From<Fail> for String {
    fn from(f: Fail) -> Self {
        f.text
    }
}

impl Fail {
    /// A refused read only has a number. To a refused write Roblox adds a reason worth showing.
    fn refused(code: u16, answer: Option<Response>) -> Self {
        let said: Value = answer.and_then(|r| r.into_json().ok()).unwrap_or_default();
        let reason = first_text([&said["errors"][0]["message"], &said["message"]]);
        Self { code, text: if reason.is_empty() { format!("HTTP {code}") } else { reason } }
    }

    /// Neither the address nor the system's own words: numbers in them could pass for a status.
    fn no_answer(url: &str, why: &str) -> Self {
        let host = url.split("://").last().and_then(|u| u.split('/').next()).unwrap_or_default();
        let who = if host.ends_with("roblox.com") { "Roblox" } else { host };
        Self { code: 0, text: format!("No usable answer from {who}: {why}.") }
    }
}

/// Whether an error from this module means that Roblox no longer accepts the session. Nothing
/// else may sign an account out: a 403 is about one request, and no answer is about the network.
pub fn signed_out(error: &str) -> bool {
    error.contains("HTTP 401")
        || error.contains("Session expired")
        // What Roblox itself says along with a 401.
        || error.contains("Authorization has been denied for this request")
        || error == "Unauthorized"
}

/// One question, or one change, before it is sent.
///
/// A demo build sends nothing that would change somebody's account, see `account`.
pub struct Call<'a> {
    method: &'static str,
    url: String,
    body: Option<Value>,
    cookie: Option<&'a str>,
    page: Option<&'a str>,
    program: Option<&'a str>,
    /// Means nothing without an account, so a demo build doesn't send it.
    personal: bool,
    /// Changes nothing, so sending it twice does no harm.
    harmless: bool,
}

impl<'a> Call<'a> {
    fn to(method: &'static str, url: String, body: Option<Value>) -> Self {
        Self { method, url, body, cookie: None, page: None, program: None, personal: false, harmless: false }
    }

    /// `host` is the part before `.roblox.com`.
    pub fn get(host: &str, path: impl Display) -> Self {
        Self::read(format!("https://{host}.roblox.com/{path}"))
    }

    /// Any address, also of somebody else.
    pub fn read(url: impl Into<String>) -> Self {
        Self::to("GET", url.into(), None)
    }

    pub fn post(host: &str, path: impl Display, body: Value) -> Self {
        Self::to("POST", format!("https://{host}.roblox.com/{path}"), Some(body))
    }

    /// A POST that only asks for something.
    pub fn ask(host: &str, path: impl Display, body: Value) -> Self {
        Self { harmless: true, ..Self::post(host, path, body) }
    }

    /// Sends the session along, if there is one.
    pub fn cookie(self, cookie: Option<&'a str>) -> Self {
        Self { cookie, ..self }
    }

    /// For what only works signed in.
    pub fn account(self, cookie: &'a str) -> Self {
        Self { cookie: Some(cookie), personal: true, ..self }
    }

    /// The page of roblox.com it seems to come from, which some services insist on.
    pub fn from_page(self, page: &'a str) -> Self {
        Self { page: Some(page), ..self }
    }

    /// In the name of another program.
    pub fn sent_by(self, program: &'a str) -> Self {
        Self { program: Some(program), ..self }
    }

    pub fn patch(self) -> Self {
        Self { method: "PATCH", ..self }
    }

    pub fn delete(self) -> Self {
        Self { method: "DELETE", body: None, ..self }
    }

    fn request(&self, token: Option<&str>) -> ureq::Request {
        let mut r = WEB.request(self.method, &self.url);
        // ureq's own reading of the address decides who may see the cookie, as it connects by it.
        let roblox = r.request_url().is_ok_and(|u| {
            u.scheme() == "https" && (u.host() == "roblox.com" || u.host().ends_with(".roblox.com"))
        });
        if let Some(cookie) = session(self.cookie).filter(|_| roblox) {
            r = r.set("Cookie", &format!(".ROBLOSECURITY={cookie}"));
        }
        if self.body.is_some() {
            r = r.set("Content-Type", "application/json").set("Accept", "application/json");
        }
        for (name, value) in [("Referer", self.page), ("User-Agent", self.program), ("x-csrf-token", token)] {
            if let Some(value) = value {
                r = r.set(name, value);
            }
        }
        r
    }

    #[cfg(not(test))]
    fn transmit(&self, token: Option<&str>) -> Result<Response, ureq::Error> {
        let request = self.request(token);
        match &self.body {
            Some(body) => request.send_string(&body.to_string()),
            None => request.call(),
        }
    }

    /// Tests get made-up answers and never reach the network.
    #[cfg(test)]
    fn transmit(&self, _token: Option<&str>) -> Result<Response, ureq::Error> {
        fake::answer(self)
    }

    /// ureq repeats a GET by itself when a kept connection turns out to be closed, but not a POST.
    fn persist(&self, token: Option<&str>) -> Result<Response, ureq::Error> {
        match self.transmit(token) {
            Err(e) if self.harmless && dropped(&e) => self.transmit(token),
            answer => answer,
        }
    }

    pub fn send(&self) -> Result<Response, Fail> {
        static TOKEN: Mutex<Option<(u64, String)>> = Mutex::new(None);
        if DEMO && self.personal {
            return Err(Fail { code: 0, text: DEMO_SAYS.to_owned() });
        }
        let answer = match self.body {
            None => self.persist(None),
            Some(_) => with_token(&TOKEN, mark(session(self.cookie)), |token| self.persist(token)),
        };
        answer.map_err(|e| match e {
            ureq::Error::Status(code, r) => Fail::refused(code, self.body.is_some().then_some(r)),
            ureq::Error::Transport(t) => Fail::no_answer(
                &self.url,
                match t.kind() {
                    ureq::ErrorKind::Dns => "its address was not found",
                    ureq::ErrorKind::ConnectionFailed => "there is no connection",
                    ureq::ErrorKind::Io => "the connection broke or took too long",
                    _ => "the answer made no sense",
                },
            ),
        })
    }

    pub fn json(&self) -> Result<Value, Fail> {
        self.send()?.into_json().map_err(|e| {
            let unreadable = e.kind() == io::ErrorKind::InvalidData;
            let why = if unreadable { "the answer made no sense" } else { "the connection broke or took too long" };
            Fail::no_answer(&self.url, why)
        })
    }

    /// The raw answer, unless it is larger than `limit`.
    pub fn bytes(&self, limit: u64) -> Result<Vec<u8>, Fail> {
        let bytes = self.beginning(limit + 1)?;
        if bytes.len() as u64 > limit {
            return Err(Fail { code: 0, text: "The file is too large.".to_owned() });
        }
        Ok(bytes)
    }

    /// The raw answer up to `limit`. The rest of a larger one is not downloaded.
    pub fn beginning(&self, limit: u64) -> Result<Vec<u8>, Fail> {
        let mut bytes = Vec::new();
        let read = self.send()?.into_reader().take(limit).read_to_end(&mut bytes);
        read.map_err(|_| Fail::no_answer(&self.url, "the connection broke or took too long"))?;
        Ok(bytes)
    }
}

fn dropped(e: &ureq::Error) -> bool {
    let cause = e.source().and_then(|s| s.downcast_ref::<io::Error>()).map(io::Error::kind);
    matches!(cause, Some(io::ErrorKind::ConnectionAborted | io::ErrorKind::ConnectionReset))
}

/// Sends a write with the last token Roblox gave this session, and once more with a fresh one if
/// it was refused for that. Keeping the token saves every later write its first, useless trip.
fn with_token(
    memory: &Mutex<Option<(u64, String)>>,
    session: u64,
    send: impl Fn(Option<&str>) -> Result<Response, ureq::Error>,
) -> Result<Response, ureq::Error> {
    let known = lock(memory).clone().filter(|(of, _)| *of == session).map(|(_, token)| token);
    let answer = send(known.as_deref());
    let Err(ureq::Error::Status(403, refusal)) = &answer else { return answer };
    let Some(token) = refusal.header("x-csrf-token").map(str::to_owned) else { return answer };
    *lock(memory) = Some((session, token.clone()));
    send(Some(&token))
}

/// Made-up answers for tests. A question that no test has an answer for gets none, as if the PC
/// were offline.
#[cfg(test)]
pub(super) mod fake {
    use std::sync::{Arc, RwLock};

    use super::*;

    pub type Reply = Result<Response, ureq::Error>;
    type Oracle = Arc<dyn Fn(&Asked) -> Option<Reply> + Send + Sync>;

    /// What a test gets to see of a request.
    pub struct Asked<'a> {
        pub method: &'a str,
        pub url: &'a str,
        pub body: Value,
        pub cookie: Option<&'a str>,
    }

    static ORACLES: RwLock<Vec<(usize, Oracle)>> = RwLock::new(Vec::new());

    /// Takes the answers away again when a test ends.
    pub struct Answers(usize);

    impl Drop for Answers {
        fn drop(&mut self) {
            ORACLES.write().unwrap_or_else(|e| e.into_inner()).retain(|(id, _)| *id != self.0);
        }
    }

    /// Tests run side by side, so an answer must only be given to questions with a test's own ids.
    #[must_use]
    pub fn answers(f: impl Fn(&Asked) -> Option<Reply> + Send + Sync + 'static) -> Answers {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        ORACLES.write().unwrap_or_else(|e| e.into_inner()).push((id, Arc::new(f)));
        Answers(id)
    }

    pub(super) fn answer(call: &Call) -> Reply {
        let asked = Asked {
            method: call.method,
            url: &call.url,
            body: call.body.clone().unwrap_or_default(),
            cookie: session(call.cookie),
        };
        let all: Vec<Oracle> =
            ORACLES.read().unwrap_or_else(|e| e.into_inner()).iter().map(|(_, f)| f.clone()).collect();
        all.iter().find_map(|f| f(&asked)).unwrap_or_else(lost)
    }

    pub fn ok(v: Value) -> Option<Reply> {
        Some(Response::new(200, "OK", &v.to_string()))
    }

    pub fn refuse(code: u16, body: &str) -> Option<Reply> {
        Some(Err(Response::new(code, "No", body).unwrap().into()))
    }

    pub fn lost() -> Reply {
        Err(io::Error::new(io::ErrorKind::ConnectionRefused, "os error 10061, see 400 401 403 404").into())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;

    use super::*;

    #[test]
    fn a_host_gets_four_tries() {
        let text = |n: &str| {
            let found = n.chars().map(|c| format!("10.0.0.{c}:443").parse().unwrap()).collect();
            dial_list(found).iter().map(|a| a.to_string().replace("10.0.0.", "").replace(":443", "")).collect::<String>()
        };
        assert_eq!(text("1"), "1111");
        assert_eq!(text("12"), "1212");
        assert_eq!(text("123"), "1231");
        assert_eq!(text("12345"), "12345");
        assert_eq!(text(""), "");
    }

    #[test]
    fn two_jobs_keep_their_places() {
        let slow = || {
            thread::sleep(Duration::from_millis(20));
            3
        };
        assert_eq!(both(slow, || "x"), (3, "x"));
        assert_eq!(both(|| "x", slow), ("x", 3));
    }

    #[test]
    fn many_jobs_keep_their_order_and_stay_within_the_width() {
        let (now, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let items: Vec<u64> = (0..40).collect();
        let out = par_map(&items, 4, |n| {
            most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(n % 3));
            now.fetch_sub(1, Ordering::SeqCst);
            n * 2
        });
        assert_eq!(out, (0..40).map(|n| n * 2).collect::<Vec<_>>());
        assert!((2..=4).contains(&most.into_inner()));
        assert!(par_map(&[] as &[u8], 4, |n| *n).is_empty());

        let here = thread::current().id();
        for (items, width) in [(&[1, 2, 3][..], 0), (&[1, 2, 3], 1), (&[1], 9)] {
            assert!(par_map(items, width, |_| thread::current().id() == here).into_iter().all(|same| same));
        }
    }

    #[test]
    fn a_panic_in_a_job_is_not_swallowed() {
        let pair = || both(|| assert!(false, "expected by a test"), || 1);
        let many = || par_map(&[1, 2, 3, 4], 3, |n| assert!(*n != 3, "expected by a test"));
        assert!(std::panic::catch_unwind(pair).is_err() && std::panic::catch_unwind(many).is_err());
    }

    fn refusal(code: u16, token: &str, body: &str) -> Result<Response, ureq::Error> {
        let token = if token.is_empty() { String::new() } else { format!("x-csrf-token: {token}\r\n") };
        let answer: Response = format!("HTTP/1.1 {code} No\r\n{token}\r\n{body}").parse().unwrap();
        Err(answer.into())
    }

    #[test]
    fn a_token_is_fetched_once_and_then_reused() {
        let (memory, sent) = (Mutex::new(None), Mutex::new(Vec::new()));
        let write = |session: u64, wanted: &str| {
            let out = with_token(&memory, session, |token| {
                lock(&sent).push(token.unwrap_or("-").to_owned());
                if token == Some(wanted) { Response::new(200, "OK", "{}") } else { refusal(403, wanted, "{}") }
            });
            assert!(out.is_ok());
            std::mem::take(&mut *lock(&sent)).join(" ")
        };
        let (a, b) = (mark(Some("a")), mark(Some("b")));
        assert_eq!(write(a, "T1"), "- T1");
        assert_eq!(write(a, "T1"), "T1");
        assert_eq!(write(a, "T2"), "T1 T2");
        assert_eq!(write(a, "T2"), "T2");
        assert_eq!(write(b, "T3"), "- T3", "a token never goes to another account");
        assert_eq!(write(a, "T4"), "- T4", "only the newest is kept");
        assert_eq!(write(mark(None), "T5"), "- T5");
    }

    #[test]
    fn a_write_is_tried_twice_at_most() {
        let (memory, tries) = (Mutex::new(None), AtomicUsize::new(0));
        let text = |token: &'static str| {
            tries.store(0, Ordering::SeqCst);
            let out = with_token(&memory, 1, |_| {
                let n = tries.fetch_add(1, Ordering::SeqCst) + 1;
                refusal(403, token, &format!(r#"{{"message":"answer {n}"}}"#))
            });
            let Err(ureq::Error::Status(code, r)) = out else { panic!("not refused") };
            (Fail::refused(code, Some(r)).text, tries.load(Ordering::SeqCst))
        };
        assert_eq!(text("T"), ("answer 2".to_owned(), 2));
        assert_eq!(text(""), ("answer 1".to_owned(), 1), "without a token it is a real refusal");
    }

    #[test]
    fn refused_writes_give_roblox_s_reason_or_the_number() {
        for (code, body, text) in [
            (400, r#"{"errors":[{"code":5,"message":"The target user is already a friend."}]}"#, "The target user is already a friend."),
            (404, r#"{"message":"NotFound"}"#, "NotFound"),
            (400, r#""CodeInvalid""#, "HTTP 400"),
            (500, "<html>Oops</html>", "HTTP 500"),
            (429, r#"{"errors":[]}"#, "HTTP 429"),
            (400, r#"{"errors":[{"code":0}],"message":"Bad input"}"#, "Bad input"),
            (404, "", "HTTP 404"),
        ] {
            let _a = fake::answers(move |a| if a.url.ends_with("/refused") { fake::refuse(code, body) } else { None });
            let write = || Call::post("test", "refused", json!({}));
            assert_eq!(write().send().unwrap_err().text, text);
            assert_eq!(write().patch().send().unwrap_err().text, text);
            let read = Call::get("test", "refused").json().unwrap_err().text;
            assert_eq!(read, format!("HTTP {code}"), "a read only names the number");
        }
    }

    #[test]
    fn no_answer_never_looks_like_a_refusal() {
        for url in ["https://economy.roblox.com/v2/assets/400401403404/details", "https://open.example.com/403"] {
            let e = Call::read(url).json().unwrap_err().text;
            assert!(["400", "401", "403", "404"].iter().all(|n| !e.contains(n)), "{e}");
            assert!(!signed_out(&e));
        }
        let _a = fake::answers(|a| a.url.ends_with("/page").then(|| Response::new(200, "OK", "<html>")));
        assert!(Call::get("test", "page").json().unwrap_err().text.contains("made no sense"));
        if !DEMO {
            let gone = Call::post("test", "gone", json!({})).account("c").sent_by("Roblox/WinInet");
            assert_eq!(gone.send().unwrap_err().code, 0);
        }
    }

    #[test]
    fn only_a_lost_session_signs_out() {
        for lost in ["HTTP 401", "Could not vote: HTTP 401", SESSION_EXPIRED, "Authorization has been denied for this request."] {
            assert!(signed_out(lost), "{lost}");
        }
        for other in ["HTTP 403", "HTTP 429", "HTTP 500", "Item 401 is not for sale.", DEMO_SAYS, ""] {
            assert!(!signed_out(other), "{other}");
        }
    }

    #[test]
    fn the_cookie_only_goes_to_roblox() {
        let sent = |url: &str| Call::read(url).cookie(Some("secret")).request(None).header("Cookie").map(str::to_owned);
        let given = (!DEMO).then(|| ".ROBLOSECURITY=secret".to_owned());
        assert_eq!(sent("https://users.roblox.com/v1"), given);
        for url in [
            "http://users.roblox.com/v1", "https://roblox.com.example.net/", "https://notroblox.com/",
            "https://users.roblox.com@example.net/", "https://t.rbxcdn.com/a", "https://example.net/?x=.roblox.com",
        ] {
            assert_eq!(sent(url), None, "{url}");
        }
    }

    #[test]
    fn writes_carry_the_right_headers() {
        let call = Call::post("test", "x", json!({ "a": 1 })).from_page(SITE).sent_by("Roblox/WinInet");
        let r = call.request(Some("T"));
        for (name, value) in [
            ("Content-Type", "application/json"), ("Accept", "application/json"), ("Referer", SITE),
            ("User-Agent", "Roblox/WinInet"), ("x-csrf-token", "T"),
        ] {
            assert_eq!(r.header(name), Some(value));
        }
        assert_eq!((r.method(), r.url(), r.header("Cookie")), ("POST", "https://test.roblox.com/x", None));
        assert_eq!(Call::get("test", "x").request(None).header("Accept"), None);
    }

    #[test]
    fn a_dead_connection_is_only_tried_again_for_questions() {
        let tries = Arc::new(AtomicUsize::new(0));
        let count = tries.clone();
        let _a = fake::answers(move |a| {
            a.url.ends_with("/stale").then(|| match count.fetch_add(1, Ordering::SeqCst) {
                0 => Err(io::Error::new(io::ErrorKind::ConnectionAborted, "closed").into()),
                _ => Response::new(200, "OK", "{}"),
            })
        });
        assert!(Call::ask("test", "stale", json!({})).json().is_ok());
        tries.store(0, Ordering::SeqCst);
        assert!(Call::post("test", "stale", json!({})).json().is_err());
        assert_eq!(tries.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn the_demo_sends_nothing_personal() {
        let asked = Arc::new(AtomicUsize::new(0));
        let count = asked.clone();
        let _a = fake::answers(move |a| {
            a.url.ends_with("/personal").then(|| {
                count.fetch_add(1, Ordering::SeqCst);
                assert!(!DEMO || a.cookie.is_none());
                Response::new(200, "OK", "{}")
            })
        });
        let write = || Call::post("test", "personal", json!({})).account("demo");
        let read = || Call::get("test", "personal");
        let all = [
            write().send().is_ok(),
            write().patch().send().is_ok(),
            write().sent_by("x").send().is_ok(),
            read().account("demo").json().is_ok(),
        ];
        assert_eq!((all, asked.load(Ordering::SeqCst)), if DEMO { ([false; 4], 0) } else { ([true; 4], 4) });
        assert!(read().cookie(Some("demo")).json().is_ok(), "public answers still come, without the cookie");
    }

    #[test]
    fn large_files_are_refused() {
        let _a = fake::answers(|a| a.url.ends_with("/file").then(|| Response::new(200, "OK", "12345")));
        assert_eq!(Call::get("test", "file").bytes(5).unwrap(), b"12345");
        assert!(Call::get("test", "file").bytes(4).is_err());
        assert_eq!(Call::get("test", "file").beginning(4).unwrap(), b"1234");
        assert_eq!(Call::get("test", "file").beginning(9).unwrap(), b"12345");
    }

    #[test]
    fn page_tokens_are_added_only_when_there_is_one() {
        assert_eq!(page("a?b=1".to_owned(), "cursor", Some("p 2/x")), "a?b=1&cursor=p%202%2Fx");
        assert_eq!([None, Some("")].map(|t| page("a".to_owned(), "cursor", t)), ["a", "a"]);
    }
}
