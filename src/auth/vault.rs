// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Sessions, encrypted by Windows so that only this user on this PC can read them.

use std::fmt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::slice;

use serde_json::{json, Value};
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};

use super::files::{data_dir, read, replace, wipe};
use crate::types::{Names, Now, Player};

/// Never a window of Windows' own in between.
const QUIETLY: u32 = CRYPTPROTECT_UI_FORBIDDEN;

/// Encrypts for the current Windows user (DPAPI). The result is Windows' own block and nothing
/// around it.
pub fn seal(plain: &[u8]) -> Option<Vec<u8>> {
    ask_windows(plain, |from, to| unsafe { CryptProtectData(from, null(), null(), null(), null(), QUIETLY, to) })
}

/// What `seal` was given. `None` if Windows refuses, as it does with data of another user or PC.
pub fn unseal(sealed: &[u8]) -> Option<Vec<u8>> {
    ask_windows(sealed, |from, to| unsafe { CryptUnprotectData(from, null_mut(), null(), null(), null(), QUIETLY, to) })
}

/// `change` is given a block to read and one to fill, and says whether that worked.
fn ask_windows(
    given: &[u8],
    change: impl FnOnce(&CRYPT_INTEGER_BLOB, &mut CRYPT_INTEGER_BLOB) -> i32,
) -> Option<Vec<u8>> {
    let size = u32::try_from(given.len()).ok().filter(|size| *size > 0)?;
    let from = CRYPT_INTEGER_BLOB { cbData: size, pbData: given.as_ptr().cast_mut() };
    let mut to = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
    let done = change(&from, &mut to) != 0 && !to.pbData.is_null();
    // SAFETY: Windows has only read `from`, which points to `given`. What it put in `to` is ours to
    // copy and to free, and freeing null does nothing.
    unsafe {
        let copy = done.then(|| slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec());
        LocalFree(to.pbData.cast());
        copy
    }
}

fn lock_away(path: &Path, text: &str) -> Result<(), String> {
    let refused = "Windows could not encrypt the sign-in, so it was not saved.";
    let sealed = seal(text.as_bytes()).ok_or(refused)?;
    replace(path, &sealed, true).map_err(|e| e.to_string())
}

fn take_out(path: &Path) -> Option<String> {
    String::from_utf8(unseal(&read(path)?)?).ok()
}

fn session() -> PathBuf {
    data_dir().join("session.dat")
}

/// Keeps the value of Roblox's `.ROBLOSECURITY` cookie, exactly as it came.
pub fn save_cookie(cookie: &str) -> Result<(), String> {
    if cookie.is_empty() {
        return Err("There is no sign-in to save.".to_owned());
    }
    lock_away(&session(), cookie)
}

/// Whether Roblox still accepts it is not known here.
pub fn load_cookie() -> Option<String> {
    take_out(&session())
}

pub fn clear_cookie() {
    wipe(&session());
}

/// An account the user can go back to without typing anything.
#[derive(Clone, PartialEq, Eq)]
pub struct SavedAccount {
    /// Whose it is. What they are doing isn't kept.
    pub player: Player,
    /// As in `save_cookie`. A secret.
    pub cookie: String,
    /// When it was used last, in Unix milliseconds. Part of the file, though nothing looks at it yet.
    pub used: u64,
}

/// Without the cookie, so that it can't end up in the log.
impl fmt::Debug for SavedAccount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let who = &self.player;
        f.debug_struct("SavedAccount").field("id", &who.id).field("name", &who.names.user).finish_non_exhaustive()
    }
}

impl SavedAccount {
    /// An entry of the file. `None` without an id, a name or a cookie. The rest can be done without.
    fn read(entry: &Value) -> Option<Self> {
        let text = |key: &str| entry[key].as_str().map(str::to_owned);
        let filled = |key: &str| text(key).filter(|t| !t.trim().is_empty());
        let (user, cookie) = (text("name")?, filled("cookie")?);
        let player = Player {
            id: entry["id"].as_u64().filter(|id| *id != 0)?,
            names: Names { shown: filled("display").unwrap_or_else(|| user.clone()), user },
            verified: entry["verified"] == true,
            face: text("headshot").unwrap_or_default(),
            now: Now::default(),
        };
        Some(Self { player, cookie, used: entry["last_used_ms"].as_u64().unwrap_or(0) })
    }

    fn entry(&self) -> Value {
        let Self { player: Player { id, names, verified, face, .. }, cookie, used } = self;
        json!({
            "id": id, "name": names.user, "display": names.shown, "verified": verified, "headshot": face,
            "last_used_ms": used, "cookie": cookie,
        })
    }
}

fn accounts_from(text: &str) -> Vec<SavedAccount> {
    let list: Value = serde_json::from_str(text).unwrap_or_default();
    list.as_array().into_iter().flatten().filter_map(SavedAccount::read).collect()
}

fn accounts_to(accounts: &[SavedAccount]) -> String {
    Value::Array(accounts.iter().map(SavedAccount::entry).collect()).to_string()
}

fn accounts_file() -> PathBuf {
    data_dir().join("accounts.dat")
}

/// In the order they were added. The menu shows them like that, and the first one takes over when
/// the one in use goes, so the list is never sorted.
pub fn load_accounts() -> Vec<SavedAccount> {
    take_out(&accounts_file()).map_or_else(Vec::new, |text| accounts_from(&text))
}

pub fn save_accounts(accounts: &[SavedAccount]) -> Result<(), String> {
    if accounts.is_empty() {
        wipe(&accounts_file());
        return Ok(());
    }
    lock_away(&accounts_file(), &accounts_to(accounts))
}

/// Adds an account at the end, or brings it up to date where it stands.
///
/// It is found by its id first. An entry that only has the same cookie counts as well: a session
/// belongs to one person, so whoever else that entry names is out of date.
pub fn keep_account(accounts: &mut Vec<SavedAccount>, who: &Player, cookie: &str, used: u64) {
    if who.id == 0 || cookie.trim().is_empty() {
        return;
    }
    let names = Names::new(&who.names.user, who.names.best());
    let player = Player { names, now: Now::default(), ..who.clone() };
    let new = SavedAccount { player, cookie: cookie.to_owned(), used };
    let by_id = accounts.iter().position(|a| a.player.id == who.id);
    let Some(place) = by_id.or_else(|| accounts.iter().position(|a| a.cookie == cookie)) else {
        accounts.push(new);
        return;
    };
    accounts[place] = new;
    let mut index = 0..;
    accounts.retain(|a| index.next() == Some(place) || (a.player.id != who.id && a.cookie != cookie));
}

#[cfg(test)]
mod tests {
    use super::super::files::tests::Scratch;
    use super::*;
    use crate::types::Doing;

    /// As Roblox sends it, warning included, and with something that isn't plain ASCII.
    const COOKIE: &str = "_|WARNING:-DO-NOT-SHARE-THIS.--|_0123ABC ไทย";

    fn user(id: u64, name: &str) -> Player {
        Player { id, names: Names::new(name, ""), ..Player::default() }
    }

    fn short(accounts: &[SavedAccount]) -> Vec<(u64, &str, &str)> {
        accounts.iter().map(|a| (a.player.id, a.player.names.user.as_str(), a.cookie.as_str())).collect()
    }

    /// What `short` leaves out.
    fn rest(a: &SavedAccount) -> (&str, &str, bool, u64) {
        (&a.player.names.shown, &a.player.face, a.player.verified, a.used)
    }

    /// The accounts of this list, as if each had signed in.
    fn list(of: &[(u64, &str, &str)]) -> Vec<SavedAccount> {
        let mut accounts = Vec::new();
        for (id, name, cookie) in of {
            keep_account(&mut accounts, &user(*id, name), cookie, 5);
        }
        accounts
    }

    #[test]
    fn windows_gives_back_what_it_encrypted() {
        for plain in [&b"x"[..], COOKIE.as_bytes(), &[0, 255, 10, 13], &vec![9; 200_000]] {
            let sealed = seal(plain).unwrap();
            assert!(!sealed.windows(plain.len().max(4)).any(|part| part == plain));
            assert_eq!(unseal(&sealed).unwrap(), plain);
        }
    }

    #[test]
    fn damaged_or_missing_data_gives_nothing() {
        let mut sealed = seal(b"a secret").unwrap();
        assert_eq!(unseal(&sealed[..sealed.len() - 1]), None);
        *sealed.last_mut().unwrap() ^= 1;
        for bad in [&sealed[..], b"", b"not encrypted", &[0; 300]] {
            assert_eq!(unseal(bad), None);
        }
        assert_eq!(seal(b""), None);
    }

    #[test]
    fn a_locked_file_opens_only_if_it_is_whole() {
        let dir = Scratch::new();
        let file = dir.file("session.dat");
        assert_eq!(take_out(&file), None);
        lock_away(&file, COOKIE).unwrap();
        assert_eq!(take_out(&file).as_deref(), Some(COOKIE));
        lock_away(&file, "the next one").unwrap();
        assert_eq!(take_out(&file).as_deref(), Some("the next one"));

        for bad in [b"plain text".to_vec(), seal(&[0xff, 0xfe]).unwrap()] {
            replace(&file, &bad, false).unwrap();
            assert_eq!(take_out(&file), None);
            assert_eq!(read(&file), Some(bad), "left alone");
        }
        let error = lock_away(&dir.file("no such folder").join("session.dat"), COOKIE).unwrap_err();
        assert!(!error.is_empty() && !error.contains(COOKIE));
    }

    #[test]
    fn the_session_is_kept_until_it_is_cleared() {
        assert_eq!(load_cookie(), None);
        assert!(save_cookie("").is_err());
        assert_eq!(load_cookie(), None);
        save_cookie(COOKIE).unwrap();
        assert!(save_cookie("").is_err());
        assert_eq!(load_cookie().as_deref(), Some(COOKIE));
        clear_cookie();
        assert!(!session().exists());
        clear_cookie();
    }

    #[test]
    fn accounts_are_kept_until_the_last_one_is_gone() {
        assert_eq!(load_accounts(), []);
        let accounts = list(&[(202, "bob", "cookie_2"), (101, "alice", COOKIE)]);
        save_accounts(&accounts).unwrap();
        assert_eq!(load_accounts(), accounts);
        save_accounts(&[]).unwrap();
        assert!(!accounts_file().exists());
        assert_eq!(load_accounts(), []);
    }

    #[test]
    fn accounts_survive_as_text() {
        let full = SavedAccount {
            player: Player {
                id: u64::MAX,
                names: Names::new("alice", "Alice \"A\" ก"),
                verified: true,
                face: "https://a.b/c.png".to_owned(),
                now: Now::default(),
            },
            cookie: " blanks stay ".to_owned(),
            used: 1_798_761_600_000,
        };
        let list = [list(&[(9, "z", "1"), (3, "a", "2")]), vec![full]].concat();
        let text = accounts_to(&list);
        assert_eq!(accounts_from(&text), list);
        assert!(!text.contains('\n'));
        let Value::Array(items) = serde_json::from_str(&text).unwrap() else { panic!("not a list") };
        let mut keys: Vec<_> = items[2].as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, ["cookie", "display", "headshot", "id", "last_used_ms", "name", "verified"]);
    }

    #[test]
    fn a_bad_entry_does_not_spoil_the_others() {
        let text = r#"[
            {"id":101,"name":"alice","cookie":"abc"},
            {"name":"no id","cookie":"x"}, {"id":0,"name":"zero","cookie":"x"}, {"id":1.5,"name":"half","cookie":"x"},
            {"id":"7","name":"text","cookie":"x"}, {"id":-7,"name":"minus","cookie":"x"},
            {"id":1,"cookie":"no name"}, {"id":1,"name":5,"cookie":"x"},
            {"id":1,"name":"no cookie"}, {"id":1,"name":"blank","cookie":"  "}, {"id":1,"name":"n","cookie":null},
            7, null, "text", [], {},
            {"id":2,"name":"","cookie":" c ","display":"  ","headshot":3,"verified":"yes","last_used_ms":-1,"new":1},
            {"id":3,"name":"cat","cookie":"d","display":"Cat","headshot":"h","verified":true,"last_used_ms":8}
        ]"#;
        let got = accounts_from(text);
        assert_eq!(short(&got), [(101, "alice", "abc"), (2, "", " c "), (3, "cat", "d")]);
        assert_eq!(got.iter().map(rest).collect::<Vec<_>>(), [("alice", "", false, 0), ("", "", false, 0), ("Cat", "h", true, 8)]);

        for bad in ["", "nonsense", "{}", "7", "null", r#"{"id":101,"name":"alice","cookie":"abc"}"#, "[{"] {
            assert_eq!(accounts_from(bad), [], "{bad}");
        }
    }

    #[test]
    fn accounts_are_added_and_updated_in_place() {
        let mut accounts = list(&[(101, "alice", "cookie_1"), (202, "bob", "cookie_2")]);
        assert_eq!(short(&accounts), [(101, "alice", "cookie_1"), (202, "bob", "cookie_2")]);

        let now = Now { doing: Doing::Playing, at: "Kite Hill".to_owned(), place: Some(21) };
        let names = Names::new("alice_new", "Al");
        let alice = Player { id: 101, names, face: "h".to_owned(), verified: true, now };
        keep_account(&mut accounts, &alice, "cookie_1_new", 77);
        assert_eq!(short(&accounts), [(101, "alice_new", "cookie_1_new"), (202, "bob", "cookie_2")]);
        assert_eq!(rest(&accounts[0]), ("Al", "h", true, 77));
        assert_eq!(rest(&accounts[1]), ("bob", "", false, 5), "the name stands in for a missing one");
        assert_eq!(accounts[0].player.now, Now::default(), "it would not be true any more");

        let before = accounts.clone();
        keep_account(&mut accounts, &user(303, "eve"), "  ", 1);
        keep_account(&mut accounts, &user(0, "eve"), "cookie_3", 1);
        assert_eq!(accounts, before);
    }

    #[test]
    fn nobody_is_in_the_list_twice() {
        let three = [(1, "a", "ca"), (2, "b", "cb"), (3, "c", "cc")];
        for (id, cookie, expected) in [
            // By its id, even if the cookie is found further up.
            (2, "ca", vec![(2, "new", "ca"), (3, "c", "cc")]),
            (1, "cc", vec![(1, "new", "cc"), (2, "b", "cb")]),
            // By its cookie, if the id is new.
            (4, "cb", vec![(1, "a", "ca"), (4, "new", "cb"), (3, "c", "cc")]),
            (4, "cd", vec![(1, "a", "ca"), (2, "b", "cb"), (3, "c", "cc"), (4, "new", "cd")]),
        ] {
            let mut accounts = list(&three);
            keep_account(&mut accounts, &user(id, "new"), cookie, 9);
            assert_eq!(short(&accounts), expected, "{id} with {cookie}");
        }

        // A list that an older version left with doubles is put right as well.
        let mut accounts = accounts_from(
            r#"[{"id":2,"name":"x","cookie":"1"},{"id":5,"name":"y","cookie":"5"},{"id":2,"name":"z","cookie":"2"},
                {"id":6,"name":"w","cookie":"2"}]"#,
        );
        assert_eq!(accounts.len(), 4);
        keep_account(&mut accounts, &user(2, "new"), "2", 9);
        assert_eq!(short(&accounts), [(2, "new", "2"), (5, "y", "5")]);
    }

    #[test]
    fn a_cookie_never_shows_up_in_debug_text() {
        let text = format!("{:?}", list(&[(101, "alice", "secret")]));
        assert!(text.contains("alice") && !text.contains("secret"), "{text}");
    }
}
