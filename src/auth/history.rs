// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What happened before: the games played and pinned, and what was already announced.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde_json::{json, Value};

use super::files::{data_dir, read_text, replace};

/// A list of places, such as `recent.txt`: one number per line, newest first.
pub fn read_ids(file: &str) -> Vec<u64> {
    read_text(&data_dir().join(file)).map_or_else(Vec::new, |text| ids_from(&text))
}

pub fn write_ids(file: &str, ids: &[u64]) {
    let _ = replace(&data_dir().join(file), ids_to(ids).as_bytes(), false);
}

fn ids_from(text: &str) -> Vec<u64> {
    text.lines().filter_map(|line| line.trim().parse().ok()).collect()
}

fn ids_to(ids: &[u64]) -> String {
    ids.iter().map(u64::to_string).collect::<Vec<_>>().join("\n")
}

/// News the user has had, so that it doesn't come again at every start. In order, so that the same
/// things make the same file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Announced {
    /// The folder names of Roblox versions. For this app, `dxmproject:` and the tag of the release.
    pub updates: BTreeSet<String>,
    /// Who asked to be friends, by the account they asked. 0 for requests from before it was known
    /// who is signed in.
    pub requests: BTreeMap<u64, BTreeSet<u64>>,
}

// Their names in the file.
const UPDATES: &str = "update_uploads";
const REQUESTS: &str = "friend_requests_by_user";

impl Announced {
    fn file() -> PathBuf {
        data_dir().join("seen_notifications.json")
    }

    pub fn load() -> Self {
        read_text(&Self::file()).map_or_else(Self::default, |text| Self::read(&text))
    }

    pub fn save(&self) {
        let _ = replace(&Self::file(), self.written().as_bytes(), false);
    }

    /// Takes what makes sense and leaves out the rest.
    fn read(text: &str) -> Self {
        let file: Value = serde_json::from_str(text).unwrap_or_default();
        let mut all = Self::default();
        let updates = file[UPDATES].as_array().into_iter().flatten().filter_map(Value::as_str);
        all.updates.extend(updates.filter(|name| !name.is_empty()).map(str::to_owned));
        for (me, people) in file[REQUESTS].as_object().into_iter().flatten() {
            let people = people.as_array().into_iter().flatten().filter_map(Value::as_u64).filter(|id| *id != 0);
            if let Ok(me) = me.parse() {
                all.requests.entry(me).or_default().extend(people);
            }
        }
        all.drop_empty()
    }

    fn written(&self) -> String {
        let all = self.clone().drop_empty();
        format!("{:#}", json!({ UPDATES: all.updates, REQUESTS: all.requests }))
    }

    fn drop_empty(mut self) -> Self {
        self.requests.retain(|_, people| !people.is_empty());
        self
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn known(updates: &[&str], requests: &[(u64, &[u64])]) -> Announced {
        Announced {
            updates: updates.iter().map(|name| (*name).to_owned()).collect(),
            requests: requests.iter().map(|(me, ids)| (*me, ids.iter().copied().collect())).collect(),
        }
    }

    #[test]
    fn ids_are_one_per_line_and_bad_lines_are_skipped() {
        for (text, expected) in [
            ("1818\n920587237", &[1818, 920587237][..]),
            (" 5 \r\n\r\nabc\r\n-3\r\n7", &[5, 7]),
            ("", &[]),
            ("2\n2\n1\n", &[2, 2, 1]),
            ("18446744073709551615\n18446744073709551616\n1.5\n3 4", &[u64::MAX]),
        ] {
            assert_eq!(ids_from(text), expected, "{text:?}");
        }
        assert_eq!(ids_to(&[3, 1, 2]), "3\n1\n2");
        assert_eq!(ids_to(&[]), "");
    }

    #[test]
    fn lists_keep_their_order_on_disk() {
        let file = data_dir().join("ids_for_a_test.txt");
        assert!(read_ids("ids_for_a_test.txt").is_empty());
        write_ids("ids_for_a_test.txt", &[3, 1, 2]);
        assert_eq!(read_ids("ids_for_a_test.txt"), [3, 1, 2]);
        write_ids("ids_for_a_test.txt", &[]);
        assert_eq!(fs::read(&file).unwrap(), b"");
        fs::write(&file, [b'1', b'\n', 0xff]).unwrap();
        assert!(read_ids("ids_for_a_test.txt").is_empty());
        fs::remove_file(&file).unwrap();
    }

    #[test]
    fn old_news_stays_old_after_a_restart() {
        assert_eq!(Announced::load(), Announced::default());
        let updates = ["version-abc123", "dxmproject:v1.1.0"];
        known(&updates, &[(42, &[1002, 1001]), (0, &[5]), (7, &[])]).save();
        assert_eq!(Announced::load(), known(&updates, &[(42, &[1001, 1002]), (0, &[5])]));
        fs::remove_file(Announced::file()).unwrap();
    }

    #[test]
    fn news_is_written_in_order() {
        let file = |all: Announced| serde_json::from_str::<Value>(&all.written()).unwrap();
        let some = file(known(&["b", "a"], &[(42, &[1002, 9, 1001]), (9, &[])]));
        assert_eq!(some, json!({ "friend_requests_by_user": { "42": [9, 1001, 1002] }, "update_uploads": ["a", "b"] }));
        assert_eq!(file(Announced::default()), json!({ "friend_requests_by_user": {}, "update_uploads": [] }));
    }

    #[test]
    fn only_what_makes_sense_was_announced() {
        for (text, expected) in [
            (
                r#"{"update_uploads":["version-abc123"],"friend_requests_by_user":{"42":[1001,1002]}}"#,
                known(&["version-abc123"], &[(42, &[1001, 1002])]),
            ),
            (r#"{"friend_requests_by_user":{"42":[0,7,"x"],"me":[1],"9":[]}}"#, known(&[], &[(42, &[7])])),
            (r#"{"update_uploads":["","a",3]}"#, known(&["a"], &[])),
            (
                r#"{"update_uploads":"a","friend_requests_by_user":{"0":[5],"1":5,"2":[-1,1.5]}}"#,
                known(&[], &[(0, &[5])]),
            ),
            (r#"{"update_uploads":["a"],"friend_requests_by_user":[[1]]}"#, known(&["a"], &[])),
            ("nonsense", known(&[], &[])),
            ("[]", known(&[], &[])),
            ("{}", known(&[], &[])),
            ("", known(&[], &[])),
        ] {
            assert_eq!(Announced::read(text), expected, "{text}");
        }
    }
}
