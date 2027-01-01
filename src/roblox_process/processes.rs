// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The Roblox programs that are running: listing them, and ending a player.

use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::{size_of, size_of_val};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{
    CloseHandle, FILETIME, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, TRUE, UNICODE_STRING,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_ACCESS_RIGHTS,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE};

use super::{end_of_word, find, PLAYER};
use crate::app::DEMO;
use crate::studio;

const CRASH_HANDLER: &str = "RobloxCrashHandler.exe";

/// One running player.
#[derive(Clone)]
pub struct RbxProc {
    pub pid: u32,
    /// When it was started, in Unix milliseconds. 0: unknown.
    pub(super) started: u64,
    pub(super) how: How,
}

/// How a player was started, as far as its command line tells. The line itself is not kept: there is
/// a ticket in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum How {
    /// The command line could not be read.
    Unreadable,
    /// Without a window, by Windows or by Roblox itself.
    ToTray,
    /// To show the Roblox app, not a game.
    AsApp,
    /// Everything else, most of all to play a game.
    Otherwise,
}

impl How {
    fn of(command: &str) -> Self {
        let command = command.to_ascii_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| command.contains(w));
        if command.is_empty() {
            Self::Unreadable
        } else if has(&["--launch-to-tray"]) {
            Self::ToTray
        } else if has(&["--app", "launchmode:app"]) && !has(&["launchmode:play", "placelauncher"]) {
            Self::AsApp
        } else {
            Self::Otherwise
        }
    }
}

#[derive(Default)]
pub struct Running {
    pub players: Vec<RbxProc>,
    /// The log of a player by its process id, where its crash handler names it.
    pub logs: HashMap<u32, PathBuf>,
    /// Only ever counted: Studio may hold unsaved work.
    pub studios: usize,
}

/// Players as of the last listing, for whoever draws them.
static LATEST: Mutex<(Option<Instant>, Vec<RbxProc>)> = Mutex::new((None, Vec::new()));

/// What runs now. `None`: Windows did not say, which does not mean that nothing runs.
pub fn list() -> Option<Running> {
    let mut out = Running::default();
    if DEMO {
        return Some(out);
    }
    each_process(|pid, name| {
        let is = |program: &str| name.eq_ignore_ascii_case(program);
        if is(studio::EXE) {
            out.studios += 1;
        } else if is(CRASH_HANDLER) {
            let command = Process::open(pid, PROCESS_QUERY_LIMITED_INFORMATION).map(|p| p.command_line());
            out.logs.extend(command.and_then(|c| read_crash_handler(&c)));
        } else if is(PLAYER) && pid != 0 && pid != std::process::id() {
            let process = Process::open(pid, PROCESS_QUERY_LIMITED_INFORMATION);
            if let Some(program) = process.as_ref().and_then(Process::program) {
                find::remember(program);
            }
            out.players.push(RbxProc {
                pid,
                started: process.as_ref().map_or(0, Process::started),
                how: How::of(&process.map(|p| p.command_line()).unwrap_or_default()),
            });
        }
    })?;
    *LATEST.lock().unwrap_or_else(PoisonError::into_inner) = (Some(Instant::now()), out.players.clone());
    Some(out)
}

/// The running players, at most two seconds old, so drawing code may ask with every frame.
pub fn recent_roblox_processes() -> Vec<RbxProc> {
    let latest = || LATEST.lock().unwrap_or_else(PoisonError::into_inner);
    // On its own line, because listing takes the same lock.
    let old = latest().0.is_none_or(|at| at.elapsed() >= Duration::from_secs(2));
    if old && list().is_none() {
        // Asking again with the next frame would not help.
        latest().0 = Some(Instant::now());
    }
    latest().1.clone()
}

/// Ends one player. True means that Windows took the request; nobody waits for it to be gone.
pub fn end(player: &RbxProc) -> bool {
    if DEMO {
        return false;
    }
    if let Some(process) = Process::open(player.pid, PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION) {
        // By now the number may belong to another program.
        let same = process.program().is_some_and(|p| find::is_player(&p))
            && (player.started == 0 || process.started() == player.started);
        if !same {
            return false;
        }
        if unsafe { TerminateProcess(process.0, 0) } != 0 {
            return true;
        }
    }
    ask_to_close(player.pid)
}

/// Asks every window of a process to close. True when there was one to ask.
fn ask_to_close(pid: u32) -> bool {
    unsafe extern "system" fn ask(window: HWND, about: LPARAM) -> BOOL {
        unsafe {
            let (pid, asked) = &mut *(about as *mut (u32, bool));
            let mut owner = 0;
            GetWindowThreadProcessId(window, &mut owner);
            if owner == *pid {
                *asked |= PostMessageW(window, WM_CLOSE, 0, 0) != 0;
            }
        }
        TRUE
    }
    let mut about = (pid, false);
    unsafe { EnumWindows(Some(ask), &raw mut about as LPARAM) };
    about.1
}

/// Calls `f` with the number and program name of everything that runs.
fn each_process(mut f: impl FnMut(u32, &str)) -> Option<()> {
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if all == INVALID_HANDLE_VALUE {
            return None;
        }
        let all = Process(all);
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all.0, &mut entry);
        if more == 0 {
            return None;
        }
        while more != 0 {
            let name = entry.szExeFile.split(|c| *c == 0).next().unwrap_or_default();
            f(entry.th32ProcessID, &String::from_utf16_lossy(name));
            more = Process32NextW(all.0, &mut entry);
        }
    }
    Some(())
}

// ---------------------------------------------------------------- one process

#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    fn NtQueryInformationProcess(process: HANDLE, what: i32, out: *mut c_void, size: u32, needed: *mut u32) -> i32;
}

/// A handle that is closed again when it is dropped.
struct Process(HANDLE);

impl Drop for Process {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

impl Process {
    fn open(pid: u32, rights: PROCESS_ACCESS_RIGHTS) -> Option<Self> {
        let handle = unsafe { OpenProcess(rights, 0, pid) };
        (!handle.is_null()).then_some(Self(handle))
    }

    fn program(&self) -> Option<PathBuf> {
        let (mut path, mut len) = ([0u16; 1024], 1024);
        let ok = unsafe { QueryFullProcessImageNameW(self.0, 0, path.as_mut_ptr(), &mut len) } != 0;
        ok.then(|| Path::new(&String::from_utf16_lossy(&path[..len as usize])).to_owned())
    }

    /// In Unix milliseconds, 0 when it is not known.
    fn started(&self) -> u64 {
        let [mut created, mut ended, mut kernel, mut user] = [FILETIME::default(); 4];
        let ok = unsafe { GetProcessTimes(self.0, &mut created, &mut ended, &mut kernel, &mut user) } != 0;
        if ok { to_unix_ms(u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime)) } else { 0 }
    }

    /// Empty when it cannot be read.
    fn command_line(&self) -> String {
        const COMMAND_LINE: i32 = 60;
        const MOST: u32 = 128 * 1024;
        // Made of u64 because the answer starts with a structure that has to be aligned.
        let mut answer = vec![0u64; 512];
        for _ in 0..2 {
            let (size, mut needed) = (size_of_val(&answer[..]) as u32, 0);
            let to = answer.as_mut_ptr().cast();
            if unsafe { NtQueryInformationProcess(self.0, COMMAND_LINE, to, size, &mut needed) } >= 0 {
                return text_in(&answer).unwrap_or_default();
            }
            if needed <= size || needed > MOST {
                break;
            }
            answer = vec![0; needed.div_ceil(8) as usize];
        }
        String::new()
    }
}

/// The text of a UNICODE_STRING at the start of `answer` whose letters are in `answer` as well.
fn text_in(answer: &[u64]) -> Option<String> {
    let size = size_of_val(answer);
    if size < size_of::<UNICODE_STRING>() {
        return None;
    }
    let head = unsafe { answer.as_ptr().cast::<UNICODE_STRING>().read() };
    let len = usize::from(head.Length);
    let from = (head.Buffer as usize).checked_sub(answer.as_ptr() as usize)?;
    if len == 0 || len % 2 != 0 || from % 2 != 0 || from > size || len > size - from {
        return None;
    }
    let letters = unsafe { std::slice::from_raw_parts(answer.as_ptr().cast::<u16>().add(from / 2), len / 2) };
    Some(String::from_utf16_lossy(letters))
}

/// Windows counts steps of 100 ns since 1601.
fn to_unix_ms(filetime: u64) -> u64 {
    filetime.saturating_sub(116_444_736_000_000_000) / 10_000
}

/// The player a crash handler looks after, and the log of that player.
fn read_crash_handler(command: &str) -> Option<(u32, PathBuf)> {
    let lower = command.to_ascii_lowercase();
    let behind = |option: &str| lower.find(option).map(|at| at + option.len());

    let pid = &lower[behind("--annotation=pid=")?..];
    let pid = pid.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;

    // A name that looks like the path itself, then the path, both without quotes as a rule.
    let (name, path) = command[behind("--attachment=")?..].split_once('=')?;
    if name.contains(" --") {
        return None;
    }
    let path = path.strip_prefix('"').unwrap_or(path);
    Some((pid, PathBuf::from(&path[..end_of_word(path, ".log")?])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crash_handler_names_player_and_log() {
        let read = |c: &str| read_crash_handler(c).map(|(pid, log)| (pid, log.to_str().unwrap().to_owned()));
        let some = |pid, log: &str| Some((pid, log.to_owned()));
        let real = r"RobloxCrashHandler.exe --attachment=attachment_0.747_Player_E6E63_last.log=C:\Users\Test User\AppData\Local\Roblox\logs\0.747.0_Player_E6E63_last.log --database=C:\logs --annotation=PID=4208 --annotation=PlatformId=2";
        assert_eq!(read(real), some(4208, r"C:\Users\Test User\AppData\Local\Roblox\logs\0.747.0_Player_E6E63_last.log"));
        assert_eq!(read(r"x.exe --annotation=pid=77 --ATTACHMENT=a.log=C:\l\b.LOG --z"), some(77, r"C:\l\b.LOG"));
        assert_eq!(read(r#"x.exe --annotation=PID=77 --attachment=a.log="C:\l\b.log""#), some(77, r"C:\l\b.log"));
        // ".log" inside the name of a folder is not the end of the path.
        let folder = r"x.exe --annotation=PID=77 --attachment=a.log=C:\my.login\b.log --z";
        assert_eq!(read(folder), some(77, r"C:\my.login\b.log"));
        for nothing in [
            r"x.exe --attachment=a.log=C:\l\b.log",
            "x.exe --annotation=PID=77",
            r"x.exe --annotation=PID= --attachment=a.log=C:\l\b.log",
            r"x.exe --annotation=PID=99999999999 --attachment=a.log=C:\l\b.log",
            r"x.exe --annotation=PID=77 --attachment=C:\l\b.log",
            r"x.exe --attachment=C:\l\b.log --annotation=PID=77 --database=C:\c.log",
            r"x.exe --annotation=PID=77 --attachment=a.txt=C:\l\b.txt",
            "",
        ] {
            assert_eq!(read(nothing), None, "{nothing}");
        }
    }

    #[test]
    fn the_command_line_tells_how_a_player_was_started() {
        for (command, how) in [
            ("", How::Unreadable),
            ("RobloxPlayerBeta.exe --Launch-To-Tray", How::ToTray),
            ("RobloxPlayerBeta.exe --app --launch-to-tray", How::ToTray),
            ("RobloxPlayerBeta.exe --app", How::AsApp),
            ("RobloxPlayerBeta.exe roblox-player:1+launchMode:App+gameinfo:x", How::AsApp),
            ("RobloxPlayerBeta.exe roblox-player:1+launchmode:play+gameinfo:x", How::Otherwise),
            ("RobloxPlayerBeta.exe --app +placelauncherurl:x", How::Otherwise),
            ("RobloxPlayerBeta.exe --app launchmode:PLAY", How::Otherwise),
            ("RobloxPlayerBeta.exe", How::Otherwise),
        ] {
            assert_eq!(How::of(command), how, "{command}");
        }
    }

    #[test]
    fn windows_times_become_unix_times() {
        assert_eq!(to_unix_ms(116_444_736_000_000_000), 0);
        assert_eq!(to_unix_ms(133_000_000_000_000_000), 1_655_526_400_000);
        assert_eq!(to_unix_ms(5), 0);
    }

    /// An answer the way Windows gives it: length and address in front, the letters behind them.
    fn answer(text: &str, len: u16, moved: isize) -> Option<String> {
        let mut buf = vec![0u64; 8];
        let head = size_of::<UNICODE_STRING>();
        let to = buf.as_mut_ptr();
        unsafe {
            for (i, c) in text.encode_utf16().enumerate() {
                to.cast::<u16>().add(head / 2 + i).write(c);
            }
            let letters = to.cast::<u8>().wrapping_offset(head as isize + moved).cast();
            to.cast::<UNICODE_STRING>().write(UNICODE_STRING { Length: len, MaximumLength: len, Buffer: letters });
        }
        text_in(&buf)
    }

    #[test]
    fn an_answer_is_read_only_inside_its_own_memory() {
        assert_eq!(answer("a งาน", 10, 0).as_deref(), Some("a งาน"));
        assert_eq!(answer("full", 48, 0).map(|t| t.len()), Some(24), "up to the last byte");
        for (len, moved) in [(0, 0), (7, 0), (50, 0), (8, 1), (8, -64), (8, 48), (2, 4096)] {
            assert_eq!(answer("text", len, moved), None, "{len} bytes at {moved}");
        }
        assert_eq!(text_in(&[]), None);
    }
}
