// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Small helpers: reading JSON without complaining, and writing numbers, dates, ids and addresses.

use std::collections::HashSet;
use std::fmt::Write;
use std::hash::{BuildHasher, RandomState};
use std::slice::Iter;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

/// The text of a JSON text; anything else reads as empty.
pub fn str_of(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}

/// A text that says something, without the blanks around it.
pub(super) fn filled(v: &Value) -> Option<String> {
    v.as_str().map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned)
}

/// The first of several texts that isn't empty.
pub(super) fn first_text<const N: usize>(options: [&Value; N]) -> String {
    options.into_iter().filter_map(Value::as_str).find(|t| !t.is_empty()).unwrap_or_default().to_owned()
}

pub(super) fn number(v: &Value) -> u64 {
    v.as_u64().unwrap_or(0)
}

pub(super) fn flag(v: &Value) -> bool {
    v.as_bool().unwrap_or(false)
}

/// An id, which Roblox never numbers 0.
pub(super) fn id_of(v: &Value) -> Option<u64> {
    v.as_u64().filter(|id| *id > 0)
}

/// A number that some services send as text.
pub(super) fn loose_number(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}

/// The entries of a list inside an answer. A list that isn't there has none.
pub(super) fn list<'a>(v: &'a Value, key: &str) -> Iter<'a, Value> {
    v[key].as_array().map_or(&[][..], Vec::as_slice).iter()
}

/// Each id once, in the order of its first place, without zeros.
pub(super) fn distinct(ids: impl IntoIterator<Item = u64>) -> Vec<u64> {
    let mut seen = HashSet::from([0]);
    ids.into_iter().filter(|id| seen.insert(*id)).collect()
}

pub(super) fn joined(ids: &[u64]) -> String {
    ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",")
}

/// Percent-encodes a text for use in an address.
pub fn enc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// `1234567` as `1,234,567`.
pub fn format_commas(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() * 4 / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A random UUID. It only ties a few requests together for Roblox and is not a secret.
pub fn new_session_id() -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    let half = || u128::from(RandomState::new().hash_one(n));
    let bits = half() << 64 | half();
    // Two places are fixed: the version, 4, and the variant, 8 to b.
    let bits = bits & !(0xf << 76) | 4 << 76;
    let bits = bits & !(3 << 62) | 2 << 62;
    let hex = format!("{bits:032x}");
    [&hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]].join("-")
}

/// An ISO time as month/day/year.
pub(super) fn short_date(iso: &str) -> Option<String> {
    let day = iso.split_once('T').map_or(iso, |(day, _)| day);
    let parts: Vec<u16> = day.split('-').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    match parts[..] {
        [y, m @ 1..=12, d @ 1..=31] => Some(format!("{m}/{d}/{y}")),
        _ => None,
    }
}

/// The day of an ISO time as it is written, such as `2017-05-30`.
pub(super) fn day_of(v: &Value) -> String {
    str_of(v).chars().take(10).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn addresses_are_escaped() {
        for (plain, escaped) in
            [("a b", "a%20b"), ("vip+1", "vip%2B1"), ("é", "%C3%A9"), ("ก", "%E0%B8%81"), ("-_.~", "-_.~"), ("", "")]
        {
            assert_eq!(enc(plain), escaped);
        }
    }

    #[test]
    fn numbers_are_grouped() {
        for (n, text) in
            [(0, "0"), (999, "999"), (1000, "1,000"), (1_234_567, "1,234,567"), (u64::MAX, "18,446,744,073,709,551,615")]
        {
            assert_eq!(format_commas(n), text);
        }
    }

    #[test]
    fn session_ids_are_uuids_and_never_repeat() {
        let many = || (0..2000).map(|_| new_session_id()).collect::<Vec<_>>();
        let (mut all, more) = super::super::both(many, many);
        all.extend(more);
        for id in &all {
            let parts: Vec<&str> = id.split('-').collect();
            assert_eq!(parts.iter().map(|p| p.len()).collect::<Vec<_>>(), [8, 4, 4, 4, 12]);
            assert!(parts[2].starts_with('4') && parts[3].starts_with(['8', '9', 'a', 'b']), "{id}");
            assert!(parts.concat().chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')));
        }
        assert_eq!(all.iter().collect::<HashSet<_>>().len(), 4000);
    }

    #[test]
    fn only_real_dates_are_dates() {
        assert_eq!(short_date("2024-03-09T18:20:01.5Z").unwrap(), "3/9/2024");
        assert_eq!(short_date("2019-12-31").unwrap(), "12/31/2019");
        for odd in ["", "soon", "2024-03", "2024-03-09 10:00", "2024-13-01"] {
            assert_eq!(short_date(odd), None);
        }
        assert_eq!(day_of(&json!("2017-05-30T08:00:00Z")), "2017-05-30");
        assert_eq!(day_of(&Value::Null), "");
    }

    #[test]
    fn json_is_read_without_complaining() {
        assert_eq!([loose_number(&json!(77)), loose_number(&json!("77"))], [Some(77); 2]);
        for odd in [json!("7x"), json!(-1), json!(1.5), Value::Null] {
            assert_eq!(loose_number(&odd), None);
        }
        assert_eq!((str_of(&json!("a")), str_of(&json!(1)), str_of(&Value::Null)), ("a".into(), "".into(), "".into()));
        assert_eq!(first_text([&json!(""), &json!(null), &json!("b"), &json!("c")]), "b");
        assert_eq!((filled(&json!(" a ")), filled(&json!("  "))), (Some("a".to_owned()), None));
        assert_eq!(list(&json!({ "data": [1, 2] }), "data").count(), 2);
        assert_eq!(list(&json!({ "data": null }), "data").count(), 0);
        assert_eq!(list(&json!("text"), "data").count(), 0);
        assert_eq!(distinct([3, 0, 1, 3]), [3, 1]);
        assert_eq!(joined(&[3, 1]), "3,1");
    }
}
