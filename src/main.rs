// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The start of DXMproject. One program file does four jobs, and the command line says which: put a
//! downloaded update in place, show the updater, start a Roblox link from the website, or be the
//! launcher itself.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod app;
mod auth;
mod avatar_3d;
mod avatar_gpu;
mod cache;
mod discord_rpc;
mod fastflags;
mod graphics;
mod images;
mod layout;
mod overlay;
mod pace;
mod roblox_process;
mod robux;
mod servers;
mod shop;
mod studio;
mod telemetry;
mod theme;
mod tray;
mod types;
mod ui;
mod updater;
mod video_preview;
mod wardrobe;

use std::ptr::null_mut;
use std::thread;

use eframe::egui;
use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK, MB_SETFOREGROUND};

use app::{DxmApp, StartupArt, DEMO};

const NAME: &str = "DXMproject";
const ROBLOX_LINK: &str = "roblox-player:";

enum Job {
    /// Nothing is left to do.
    Done,
    Updater(updater::Order),
    Link(String),
    Launcher { in_tray: bool },
}

/// What `choose_job` asks of the rest of the program, so that tests can answer instead.
trait Pc {
    /// Puts a downloaded update in place, if that is what the arguments are for.
    fn quiet_update(&mut self, args: &[String]) -> bool;
    fn updater(&mut self, args: &[String]) -> Option<updater::Order>;
    fn remove_old_updates(&mut self);
    /// True if the tray is switched on.
    fn read_settings(&mut self) -> bool;
    fn is_already_running(&mut self) -> bool;
    fn focus_running(&mut self) -> bool;
}

/// The order matters. Updates run while the old program is still ending, and need the files that
/// the clean-up removes. A link starts its game even while another copy is open, and leaves that
/// copy alone. That copy is asked before there is a window, which makes a second start instant.
fn choose_job(args: &[String], demo: bool, pc: &mut impl Pc) -> Job {
    if pc.quiet_update(args) {
        return Job::Done;
    }
    if let Some(update) = pc.updater(args) {
        return Job::Updater(update);
    }
    pc.remove_old_updates();
    if let Some(link) = args.get(1).filter(|arg| arg.starts_with(ROBLOX_LINK)) {
        return Job::Link(link.clone());
    }
    if !pc.read_settings() || demo {
        // The demo has no icon to bring a hidden window back with, and is no second copy.
        return Job::Launcher { in_tray: false };
    }
    let in_tray = tray::should_start_in_tray(args, true);
    // Starting into the tray should not bring up a window, not even one that is there already.
    let taken = if in_tray { pc.is_already_running() } else { pc.focus_running() };
    if taken { Job::Done } else { Job::Launcher { in_tray } }
}

/// The real one. Remembers what else is needed from the settings, which are read once.
#[derive(Default)]
struct ThisPc {
    native_frame: bool,
}

impl Pc for ThisPc {
    fn quiet_update(&mut self, args: &[String]) -> bool {
        updater::swap_if_told(args)
    }

    fn updater(&mut self, args: &[String]) -> Option<updater::Order> {
        updater::Order::read(args)
    }

    fn remove_old_updates(&mut self) {
        updater::cleanup_old_binary();
    }

    fn read_settings(&mut self) -> bool {
        let settings = auth::load_settings();
        self.native_frame = settings.native_frame;
        settings.tray.on
    }

    fn is_already_running(&mut self) -> bool {
        tray::is_already_running()
    }

    fn focus_running(&mut self) -> bool {
        tray::try_focus_existing_instance()
    }
}

fn main() -> eframe::Result<()> {
    graphics::write_down_crashes();
    // `env::args` would panic on text that isn't valid Unicode.
    let args: Vec<String> = std::env::args_os().map(|arg| arg.to_string_lossy().into_owned()).collect();
    let mut pc = ThisPc::default();
    let result = match choose_job(&args, DEMO, &mut pc) {
        Job::Done => Ok(()),
        Job::Updater(update) => updater::run_updater_window(update),
        Job::Link(link) => {
            start_link(&link);
            Ok(())
        }
        Job::Launcher { in_tray } => open_launcher(&args, in_tray, pc.native_frame),
    };
    result.inspect_err(|e| auth::log(&format!("DXMproject ended with an error: {e}")))
}

/// The link holds a login ticket, so it is never shown or logged.
fn start_link(link: &str) {
    let Err(e) = roblox_process::launch_from_uri(link, false) else { return };
    auth::log(&format!("Couldn't start Roblox from a link: {e}"));
    let (text, title) = (tray::wide_nul(&format!("Roblox couldn't be started.\n\n{e}")), tray::wide_nul(NAME));
    unsafe { MessageBoxW(null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR | MB_SETFOREGROUND) };
}

fn window_options(in_tray: bool, native_frame: bool) -> eframe::NativeOptions {
    let viewport = egui::ViewportBuilder::default()
        .with_title(NAME)
        .with_inner_size([1200.0, 780.0])
        .with_min_inner_size([760.0, 520.0])
        .with_decorations(native_frame)
        .with_visible(!in_tray);
    eframe::NativeOptions { viewport: graphics::with_logo(viewport), ..Default::default() }
}

fn open_launcher(args: &[String], in_tray: bool, native_frame: bool) -> eframe::Result<()> {
    // Pictures and fonts are unpacked while the window and the graphics start.
    let mut art = thread::Builder::new().spawn(StartupArt::load).ok();
    graphics::open_window(window_options(in_tray, native_frame), args, move |cc| {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        ui::frame::round_corners(cc);
        // Gone when this is the second attempt, with another renderer.
        let art = art.take().and_then(|thread| thread.join().ok()).unwrap_or_else(StartupArt::load);
        DxmApp::new(cc, in_tray, art)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Default)]
    struct Fake {
        tray_off: bool,
        running: bool,
        demo: bool,
    }

    struct Asked(Fake, Vec<&'static str>);

    impl Pc for Asked {
        fn quiet_update(&mut self, args: &[String]) -> bool {
            self.1.push("quiet");
            args.len() >= 4 && args[1] == "--quiet-apply"
        }

        fn updater(&mut self, args: &[String]) -> Option<updater::Order> {
            self.1.push("updater");
            updater::Order::read(args)
        }

        fn remove_old_updates(&mut self) {
            self.1.push("clean");
        }

        fn read_settings(&mut self) -> bool {
            self.1.push("settings");
            !self.0.tray_off
        }

        fn is_already_running(&mut self) -> bool {
            self.1.push("look");
            self.0.running
        }

        fn focus_running(&mut self) -> bool {
            self.1.push("focus");
            self.0.running
        }
    }

    /// What a command line leads to, and everything that was asked on the way.
    fn start(line: &str, fake: Fake) -> (String, String) {
        let args: Vec<String> = std::iter::once("DXMproject.exe").chain(line.split_whitespace()).map(String::from).collect();
        let mut pc = Asked(fake, Vec::new());
        let job = match choose_job(&args, fake.demo, &mut pc) {
            Job::Done => "done".to_owned(),
            Job::Updater(update) => format!("update to {}", update.to),
            Job::Link(link) => link,
            Job::Launcher { in_tray: true } => "tray".to_owned(),
            Job::Launcher { in_tray: false } => "window".to_owned(),
        };
        (job, pc.1.join(" "))
    }

    #[test]
    fn the_command_line_says_which_job_it_is() {
        for (line, job) in [
            ("", "window"),
            ("--tray", "tray"),
            ("--unknown --START-MINIMIZED", "tray"),
            ("--renderer warp", "window"),
            ("roblox-player:1+launchmode:play", "roblox-player:1+launchmode:play"),
            ("--tray roblox-player:1+launchmode:play", "tray"),
            ("ROBLOX-PLAYER:1", "window"),
            ("--updater", "window"),
            ("--updater a.exe 1.0.0 1.1.0 https://example.com/a.exe 1 00", "update to 1.1.0"),
            ("--tray --updater a.exe 1.0.0 1.1.0 https://example.com/a.exe 1 00", "tray"),
            ("--quiet-apply a.exe b.exe", "done"),
            ("--quiet-apply a.exe", "window"),
        ] {
            assert_eq!(start(line, Fake::default()).0, job, "{line}");
        }
    }

    #[test]
    fn each_job_only_touches_what_it_needs() {
        let running = Fake { running: true, ..Default::default() };
        let asked = |line| start(line, running).1;
        assert_eq!(asked("--quiet-apply a.exe b.exe"), "quiet");
        assert_eq!(asked("--updater a.exe 1.0.0 1.1.0 https://example.com/a.exe 1 00"), "quiet updater");
        assert_eq!(asked("roblox-player:1"), "quiet updater clean");
        assert_eq!(asked(""), "quiet updater clean settings focus");
        assert_eq!(asked("--tray"), "quiet updater clean settings look");
    }

    #[test]
    fn a_second_start_ends_when_the_tray_is_on() {
        let running = Fake { running: true, ..Default::default() };
        assert_eq!(start("", running).0, "done");
        assert_eq!(start("--tray", running).0, "done");
        let off = Fake { tray_off: true, ..running };
        for line in ["", "--tray"] {
            assert_eq!(start(line, off), ("window".to_owned(), "quiet updater clean settings".to_owned()));
        }
    }

    #[test]
    fn the_demo_always_opens_its_own_window() {
        let demo = Fake { demo: true, running: true, ..Default::default() };
        for line in ["", "--tray"] {
            // The settings also say what kind of frame the window gets.
            assert_eq!(start(line, demo), ("window".to_owned(), "quiet updater clean settings".to_owned()));
        }
    }

    #[test]
    fn the_window_is_set_up_for_its_start() {
        let normal = window_options(false, false).viewport;
        assert_eq!(normal.title.as_deref(), Some("DXMproject"));
        assert_eq!(normal.inner_size, Some(egui::vec2(1200.0, 780.0)));
        assert_eq!(normal.min_inner_size, Some(egui::vec2(760.0, 520.0)));
        assert_eq!((normal.visible, normal.decorations), (Some(true), Some(false)));
        assert!(normal.icon.is_some());
        let hidden = window_options(true, true).viewport;
        assert_eq!((hidden.visible, hidden.decorations), (Some(false), Some(true)));
    }
}
