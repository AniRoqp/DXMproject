// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Signing in without a password: Roblox makes a short code, and the player approves it on a
//! device where they are signed in already.

use std::sync::{Arc, Weak};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::http::{Call, Fail};
use super::text::{filled, str_of};
use crate::app::DEMO;
use crate::types::Msg;

const SERVICE: &str = "auth-token-service";

/// Starts a sign-in and returns at once. It goes on for as long as somebody keeps what this
/// returns. After that no request and no message follows, so nobody is signed in who has given up.
pub fn sign_in_with_code(tell: impl Fn(Msg) + Send + 'static) -> Arc<()> {
    let wanted = Arc::new(());
    let login = Login { tell, wanted: Arc::downgrade(&wanted), every: Duration::from_secs(3) };
    thread::spawn(move || login.run());
    wanted
}

enum Stop {
    /// Nobody is waiting for it any more.
    Unwanted,
    Failed(String),
}

fn failed<T>(why: impl Into<String>) -> Result<T, Stop> {
    Err(Stop::Failed(why.into()))
}

struct Login<T> {
    tell: T,
    wanted: Weak<()>,
    /// Time between two questions whether the code was approved.
    every: Duration,
}

impl<T: Fn(Msg)> Login<T> {
    fn run(&self) {
        let end = match self.sign_in() {
            Ok(session) => Ok(session),
            Err(Stop::Failed(why)) => Err(why),
            Err(Stop::Unwanted) => return,
        };
        // Whoever gave up in this very moment doesn't hear it.
        let _ = self.tell(Msg::SignedIn(end));
    }

    fn still_wanted(&self) -> Result<(), Stop> {
        if self.wanted.strong_count() == 0 { Err(Stop::Unwanted) } else { Ok(()) }
    }

    fn tell(&self, msg: Msg) -> Result<(), Stop> {
        self.still_wanted()?;
        (self.tell)(msg);
        Ok(())
    }

    fn pause(&self) -> Result<(), Stop> {
        let end = Instant::now() + self.every;
        loop {
            self.still_wanted()?;
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(());
            }
            thread::sleep(left.min(Duration::from_millis(200)));
        }
    }

    fn sign_in(&self) -> Result<String, Stop> {
        if DEMO {
            return failed("Signing in is not part of the demo.");
        }
        let v = match Call::post("apis", format!("{SERVICE}/v1/login/create"), json!({})).json() {
            Ok(v) => v,
            Err(e) => return failed(format!("Quick Login could not start. {}", e.text)),
        };
        let Some(code) = filled(&v["code"]) else { return failed("Roblox sent no code. Please try again.") };
        let Some(key) = filled(&v["privateKey"]) else {
            return failed("Roblox sent a code that can't be used. Please try again.");
        };
        // Without the picture the code can still be typed.
        let path = filled(&v["imagePath"]).filter(|path| path.starts_with('/'));
        let picture = path.and_then(|path| Call::get("apis", format!("{SERVICE}{path}")).bytes(64 << 10).ok());
        self.tell(Msg::LoginCode { code: code.clone(), picture })?;

        self.wait_for_approval(&code, &key)?;
        self.still_wanted()?;
        let body = json!({ "ctype": "AuthToken", "cvalue": code, "password": key });
        match Call::post("auth", "v2/login", body).send() {
            Ok(answer) => session_in(&answer.all("set-cookie"))
                .ok_or_else(|| Stop::Failed("You approved the sign-in, but Roblox sent no session. Please try again.".to_owned())),
            Err(e) => failed(format!("The sign-in was approved but did not work. {}", e.text)),
        }
    }

    fn wait_for_approval(&self, code: &str, key: &str) -> Result<(), Stop> {
        loop {
            self.pause()?;
            let body = json!({ "code": code, "privateKey": key });
            match read_status(Call::post("apis", format!("{SERVICE}/v1/login/status"), body).json()) {
                Status::Approved => return Ok(()),
                Status::Refused => return failed("The sign-in was declined on the other device. Press New code to try again."),
                Status::RunOut => return failed("This code has run out. Press New code to get another one."),
                Status::Typed(by) => self.tell(Msg::CodeTyped { code: code.to_owned(), by })?,
                Status::Waiting => {}
            }
        }
    }
}

#[derive(Debug, PartialEq)]
enum Status {
    Approved,
    Refused,
    RunOut,
    /// Somebody typed the code and has yet to approve it: who, if Roblox says so.
    Typed(Option<String>),
    /// Nothing has happened, or there is a passing problem. Both are worth another question.
    Waiting,
}

fn read_status(answer: Result<Value, Fail>) -> Status {
    match answer {
        Ok(v) => match str_of(&v["status"]).as_str() {
            "Validated" => Status::Approved,
            "Cancelled" => Status::Refused,
            "UserLinked" => Status::Typed(filled(&v["accountName"])),
            _ => Status::Waiting,
        },
        Err(Fail { code: 400 | 404, .. }) => Status::RunOut,
        Err(_) => Status::Waiting,
    }
}

/// The new session among the cookies of an answer. An empty one is a deletion.
fn session_in(cookies: &[&str]) -> Option<String> {
    cookies.iter().find_map(|cookie| {
        let (name, value) = cookie.split(';').next()?.split_once('=')?;
        let value = value.trim();
        (name.trim() == ".ROBLOSECURITY" && !value.is_empty()).then(|| value.to_owned())
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::{channel, Receiver};
    use std::sync::Mutex;

    use super::super::http::{fake, lock};
    use super::*;

    #[test]
    fn the_session_is_found_among_the_cookies() {
        for (cookies, session) in [
            (&["GuestData=1; path=/", ".ROBLOSECURITY=abc123; domain=.roblox.com; HttpOnly"][..], Some("abc123")),
            (&["  .ROBLOSECURITY= abc ; path=/"], Some("abc")),
            (&[".ROBLOSECURITY=; expires=Thu, 01 Jan 1970"], None),
            (&[".ROBLOSECURITY=; path=/", ".ROBLOSECURITY=new; path=/"], Some("new")),
            (&["X.ROBLOSECURITY=abc"], None),
            (&[], None),
            (&[".ROBLOSECURITY=_|WARNING:-DO-NOT-SHARE: text.|_A=b-C; path=/"], Some("_|WARNING:-DO-NOT-SHARE: text.|_A=b-C")),
        ] {
            assert_eq!(session_in(cookies).as_deref(), session);
        }
    }

    #[test]
    fn a_status_is_judged_by_code_and_not_by_words() {
        let refused = |code| read_status(Err(Fail { code, text: "says nothing about 400 or 404".to_owned() }));
        assert_eq!([refused(400), refused(404)], [Status::RunOut, Status::RunOut]);
        assert_eq!([refused(0), refused(429), refused(500)], [Status::Waiting, Status::Waiting, Status::Waiting]);
        let says = |v: Value| read_status(Ok(v));
        assert_eq!(says(json!({ "status": "Validated" })), Status::Approved);
        assert_eq!(says(json!({ "status": "validated" })), Status::Waiting, "a word like it");
        assert_eq!(says(json!({ "status": "Cancelled" })), Status::Refused);
        let linked = json!({ "status": "UserLinked", "accountName": "mika" });
        assert_eq!(says(linked), Status::Typed(Some("mika".to_owned())));
        assert_eq!(says(json!({ "status": "UserLinked", "accountName": null })), Status::Typed(None));
        assert_eq!(says(json!({ "status": "Created", "accountName": null })), Status::Waiting);
        assert_eq!(says(json!("text")), Status::Waiting);
    }

    /// Only one test may play Roblox's sign-in service at a time.
    static SERVICE_FREE: Mutex<()> = Mutex::new(());

    /// Answers a whole sign-in. `statuses` come one after the other; `logins` counts sign-ins.
    fn service(statuses: &'static [(u16, &'static str)], logins: Arc<AtomicUsize>) -> fake::Answers {
        let asked = AtomicUsize::new(0);
        fake::answers(move |a| match a.url {
            "https://apis.roblox.com/auth-token-service/v1/login/create" => {
                fake::ok(json!({ "code": "ABC123", "privateKey": "secret-key", "imagePath": "/v1/qr?x" }))
            }
            "https://apis.roblox.com/auth-token-service/v1/qr?x" => Some(ureq::Response::new(200, "OK", "picture")),
            "https://apis.roblox.com/auth-token-service/v1/login/status" => {
                assert_eq!(a.body, json!({ "code": "ABC123", "privateKey": "secret-key" }));
                match statuses[asked.fetch_add(1, Ordering::SeqCst).min(statuses.len() - 1)] {
                    (200, body) => Some(ureq::Response::new(200, "OK", body)),
                    (code, body) => fake::refuse(code, body),
                }
            }
            "https://auth.roblox.com/v2/login" => {
                assert_eq!(a.body, json!({ "ctype": "AuthToken", "cvalue": "ABC123", "password": "secret-key" }));
                logins.fetch_add(1, Ordering::SeqCst);
                Some("HTTP/1.1 200 OK\r\nSet-Cookie: .ROBLOSECURITY=the-session; path=/\r\n\r\n{}".parse())
            }
            _ => None,
        })
    }

    /// The sign-in, what keeps it going, and what it says.
    fn login(every: Duration) -> (Login<impl Fn(Msg) + Send>, Arc<()>, Receiver<Msg>) {
        let ((tx, rx), wanted) = (channel(), Arc::new(()));
        (Login { tell: move |msg| drop(tx.send(msg)), wanted: Arc::downgrade(&wanted), every }, wanted, rx)
    }

    fn heard(rx: &Receiver<Msg>) -> Vec<String> {
        let text = |msg| match msg {
            Msg::LoginCode { code, picture } => format!("{code} {:?}", picture.map(|b| b.len())),
            Msg::CodeTyped { code, by } => format!("{code} typed by {by:?}"),
            Msg::SignedIn(Ok(session)) => format!("signed in: {session}"),
            Msg::SignedIn(Err(why)) => why,
            _ => "something else".to_owned(),
        };
        rx.try_iter().map(text).collect()
    }

    #[test]
    fn a_sign_in_runs_from_code_to_session() {
        let _only = lock(&SERVICE_FREE);
        let (login, _wanted, rx) = login(Duration::ZERO);
        if DEMO {
            login.run();
            assert_eq!(heard(&rx), ["Signing in is not part of the demo."]);
            return;
        }
        let logins = Arc::default();
        let _a = service(
            &[
                (200, r#"{"status":"Created"}"#), (500, ""), (429, ""), (200, "<html>"),
                (200, r#"{"status":"UserLinked","accountName":"mika"}"#), (200, r#"{"status":"Validated"}"#),
            ],
            logins,
        );
        login.run();
        assert_eq!(heard(&rx), ["ABC123 Some(7)", "ABC123 typed by Some(\"mika\")", "signed in: the-session"]);
    }

    #[test]
    fn a_code_ends_when_it_runs_out_or_is_declined() {
        if DEMO {
            return;
        }
        let _only = lock(&SERVICE_FREE);
        for (statuses, words) in [
            (&[(400, r#"{"errors":[{"message":"CodeInvalid"}]}"#)][..], "New code"),
            (&[(404, "")], "run out"),
            (&[(200, r#"{"status":"Cancelled"}"#)], "declined"),
        ] {
            let logins: Arc<AtomicUsize> = Arc::default();
            let _a = service(statuses, logins.clone());
            let (login, _wanted, rx) = login(Duration::ZERO);
            login.run();
            let last = heard(&rx).pop().unwrap();
            assert!(last.contains(words) && !last.contains("secret-key"), "{last}");
            assert_eq!(logins.load(Ordering::SeqCst), 0);
        }
        let (login, _wanted, rx) = login(Duration::ZERO);
        login.run();
        assert!(heard(&rx)[0].starts_with("Quick Login could not start."), "offline");
    }

    #[test]
    fn nobody_is_signed_in_after_a_cancel() {
        if DEMO {
            return;
        }
        let _only = lock(&SERVICE_FREE);
        // Cancelled before anything, between approval and sign-in, and during the sign-in itself.
        for (moment, said) in [("create", 0), ("status", 1), ("v2/login", 1)] {
            let logins: Arc<AtomicUsize> = Arc::default();
            let (login, wanted, rx) = login(Duration::ZERO);
            let wanted = Mutex::new(Some(wanted));
            let _first = fake::answers(move |a| {
                if a.url.ends_with(moment) {
                    *lock(&wanted) = None;
                }
                None
            });
            let _a = service(&[(200, r#"{"status":"Validated"}"#)], logins.clone());
            login.run();
            assert_eq!(heard(&rx).len(), said, "{moment}");
            assert_eq!(logins.load(Ordering::SeqCst), usize::from(moment == "v2/login"));
        }

        // While it waits, it notices quickly.
        let _a = service(&[(200, r#"{"status":"Created"}"#)], Arc::default());
        let (login, wanted, rx) = login(Duration::from_secs(60));
        let (begin, thread) = (Instant::now(), thread::spawn(move || login.run()));
        thread::sleep(Duration::from_millis(50));
        drop(wanted);
        thread.join().unwrap();
        assert!(begin.elapsed() < Duration::from_secs(5));
        assert_eq!(heard(&rx), ["ABC123 Some(7)"]);
    }
}
