// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Starting a game: a ticket from Roblox, the link made of it, and the player started with that.
//!
//! A ticket signs the account in, so neither it nor the link may ever show up in a text or the log.

use std::io;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::json;
use windows_sys::Win32::System::Threading::NORMAL_PRIORITY_CLASS;

use super::{close_tray_roblox_processes, find_player, links, now_unix_ms};
use crate::api::{enc, Call, SITE};
use crate::app::DEMO;
use crate::auth::{load_settings, log};
use crate::fastflags::{load_fastflags, sync_client_fastflags};

const IN_DEMO: &str = "The demo does not start Roblox";

/// Which server of a place to join, and who picks it.
#[derive(Clone, PartialEq, Debug)]
pub enum Seat {
    /// Roblox does.
    Any,
    /// This one, by its job id.
    Server(String),
    /// The private one this code from a link leads to.
    Private(String),
    /// Roblox does, and the game is told this. It reads it as `Player:GetJoinData().LaunchData`.
    Telling(String),
}

impl Seat {
    /// Without the spaces that come along when something is pasted. What is empty then leaves the
    /// choice to Roblox.
    fn tidy(self) -> Self {
        match self {
            Self::Server(name) | Self::Private(name) if name.trim().is_empty() => Self::Any,
            Self::Server(job) => Self::Server(job.trim().to_owned()),
            Self::Private(code) => Self::Private(code.trim().to_owned()),
            other => other,
        }
    }

    /// What the app says while it starts. It looks for "Joining" and "Launching" in here later on.
    fn status(&self) -> &'static str {
        match self {
            Self::Any => "Launching Roblox (signed in)...",
            Self::Server(_) => "Joining selected server...",
            Self::Private(_) => "Joining private server...",
            Self::Telling(_) => "Launching the shop on Roblox...",
        }
    }

    /// Where the player asks for its server.
    fn address(&self, place: u64) -> String {
        let (request, which) = match self {
            Self::Any => ("RequestGame", String::new()),
            Self::Telling(what) => ("RequestGame", format!("&launchData={}", enc(what))),
            Self::Server(job) => ("RequestGameJob", format!("&gameId={}", enc(job))),
            Self::Private(code) => ("RequestPrivateGame", format!("&linkCode={}", enc(code))),
        };
        format!(
            "https://assetgame.roblox.com/game/PlaceLauncher.ashx?request={request}&browserTrackerId=0\
             &placeId={place}{which}&isPlayTogetherGame=false"
        )
    }
}

fn link(ticket: &str, at_ms: u64, address: &str) -> String {
    format!(
        "roblox-player:1+launchmode:play+gameinfo:{ticket}+launchtime:{at_ms}+placelauncherurl:{}\
         +robloxLocale:en_us+gameLocale:en_us",
        enc(address)
    )
}

/// Good for one start within a short time, so it is asked for right before that.
fn ticket(cookie: &str) -> Result<String, String> {
    // Without a page it seems to come from, Roblox says no.
    let answer = Call::post("auth", "v1/authentication-ticket", json!({})).account(cookie).from_page(SITE).send()?;
    let ticket = answer.header("rbx-authentication-ticket").filter(|t| !t.is_empty());
    ticket.map(str::to_owned).ok_or_else(|| "Your Roblox session has run out. Please sign in again".to_owned())
}

/// Starts the player in the name of an account. Gives a line to show. Blocking: call it from a
/// worker thread.
pub fn start_game(place: u64, seat: Seat, cookie: &str) -> Result<String, String> {
    if DEMO {
        return Err(IN_DEMO.to_owned());
    }
    let (ticket, seat) = (ticket(cookie)?, seat.tidy());
    launch_from_uri(&link(&ticket, now_unix_ms(), &seat.address(place)), true)?;
    Ok(seat.status().to_owned())
}

/// Writes the saved FastFlags and this frame limit to the client. `None`: no limit of ours.
pub fn apply_fps_setting(target_fps: Option<u32>) -> Result<(), String> {
    if DEMO {
        return Ok(());
    }
    sync_client_fastflags(&load_fastflags(), target_fps, &[])
}

/// Starts the client with a `roblox-player:` link, whether it is ours or came from the browser.
pub fn launch_from_uri(link: &str, tidy_first: bool) -> Result<(), String> {
    if DEMO {
        return Err(IN_DEMO.to_owned());
    }
    let settings = load_settings();
    // The client reads them only while starting, and an update of Roblox leaves them behind. The
    // game should start even without them.
    if let Err(e) = apply_fps_setting(settings.fps) {
        log(&format!("FastFlags not written before the start: {e}"));
    }
    // A player waiting in the tray can swallow the start of a new one.
    if tidy_first && settings.close_roblox && close_tray_roblox_processes() > 0 {
        std::thread::sleep(Duration::from_millis(100));
    }
    let run = |player: &Path| {
        // Without the flag it would inherit the lower priority of a DXMproject with a CPU limit.
        Command::new(player).arg(link).creation_flags(NORMAL_PRIORITY_CLASS).spawn().map(drop)
    };
    // The error of `open` can contain the whole link, so only its success counts.
    let through_windows = || open::that(link).is_ok();
    start(find_player(), run, (!links::lead_here()).then_some(through_windows))
}

/// Starts the player itself, or else asks Windows to open the link. There is no asking when Windows
/// would hand the link straight back to this app: that would go round in circles for ever.
fn start(
    player: Option<PathBuf>,
    run: impl FnOnce(&Path) -> io::Result<()>,
    through_windows: Option<impl FnOnce() -> bool>,
) -> Result<(), String> {
    let mut why = match player.as_deref().map(run) {
        Some(Ok(())) => return Ok(()),
        Some(Err(e)) => format!("Roblox could not be started ({e})"),
        None => "Roblox was not found on this PC".to_owned(),
    };
    if let Some(open) = through_windows {
        if open() {
            return Ok(());
        }
        why += ", and Windows could not open the link either";
    }
    Err(format!("{why}. Install Roblox from roblox.com and try again"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const ADDRESS: &str = "https://assetgame.roblox.com/game/PlaceLauncher.ashx?request=";

    #[test]
    fn the_address_names_the_server() {
        let address = |seat: Seat| seat.tidy().address(1818).strip_prefix(ADDRESS).unwrap().to_owned();
        let public = "RequestGame&browserTrackerId=0&placeId=1818&isPlayTogetherGame=false";
        let private = "RequestPrivateGame&browserTrackerId=0&placeId=1818&linkCode=vip%2B1&isPlayTogetherGame=false";
        for nobody_chose in [Seat::Any, Seat::Server("  ".into()), Seat::Private("".into())] {
            assert_eq!(address(nobody_chose), public);
        }
        let job = "RequestGameJob&browserTrackerId=0&placeId=1818&gameId=job-1&isPlayTogetherGame=false";
        assert_eq!([" job-1 ", "job-1"].map(|id| address(Seat::Server(id.into()))), [job; 2]);
        assert_eq!(["vip+1", " vip+1 "].map(|code| address(Seat::Private(code.into()))), [private; 2]);
        let told = "RequestGame&browserTrackerId=0&placeId=1818&launchData=a71&isPlayTogetherGame=false";
        assert_eq!(address(Seat::Telling("a71".into())), told);
    }

    #[test]
    fn the_link_carries_ticket_time_and_address() {
        let made = |seat: Seat| link("TICKET", 1_767_225_600_000, &seat.address(1818));
        let expected = |request: &str, which: &str| {
            format!(
                "roblox-player:1+launchmode:play+gameinfo:TICKET+launchtime:1767225600000+placelauncherurl:\
                 https%3A%2F%2Fassetgame.roblox.com%2Fgame%2FPlaceLauncher.ashx%3Frequest%3D{request}\
                 %26browserTrackerId%3D0%26placeId%3D1818{which}%26isPlayTogetherGame%3Dfalse\
                 +robloxLocale:en_us+gameLocale:en_us"
            )
        };
        assert_eq!(made(Seat::Any), expected("RequestGame", ""));
        let job = "cf9da149-3ee6-4b1a-9a55-0c2f5d1e7a10";
        assert_eq!(made(Seat::Server(job.into())), expected("RequestGameJob", &format!("%26gameId%3D{job}")));
        // The code is encoded twice: for the address, and with it for the link.
        assert_eq!(made(Seat::Private("vip+1".into())), expected("RequestPrivateGame", "%26linkCode%3Dvip%252B1"));
    }

    #[test]
    fn the_status_tells_what_is_being_joined() {
        assert_eq!(Seat::Private("code".into()).tidy().status(), "Joining private server...");
        assert_eq!(Seat::Server("job".into()).tidy().status(), "Joining selected server...");
        assert_eq!(Seat::Server("".into()).tidy().status(), "Launching Roblox (signed in)...");
    }

    #[test]
    fn a_link_is_never_handed_back_to_this_app() {
        let (ran, asked) = (Cell::new(0), Cell::new(0));
        let works = |_: &Path| Ok(ran.set(ran.get() + 1));
        let broken = |_: &Path| Err(io::Error::from(io::ErrorKind::PermissionDenied));
        let windows = |opens: bool| {
            let asked = &asked;
            move || {
                asked.set(asked.get() + 1);
                opens
            }
        };
        let player = || Some(PathBuf::from("player"));

        assert_eq!(start(player(), works, Some(windows(true))), Ok(()));
        assert_eq!((ran.get(), asked.get()), (1, 0), "the player alone is enough");
        assert_eq!(start(None, works, Some(windows(true))), Ok(()));
        assert_eq!(start(player(), broken, Some(windows(true))), Ok(()));
        assert_eq!((ran.get(), asked.get()), (1, 2));

        // Links come to this app, so Windows must not be asked.
        let nobody = None::<fn() -> bool>;
        assert!(start(None, works, nobody).unwrap_err().starts_with("Roblox was not found on this PC."));
        assert!(start(player(), broken, nobody).unwrap_err().starts_with("Roblox could not be started ("));
        let both = start(None, works, Some(windows(false))).unwrap_err();
        assert!(both.contains("not found") && both.contains("either") && both.contains("roblox.com"));
    }
}
