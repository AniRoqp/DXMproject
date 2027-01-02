// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The icon beside the clock, the meeting point for a second start, and "start with Windows".
//!
//! The icon belongs to a hidden window on a thread of its own, which sleeps until a message comes.
//! A second start of the program finds the first one by that window, so the window is there even
//! while the icon is switched off.

use std::cell::OnceCell;
use std::io;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIIF_NOSOUND, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE};
use winreg::RegKey;

use crate::app::DEMO;

/// Other versions of the program look for exactly this class and title, and send `WM_SHOW_YOURSELF`.
const WINDOW_CLASS: &str = "DXMprojectTrayHostWindow";
const WINDOW_TITLE: &str = "DXMprojectTrayHost";
const WM_SHOW_YOURSELF: u32 = WM_APP + 4;
const ANSWER_MS: u32 = 400;

const WM_ICON: u32 = WM_APP + 1;
const WM_APPLY: u32 = WM_APP + 2;
const ICON_ID: u32 = 1;

/// What the user picked in the menu, or by a click on the icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Show,
    Hide,
    Studio,
    /// The other way than it is now.
    Discord,
    Settings,
    Updates,
    Quit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Look {
    /// What the icon says under the mouse. `None`: there is no icon.
    pub icon: Option<String>,
    pub menu: Menu,
}

/// What the menu depends on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Menu {
    /// The window is on screen, not put away.
    pub window: bool,
    /// Who is signed in, or what is being played.
    pub line: String,
    /// Shown on Discord.
    pub discord: bool,
    /// Roblox Studio is installed.
    pub studio: bool,
}

/// Text for Windows: UTF-16 with a 0 at the end.
pub fn wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Copies what fits without cutting through a character, and leaves room for the closing 0.
fn fill(room: &mut [u16], text: &str) {
    room.fill(0);
    let mut used = 0;
    for c in text.chars() {
        let end = used + c.len_utf16();
        if end >= room.len() {
            break;
        }
        c.encode_utf16(&mut room[used..end]);
        used = end;
    }
}

/// The hover text as Windows will show it: never empty, at most 127 units.
fn clamp_tooltip(raw: &str) -> String {
    let mut room = [0; 128];
    fill(&mut room, match raw.trim() {
        "" => "DXMproject",
        text => text,
    });
    let text = room.split(|u| *u == 0).next().unwrap_or_default();
    String::from_utf16_lossy(text)
}

impl Look {
    fn cut(self) -> Self {
        Self { icon: self.icon.as_deref().map(clamp_tooltip), ..self }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

// ---------------------------------------------------------------- what the program asks for

/// Shared by the program and the tray's thread. That thread must let go of it before it calls
/// Windows, which may call right back into `on_message`.
struct Wanted {
    look: Look,
    /// Title and text, until they have been shown.
    balloon: Option<[String; 2]>,
    quit: bool,
    /// The hidden window while it can take messages; a number, since a pointer can't be shared.
    window: Option<isize>,
}

impl Wanted {
    fn new(look: Look) -> Self {
        Self { look: look.cut(), balloon: None, quit: false, window: None }
    }

    /// There is an icon, balloons may appear, and a second start can hand over to this copy.
    fn in_use(&self) -> bool {
        self.look.icon.is_some() && !self.quit
    }

    /// True if the icon has to change. The menu doesn't count: it is made when it opens.
    fn update(&mut self, look: Look) -> bool {
        if self.quit {
            return false;
        }
        let before = std::mem::replace(&mut self.look, look.cut());
        if !self.in_use() {
            self.balloon = None;
        }
        before.icon != self.look.icon
    }

    fn ask_balloon(&mut self, title: &str, body: &str) -> bool {
        if self.in_use() {
            self.balloon = Some([title.to_owned(), body.to_owned()]);
        }
        self.in_use()
    }

    /// Only ever queues the message, so this is fine while the lock is held. Holding it also means
    /// that the window still exists.
    fn post(&self, msg: u32) -> bool {
        self.window.is_some_and(|w| unsafe { PostMessageW(w as HWND, msg, 0, 0) } != 0)
    }
}

pub struct Tray {
    wanted: Arc<Mutex<Wanted>>,
    /// Until someone has waited for its end.
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Tray {
    /// Returns at once. `tell` is called on the tray's own thread. If that or its window can't be
    /// made, the program has no tray.
    pub fn new(look: Look, tell: impl Fn(Pick) + Send + 'static) -> Self {
        let tray = Self { wanted: Arc::new(Mutex::new(Wanted::new(look))), thread: Mutex::default() };
        // Without a window, a real start can't mistake the demo for a running copy.
        if !DEMO {
            tray.start(tell);
        }
        tray
    }

    fn start(&self, tell: impl Fn(Pick) + Send + 'static) {
        let wanted = self.wanted.clone();
        let named = thread::Builder::new().name("dxmproject-tray".to_owned());
        *lock(&self.thread) = named.spawn(move || run(wanted, Box::new(tell))).ok();
    }

    /// Cheap enough to call after every change.
    pub fn show(&self, look: Look) {
        let mut wanted = lock(&self.wanted);
        if wanted.update(look) {
            wanted.post(WM_APPLY);
        }
    }

    pub fn show_balloon(&self, title: &str, body: &str) {
        let mut wanted = lock(&self.wanted);
        if wanted.ask_balloon(title, body) {
            wanted.post(WM_APPLY);
        }
    }

    /// Takes the icon away and waits for the thread. Can be called again at any time.
    pub fn shutdown(&self) {
        let will_end = {
            let mut wanted = lock(&self.wanted);
            wanted.quit = true;
            // Without a window the thread is either done or about to look at `quit`. One that can't
            // be told is not waited for.
            wanted.window.is_none() || wanted.post(WM_CLOSE)
        };
        let thread = lock(&self.thread).take();
        if let Some(thread) = thread.filter(|_| will_end) {
            let _ = thread.join();
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.shutdown();
    }
}

// ---------------------------------------------------------------- the menu

#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    Line,
    /// Grey text.
    Note(String),
    Choice { text: &'static str, ticked: bool, pick: Pick },
}

impl Menu {
    fn rows(&self) -> Vec<Row> {
        let choice = |text, pick| Row::Choice { text, ticked: pick == Pick::Discord && self.discord, pick };
        // Names of games can hold anything. Windows underlines the letter after a single `&`, and
        // puts what follows a tab on the right.
        let line = self.line.split_whitespace().collect::<Vec<_>>().join(" ").replace('&', "&&");
        let window: &[(&str, Pick)] = match self.window {
            true => &[("Focus DXMproject", Pick::Show), ("Minimize to Tray", Pick::Hide)],
            false => &[("Open DXMproject", Pick::Show)],
        };
        let mut rows: Vec<Row> = window.iter().map(|(text, pick)| choice(text, *pick)).collect();
        rows.push(Row::Note(if line.is_empty() { "Status: Idle".to_owned() } else { line }));
        rows.push(Row::Line);
        rows.extend(self.studio.then(|| choice("Open Roblox Studio", Pick::Studio)));
        rows.extend([
            choice("Discord Rich Presence", Pick::Discord),
            choice("Settings", Pick::Settings),
            choice("Check for Updates", Pick::Updates),
            Row::Line,
            choice("Quit DXMproject", Pick::Quit),
        ]);
        rows
    }
}

/// Rows are numbered from 1 in the menu; 0 is what Windows reports when nothing was chosen.
fn picked(rows: &[Row], number: i32) -> Option<Pick> {
    match rows.get(usize::try_from(number).ok()?.checked_sub(1)?)? {
        Row::Choice { pick, .. } => Some(*pick),
        _ => None,
    }
}

// ---------------------------------------------------------------- the hidden window

struct Icon {
    handle: HICON,
    /// The standard icon of Windows is only borrowed.
    ours: bool,
}

impl Icon {
    fn load() -> Self {
        let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64) as u32;
        if let Some(pixels) = logo_pixels(size) {
            // The alpha of the pixels decides what shows. The mask has to be there, but isn't used.
            let mask = vec![0; (size * size) as usize];
            let side = size as i32;
            let handle = unsafe { CreateIcon(null_mut(), side, side, 1, 32, mask.as_ptr(), pixels.as_ptr()) };
            if !handle.is_null() {
                return Self { handle, ours: true };
            }
        }
        Self { handle: unsafe { LoadIconW(null_mut(), IDI_APPLICATION) }, ours: false }
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        if self.ours {
            unsafe { DestroyIcon(self.handle) };
        }
    }
}

/// The logo as a square of blue, green, red and alpha bytes.
fn logo_pixels(size: u32) -> Option<Vec<u8>> {
    let logo = image::load_from_memory(include_bytes!("../assets/logo.png")).ok()?;
    let mut pixels = logo.resize_exact(size, size, image::imageops::FilterType::Lanczos3).into_rgba8().into_raw();
    pixels.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
    Some(pixels)
}

/// Everything the window needs to answer a message. `on_message` can be entered again while it is
/// still busy, so nothing in here is ever borrowed for writing.
struct Host {
    wanted: Arc<Mutex<Wanted>>,
    tell: Box<dyn Fn(Pick)>,
    /// Made when it is first needed.
    icon: OnceCell<Icon>,
    /// Sent to every window when the taskbar starts, which has then forgotten all icons.
    taskbar_created: u32,
}

thread_local! {
    /// Each tray has a thread to itself, so this is the one of the window being called.
    static HOST: OnceCell<Host> = const { OnceCell::new() };
}

impl Host {
    fn notify(&self, how: u32, window: HWND, set: impl FnOnce(&mut NOTIFYICONDATAW)) -> bool {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: ICON_ID,
            ..Default::default()
        };
        set(&mut data);
        unsafe { Shell_NotifyIconW(how, &data) != 0 }
    }

    /// Makes the icon match what is wanted now.
    fn apply(&self, window: HWND) {
        let tip = {
            let wanted = lock(&self.wanted);
            wanted.look.icon.clone().filter(|_| wanted.in_use())
        };
        let Some(tip) = tip else {
            self.notify(NIM_DELETE, window, |_| {});
            return;
        };
        let icon = self.icon.get_or_init(Icon::load).handle;
        let there = [NIM_MODIFY, NIM_ADD].into_iter().any(|how| {
            self.notify(how, window, |d| {
                d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
                d.uCallbackMessage = WM_ICON;
                d.hIcon = icon;
                fill(&mut d.szTip, &tip);
            })
        });
        if !there {
            // No taskbar yet. It says so when it comes, and a balloon waits until then.
            return;
        }
        let balloon = lock(&self.wanted).balloon.take();
        if let Some([title, body]) = balloon {
            self.notify(NIM_MODIFY, window, |d| {
                d.uFlags = NIF_INFO;
                d.dwInfoFlags = NIIF_INFO | NIIF_NOSOUND;
                fill(&mut d.szInfoTitle, &title);
                fill(&mut d.szInfo, &body);
            });
        }
    }

    fn open_menu(&self, window: HWND) {
        let rows = {
            let wanted = lock(&self.wanted);
            if wanted.quit {
                return;
            }
            wanted.look.menu.rows()
        };
        let number = unsafe {
            let menu = CreatePopupMenu();
            for (i, row) in rows.iter().enumerate() {
                let (flags, text) = match row {
                    Row::Line => (MF_SEPARATOR, ""),
                    Row::Note(text) => (MF_GRAYED, text.as_str()),
                    Row::Choice { text, ticked, .. } => (if *ticked { MF_CHECKED } else { MF_STRING }, *text),
                };
                AppendMenuW(menu, flags, i + 1, wide_nul(text).as_ptr());
            }
            let mut at = POINT::default();
            GetCursorPos(&mut at);
            // Both needed by Windows: without the first the menu stays open when the user clicks
            // elsewhere, without the last the next one may close at once.
            SetForegroundWindow(window);
            let number = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, at.x, at.y, 0, window, null());
            PostMessageW(window, WM_NULL, 0, 0);
            DestroyMenu(menu);
            number
        };
        if let Some(pick) = picked(&rows, number) {
            (self.tell)(pick);
        }
    }

    /// The answer to one message, or nothing when Windows should deal with it.
    fn answer(&self, window: HWND, msg: u32, lparam: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_SHOW_YOURSELF => {
                let yes = lock(&self.wanted).in_use();
                if yes {
                    (self.tell)(Pick::Show);
                }
                return Some(LRESULT::from(yes));
            }
            WM_ICON => match lparam as u32 {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => (self.tell)(Pick::Show),
                WM_RBUTTONUP | WM_CONTEXTMENU => self.open_menu(window),
                _ => {}
            },
            WM_APPLY => self.apply(window),
            WM_CLOSE => unsafe {
                // An open menu has a message loop of its own, which has to end first.
                EndMenu();
                DestroyWindow(window);
            },
            WM_DESTROY => {
                lock(&self.wanted).window = None;
                self.notify(NIM_DELETE, window, |_| {});
                unsafe { PostQuitMessage(0) };
            }
            _ if msg == self.taskbar_created => self.apply(window),
            _ => return None,
        }
        Some(0)
    }
}

unsafe extern "system" fn on_message(window: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    HOST.with(|host| host.get().and_then(|h| h.answer(window, msg, lparam)))
        .unwrap_or_else(|| unsafe { DefWindowProcW(window, msg, wparam, lparam) })
}

fn run(wanted: Arc<Mutex<Wanted>>, tell: Box<dyn Fn(Pick)>) {
    let taskbar_created = unsafe { RegisterWindowMessageW(wide_nul("TaskbarCreated").as_ptr()) };
    HOST.with(|host| {
        let host = host.get_or_init(|| Host { wanted, tell, icon: OnceCell::new(), taskbar_created });
        unsafe {
            let (module, class) = (GetModuleHandleW(null()), wide_nul(WINDOW_CLASS));
            // Fails when an earlier tray of this process did it already, which is just as good.
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(on_message),
                hInstance: module,
                lpszClassName: class.as_ptr(),
                ..Default::default()
            });
            // An ordinary window that is never shown: a message-only one can't be found by a second
            // start and doesn't hear about the taskbar.
            let title = wide_nul(WINDOW_TITLE);
            let window = CreateWindowExW(
                0, class.as_ptr(), title.as_ptr(), 0, 0, 0, 0, 0, null_mut(), null_mut(), module, null(),
            );
            if window.is_null() {
                return;
            }
            // In one step, so that `shutdown` either finds the window or has left word here.
            let quit = {
                let mut wanted = lock(&host.wanted);
                wanted.window = Some(window as isize);
                wanted.quit
            };
            if quit {
                DestroyWindow(window);
            } else {
                host.apply(window);
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                DispatchMessageW(&msg);
            }
        }
    });
}

// ---------------------------------------------------------------- a second start

/// The hidden windows of all copies running for this user.
fn running_copies() -> Vec<HWND> {
    /// Keeps the windows with our class and title. Asking for them this way sends no message, so a
    /// copy that hangs can't hold this one up.
    unsafe extern "system" fn look_at(window: HWND, found: LPARAM) -> BOOL {
        let mut text = [0u16; 64];
        let class = unsafe { GetClassNameW(window, text.as_mut_ptr(), text.len() as i32) };
        if String::from_utf16_lossy(&text[..class as usize]) == WINDOW_CLASS {
            let title = unsafe { InternalGetWindowText(window, text.as_mut_ptr(), text.len() as i32) };
            if String::from_utf16_lossy(&text[..title as usize]) == WINDOW_TITLE {
                unsafe { (*(found as *mut Vec<HWND>)).push(window) };
            }
        }
        1
    }

    // Windows makes the list in one go. Going from one window to the next would lose the way
    // whenever one closes in the meantime.
    let mut found = Vec::new();
    unsafe { EnumWindows(Some(look_at), &raw mut found as LPARAM) };
    found
}

fn agrees_to_show(window: HWND) -> bool {
    let mut answer = 0;
    let sent = unsafe {
        SendMessageTimeoutW(window, WM_SHOW_YOURSELF, 0, 0, SMTO_ABORTIFHUNG, ANSWER_MS, &mut answer)
    };
    sent != 0 && answer == 1
}

/// Is there another copy, whatever it is doing? Doesn't disturb it.
pub fn is_already_running() -> bool {
    !running_copies().is_empty()
}

/// Brings a running copy to the front. False if there is none that wants to.
pub fn try_focus_existing_instance() -> bool {
    // Only the program the user just started may take the foreground, so it has to pass that on.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    running_copies().into_iter().any(agrees_to_show)
}

/// The first argument is the program itself.
pub fn should_start_in_tray(args: &[String], tray_enabled: bool) -> bool {
    let asks = |arg: &String| {
        ["--tray", "--minimized", "--start-minimized"].iter().any(|flag| arg.trim().eq_ignore_ascii_case(flag))
    };
    tray_enabled && args.iter().skip(1).any(asks)
}

// ---------------------------------------------------------------- start with Windows

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Task Manager notes which entries the user switched off.
const APPROVED_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const ENTRY: &str = "DXMproject";

fn startup_command(program: &Path, minimized: bool) -> String {
    format!("\"{}\"{}", program.display(), if minimized { " --tray" } else { "" })
}

/// A program in quotes, or anything at all without them.
fn names_a_program(command: &str) -> bool {
    match command.trim().strip_prefix('"') {
        Some(rest) => rest.split_once('"').is_some_and(|(program, _)| !program.trim().is_empty()),
        None => !command.trim().is_empty(),
    }
}

/// Reads Task Manager's mark. An entry it never touched has none and is on.
fn is_approved(mark: &[u8]) -> bool {
    matches!(mark.first(), None | Some(2 | 6))
}

/// The stored command, if Windows is going to run it.
fn active_command() -> Option<String> {
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let command: String = user.open_subkey_with_flags(RUN_KEY, KEY_READ).ok()?.get_value(ENTRY).ok()?;
    let mark = user.open_subkey_with_flags(APPROVED_KEY, KEY_READ).and_then(|key| key.get_raw_value(ENTRY));
    let approved = match mark {
        Ok(mark) => is_approved(&mark.bytes),
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    };
    (approved && names_a_program(&command)).then_some(command)
}

pub fn is_windows_startup_enabled() -> bool {
    !DEMO && active_command().is_some()
}

pub fn set_windows_startup(enabled: bool, start_minimized: bool) -> Result<(), String> {
    if DEMO {
        return Ok(());
    }
    let user = RegKey::predef(HKEY_CURRENT_USER);
    if enabled {
        let program = std::env::current_exe().map_err(|e| format!("Couldn't find out where DXMproject is stored: {e}"))?;
        let (key, _) = user
            .create_subkey_with_flags(RUN_KEY, KEY_SET_VALUE)
            .map_err(|e| format!("Couldn't open the list of programs that start with Windows: {e}"))?;
        key.set_value(ENTRY, &startup_command(&program, start_minimized))
            .map_err(|e| format!("Couldn't add DXMproject to the programs that start with Windows: {e}"))?;
    }
    // Without its old mark, an entry the user once switched off in Task Manager works again.
    let clear: &[&str] = if enabled { &[APPROVED_KEY] } else { &[RUN_KEY, APPROVED_KEY] };
    for path in clear {
        if let Ok(key) = user.open_subkey_with_flags(path, KEY_SET_VALUE) {
            let _ = key.delete_value(ENTRY);
        }
    }
    Ok(())
}

/// Repairs the entry after the program was moved or the choice to start hidden has changed.
pub fn sync_windows_startup_path_if_enabled(start_minimized: bool) {
    if DEMO {
        return;
    }
    let (Some(stored), Ok(program)) = (active_command(), std::env::current_exe()) else { return };
    if stored != startup_command(&program, start_minimized) {
        let _ = set_windows_startup(true, start_minimized);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{channel, Receiver};
    use std::time::{Duration, Instant};

    use super::*;

    fn open() -> Menu {
        Menu { window: true, line: "Idle".into(), discord: true, studio: false }
    }

    fn icon(hover: &str) -> Look {
        Look { icon: Some(hover.into()), menu: open() }
    }

    fn no_icon() -> Look {
        Look { icon: None, menu: open() }
    }

    #[test]
    fn text_for_windows_ends_with_a_zero() {
        assert_eq!(wide_nul("Ab"), [0x41, 0x62, 0]);
        assert_eq!(wide_nul(""), [0]);
        assert_eq!(wide_nul("\u{1F600}"), [0xD83D, 0xDE00, 0]);
    }

    #[test]
    fn the_tooltip_fits_and_is_never_empty() {
        let a = |n| "a".repeat(n);
        assert_eq!(clamp_tooltip("  "), "DXMproject");
        assert_eq!(clamp_tooltip(" hi "), "hi");
        assert_eq!(clamp_tooltip(&a(200)), a(127));
        assert_eq!(clamp_tooltip(&(a(126) + "\u{1F600}")), a(126));
        assert_eq!(clamp_tooltip(&(a(125) + "\u{1F600}")), a(125) + "\u{1F600}");
    }

    #[test]
    fn balloon_texts_are_cut_to_the_room_there_is() {
        let mut title = [7; 64];
        fill(&mut title, &"ก".repeat(100));
        assert!(title[..63].iter().all(|u| *u == 0x0E01) && title[63] == 0);
        fill(&mut title, "Hi");
        assert!(title[2..].iter().all(|u| *u == 0), "nothing is left of the longer text");
    }

    /// The menu as one line per row: `-` a line, `()` grey, `[x]` ticked.
    fn texts(menu: &Menu) -> Vec<String> {
        let show = |row| match row {
            Row::Line => "-".to_owned(),
            Row::Note(text) => format!("({text})"),
            Row::Choice { text, ticked, pick } => format!("{}{text} {pick:?}", if ticked { "[x] " } else { "" }),
        };
        menu.rows().into_iter().map(show).collect()
    }

    #[test]
    fn the_menu_follows_the_state() {
        assert_eq!(
            texts(&Menu { studio: true, line: "Playing: Crossroads".into(), ..open() }),
            [
                "Focus DXMproject Show",
                "Minimize to Tray Hide",
                "(Playing: Crossroads)",
                "-",
                "Open Roblox Studio Studio",
                "[x] Discord Rich Presence Discord",
                "Settings Settings",
                "Check for Updates Updates",
                "-",
                "Quit DXMproject Quit",
            ]
        );
        assert_eq!(
            texts(&Menu { line: " ".into(), ..Menu::default() }),
            [
                "Open DXMproject Show",
                "(Status: Idle)",
                "-",
                "Discord Rich Presence Discord",
                "Settings Settings",
                "Check for Updates Updates",
                "-",
                "Quit DXMproject Quit",
            ]
        );
    }

    #[test]
    fn names_of_games_cannot_upset_the_menu() {
        let note = |text: &str| texts(&Menu { line: text.into(), ..open() })[2].clone();
        assert_eq!(note("Tom & Jerry"), "(Tom && Jerry)");
        assert_eq!(note("Playing:\tA\nB"), "(Playing: A B)");
    }

    #[test]
    fn the_number_of_a_row_says_what_was_picked() {
        let rows = open().rows();
        assert_eq!(picked(&rows, 1), Some(Pick::Show));
        assert_eq!(picked(&rows, rows.len() as i32), Some(Pick::Quit));
        for nothing in [-1, 0, 3, 4, 99] {
            assert_eq!(picked(&rows, nothing), None, "{nothing}");
        }
    }

    #[test]
    fn the_icon_is_only_touched_when_it_changes() {
        let mut w = Wanted::new(icon(" a "));
        assert!(!w.update(icon("a")), "the same after cutting");
        assert!(!w.update(Look { menu: Menu::default(), ..icon("a") }), "menu only");
        assert!(!w.look.menu.window, "but it is remembered");
        assert!(w.update(icon("b")));
        assert!(w.update(no_icon()));
        w.quit = true;
        assert!(!w.update(icon("b")));
        assert_eq!(w.look.icon, None, "nothing changes after the end");
    }

    #[test]
    fn balloons_need_a_tray_and_the_latest_wins() {
        let mut w = Wanted::new(no_icon());
        assert!(!w.ask_balloon("a", "1"));
        assert_eq!(w.balloon, None);
        w.update(icon("a"));
        assert!(w.ask_balloon("a", "1") && w.ask_balloon("b", "2"));
        assert_eq!(w.balloon, Some(["b".to_owned(), "2".to_owned()]));
        w.update(no_icon());
        assert_eq!(w.balloon, None, "switched off before it was shown");
        w.update(icon("a"));
        w.quit = true;
        assert!(!w.ask_balloon("c", "3") && !w.in_use());
    }

    #[test]
    fn the_logo_becomes_a_small_see_through_picture() {
        for size in [16, 20, 64] {
            let pixels = logo_pixels(size).unwrap();
            assert_eq!(pixels.len() as u32, size * size * 4);
            let alpha = |x: u32, y: u32| pixels[((y * size + x) * 4 + 3) as usize];
            assert!(alpha(0, 0) < 128, "round corners");
            assert_eq!(alpha(size / 2, size / 2), 255);
        }
        // The frame at the bottom is blue, and blue comes first.
        let pixels = logo_pixels(64).unwrap();
        let bottom = &pixels[(63 * 64 + 32) * 4..][..4];
        assert!(bottom[0] > bottom[2], "{bottom:?}");
    }

    /// Without an icon, so nothing appears on the desktop of whoever runs the tests.
    fn hidden_tray() -> (Tray, Receiver<Pick>, HWND) {
        let (tray, rx) = started();
        let start = Instant::now();
        loop {
            let window = lock(&tray.wanted).window;
            if let Some(window) = window {
                return (tray, rx, window as HWND);
            }
            assert!(start.elapsed() < Duration::from_secs(10), "no window");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Also in the demo, which has none of its own.
    fn started() -> (Tray, Receiver<Pick>) {
        let (tx, rx) = channel();
        let tray = Tray { wanted: Arc::new(Mutex::new(Wanted::new(no_icon()))), thread: Mutex::default() };
        tray.start(move |pick| _ = tx.send(pick));
        (tray, rx)
    }

    #[test]
    fn the_window_answers_while_the_icon_is_off() {
        let (tray, rx, window) = hidden_tray();
        assert!(running_copies().contains(&window), "a second start finds it");
        assert!(!agrees_to_show(window));
        for mouse in [WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP] {
            unsafe { SendMessageW(window, WM_ICON, 1, mouse as LPARAM) };
        }
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [Pick::Show], "only for the click");

        tray.shutdown();
        assert_eq!(lock(&tray.wanted).window, None);
        assert!(!running_copies().contains(&window));
        tray.shutdown();
        tray.show(icon("a"));
        tray.show_balloon("a", "b");
        assert_eq!(lock(&tray.wanted).look.icon, None);
        assert!(rx.recv().is_err(), "the thread is gone");
    }

    #[test]
    fn copies_that_come_and_go_hide_nobody() {
        let (tray, _rx, window) = hidden_tray();
        let busy = AtomicBool::new(true);
        let missed = thread::scope(|scope| {
            for _ in 0..3 {
                scope.spawn(|| {
                    while busy.load(Ordering::Relaxed) {
                        hidden_tray().0.shutdown();
                    }
                });
            }
            let start = Instant::now();
            let mut missed = 0;
            while start.elapsed() < Duration::from_millis(1500) {
                missed += u32::from(!running_copies().contains(&window));
            }
            busy.store(false, Ordering::Relaxed);
            missed
        });
        assert_eq!(missed, 0);
        tray.shutdown();
    }

    #[test]
    fn closing_the_window_from_outside_ends_the_thread() {
        let (tray, rx, window) = hidden_tray();
        unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
        assert!(rx.recv_timeout(Duration::from_secs(10)).is_err());
        tray.shutdown();
        assert!(lock(&tray.thread).is_none());
    }

    #[test]
    fn ending_right_after_the_start_never_hangs() {
        let (done, finished) = channel();
        thread::spawn(move || {
            for round in 0..300 {
                let (tray, _rx) = started();
                // Comes before, during and after the window is made.
                thread::sleep(Duration::from_micros(round % 30 * 20));
                tray.shutdown();
            }
            let _ = done.send(());
        });
        finished.recv_timeout(Duration::from_secs(60)).expect("a shutdown hangs");
    }

    #[test]
    fn only_a_flag_after_the_program_starts_in_the_tray() {
        let hidden = |args: &[&str], on| should_start_in_tray(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>(), on);
        assert!(hidden(&["dxmproject.exe", "--tray"], true));
        assert!(!hidden(&["dxmproject.exe", "--tray"], false));
        assert!(!hidden(&["dxmproject.exe"], true));
        assert!(hidden(&["dxmproject.exe", "--minimized"], true));
        assert!(hidden(&["dxmproject.exe", "--start-minimized"], true));
        assert!(hidden(&["dxmproject.exe", "--renderer=gl", " --TRAY "], true));
        assert!(!hidden(&["--tray"], true));
        assert!(!hidden(&[], true));
    }

    #[test]
    fn the_startup_command_is_written_in_quotes() {
        let path = Path::new(r"C:\Program Files\DXMproject\dxmproject.exe");
        assert_eq!(startup_command(path, true), r#""C:\Program Files\DXMproject\dxmproject.exe" --tray"#);
        assert_eq!(startup_command(path, false), r#""C:\Program Files\DXMproject\dxmproject.exe""#);
    }

    #[test]
    fn a_startup_command_needs_a_program() {
        for good in [
            r#""C:\Program Files\DXMproject\dxmproject.exe" --tray"#,
            r#""C:\Program Files\DXMproject\dxmproject.exe""#,
            r"C:\Apps\dxmproject.exe --MINIMIZED",
            r"C:\Apps\dxmproject.exe",
            r#""C:\Apps\dxmproject.exe" --renderer=gl --start-minimized"#,
            r"C:\Program Files\x.exe --tray",
        ] {
            assert!(names_a_program(good), "{good}");
        }
        for bad in ["", "   ", r#""""#, r#""  " --tray"#, r#""C:\Apps\x.exe"#] {
            assert!(!names_a_program(bad), "{bad}");
        }
    }

    #[test]
    fn task_manager_can_switch_the_entry_off() {
        for (mark, on) in [(&[2, 0, 0, 0][..], true), (&[6, 0, 0, 0], true), (&[3, 0, 0, 0], false), (&[1, 0, 0, 0], false), (&[], true)] {
            assert_eq!(is_approved(mark), on, "{mark:?}");
        }
    }
}
