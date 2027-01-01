// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Last known home screen, saved between runs so the next launch opens on content, not a spinner.
//!
//! It holds account data (friends, recents), so it is DPAPI-encrypted like the session file and
//! deleted on sign-out or account switch.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

use serde_json::{json, Value};

use crate::api::{remember_place_universe, str_of};
use crate::auth::{data_dir, seal, unseal};
use crate::roblox_process::now_unix_ms;
use crate::types::{Covers, Creator, Game, ItemKind, Me, Names, Player, Sort, Votes, Wearable};

const FORMAT: u64 = 1;
const MAX_AGE_MS: u64 = 14 * 24 * 3600 * 1000;

#[derive(Clone, Debug, Default)]
pub struct HomeSnapshot {
    pub saved_ms: u64,
    pub me: Option<Me>,
    pub friends: Vec<Player>,
    pub sorts: Vec<Sort>,
    pub recent: Vec<Game>,
    pub favs: Vec<Game>,
    pub covers: Covers,
    /// What is worn beyond Roblox's limits. Roblox doesn't know about it.
    pub beyond: Vec<Wearable>,
}

fn path() -> PathBuf {
    data_dir().join("cache").join("home.dat")
}

pub fn load() -> Option<HomeSnapshot> {
    let plain = unseal(&fs::read(path()).ok()?)?;
    let snap = from_json(&serde_json::from_slice(&plain).ok()?)?;
    (now_unix_ms().saturating_sub(snap.saved_ms) < MAX_AGE_MS).then_some(snap)
}

/// Blocking (encryption and disk): call it from a worker thread.
pub fn save(snap: &HomeSnapshot) {
    let Some(sealed) = seal(to_json(snap).to_string().as_bytes()) else { return };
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
    /// Takes along the pictures of the games in it.
    pub fn with_covers(mut self, all: &Covers) -> Self {
        let used: HashSet<u64> = self
            .sorts
            .iter()
            .flat_map(|s| s.games.iter())
            .chain(&self.recent)
            .chain(&self.favs)
            .map(|g| g.universe)
            .collect();
        let pick = |m: &HashMap<u64, String>| -> HashMap<u64, String> {
            m.iter().filter(|(id, _)| used.contains(id)).map(|(k, v)| (*k, v.clone())).collect()
        };
        self.covers = Covers { wide: pick(&all.wide), icon: pick(&all.icon) };
        self
    }
}

fn game_json(g: &Game) -> Value {
    // Descriptions are long and only shown on the game page, which reloads them anyway.
    json!([g.universe, g.place, g.name, g.creator.name, g.creator.verified, g.playing, g.votes.up, g.votes.down])
}

fn game_from(v: &Value) -> Option<Game> {
    let game = Game {
        universe: v[0].as_u64()?,
        place: v[1].as_u64()?,
        name: str_of(&v[2]),
        about: String::new(),
        creator: Creator { name: str_of(&v[3]), verified: v[4].as_bool().unwrap_or(false) },
        playing: v[5].as_u64().unwrap_or(0),
        votes: Votes { up: v[6].as_u64().unwrap_or(0), down: v[7].as_u64().unwrap_or(0) },
    };
    remember_place_universe(game.place, game.universe);
    Some(game)
}

fn user_json(u: &Player) -> Value {
    json!([u.id, u.names.user, u.names.shown, u.face, u.verified])
}

/// Presence is left out on purpose: "playing X" from yesterday would be a lie.
fn user_from(v: &Value) -> Option<Player> {
    Some(Player {
        id: v[0].as_u64()?,
        names: Names { user: str_of(&v[1]), shown: str_of(&v[2]) },
        face: str_of(&v[3]),
        verified: v[4].as_bool().unwrap_or(false),
        ..Player::default()
    })
}

fn item_json(a: &Wearable) -> Value {
    json!([a.id, a.name, a.picture, a.kind.id, a.kind.name, a.meta])
}

fn item_from(v: &Value) -> Option<Wearable> {
    Some(Wearable {
        id: v[0].as_u64()?,
        name: str_of(&v[1]),
        picture: str_of(&v[2]),
        kind: ItemKind { id: v[3].as_u64()?, name: str_of(&v[4]) },
        meta: v[5].is_object().then(|| v[5].clone()),
        ..Wearable::default()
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
            "user": user_json(&p.player), "friends": p.friends, "avatar": p.body,
        })),
        "friends": s.friends.iter().map(user_json).collect::<Vec<_>>(),
        "sorts": s.sorts.iter().map(|x| json!([x.title, games(&x.games), x.home])).collect::<Vec<_>>(),
        "recent": games(&s.recent),
        "favs": games(&s.favs),
        "wide": urls_json(&s.covers.wide),
        "icon": urls_json(&s.covers.icon),
        "beyond": s.beyond.iter().map(item_json).collect::<Vec<_>>(),
    })
}

fn from_json(v: &Value) -> Option<HomeSnapshot> {
    if v["format"].as_u64() != Some(FORMAT) {
        return None;
    }
    Some(HomeSnapshot {
        saved_ms: v["saved_ms"].as_u64()?,
        me: user_from(&v["me"]["user"]).map(|player| Me {
            player,
            friends: v["me"]["friends"].as_u64().unwrap_or(0),
            body: str_of(&v["me"]["avatar"]),
            robux: None,
        }),
        friends: list(&v["friends"], user_from),
        sorts: list(&v["sorts"], |s| {
            Some(Sort { title: s[0].as_str()?.to_string(), games: list(&s[1], game_from), home: s[2] == true })
        }),
        recent: list(&v["recent"], game_from),
        favs: list(&v["favs"], game_from),
        covers: Covers { wide: urls_from(&v["wide"]), icon: urls_from(&v["icon"]) },
        beyond: list(&v["beyond"], item_from),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Doing, Now};

    fn game(id: u64) -> Game {
        Game { universe: id, place: id * 10, name: format!("G{id}"), votes: Votes { up: 9, down: 1 }, ..Game::default() }
    }

    #[test]
    fn snapshot_survives_a_round_trip_without_stale_presence() {
        let friend = Player {
            id: 7,
            names: Names::new("bee", "Bee"),
            now: Now { doing: Doing::Playing, at: "Obby".into(), place: Some(5) },
            ..Player::default()
        };
        let kind = ItemKind { id: 8, name: "Hat".into() };
        let meta = Some(json!({ "order": 2 }));
        let hat = Wearable { id: 5, kind, name: "Cap".into(), picture: "c".into(), meta, ..Wearable::default() };
        let wide = [(1, "a".to_string()), (99, "unused".to_string())].into();
        let snap = HomeSnapshot {
            saved_ms: 5,
            friends: vec![friend],
            sorts: vec![Sort { title: "Top".into(), games: vec![game(1), game(2)], home: true }],
            recent: vec![game(3)],
            beyond: vec![hat],
            ..HomeSnapshot::default()
        }
        .with_covers(&Covers { wide, ..Covers::default() });

        let back = from_json(&to_json(&snap)).unwrap();
        assert_eq!((&back.sorts[0].games, back.sorts[0].home), (&snap.sorts[0].games, true));
        assert_eq!((&back.recent, &back.beyond), (&snap.recent, &snap.beyond));
        assert_eq!((back.friends[0].id, &back.friends[0].names), (7, &Names::new("bee", "Bee")));
        assert_eq!(back.friends[0].now, Now::default());
        assert_eq!((back.covers.wide.len(), back.covers.icon.len()), (1, 0));
        assert!(back.me.is_none());
    }

    #[test]
    fn unknown_formats_are_ignored() {
        assert!(from_json(&json!({ "format": 999, "saved_ms": 1 })).is_none());
        assert!(from_json(&json!("nonsense")).is_none());
    }
}
