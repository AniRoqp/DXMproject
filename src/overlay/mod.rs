// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The strip of numbers over the game: FPS, CPU, GPU and RAM.
//!
//! It is a click-through window of its own, so nothing is loaded into Roblox and its memory is
//! never read. The thread sleeps until Roblox comes to the front, then wakes once a second.

mod paint;
mod sample;

use std::mem::zeroed;
use std::ptr::{null, null_mut};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForWindow, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use paint::{Cell, Painter};
use sample::{Meter, Reading};

use crate::tray::wide_nul;

pub const HOTKEY: &str = "Ctrl + Shift + O";

const WM_APPLY: u32 = WM_APP + 1;
const WM_FRONT: u32 = WM_APP + 2;
const HOTKEY_ID: i32 = 1;
const EVERY_MS: u32 = 1000;
/// Rates need two samples; the first number should not take a whole second to appear.
const FIRST_MS: u32 = 400;
const PREVIEW: Duration = Duration::from_secs(4);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Spot {
    TopLeft,
    #[default]
    Top,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Spot {
    /// Value, name in settings.json, label.
    pub const ALL: [(Self, &'static str, &'static str); 5] = [
        (Self::TopLeft, "top_left", "Top left"),
        (Self::Top, "top", "Top"),
        (Self::TopRight, "top_right", "Top right"),
        (Self::BottomLeft, "bottom_left", "Bottom left"),
        (Self::BottomRight, "bottom_right", "Bottom right"),
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| s.0 == self).unwrap_or(0)
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct OverlayConfig {
    pub on: bool,
    pub fps: bool,
    pub cpu: bool,
    pub gpu: bool,
    pub ram: bool,
    pub ping: bool,
    pub spot: Spot,
    /// On top of Roblox Studio as well.
    pub studio: bool,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self { on: true, fps: true, cpu: true, gpu: true, ram: true, ping: true, spot: Spot::Top, studio: false }
    }
}

impl OverlayConfig {
    pub fn from_json(v: &Value) -> Self {
        let def = Self::default();
        let flag = |key: &str, or: bool| v[key].as_bool().unwrap_or(or);
        Self {
            on: flag("on", def.on),
            fps: flag("fps", def.fps),
            cpu: flag("cpu", def.cpu),
            gpu: flag("gpu", def.gpu),
            ram: flag("ram", def.ram),
            ping: flag("ping", def.ping),
            spot: Spot::ALL
                .iter()
                .find(|s| v["spot"].as_str() == Some(s.1))
                .map_or(def.spot, |s| s.0),
            studio: flag("studio", def.studio),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "on": self.on,
            "fps": self.fps,
            "cpu": self.cpu,
            "gpu": self.gpu,
            "ram": self.ram,
            "ping": self.ping,
            "spot": Spot::ALL[self.spot.index()].1,
            "studio": self.studio,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stat {
    /// Frames per second.
    Fps,
    /// Percent of all cores.
    Cpu,
    /// Percent of the busiest part of the graphics card.
    Gpu,
    /// Percent of installed memory.
    Ram,
    /// Milliseconds to the data centre of the server being played on.
    Ping,
}

/// Decides the colour of a number: white, yellow or red.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Good,
    Warn,
    Bad,
}

/// How worrying a reading is.
fn level(stat: Stat, value: f32) -> Level {
    // TODO(human): set the limits that matter to you. These work as they are. FPS is the odd one
    // out: low is bad. A busy GPU is normal in games, so it only ever warns here.
    match stat {
        Stat::Fps if value < 30.0 => Level::Bad,
        Stat::Fps if value < 55.0 => Level::Warn,
        Stat::Cpu if value >= 95.0 => Level::Bad,
        Stat::Cpu if value >= 85.0 => Level::Warn,
        Stat::Gpu if value >= 98.0 => Level::Warn,
        Stat::Ram if value >= 93.0 => Level::Bad,
        Stat::Ram if value >= 85.0 => Level::Warn,
        Stat::Ping if value >= 250.0 => Level::Bad,
        Stat::Ping if value >= 130.0 => Level::Warn,
        _ => Level::Good,
    }
}

fn cells(config: &OverlayConfig, r: &Reading) -> Vec<Cell> {
    let cell = |stat, label, widest, value: Option<f32>, text: String| Cell {
        label,
        widest,
        level: value.map_or(Level::Good, |v| level(stat, v)),
        text: if value.is_some() { text } else { "--".to_owned() },
    };
    let pct = |v: Option<f32>| format!("{:.0}%", v.unwrap_or(0.0));
    let mut out = Vec::new();
    if config.fps {
        out.push(cell(Stat::Fps, "FPS", "888", r.fps, format!("{:.0}", r.fps.unwrap_or(0.0))));
    }
    if config.cpu {
        out.push(cell(Stat::Cpu, "CPU", "88%", r.cpu, pct(r.cpu)));
    }
    if config.gpu {
        out.push(cell(Stat::Gpu, "GPU", "88%", r.gpu, pct(r.gpu)));
    }
    if config.ram {
        out.push(cell(Stat::Ram, "RAM", "88.8 GB", r.ram_pct, format!("{:.1} GB", r.ram_gb)));
    }
    if config.ping {
        out.push(cell(Stat::Ping, "PING", "888 ms", r.ping, format!("{:.0} ms", r.ping.unwrap_or(0.0))));
    }
    out
}

/// Top-left corner of a strip of `size` inside the game's picture.
fn place(area: RECT, size: (i32, i32), spot: Spot, scale: f32) -> (i32, i32) {
    let gap = (10.0 * scale).round() as i32;
    // Roblox keeps its menu and chat buttons in the top left corner.
    let below_buttons = (64.0 * scale).round() as i32;
    let (left, right) = (area.left + gap, area.right - size.0 - gap);
    let (top, bottom) = (area.top + gap, area.bottom - size.1 - gap);
    match spot {
        Spot::TopLeft => (left, area.top + below_buttons),
        Spot::Top => ((area.left + area.right - size.0) / 2, top),
        Spot::TopRight => (right, top),
        Spot::BottomLeft => (left, bottom),
        Spot::BottomRight => (right, bottom),
    }
}

struct Request {
    config: OverlayConfig,
    preview: bool,
}

/// Owns the overlay's thread, which only exists while the overlay is turned on.
pub struct Overlay {
    request: Arc<Mutex<Request>>,
    thread: Option<(u32, JoinHandle<()>)>,
}

impl Overlay {
    pub fn new(config: &OverlayConfig) -> Self {
        let request = Request { config: config.clone(), preview: false };
        let mut overlay = Self { request: Arc::new(Mutex::new(request)), thread: None };
        overlay.apply(config, false);
        overlay
    }

    /// `preview` shows the strip over this app for a moment, when no game is in front.
    pub fn apply(&mut self, config: &OverlayConfig, preview: bool) {
        if !config.on {
            self.shutdown();
            return;
        }
        *self.request.lock().unwrap_or_else(PoisonError::into_inner) =
            Request { config: config.clone(), preview };
        if self.thread.is_none() {
            let (ready, started) = sync_channel(1);
            let request = Arc::clone(&self.request);
            let thread = std::thread::Builder::new()
                .name("dxmproject-overlay".to_owned())
                .spawn(move || run(&request, &ready));
            self.thread = thread.ok().and_then(|t| Some((started.recv().ok()?, t)));
        }
        if let Some((id, _)) = &self.thread {
            unsafe { PostThreadMessageW(*id, WM_APPLY, 0, 0) };
        }
    }

    pub fn shutdown(&mut self) {
        if let Some((id, thread)) = self.thread.take() {
            unsafe { PostThreadMessageW(id, WM_QUIT, 0, 0) };
            let _ = thread.join();
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.shutdown();
    }
}

unsafe extern "system" fn on_front(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    unsafe { PostThreadMessageW(GetCurrentThreadId(), WM_FRONT, 0, 0) };
}

/// Everything arrives as a message to this thread, so no window procedure shares its state.
fn run(request: &Mutex<Request>, ready: &SyncSender<u32>) {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut msg: MSG = zeroed();
        // Creates the message queue, so that nothing posted after `ready` is lost.
        PeekMessageW(&mut msg, null_mut(), WM_USER, WM_USER, PM_NOREMOVE);
        let _ = ready.send(GetCurrentThreadId());

        let (module, class) = (GetModuleHandleW(null()), wide_nul("DXMprojectOverlay"));
        let wc = WNDCLASSW {
            lpfnWndProc: Some(DefWindowProcW),
            hInstance: module,
            lpszClassName: class.as_ptr(),
            ..zeroed()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class.as_ptr(),
            wide_nul("DXMproject overlay").as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            null_mut(),
            Some(on_front),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        let mut hud = Hud::new(hwnd);
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if !msg.hwnd.is_null() {
                DispatchMessageW(&msg);
                continue;
            }
            match msg.message {
                WM_APPLY => {
                    let (config, preview) = {
                        let r = request.lock().unwrap_or_else(PoisonError::into_inner);
                        (r.config.clone(), r.preview)
                    };
                    hud.apply(config, preview);
                }
                WM_FRONT => hud.look_for_game(),
                WM_TIMER => hud.tick(),
                WM_HOTKEY => hud.toggle(),
                _ => {}
            }
        }
        hud.leave();
        if !hook.is_null() {
            UnhookWinEvent(hook);
        }
        DestroyWindow(hwnd);
    }
}

/// Times the way to the data centre Roblox is connected to, on a thread of its own because the
/// answer can take a second to come, or never come.
#[derive(Default)]
struct Probe {
    /// Held by the thread while it waits for an answer.
    log: std::sync::Arc<std::sync::Mutex<crate::servers::LogWatch>>,
    last: std::sync::Arc<std::sync::Mutex<LastPing>>,
    asked: Option<Instant>,
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct LastPing {
    ms: Option<f32>,
    /// Tries without an answer since then.
    missed: u8,
}

impl LastPing {
    /// One lost packet is not worth a blank on screen. Three in a row are.
    fn after(self, connected: bool, got: Option<f32>) -> Self {
        match got {
            Some(ms) => Self { ms: Some(ms), missed: 0 },
            None if connected => Self { ms: self.ms.filter(|_| self.missed < 2), missed: self.missed.saturating_add(1) },
            None => Self::default(),
        }
    }
}

impl Probe {
    /// The newest measurement. Starts the next one when it is time.
    fn now(&mut self) -> Option<f32> {
        let last = *self.last.lock().ok()?;
        let every = Duration::from_secs(if last.missed > 0 { 1 } else { 4 });
        if self.asked.is_none_or(|t| t.elapsed() >= every) && self.log.try_lock().is_ok() {
            self.asked = Some(Instant::now());
            let (log, last) = (self.log.clone(), self.last.clone());
            std::thread::spawn(move || {
                let Ok(mut log) = log.lock() else { return };
                if let Some(dir) = crate::roblox_process::roblox_logs_dir() {
                    log.refresh(&dir);
                }
                let site = log.address.as_deref().and_then(crate::servers::site_of_address);
                let got = site.and_then(|i| crate::servers::measure(i, 1)).map(|p| p.typical);
                if let Ok(mut last) = last.lock() {
                    *last = last.after(site.is_some(), got);
                }
            });
        }
        last.ms
    }
}

struct Hud {
    hwnd: HWND,
    config: OverlayConfig,
    /// The window the strip sits on.
    over: HWND,
    in_game: bool,
    /// The program in front is Studio, which has no server and no single frame rate.
    in_studio: bool,
    /// Turned off with the hotkey.
    muted: bool,
    preview_until: Option<Instant>,
    timer: usize,
    meter: Meter,
    probe: Probe,
    reading: Option<Reading>,
    painter: Painter,
    /// What is on screen now, to skip work when nothing changed.
    drawn: Option<(Vec<Cell>, u32, (i32, i32), (i32, i32))>,
}

impl Hud {
    fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            config: OverlayConfig::default(),
            over: null_mut(),
            in_game: false,
            in_studio: false,
            muted: false,
            preview_until: None,
            timer: 0,
            meter: Meter::default(),
            probe: Probe::default(),
            reading: None,
            painter: Painter::new(),
            drawn: None,
        }
    }

    fn apply(&mut self, config: OverlayConfig, preview: bool) {
        self.config = config;
        self.muted = false;
        self.look_for_game();
        if preview && !self.in_game {
            let front = unsafe { GetForegroundWindow() };
            if owner(front) == std::process::id() {
                let running = self.preview_until.replace(Instant::now() + PREVIEW).is_some();
                if !running || self.over != front {
                    self.follow(front, None);
                }
            }
        }
        self.draw();
    }

    /// Runs whenever another window comes to the front, and with every tick.
    fn look_for_game(&mut self) {
        let front = unsafe { GetForegroundWindow() };
        if self.in_game && front == self.over && (self.config.studio || !self.in_studio) {
            return;
        }
        let pid = owner(front);
        let name = if pid == 0 { None } else { exe_name(pid) };
        let is = |exe: &str| name.as_ref().is_some_and(|n| n.eq_ignore_ascii_case(exe));
        let studio = self.config.studio && is(crate::studio::EXE);
        if studio || is(&target()) {
            self.leave();
            self.in_game = true;
            self.in_studio = studio;
            self.follow(front, Some(pid));
            let keys = MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT;
            unsafe { RegisterHotKey(null_mut(), HOTKEY_ID, keys, u32::from(b'O')) };
        } else if self.in_game || (self.preview_until.is_some() && front != self.over) {
            self.leave();
        }
    }

    fn follow(&mut self, over: HWND, pid: Option<u32>) {
        self.over = over;
        self.reading = None;
        self.meter.start(pid);
        self.wake_in(FIRST_MS);
    }

    /// Back to sleep until the game returns.
    fn leave(&mut self) {
        if self.in_game {
            unsafe { UnregisterHotKey(null_mut(), HOTKEY_ID) };
        }
        self.in_game = false;
        self.in_studio = false;
        self.preview_until = None;
        self.over = null_mut();
        self.reading = None;
        self.wake_in(0);
        self.hide();
    }

    fn wake_in(&mut self, ms: u32) {
        unsafe {
            if self.timer != 0 {
                KillTimer(null_mut(), self.timer);
            }
            self.timer = if ms == 0 { 0 } else { SetTimer(null_mut(), 0, ms, None) };
        }
    }

    fn tick(&mut self) {
        self.look_for_game();
        if self.preview_until.is_some_and(|t| Instant::now() >= t) {
            self.leave();
        }
        if self.over.is_null() {
            return;
        }
        if let Some(mut reading) = self.meter.read() {
            reading.ping = (self.in_game && !self.in_studio && self.config.ping).then(|| self.probe.now()).flatten();
            if self.reading.replace(reading).is_none() {
                self.wake_in(EVERY_MS);
            }
        }
        self.draw();
    }

    fn toggle(&mut self) {
        self.muted = !self.muted;
        self.draw();
    }

    fn hide(&mut self) {
        if self.drawn.take().is_some() {
            unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        }
    }

    fn draw(&mut self) {
        let Some(reading) = self.reading.filter(|_| !self.muted) else { return self.hide() };
        let mut config = self.config.clone();
        // Studio draws its panels and the scene separately, so counting its frames says nothing.
        config.fps &= !self.in_studio;
        config.ping &= !self.in_studio;
        let cells = cells(&config, &reading);
        let Some(area) = picture(self.over).filter(|_| !cells.is_empty()) else { return self.hide() };
        let dpi = unsafe { GetDpiForWindow(self.over) }.max(96);
        let scale = dpi as f32 / 96.0;

        if let Some((old, old_dpi, size, at)) = &mut self.drawn {
            if *old == cells && *old_dpi == dpi {
                let to = place(area, *size, self.config.spot, scale);
                if to != *at {
                    *at = to;
                    let keep = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
                    unsafe { SetWindowPos(self.hwnd, null_mut(), to.0, to.1, 0, 0, keep) };
                }
                return;
            }
        }
        let Some(canvas) = self.painter.strip(&cells, scale) else { return };
        let size = (canvas.w, canvas.h);
        let at = place(area, size, self.config.spot, scale);
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                null_mut(),
                &POINT { x: at.0, y: at.1 },
                &SIZE { cx: size.0, cy: size.1 },
                canvas.dc,
                &POINT { x: 0, y: 0 },
                0,
                &blend,
                ULW_ALPHA,
            );
            if self.drawn.is_none() {
                let keep = SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
                SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, keep);
            }
        }
        self.drawn = Some((cells, dpi, size, at));
    }
}

/// The part of the screen a window draws into, without its title bar. Programs also own tiny helper
/// windows that can come to the front; there is no room for the strip on those.
fn picture(hwnd: HWND) -> Option<RECT> {
    unsafe {
        let (mut rect, mut origin) = (zeroed::<RECT>(), POINT { x: 0, y: 0 });
        if GetClientRect(hwnd, &mut rect) == 0 || rect.right < 480 || rect.bottom < 200 {
            return None;
        }
        ClientToScreen(hwnd, &mut origin);
        rect.left += origin.x;
        rect.right += origin.x;
        rect.top += origin.y;
        rect.bottom += origin.y;
        Some(rect)
    }
}

fn owner(hwnd: HWND) -> u32 {
    let mut pid = 0;
    if !hwnd.is_null() {
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    }
    pid
}

/// The program to sit on. Demo builds must leave a real game alone, so they name another one.
fn target() -> String {
    if cfg!(feature = "demo") {
        std::env::var("DXM_OVERLAY_TARGET").unwrap_or_default()
    } else {
        "RobloxPlayerBeta.exe".to_owned()
    }
}

fn exe_name(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let (mut path, mut len) = ([0u16; 1024], 1024);
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len) != 0;
        CloseHandle(process);
        let path = String::from_utf16_lossy(&path[..if ok { len as usize } else { 0 }]);
        path.rsplit('\\').next().filter(|n| !n.is_empty()).map(str::to_owned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_lost_packet_does_not_blank_the_ping() {
        let p = LastPing::default().after(true, Some(36.0));
        let (once, twice) = (p.after(true, None), p.after(true, None).after(true, None));
        assert_eq!((once.ms, twice.ms), (Some(36.0), Some(36.0)));
        assert_eq!(twice.after(true, None).ms, None);
        assert_eq!(twice.after(true, Some(40.0)), LastPing { ms: Some(40.0), missed: 0 });
        assert_eq!(once.after(false, None), LastPing::default(), "left the server");
    }

    #[test]
    fn settings_survive_a_round_trip_and_bad_input() {
        let config = OverlayConfig { on: false, gpu: false, spot: Spot::BottomRight, studio: true, ..Default::default() };
        assert_eq!(OverlayConfig::from_json(&config.to_json()), config);
        assert_eq!(OverlayConfig::from_json(&Value::Null), OverlayConfig::default());
        assert_eq!(OverlayConfig::from_json(&json!({"spot": "moon", "on": 3})), OverlayConfig::default());
    }

    #[test]
    fn the_strip_stays_inside_the_game() {
        let area = RECT { left: -1920, top: 40, right: 0, bottom: 1080 };
        for (spot, ..) in Spot::ALL {
            let (x, y) = place(area, (400, 30), spot, 1.5);
            assert!(x >= area.left && x + 400 <= area.right, "{spot:?} {x}");
            assert!(y >= area.top && y + 30 <= area.bottom, "{spot:?} {y}");
        }
        assert_eq!(place(area, (400, 30), Spot::Top, 1.0), (-1160, 50));
    }

    #[test]
    fn only_the_chosen_numbers_are_shown() {
        let reading = Reading { fps: None, cpu: Some(12.4), gpu: Some(99.0), ram_gb: 9.61, ram_pct: Some(30.0), ping: Some(38.4) };
        let config = OverlayConfig { cpu: false, ..Default::default() };
        let shown: Vec<_> = cells(&config, &reading).into_iter().map(|c| (c.label, c.text)).collect();
        let want = [("FPS", "--"), ("GPU", "99%"), ("RAM", "9.6 GB"), ("PING", "38 ms")];
        assert_eq!(shown, want.map(|(l, t)| (l, t.to_owned())));
    }

    #[test]
    fn a_healthy_game_shows_no_warnings() {
        for (stat, value) in [(Stat::Fps, 240.0), (Stat::Cpu, 20.0), (Stat::Gpu, 40.0), (Stat::Ram, 40.0), (Stat::Ping, 40.0)] {
            assert_eq!(level(stat, value), Level::Good, "{stat:?}");
        }
    }

    #[test]
    fn the_thread_starts_and_stops_cleanly() {
        let mut overlay = Overlay::new(&OverlayConfig::default());
        assert!(overlay.thread.is_some());
        overlay.apply(&OverlayConfig { on: false, ..Default::default() }, false);
        assert!(overlay.thread.is_none());
        overlay.apply(&OverlayConfig::default(), true);
        assert!(overlay.thread.is_some());
    }
}
