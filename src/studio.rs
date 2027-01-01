// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Roblox Studio: where it is, what was opened in it lately, and opening things with it.
//!
//! Everything goes through the command line Roblox documents for Studio
//! (create.roblox.com/docs/studio/cli). Studio signs in by itself, so nothing about the account is
//! handed over, and its settings in the registry are only ever read.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
use winreg::RegKey;

use crate::api::{games_by_universe, other_build, par_map, players_by_ids, str_of, Call};
use crate::fastflags::{load_fastflags, sync_to_version_dir, FastFlagsConfig};

pub const EXE: &str = "RobloxStudioBeta.exe";
/// Roblox's own installer, for a PC without Studio.
pub const INSTALLER: &str = "https://setup.rbxcdn.com/RobloxStudioInstaller.exe";
pub const CREATOR_HUB: &str = "https://create.roblox.com/dashboard/creations";
const SETTINGS_KEY: &str = r"Software\Roblox\RobloxStudio";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StudioConfig {
    /// Give Studio the FastFlags of this app as well.
    pub fastflags: bool,
    /// Tell Discord that Studio is open. Never says which place.
    pub discord: bool,
}

impl Default for StudioConfig {
    fn default() -> Self {
        Self { fastflags: false, discord: true }
    }
}

impl StudioConfig {
    pub fn from_json(v: &Value) -> Self {
        let def = Self::default();
        let flag = |key: &str, or: bool| v[key].as_bool().unwrap_or(or);
        Self { fastflags: flag("fastflags", def.fastflags), discord: flag("discord", def.discord) }
    }

    pub fn to_json(self) -> Value {
        json!({ "fastflags": self.fastflags, "discord": self.discord })
    }
}

/// What to open in Studio.
#[derive(Clone, PartialEq, Debug)]
pub enum Target {
    /// Its start page.
    Start,
    Place { place: u64, universe: u64 },
    File(PathBuf),
}

/// An experience the account can edit.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Creation {
    pub universe: u64,
    pub place: u64,
    pub name: String,
    /// The group it belongs to, or 0.
    pub group: u64,
    /// Who made it, when that is neither the account nor one of its groups.
    pub by: String,
    pub public: bool,
    pub updated: Option<SystemTime>,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Creations {
    pub list: Vec<Creation>,
    /// The groups something can be edited in.
    pub groups: Vec<(u64, String)>,
    /// Groups whose experiences could not be read.
    pub failed: usize,
}

/// A place file on this PC that Studio had open.
#[derive(Clone, PartialEq, Debug)]
pub struct RecentFile {
    pub path: PathBuf,
    pub opened: Option<SystemTime>,
}

/// What this PC knows about Studio.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Local {
    pub exe: Option<PathBuf>,
    pub files: Vec<RecentFile>,
    /// Experiences by when Studio last opened them.
    pub opened: HashMap<u64, Option<SystemTime>>,
    /// The account Studio was last used with, when that is another one.
    pub last_account: Option<String>,
}

/// The version Roblox hands out, and whether it is the one on this PC.
#[derive(Clone, PartialEq, Debug)]
pub struct Newest {
    pub version: String,
    pub here: bool,
}

/// Everything the page shows.
#[derive(Default)]
pub struct Workshop {
    /// Studio was on this PC when the app started, or when the page last looked.
    pub installed: bool,
    pub local: Option<Local>,
    pub creations: Option<Result<Creations, String>>,
    pub loading: bool,
    pub newest: Option<Result<Newest, String>>,
    /// What was opened last, and when: Studio takes a while to show up, and a second click would
    /// start a second one.
    pub opening: Option<(Target, Instant)>,
    /// How many Studio windows are running.
    pub running: usize,
    pub since: Option<u64>,
    /// The group being looked at. `None`: everything.
    pub group: Option<u64>,
    pub find: String,
    pub choosing: bool,
}

impl Workshop {
    pub fn can_edit(&self, universe: u64) -> bool {
        matches!(&self.creations, Some(Ok(c)) if c.list.iter().any(|x| x.universe == universe))
    }

    /// What to show: the chosen group, the searched words, newest work first.
    pub fn shown(&self) -> Vec<&Creation> {
        let Some(Ok(all)) = &self.creations else { return Vec::new() };
        let want = self.find.trim().to_lowercase();
        let mut list: Vec<&Creation> = all
            .list
            .iter()
            .filter(|c| self.group.is_none_or(|g| c.group == g && c.by.is_empty()))
            .filter(|c| want.is_empty() || c.name.to_lowercase().contains(&want))
            .collect();
        list.sort_by_key(|c| std::cmp::Reverse((self.opened(c.universe), c.updated)));
        list
    }

    /// When Studio last had it open.
    pub fn opened(&self, universe: u64) -> Option<SystemTime> {
        *self.local.as_ref()?.opened.get(&universe)?
    }

    /// False while Studio is still starting with the same thing.
    pub fn may_open(&mut self, target: &Target) -> bool {
        const STARTING: Duration = Duration::from_secs(8);
        if matches!(&self.opening, Some((t, at)) if t == target && at.elapsed() < STARTING) {
            return false;
        }
        self.opening = Some((target.clone(), Instant::now()));
        true
    }
}

// ---------------------------------------------------------------- finding Studio

/// The program in a registered command, when it is Studio itself and still there.
fn exe_of_command(cmd: &str) -> Option<PathBuf> {
    let cmd = cmd.trim();
    let end = cmd.to_ascii_lowercase().find(&EXE.to_ascii_lowercase())? + EXE.len();
    let path = PathBuf::from(cmd[..end].trim_start_matches('"'));
    path.is_file().then_some(path)
}

/// The Studio that links open, or the newest one on disk when another launcher took the links over.
pub fn find_studio() -> Option<PathBuf> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let registered = hkcu
        .open_subkey_with_flags(r"Software\Classes\roblox-studio\shell\open\command", KEY_READ)
        .and_then(|k| k.get_value::<String, _>(""))
        .ok()
        .and_then(|cmd| exe_of_command(&cmd));
    registered.or_else(|| {
        let roots = ["LOCALAPPDATA", "ProgramFiles(x86)", "ProgramFiles"];
        let dirs = roots.iter().filter_map(std::env::var_os).map(|r| PathBuf::from(r).join("Roblox").join("Versions"));
        let found = dirs.filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten().map(|e| e.path().join(EXE));
        found.filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p))).max().map(|x| x.1)
    })
}

/// Asks Roblox which version is the newest.
pub fn newest(exe: &Path) -> Result<Newest, String> {
    let v = Call::get("clientsettingscdn", "v2/client-version/WindowsStudio64").json()?;
    // Studio lives in a folder named after its build.
    let folder = exe.parent().and_then(|d| d.file_name()).and_then(|n| n.to_str());
    Ok(Newest { version: str_of(&v["version"]), here: crate::app::DEMO || folder.and_then(|folder| other_build(&v, folder)).is_none() })
}

// ---------------------------------------------------------------- opening

fn arguments(target: &Target) -> Vec<OsString> {
    let words = |list: &[&str]| list.iter().map(OsString::from).collect::<Vec<_>>();
    match target {
        Target::Start => Vec::new(),
        Target::Place { place, universe } => {
            words(&["--task", "EditPlace", "--placeId", &place.to_string(), "--universeId", &universe.to_string()])
        }
        Target::File(path) => {
            let mut args = words(&["--task", "EditFile", "--localPlaceFile"]);
            args.push(path.into());
            args
        }
    }
}

/// A place file that is there to be opened.
pub fn is_place_file(path: &Path) -> bool {
    let kind = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
    (kind.eq_ignore_ascii_case("rbxl") || kind.eq_ignore_ascii_case("rbxlx")) && path.is_absolute() && path.is_file()
}

pub fn open(target: &Target, use_flags: bool) -> Result<(), String> {
    if let Target::File(path) = target {
        if !is_place_file(path) {
            return Err(format!("{} is not there any more", path.display()));
        }
    }
    let exe = find_studio().ok_or("Roblox Studio is not installed")?;
    if use_flags {
        follow_flags(&load_fastflags(), &[])?;
    }
    // Studio writes its whole log to the output of the program that started it.
    let quiet = || std::process::Stdio::null();
    // Without this it would inherit the lower priority of a DXMproject with a CPU limit.
    const NORMAL_PRIORITY: u32 = 0x20;
    let mut studio = Command::new(exe);
    studio.args(arguments(target)).stdin(quiet()).stdout(quiet()).stderr(quiet()).creation_flags(NORMAL_PRIORITY);
    let started = studio.spawn();
    started.map(|_| ()).map_err(|e| format!("Windows could not start Studio: {e}"))
}

// ---------------------------------------------------------------- FastFlags

/// Changed FastFlags go to Studio too. Without Studio there is nothing to do.
pub fn follow_flags(flags: &FastFlagsConfig, removed: &[&str]) -> Result<(), String> {
    match find_studio().as_deref().and_then(Path::parent) {
        Some(dir) => sync_to_version_dir(dir, flags, None, removed),
        None => Ok(()),
    }
}

/// Turns the FastFlags on for Studio, or takes them out of its folder again.
pub fn switch_flags(on: bool) -> Result<(), String> {
    let exe = find_studio().ok_or("Roblox Studio is not installed")?;
    let flags = load_fastflags();
    put_flags(exe.parent().ok_or("Studio has no folder")?, on.then_some(&flags), &flags)
}

/// Writes the wanted flags, or takes out what the saved ones had put there.
fn put_flags(dir: &Path, wanted: Option<&FastFlagsConfig>, saved: &FastFlagsConfig) -> Result<(), String> {
    match wanted {
        // The frame limit is a setting for playing, so Studio keeps its own.
        Some(flags) => sync_to_version_dir(dir, flags, None, &[]),
        None => {
            let own: Vec<&str> = saved.custom_flags.keys().map(|k| k.trim()).collect();
            sync_to_version_dir(dir, &FastFlagsConfig::default(), None, &own)
        }
    }
}

// ---------------------------------------------------------------- what Studio remembers

/// Reads a date the way Studio saves it: Qt's `@DateTime(...)`, one byte to a UTF-16 unit, holding
/// a day number, the milliseconds of that day, and which clock they are on.
fn qt_time(raw: &[u8], local_offset: i64) -> Option<SystemTime> {
    let bytes: Vec<u8> = raw.chunks_exact(2).map(|c| c[0]).collect();
    // Four bytes of type and one for "empty" come before the date.
    let data = bytes.strip_prefix(b"@DateTime(")?.get(5..18)?;
    let day = i64::from_be_bytes(data[..8].try_into().ok()?);
    let ms = u32::from_be_bytes(data[8..12].try_into().ok()?);
    // 1 is UTC; 0 is the clock on the wall.
    let offset = if data[12] == 1 { 0 } else { local_offset };
    // Day 2,440,588 is 1 January 1970.
    let secs = day.checked_sub(2_440_588)?.checked_mul(86_400)?.checked_add(i64::from(ms / 1000))?.checked_sub(offset)?;
    UNIX_EPOCH.checked_add(Duration::from_secs(u64::try_from(secs).ok()?))
}

/// Seconds this PC's clock is ahead of UTC.
fn local_offset() -> i64 {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
    let (mut here, mut utc) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        GetLocalTime(&mut here);
        GetSystemTime(&mut utc);
    }
    let of = |t: &SYSTEMTIME| seconds([t.wYear, t.wMonth, t.wDay].map(i64::from), [t.wHour, t.wMinute, t.wSecond].map(i64::from));
    // Every time zone is a multiple of 15 minutes; the clock may tick between the two readings.
    ((of(&here) - of(&utc)) as f64 / 900.0).round() as i64 * 900
}

/// What Studio remembers, and the account it was last used with.
fn read_local(user: u64) -> (Local, Option<u64>) {
    let mut out = Local { exe: find_studio(), ..Default::default() };
    let Ok(root) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(SETTINGS_KEY, KEY_READ) else {
        return (out, None);
    };
    let offset = local_offset();
    let mut last: Option<(SystemTime, u64)> = None;
    for name in root.enum_keys().flatten() {
        let Ok(key) = root.open_subkey_with_flags(&name, KEY_READ) else { continue };
        // Every account has a list of files and a list of places, with its number in the name.
        let files = name.strip_suffix("rbxRecentFiles_v03");
        let places = name.strip_prefix("rbxRecentRobloxApiGames_v02_");
        let Some(account) = files.or(places).and_then(|n| n.parse::<u64>().ok()) else { continue };
        let mut when = |key: &RegKey, name: &str| {
            let t = key.get_raw_value(name).ok().and_then(|v| qt_time(&v.bytes, offset));
            last = last.max(t.map(|t| (t, account)));
            t
        };
        if files.is_some() {
            // The files belong to whoever uses this PC, whichever account Studio was on.
            for i in 0..key.get_value::<u32, _>("rbxRecentFilesCount").unwrap_or(0).min(50) {
                let Ok(path) = key.get_value::<String, _>(format!("{i}name")) else { continue };
                let path = PathBuf::from(path.replace('/', "\\"));
                let opened = when(&key, &format!("{i}lastReadTime"));
                match out.files.iter_mut().find(|f| f.path == path) {
                    Some(f) => f.opened = f.opened.max(opened),
                    None => out.files.push(RecentFile { path, opened }),
                }
            }
        } else {
            for i in 0..key.get_value::<u32, _>("rbxRecentRobloxApiGamesCount").unwrap_or(0).min(50) {
                let id = key.get_value::<String, _>(format!("d{i}gameId")).ok().and_then(|s| s.parse().ok());
                let opened = when(&key, &format!("d{i}elastReadTime"));
                if let Some(id) = id.filter(|_| account == user) {
                    out.opened.insert(id, opened);
                }
            }
        }
    }
    out.files.retain(|f| is_place_file(&f.path));
    out.files.sort_by(|a, b| b.opened.cmp(&a.opened));
    out.files.truncate(12);
    (out, last.map(|l| l.1))
}

/// Reads what is on this PC. The demo gets made-up files and never looks at the real ones.
pub fn look_around(user: u64) -> Local {
    if !crate::app::DEMO {
        let (mut local, last) = read_local(user);
        if let Some(other) = last.filter(|id| *id != user) {
            let found = players_by_ids(&[other], None).ok().and_then(|u| u.into_iter().next());
            local.last_account = found.map(|u| u.names.user).filter(|n| !n.is_empty());
        }
        return local;
    }
    let ago = |hours: u64| SystemTime::now().checked_sub(Duration::from_secs(hours * 3600));
    let file = |path: &str, hours| RecentFile { path: path.into(), opened: ago(hours) };
    Local {
        exe: Some(PathBuf::from(r"C:\Demo\version-demo").join(EXE)),
        files: vec![file(r"C:\Projects\Obby\Obby.rbxl", 3), file(r"C:\Projects\Tycoon\Tycoon test.rbxlx", 52)],
        opened: HashMap::from([(295_594, ago(5))]),
        last_account: None,
    }
}

// ---------------------------------------------------------------- what the account can edit

fn to_creation(v: &Value, group: u64) -> Option<Creation> {
    let place = v["rootPlaceId"].as_u64().or_else(|| v["rootPlace"]["id"].as_u64())?;
    Some(Creation {
        universe: v["id"].as_u64()?,
        place,
        name: str_of(&v["name"]),
        group,
        by: String::new(),
        public: v["privacyType"].as_str().is_none_or(|p| p.eq_ignore_ascii_case("public")),
        updated: v["updated"].as_str().and_then(iso_time),
    })
}

/// `2026-12-18T21:25:22.123Z`, always UTC.
fn iso_time(text: &str) -> Option<SystemTime> {
    let n = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let secs = seconds([n(0, 4)?, n(5, 7)?, n(8, 10)?], [n(11, 13)?, n(14, 16)?, n(17, 19)?]);
    UNIX_EPOCH.checked_add(Duration::from_secs(u64::try_from(secs).ok()?))
}

/// Seconds since 1970 of a year, month and day, and an hour, minute and second.
fn seconds([y, m, d]: [i64; 3], [hour, min, sec]: [i64; 3]) -> i64 {
    // Counting years from March puts the leap day last.
    let y = if m <= 2 { y - 1 } else { y };
    let of_year = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let days = y * 365 + y / 4 - y / 100 + y / 400 + of_year - 719_468;
    days * 86_400 + hour * 3600 + min * 60 + sec
}

/// Every page of a list, up to 300 entries.
fn pages(url: &str, cookie: Option<&str>) -> Result<Vec<Value>, String> {
    let (mut all, mut cursor) = (Vec::new(), String::new());
    for _ in 0..6 {
        let next = if cursor.is_empty() { String::new() } else { format!("&cursor={}", crate::api::enc(&cursor)) };
        let mut v = Call::read(format!("{url}{next}")).cookie(cookie).json()?;
        if let Value::Array(list) = v["data"].take() {
            all.extend(list);
        }
        cursor = str_of(&v["nextPageCursor"]);
        if cursor.is_empty() {
            break;
        }
    }
    Ok(all)
}

/// The account's own experiences and those of its groups, private ones included, and what else
/// Studio opened for it: places of friends, for example.
pub fn fetch_creations(cookie: &str, opened: &[u64]) -> Result<Creations, String> {
    if crate::app::DEMO {
        // The public experiences of Roblox's own account.
        let list = pages("https://games.roblox.com/v2/users/1/games?accessFilter=Public&limit=50&sortOrder=Desc", None)?;
        return Ok(Creations { list: list.iter().filter_map(|v| to_creation(v, 0)).collect(), ..Default::default() });
    }
    let what = "isArchived=false&limit=50&sortOrder=Desc";
    let own = pages(&format!("https://develop.roblox.com/v1/user/universes?{what}"), Some(cookie))?;
    let mut out = Creations { list: own.iter().filter_map(|v| to_creation(v, 0)).collect(), ..Default::default() };

    let groups = Call::get("develop", "v1/user/groups/canmanagegamesoritems").cookie(Some(cookie)).json();
    let groups = match &groups {
        Ok(v) => v["data"].as_array().into_iter().flatten().filter_map(|g| Some((g["id"].as_u64()?, str_of(&g["name"])))).collect(),
        Err(_) => {
            out.failed += 1;
            Vec::new()
        }
    };
    let found = par_map(&groups, 4, |(id, _)| pages(&format!("https://develop.roblox.com/v1/groups/{id}/universes?{what}"), Some(cookie)));
    let mut seen: HashSet<u64> = out.list.iter().map(|c| c.universe).collect();
    for ((id, name), list) in groups.into_iter().zip(found) {
        match list {
            Ok(list) => {
                let new: Vec<_> = list.iter().filter_map(|v| to_creation(v, id)).filter(|c| seen.insert(c.universe)).collect();
                if !new.is_empty() {
                    out.groups.push((id, name));
                    out.list.extend(new);
                }
            }
            Err(_) => out.failed += 1,
        }
    }
    let others: Vec<u64> = opened.iter().copied().filter(|id| !seen.contains(id)).collect();
    for g in games_by_universe(&others).into_iter().filter(|g| g.place != 0 && !g.name.is_empty()) {
        out.list.push(Creation { universe: g.universe, place: g.place, name: g.name, by: g.creator.name, public: true, ..Default::default() });
    }
    Ok(out)
}

/// "5 minutes ago", for dates in the past.
pub fn ago(when: SystemTime, now: SystemTime) -> String {
    let secs = now.duration_since(when).unwrap_or_default().as_secs();
    let (n, unit) = match secs {
        0..60 => return "just now".to_owned(),
        60..3600 => (secs / 60, "minute"),
        3600..86_400 => (secs / 3600, "hour"),
        86_400..2_592_000 => (secs / 86_400, "day"),
        2_592_000..31_536_000 => (secs / 2_592_000, "month"),
        _ => (secs / 31_536_000, "year"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fastflags::Switch;

    fn unix(secs: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(secs)
    }

    #[test]
    fn studio_gets_the_arguments_roblox_documents() {
        let text = |t| arguments(&t).into_iter().map(|a| a.into_string().unwrap()).collect::<Vec<_>>().join("|");
        assert_eq!(text(Target::Start), "");
        assert_eq!(text(Target::Place { place: 7, universe: 9 }), "--task|EditPlace|--placeId|7|--universeId|9");
        // One argument, so spaces and Thai letters need no quoting here.
        assert_eq!(text(Target::File(r"C:\งาน\My place.rbxl".into())), r"--task|EditFile|--localPlaceFile|C:\งาน\My place.rbxl");
    }

    #[test]
    fn only_place_files_that_exist_are_opened() {
        let dir = std::env::temp_dir().join(format!("dxm_studio_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, ok) in [("a.rbxl", true), ("b.RBXLX", true), ("c.exe", false), ("d.rbxm", false)] {
            std::fs::write(dir.join(name), b"x").unwrap();
            assert_eq!(is_place_file(&dir.join(name)), ok, "{name}");
        }
        assert!(!is_place_file(&dir.join("gone.rbxl")));
        assert!(!is_place_file(Path::new("a.rbxl")));
        let exe = dir.join("Roblox Studio").join(EXE);
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, b"x").unwrap();
        assert_eq!(exe_of_command(&format!("\"{}\" %1", exe.display())), Some(exe.clone()));
        assert_eq!(exe_of_command(&format!("{} %1", exe.display())), Some(exe));
        assert_eq!(exe_of_command(r#""C:\Other\Launcher.exe" %1"#), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn turning_the_flags_off_leaves_nothing_of_ours_behind() {
        let dir = std::env::temp_dir().join(format!("dxm_studio_flags_{}", std::process::id()));
        let file = dir.join("ClientSettings").join("ClientAppSettings.json");
        let mut flags = FastFlagsConfig::default();
        *flags.switch(Switch::Shadows) = true;
        flags.custom_flags.insert("FFlagMine".to_owned(), Value::Bool(true));
        put_flags(&dir, Some(&flags), &flags).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("FFlagMine") && text.contains("FIntRenderShadowIntensity"));
        put_flags(&dir, None, &flags).unwrap();
        assert!(!file.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_the_dates_studio_saves() {
        let mut bytes = b"@DateTime(".to_vec();
        // Day 0x258ED9 is 26 December 2026; 0x02C07212 ms is 12:49:26. Taken from a real entry.
        bytes.extend([0, 0, 0, 0x10, 0, 0, 0, 0, 0, 0, 0x25, 0x8E, 0xD9, 0x02, 0xC0, 0x72, 0x12, 0]);
        let raw = |b: &[u8]| b.iter().chain(b")").flat_map(|x| [*x, 0]).collect::<Vec<u8>>();
        assert_eq!(qt_time(&raw(&bytes), 0), iso_time("2026-12-26T12:49:26Z"));
        assert_eq!(qt_time(&raw(&bytes), 7 * 3600), iso_time("2026-12-26T05:49:26Z"));
        // The same moment marked as UTC is not moved.
        *bytes.last_mut().unwrap() = 1;
        assert_eq!(qt_time(&raw(&bytes), 7 * 3600), iso_time("2026-12-26T12:49:26Z"));
        assert_eq!(qt_time(b"", 0), None);
        assert_eq!(qt_time(&raw(&bytes[..16]), 0), None);
    }

    #[test]
    fn reads_the_dates_roblox_sends() {
        assert_eq!(iso_time("1970-01-01T00:00:00Z"), Some(unix(0)));
        assert_eq!(iso_time("2024-02-29T23:59:59.5Z"), Some(unix(1_709_251_199)));
        assert_eq!(iso_time("2026-03-01T00:00:00Z"), Some(unix(1_772_323_200)));
        assert_eq!(iso_time("yesterday"), None);
        assert_eq!(local_offset() % 900, 0);
    }

    #[test]
    fn says_how_long_ago_something_was() {
        let now = unix(100_000_000);
        let text = |s: u64| ago(now - Duration::from_secs(s), now);
        assert_eq!([text(5), text(60), text(7200), text(86_400)], ["just now", "1 minute ago", "2 hours ago", "1 day ago"]);
        assert_eq!(ago(now + Duration::from_secs(9), now), "just now");
    }

    #[test]
    fn private_experiences_and_odd_answers_are_read() {
        let own = json!({ "id": 9, "name": "Obby", "rootPlaceId": 7, "privacyType": "Private", "updated": "2026-12-18T21:25:22Z" });
        let c = to_creation(&own, 0).unwrap();
        assert_eq!((c.universe, c.place, c.public, c.updated.is_some()), (9, 7, false, true));
        let listed = json!({ "id": 9, "name": "Obby", "rootPlace": { "id": 7 } });
        assert!(to_creation(&listed, 3).is_some_and(|c| c.public && c.group == 3));
        assert_eq!(to_creation(&json!({ "id": 9, "rootPlaceId": null }), 0), None);
    }

    #[test]
    fn the_last_opened_comes_first_and_filters_work() {
        let c = |universe, name: &str, group, updated| Creation {
            universe,
            name: name.to_owned(),
            group,
            updated: Some(unix(updated)),
            ..Default::default()
        };
        let mut friend = c(4, "Friend's town", 0, 1);
        friend.by = "Friend".to_owned();
        let list = vec![c(1, "Old Obby", 0, 10), c(2, "Tycoon", 5, 30), c(3, "New OBBY", 0, 20), friend];
        let mut w = Workshop {
            local: Some(Local { opened: HashMap::from([(1, Some(unix(99)))]), ..Default::default() }),
            creations: Some(Ok(Creations { list, ..Default::default() })),
            ..Default::default()
        };
        let ids = |w: &Workshop| w.shown().iter().map(|c| c.universe).collect::<Vec<_>>();
        assert_eq!(ids(&w), [1, 2, 3, 4]);
        w.find = " obby ".to_owned();
        assert_eq!(ids(&w), [1, 3]);
        (w.find, w.group) = (String::new(), Some(0));
        assert_eq!(ids(&w), [1, 3], "a friend's place is not one's own");
        w.group = Some(5);
        assert_eq!(ids(&w), [2]);
        assert!(w.can_edit(3) && !w.can_edit(8));
    }

    #[test]
    fn a_second_click_does_not_start_a_second_studio() {
        let mut w = Workshop::default();
        let (a, b) = (Target::Start, Target::Place { place: 1, universe: 2 });
        assert!(w.may_open(&a) && !w.may_open(&a) && w.may_open(&b));
    }

    #[test]
    fn settings_survive_a_round_trip() {
        let c = StudioConfig { fastflags: true, discord: false };
        assert_eq!(StudioConfig::from_json(&c.to_json()), c);
        assert_eq!(StudioConfig::from_json(&Value::Null), StudioConfig::default());
    }
}
