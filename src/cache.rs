//! Last known home screen, saved between runs so the next launch opens on content, not a spinner.
//!
//! It holds account data (friends, recents), so it is DPAPI-encrypted like the session file and
//! deleted on sign-out or account switch.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

use serde_json::{json, Value};

use crate::api::{remember_place_universe, str_of};
use crate::auth::{data_dir, dpapi_transform};
use crate::roblox_process::now_unix_ms;
use crate::types::{Game, Profile, Sort, User};

const FORMAT: u64 = 1;
const MAX_AGE_MS: u64 = 14 * 24 * 3600 * 1000;

#[derive(Clone, Debug, Default)]
pub struct HomeSnapshot {
    pub saved_ms: u64,
    pub me: Option<Profile>,
    pub friends: Vec<User>,
    pub sorts: Vec<Sort>,
    pub recent: Vec<Game>,
    pub favs: Vec<Game>,
    pub wide: HashMap<u64, String>,
    pub icon: HashMap<u64, String>,
}

fn path() -> PathBuf {
    data_dir().join("cache").join("home.dat")
}

pub fn load() -> Option<HomeSnapshot> {
    let plain = dpapi_transform(&fs::read(path()).ok()?, false)?;
    let snap = from_json(&serde_json::from_slice(&plain).ok()?)?;
    (now_unix_ms().saturating_sub(snap.saved_ms) < MAX_AGE_MS).then_some(snap)
}

/// Blocking (encryption and disk): call it from a worker thread.
pub fn save(snap: &HomeSnapshot) {
    let Some(sealed) = serde_json::to_vec(&to_json(snap))
        .ok()
        .and_then(|plain| dpapi_transform(&plain, true))
    else {
        return;
    };
    let path = path();
    let tmp = path.with_extension("tmp");
    let _ = fs::create_dir_all(data_dir().join("cache"));
    if fs::write(&tmp, sealed).is_ok() {
        let _ = fs::rename(&tmp, path);
    }
}

pub fn clear() {
    let _ = fs::remove_file(path());
}

impl HomeSnapshot {
    /// Keeps only the thumbnail links the snapshot itself refers to.
    pub fn with_thumbs(mut self, wide: &HashMap<u64, String>, icon: &HashMap<u64, String>) -> Self {
        let used: HashSet<u64> = self
            .sorts
            .iter()
            .flat_map(|s| s.games.iter())
            .chain(&self.recent)
            .chain(&self.favs)
            .map(|g| g.universe_id)
            .collect();
        let pick = |m: &HashMap<u64, String>| -> HashMap<u64, String> {
            m.iter().filter(|(id, _)| used.contains(id)).map(|(k, v)| (*k, v.clone())).collect()
        };
        self.wide = pick(wide);
        self.icon = pick(icon);
        self
    }
}

fn game_json(g: &Game) -> Value {
    // Descriptions are long and only shown on the game page, which reloads them anyway.
    json!([g.universe_id, g.place_id, g.name, g.creator, g.creator_verified, g.playing, g.up, g.down])
}

fn game_from(v: &Value) -> Option<Game> {
    let game = Game {
        universe_id: v[0].as_u64()?,
        place_id: v[1].as_u64()?,
        name: str_of(&v[2]),
        creator: str_of(&v[3]),
        creator_verified: v[4].as_bool().unwrap_or(false),
        playing: v[5].as_u64().unwrap_or(0),
        up: v[6].as_u64().unwrap_or(0),
        down: v[7].as_u64().unwrap_or(0),
        description: String::new(),
    };
    remember_place_universe(game.place_id, game.universe_id);
    Some(game)
}

fn user_json(u: &User) -> Value {
    json!([u.id, u.name, u.display, u.headshot, u.verified])
}

/// Presence is left out on purpose: "playing X" from yesterday would be a lie.
fn user_from(v: &Value) -> Option<User> {
    Some(User {
        id: v[0].as_u64()?,
        name: str_of(&v[1]),
        display: str_of(&v[2]),
        headshot: str_of(&v[3]),
        verified: v[4].as_bool().unwrap_or(false),
        ..User::default()
    })
}

fn list<T>(v: &Value, f: impl Fn(&Value) -> Option<T>) -> Vec<T> {
    v.as_array().into_iter().flatten().filter_map(f).collect()
}

fn urls_json(m: &HashMap<u64, String>) -> Value {
    Value::Array(m.iter().map(|(id, url)| json!([id, url])).collect())
}

fn urls_from(v: &Value) -> HashMap<u64, String> {
    list(v, |e| Some((e[0].as_u64()?, e[1].as_str()?.to_string()))).into_iter().collect()
}

fn to_json(s: &HomeSnapshot) -> Value {
    let games = |g: &[Game]| Value::Array(g.iter().map(game_json).collect());
    json!({
        "format": FORMAT,
        "saved_ms": s.saved_ms,
        "me": s.me.as_ref().map(|p| json!({
            "user": user_json(&p.user), "friends": p.friends, "avatar": p.avatar,
        })),
        "friends": s.friends.iter().map(user_json).collect::<Vec<_>>(),
        "sorts": s.sorts.iter().map(|x| json!([x.title, games(&x.games)])).collect::<Vec<_>>(),
        "recent": games(&s.recent),
        "favs": games(&s.favs),
        "wide": urls_json(&s.wide),
        "icon": urls_json(&s.icon),
    })
}

fn from_json(v: &Value) -> Option<HomeSnapshot> {
    if v["format"].as_u64() != Some(FORMAT) {
        return None;
    }
    Some(HomeSnapshot {
        saved_ms: v["saved_ms"].as_u64()?,
        me: user_from(&v["me"]["user"]).map(|user| Profile {
            user,
            friends: v["me"]["friends"].as_u64().unwrap_or(0),
            avatar: str_of(&v["me"]["avatar"]),
            robux: None,
        }),
        friends: list(&v["friends"], user_from),
        sorts: list(&v["sorts"], |s| {
            Some(Sort { title: s[0].as_str()?.to_string(), games: list(&s[1], game_from) })
        }),
        recent: list(&v["recent"], game_from),
        favs: list(&v["favs"], game_from),
        wide: urls_from(&v["wide"]),
        icon: urls_from(&v["icon"]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(id: u64) -> Game {
        Game { universe_id: id, place_id: id * 10, name: format!("G{id}"), up: 9, down: 1, ..Game::default() }
    }

    #[test]
    fn snapshot_survives_a_round_trip_without_stale_presence() {
        let friend = User { id: 7, name: "bee".into(), presence: 2, location: "Obby".into(), ..User::default() };
        let thumbs: HashMap<u64, String> = [(1, "a".to_string()), (99, "unused".to_string())].into();
        let snap = HomeSnapshot {
            saved_ms: 5,
            friends: vec![friend],
            sorts: vec![Sort { title: "Top".into(), games: vec![game(1), game(2)] }],
            recent: vec![game(3)],
            ..HomeSnapshot::default()
        }
        .with_thumbs(&thumbs, &HashMap::new());

        let back = from_json(&to_json(&snap)).unwrap();
        assert_eq!(back.sorts[0].games, snap.sorts[0].games);
        assert_eq!(back.recent, snap.recent);
        assert_eq!((back.friends[0].id, back.friends[0].presence), (7, 0));
        assert!(back.friends[0].location.is_empty());
        assert_eq!(back.wide.len(), 1);
        assert!(back.me.is_none());
    }

    #[test]
    fn unknown_formats_are_ignored() {
        assert!(from_json(&json!({ "format": 999, "saved_ms": 1 })).is_none());
        assert!(from_json(&json!("nonsense")).is_none());
    }
}
