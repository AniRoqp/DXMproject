// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Finds the game in whatever people paste: a place id, a page on roblox.com, a share or
//! private server link, or one of the addresses that start Roblox.

use serde_json::{json, Value};

use super::games::{games_by_universe, remember_place_universe, universe_of_place};
use super::http::{Call, SITE};
use super::text::{filled, number};
use crate::types::{LinkedGame, Outcome};

/// What a link says by itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameLink {
    pub to: LinkTo,
    /// The code that opens a private server.
    pub private_server: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkTo {
    Place(u64),
    /// Only Roblox knows where this leads. `kind` is its word for what was shared, if the link has it.
    Share { code: String, kind: Option<String> },
}

/// The pieces of a link, as they are found.
#[derive(Default)]
struct Pieces {
    place: Option<u64>,
    private_server: Option<String>,
    share: Option<String>,
    share_kind: Option<String>,
}

impl Pieces {
    /// A place says more than a share code. `None`: this leads to no game.
    fn put_together(self) -> Option<GameLink> {
        let to = match (self.place, self.share) {
            (Some(place), _) => LinkTo::Place(place),
            (None, Some(code)) => LinkTo::Share { code, kind: self.share_kind },
            (None, None) => return None,
        };
        Some(GameLink { to, private_server: self.private_server })
    }
}

/// Reads a game link without asking anybody. Cheap enough to run while the user types.
pub fn parse_game_link(text: &str) -> Option<GameLink> {
    let text = unwrap(text);
    let pieces = if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) {
        Pieces { place: place(text), ..Default::default() }
    } else if text.contains(char::is_whitespace) {
        return None;
    } else {
        // Short links and launch addresses carry another address inside.
        read_address(text, 3)?
    };
    pieces.put_together()
}

/// Takes off blanks, quotes and brackets that came along from a chat.
fn unwrap(text: &str) -> &str {
    let mut text = text.trim();
    while let Some(inner) = [('<', '>'), ('"', '"'), ('\'', '\'')]
        .iter()
        .find_map(|(open, close)| text.strip_prefix(*open)?.strip_suffix(*close))
    {
        text = inner.trim();
    }
    text
}

fn place(digits: &str) -> Option<u64> {
    digits.parse().ok().filter(|id| *id > 0)
}

/// `strip_prefix` that doesn't mind capitals.
fn after<'a>(text: &'a str, start: &str) -> Option<&'a str> {
    let (head, rest) = text.split_at_checked(start.len())?;
    head.eq_ignore_ascii_case(start).then_some(rest)
}

fn read_address(text: &str, depth: u8) -> Option<Pieces> {
    let depth = depth.checked_sub(1)?;
    let text = text.split('#').next()?;
    if let Some(parts) = after(text, "roblox-player:") {
        let inner = parts.split('+').find_map(|part| after(part, "placelauncherurl:"))?;
        return read_address(&decode(inner), depth);
    }
    if let Some(rest) = after(text, "roblox://") {
        let rest = rest.trim_end_matches('/');
        return Some(match rest.split_once('?') {
            Some((path, query)) => read_parts(path, query, depth),
            None if rest.contains('/') => read_parts(rest, "", depth),
            None => read_parts("", rest, depth),
        });
    }
    let rest = after(text, "https://").or_else(|| after(text, "http://")).unwrap_or(text);
    let (page, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (host, path) = page.split_once('/').unwrap_or((page, ""));
    let host = host.to_ascii_lowercase();
    let roblox = ["roblox.com", "ro.blox.com"]
        .iter()
        .any(|site| host.strip_suffix(site).is_some_and(|sub| sub.is_empty() || sub.ends_with('.')));
    roblox.then(|| read_parts(path, query, depth))
}

fn read_parts(path: &str, query: &str, depth: u8) -> Pieces {
    let parts: Vec<&str> = path.split('/').collect();
    let in_path = parts.windows(2).find(|w| w[0].eq_ignore_ascii_case("games")).and_then(|w| place(w[1]));
    let shared = parts.iter().any(|p| ["share", "share-links", "share_links"].iter().any(|s| p.eq_ignore_ascii_case(s)));

    let (mut link, mut inside) = (Pieces::default(), None);
    for (name, value) in query.split('&').filter_map(|pair| pair.split_once('=')) {
        let value = decode(value).trim().to_owned();
        if value.is_empty() {
            continue;
        }
        match decode(name).trim().to_ascii_lowercase().as_str() {
            "placeid" => link.place = link.place.or_else(|| place(&value)),
            "privateserverlinkcode" | "linkcode" => link.private_server = Some(value),
            "code" if shared => link.share = Some(value),
            "type" if shared => link.share_kind = Some(value),
            "af_dp" | "af_web_dp" => inside = inside.or_else(|| read_address(&value, depth)),
            _ => {}
        }
    }
    link.place = link.place.or(in_path);
    match inside {
        Some(inside) if link.place.is_none() => Pieces {
            private_server: inside.private_server.or(link.private_server),
            share: inside.share.or(link.share),
            share_kind: inside.share_kind.or(link.share_kind),
            ..inside
        },
        _ => link,
    }
}

/// Undoes percent-encoding, with `+` as a blank. What isn't valid stays as it is.
fn decode(text: &str) -> String {
    let hex = |b: Option<&u8>| char::from(*b?).to_digit(16).map(|d| d as u8);
    let (bytes, mut out, mut i) = (text.as_bytes(), Vec::with_capacity(text.len()), 0);
    while let Some(b) = bytes.get(i) {
        i += 1;
        match (b, hex(bytes.get(i)), hex(bytes.get(i + 1))) {
            (b'%', Some(high), Some(low)) => {
                out.push(high << 4 | low);
                i += 2;
            }
            (b'+', ..) => out.push(b' '),
            _ => out.push(*b),
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Where a share link leads. Either id may be 0, but not both.
#[derive(Debug, PartialEq)]
struct Target {
    place: u64,
    universe: u64,
    private_server: Option<String>,
}

fn read_share(v: &Value) -> Option<Target> {
    let kinds = [
        "privateServerInviteData",
        "experienceInviteData",
        "experienceDetailsInviteData",
        "notificationExperienceInviteData",
    ];
    kinds.iter().map(|kind| &v[*kind]).find_map(|data| {
        let (place, universe) = (number(&data["placeId"]), number(&data["universeId"]));
        (place > 0 || universe > 0).then(|| Target {
            place,
            universe,
            private_server: filled(&data["linkCode"]).or_else(|| filled(&data["privateServerLinkCode"])),
        })
    })
}

/// A link may name no type or an outdated one, so the usual ones are tried as well.
fn open_share(code: &str, kind: Option<&str>, cookie: Option<&str>) -> Option<Target> {
    let usual = ["Server", "ExperienceInvite", "ExperienceDetails"];
    let others = usual.into_iter().filter(|u| !kind.is_some_and(|k| k.eq_ignore_ascii_case(u)));
    kind.into_iter().chain(others).find_map(|kind| {
        let body = json!({ "linkId": code, "linkType": kind });
        let call = Call::post("apis", "sharelinks/v1/resolve-link", body).cookie(cookie).from_page(SITE);
        read_share(&call.json().ok()?)
    })
}

/// Finds the game behind a link and the place to join, which need not be where the game starts.
pub fn follow_link(text: &str, cookie: Option<&str>) -> Outcome<LinkedGame> {
    let link = parse_game_link(text)
        .ok_or("That is not a game link. Try something like https://www.roblox.com/games/1818 or just 1818.")?;
    let target = match link.to {
        LinkTo::Share { code, kind } => open_share(&code, kind.as_deref(), cookie)
            .ok_or("This share link could not be opened. Try the game's full address or its place ID.")?,
        LinkTo::Place(place) => Target { place, universe: 0, private_server: None },
    };
    remember_place_universe(target.place, target.universe);
    let universe = universe_of_place(target.place).unwrap_or(target.universe);
    let game = games_by_universe(&[universe]).pop().ok_or("No game was found for that link.")?;
    Ok(LinkedGame {
        place: if target.place > 0 { target.place } else { game.place },
        private_server: target.private_server.or(link.private_server),
        game,
    })
}

#[cfg(test)]
mod tests {
    use super::super::http::fake;
    use super::*;

    fn link(place: u64, private: &str, share: &str, kind: &str) -> Option<GameLink> {
        let text = |t: &str| Some(t.to_owned()).filter(|t| !t.is_empty());
        let to = if place > 0 { LinkTo::Place(place) } else { LinkTo::Share { code: share.to_owned(), kind: text(kind) } };
        Some(GameLink { to, private_server: text(private) })
    }

    const PLAYER: &str = "roblox-player:1+launchmode:play+gameinfo:TICKET+placelauncherurl:https%3A%2F%2Fassetgame.roblox.com%2Fgame%2FPlaceLauncher.ashx%3Frequest%3DRequestGame%26placeId%3D606849621";

    #[test]
    fn places_are_found_in_all_kinds_of_links() {
        const J: u64 = 606849621;
        for (text, place) in [
            ("1818", 1818), (" 0001818 ", 1818), ("\"1818\"", 1818),
            ("< \"https://www.roblox.com/games/606849621/Jailbreak\" >", J),
            ("roblox.com/games/606849621", J),
            ("HTTPS://WWW.ROBLOX.COM/GAMES/606849621", J),
            ("http://roblox.com/games/606849621/Jailbreak#about", J),
            ("https://www.roblox.com/de/games/606849621/Jailbreak", J),
            ("https://www.roblox.com/games/606849621/x?privateServerLinkCode=", J),
            ("https://www.roblox.com/games/start?placeId=142823291", 142823291),
            ("https://www.roblox.com/games/606849621/x?placeId=142823291", 142823291),
            ("https://www.roblox.com/games/606849621/x?placeId=0", J),
            ("https://www.roblox.com/games/606849621/x?placeId=abc", J),
            ("https://www.roblox.com/games/606849621/x#?placeId=5", J),
            ("www.roblox.com?placeId=5", 5),
            ("https://www.roblox.com/games/606849621/x?code=feed01&type=Server", J),
            ("roblox://placeId=606849621", J), ("ROBLOX://PLACEID=606849621", J),
            ("roblox://placeId=606849621/", J), (PLAYER, J),
            ("https://ro.blox.com/Ab12?af_dp=roblox%3A%2F%2FplaceId%3D5&placeId=606849621", J),
        ] {
            assert_eq!(parse_game_link(text), link(place, "", "", ""), "{text}");
        }
    }

    #[test]
    fn private_servers_and_shares_are_found() {
        const J: u64 = 606849621;
        for (text, expected) in [
            ("https://www.roblox.com/games/606849621/Jailbreak?privateServerLinkCode=12%2034", link(J, "12 34", "", "")),
            ("https://www.roblox.com/games/606849621/x?linkCode=a+b", link(J, "a b", "", "")),
            ("https://www.roblox.com/games/606849621/x?linkCode=100%", link(J, "100%", "", "")),
            ("https://www.roblox.com/share?code=feed01&type=Server", link(0, "", "feed01", "Server")),
            ("https://www.roblox.com/share-links?code=feed01&type=ExperienceInvite", link(0, "", "feed01", "ExperienceInvite")),
            ("https://www.roblox.com/share?code=feed01", link(0, "", "feed01", "")),
            ("roblox://share?code=feed01&type=Server", link(0, "", "feed01", "Server")),
            ("roblox://navigation/share_links?code=feed01&type=Server", link(0, "", "feed01", "Server")),
            ("roblox://placeId=606849621&linkCode=zz9", link(J, "zz9", "", "")),
            ("roblox://experiences/start?placeId=606849621&linkCode=zz9", link(J, "zz9", "", "")),
            (&format!("{PLAYER}%26linkCode%3Dzz9"), link(J, "zz9", "", "")),
            ("https://ro.blox.com/Ab12?af_dp=roblox%3A%2F%2FplaceId%3D606849621%26linkCode%3Dzz9", link(J, "zz9", "", "")),
            ("https://ro.blox.com/Ab12?af_web_dp=https%3A%2F%2Fwww.roblox.com%2Fshare%3Fcode%3Dfeed01%26type%3DServer", link(0, "", "feed01", "Server")),
        ] {
            assert_eq!(parse_game_link(text), expected, "{text}");
        }
    }

    #[test]
    fn everything_else_is_not_a_game() {
        for text in [
            "", "   ", "<>", "\"", "0", "-5", "1818.0", "99999999999999999999", "murder mystery 2", "สวัสดี",
            "https://www.roblox.com/home", "https://www.roblox.com/home?privateServerLinkCode=77",
            "https://www.roblox.com/home?code=feed01&type=Server", "https://www.roblox.com/share?type=Server",
            "https://www.roblox.com/games/", "https://www.roblox.com/games/0/x", "https://www.roblox.com/users/5/profile",
            "https://create.roblox.com/store/asset/1818", "https://ro.blox.com/Ab12", "https://notroblox.com/games/606849621",
            "https://roblox.com.example.net/games/606849621", "ftp://www.roblox.com/games/606849621",
            "https://www.roblox.com/games/606849621/My Game", "roblox://", "roblox-player:1+launchmode:app",
            "roblox-playe\u{e9}",
        ] {
            assert_eq!(parse_game_link(text), None, "{text}");
        }
    }

    #[test]
    fn links_inside_links_end_somewhere() {
        let mut text = "roblox://placeId=5".to_owned();
        for _ in 0..6 {
            text = format!("https://ro.blox.com/a?af_dp={}", super::super::text::enc(&text));
        }
        assert_eq!(parse_game_link(&text), None);
    }

    #[test]
    fn share_answers_are_read() {
        let target = |place, universe, code: Option<&str>| Some(Target { place, universe, private_server: code.map(str::to_owned) });
        let v = json!({ "experienceInviteData": { "placeId": 0, "universeId": null },
            "privateServerInviteData": { "placeId": 81, "universeId": 8, "linkCode": " k1 " } });
        assert_eq!(read_share(&v), target(81, 8, Some("k1")));
        let v = json!({ "privateServerInviteData": null, "experienceDetailsInviteData": { "universeId": 8 } });
        assert_eq!(read_share(&v), target(0, 8, None));
        assert_eq!(read_share(&json!({ "privateServerInviteData": { "status": "Expired", "linkCode": "k1" } })), None);
    }

    #[test]
    fn links_lead_to_games() {
        let _a = fake::answers(|a| match a.url {
            "https://apis.roblox.com/sharelinks/v1/resolve-link" if a.body["linkId"] == "links76" => match a.body["linkType"].as_str()? {
                "experienceinvite" => fake::refuse(400, ""),
                "Server" => fake::ok(json!({ "privateServerInviteData": { "status": "Expired" } })),
                "ExperienceDetails" => fake::ok(json!({ "experienceDetailsInviteData": { "universeId": 7_600_001 } })),
                other => panic!("{other} was already tried"),
            },
            "https://apis.roblox.com/universes/v1/places/7600012/universe" => fake::ok(json!({ "universeId": 7_600_001 })),
            "https://games.roblox.com/v1/games?universeIds=7600001" => {
                fake::ok(json!({ "data": [{ "id": 7_600_001, "rootPlaceId": 7_600_011, "name": "Hill" }] }))
            }
            _ => None,
        });
        let found = follow_link("https://www.roblox.com/share?code=links76&type=experienceinvite", None).unwrap();
        assert_eq!((found.game.name.as_str(), found.place, found.private_server), ("Hill", 7_600_011, None));
        let found = follow_link("https://www.roblox.com/games/7600012/x?linkCode=k", None).unwrap();
        assert_eq!((found.place, found.private_server.as_deref()), (7_600_012, Some("k")), "not the start place");

        let says = |text: &str| follow_link(text, None).unwrap_err();
        assert!(says("hello").contains("not a game link"));
        assert!(says("https://www.roblox.com/share?code=links77").contains("share link"));
        assert!(says("7600099").contains("No game"));
    }
}
