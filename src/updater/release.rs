// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Asks GitHub for the latest release and reads what it says.

use std::error::Error as _;
use std::sync::Mutex;

use serde_json::Value;

use super::fetch::{is_sha256, Source};
use super::{agent, lock, RELEASES_REPO, VERSION};

/// A version that is newer than this one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// Plain `major.minor.patch`, while `tag` is what it is called on GitHub.
    pub version: String,
    pub tag: String,
    pub title: String,
    pub notes: String,
    /// Its page on GitHub.
    pub page: String,
    pub way: Way,
    /// `None`: there is nothing to install, only something to read.
    pub program: Option<Program>,
}

/// How a version is offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// It is small enough to load in the background, for the next start.
    Quietly,
    WithRestart,
}

/// The file to download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub name: String,
    pub source: Source,
}

impl Release {
    pub(super) fn source(&self) -> Result<&Source, String> {
        let program = self.program.as_ref().ok_or("This release has no Windows program to install.")?;
        Ok(&program.source)
    }
}

// ---------------------------------------------------------------- asking

/// What GitHub said, and its mark for that answer. Sending the mark back gets a short "still the same".
#[derive(Clone)]
struct Answer {
    etag: Option<String>,
    json: Value,
}

static LAST: Mutex<Option<Answer>> = Mutex::new(None);

pub fn newer_release() -> Result<Option<Release>, String> {
    let Some(repo) = RELEASES_REPO.filter(|_| !crate::app::DEMO) else { return Ok(None) };
    let known = lock(&LAST).clone();
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let mut ask = agent(6, 12).get(&url).set("Accept", "application/vnd.github+json");
    if let Some(etag) = known.as_ref().and_then(|a| a.etag.as_deref()) {
        ask = ask.set("If-None-Match", etag);
    }
    let Some(answer) = read_answer(ask.call(), known)? else { return Ok(None) };
    let found = parse_release(&answer.json, VERSION);
    if answer.etag.is_some() {
        *lock(&LAST) = Some(answer);
    }
    Ok(found)
}

/// `None` when there is no release to be seen.
fn read_answer(got: Result<ureq::Response, ureq::Error>, known: Option<Answer>) -> Result<Option<Answer>, String> {
    match got {
        Ok(resp) if resp.status() == 304 && known.is_some() => Ok(known),
        Ok(resp) if resp.status() == 200 => {
            let etag = resp.header("ETag").map(str::to_owned);
            let json = resp.into_json().map_err(|_| "GitHub's answer about updates could not be read.")?;
            Ok(Some(Answer { etag, json }))
        }
        Err(ureq::Error::Status(404, _)) => Ok(None),
        Ok(resp) | Err(ureq::Error::Status(_, resp)) => {
            Err(format!("GitHub could not say whether there is a new version (error {}).", resp.status()))
        }
        Err(ureq::Error::Transport(t)) => {
            let reason = t.source().map(|s| s.to_string()).or_else(|| t.message().map(str::to_owned));
            Err(format!("The update server could not be reached: {}", reason.unwrap_or_else(|| t.kind().to_string())))
        }
    }
}

// ---------------------------------------------------------------- reading

/// The release in GitHub's answer, if it is newer than `current`.
fn parse_release(v: &Value, current: &str) -> Option<Release> {
    let own = |key: &str| text(v, key).unwrap_or_default();
    let tag = own("tag_name");
    if v["draft"] == true || !is_newer(&tag, current) {
        return None;
    }
    let (major, minor, patch) = parse_version(&tag)?;
    let title = Some(own("name")).filter(|t| !t.is_empty()).unwrap_or_else(|| tag.clone());
    let notes = own("body");
    Some(Release {
        version: format!("{major}.{minor}.{patch}"),
        way: way_of(&tag, current, &title, &notes),
        tag,
        title,
        notes,
        page: own("html_url"),
        program: choose_program(&v["assets"]),
    })
}

fn text(v: &Value, key: &str) -> Option<String> {
    v[key].as_str().map(|text| text.trim().to_owned())
}

/// The first program that carries our name, or else the first program.
fn choose_program(files: &Value) -> Option<Program> {
    let programs = files.as_array()?.iter().filter_map(read_program);
    programs.min_by_key(|program| !program.name.to_lowercase().contains("dxmproject"))
}

fn read_program(file: &Value) -> Option<Program> {
    let name = text(file, "name").filter(|name| name.to_lowercase().ends_with(".exe"))?;
    let source = Source {
        url: text(file, "browser_download_url")?,
        size: file["size"].as_u64().unwrap_or(0),
        sha256: sha256_of(&file["digest"]).unwrap_or_default(),
    };
    Some(Program { name, source })
}

fn sha256_of(digest: &Value) -> Option<String> {
    let hex = digest.as_str()?.strip_prefix("sha256:")?;
    is_sha256(hex).then(|| hex.to_ascii_lowercase())
}

/// Up to three numbers, with or without a `v`. What follows a `-` or `+` is not looked at, so a
/// beta counts as the version it is a beta of.
fn parse_version(raw: &str) -> Option<(u64, u64, u64)> {
    let plain = raw.trim().trim_start_matches(['v', 'V']).split(['-', '+']).next()?;
    let numbers = plain.split('.').map(|n| n.parse().ok()).collect::<Option<Vec<u64>>>()?;
    match numbers[..] {
        [a] => Some((a, 0, 0)),
        [a, b] => Some((a, b, 0)),
        [a, b, c] => Some((a, b, c)),
        _ => None,
    }
}

fn is_newer(remote: &str, current: &str) -> bool {
    matches!((parse_version(remote), parse_version(current)), (Some(r), Some(c)) if r > c)
}

/// The author can decide with a word in square brackets. Without one, only a higher third number is
/// small enough for the background.
fn way_of(remote: &str, current: &str, title: &str, notes: &str) -> Way {
    let text = format!("{title}\n{notes}").to_lowercase();
    let says = |marks: [&str; 2]| marks.iter().any(|m| text.contains(m));
    let small = || match (parse_version(remote), parse_version(current)) {
        (Some(r), Some(c)) => (r.0, r.1) == (c.0, c.1) && r.2 > c.2,
        _ => false,
    };
    if !says(["[full]", "[restart]"]) && (says(["[patch]", "[hotfix]"]) || small()) {
        Way::Quietly
    } else {
        Way::WithRestart
    }
}

/// The first line of the notes that says something, without its Markdown.
pub fn headline(notes: &str) -> Option<String> {
    notes.lines().map(str::trim).find_map(|line| {
        // Headings, GitHub's own remark and its link to the list of changes.
        if line.starts_with('#') || line.starts_with("<!--") || line.contains("Full Changelog") {
            return None;
        }
        let bare = line.trim_start_matches(|c: char| c == '-' || c == '*' || c.is_whitespace());
        let plain = bare.replace("**", "").replace('`', "");
        let short: String = plain.trim().chars().take(90).collect();
        (!short.is_empty()).then_some(short)
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn versions_are_read_with_or_without_decoration() {
        for (text, want) in [
            ("v0.1.0", (0, 1, 0)),
            ("0.2.5-beta.1", (0, 2, 5)),
            ("1.4", (1, 4, 0)),
            ("V2", (2, 0, 0)),
            ("1.2.3+build7", (1, 2, 3)),
            (" 1.2.3 ", (1, 2, 3)),
            ("1.10.0", (1, 10, 0)),
        ] {
            assert_eq!(parse_version(text), Some(want), "{text}");
        }
        for text in ["", "v", "  ", "1.2.3.4", "1..3", "1.", "1.x", "release-1.2.0", "-1.0", "18446744073709551616"] {
            assert_eq!(parse_version(text), None, "{text}");
        }
    }

    #[test]
    fn only_higher_numbers_are_newer() {
        for (remote, current, newer) in [
            ("v0.1.1", "0.1.0", true),
            ("v0.2.0", "0.1.9", true),
            ("1.0.0", "0.99.99", true),
            ("1.10.0", "1.9.0", true),
            ("v1.1.0-beta", "1.0.0", true),
            ("v0.1.0", "0.1.0", false),
            ("v0.0.9", "0.1.0", false),
            ("nightly", "1.0.0", false),
            ("1.0.0", "nightly", false),
            ("1.1.0", "v1.1.0-beta", false),
        ] {
            assert_eq!(is_newer(remote, current), newer, "{remote} over {current}");
        }
    }

    #[test]
    fn words_in_brackets_beat_the_numbers() {
        use Way::{Quietly, WithRestart};
        for (to, title, notes, want) in [
            ("v1.0.1", "Fixes", "", Quietly),
            ("v1.0.9", "", "", Quietly),
            ("v1.1.0", "", "", WithRestart),
            ("v2.0.0", "", "", WithRestart),
            ("v1.0.1", "Update [full]", "", WithRestart),
            ("v1.0.1", "", "Needs a [RESTART]", WithRestart),
            ("v2.0.0", "", "A [hotfix] for links", Quietly),
            ("v1.0.1", "[patch]", "[full]", WithRestart),
            ("1.0.0", "", "", WithRestart),
            ("nightly", "", "", WithRestart),
        ] {
            assert_eq!(way_of(to, "1.0.0", title, notes), want, "{to} {title} {notes}");
        }
    }

    #[test]
    fn the_headline_is_the_first_line_that_says_something() {
        let first = |notes| headline(notes);
        let notes = "## New\n\n- **Roblox Studio** has its own page\n- More\n\n**Full Changelog**: https://x";
        assert_eq!(first(notes).as_deref(), Some("Roblox Studio has its own page"));
        assert_eq!(first("* `F9` opens the overlay").as_deref(), Some("F9 opens the overlay"));
        assert_eq!(first("**Full Changelog**: https://github.com/a/b/compare/v1...v2"), None);
        assert_eq!(first(""), None);
        assert_eq!(first("---\r\n<!-- made by GitHub -->\r\nHello").as_deref(), Some("Hello"));
        let long = first(&"ก".repeat(200)).unwrap();
        assert_eq!(long, "ก".repeat(90));
    }

    fn files(names: &[&str]) -> Value {
        let file = |n: &&str| json!({ "name": n, "browser_download_url": format!("https://x/{n}") });
        names.iter().map(file).collect()
    }

    #[test]
    fn our_own_name_wins_then_the_first_program() {
        for (names, want) in [
            (&["setup.exe", "DXMproject.exe"][..], Some("DXMproject.exe")),
            (&["DXMproject.exe", "setup.exe"], Some("DXMproject.exe")),
            (&["DXMproject.exe", "dxmproject-arm64.exe"], Some("DXMproject.exe")),
            (&["dxmproject-arm64.exe", "DXMproject.exe"], Some("dxmproject-arm64.exe")),
            (&["a.exe", "b.exe"], Some("a.exe")),
            (&["notes.txt", "A.EXE"], Some("A.EXE")),
            (&["DXMproject.exe.sha256", "DXMproject.zip"], None),
            (&[], None),
        ] {
            assert_eq!(choose_program(&files(names)).map(|x| x.name).as_deref(), want, "{names:?}");
        }
        assert!(choose_program(&json!([{ "name": "a.exe" }, { "browser_download_url": "https://x/b.exe" }, 7])).is_none());
    }

    #[test]
    fn a_release_is_read_completely() {
        let digest = format!("sha256:{}", "AB".repeat(32));
        let v = json!({
            "tag_name": " v0.1.2 ", "name": "Small Bugfix Patch", "body": " Two fixes \n", "html_url": "https://page",
            "draft": false,
            "assets": [
                { "name": "notes.txt", "browser_download_url": "https://x/notes.txt", "size": 512 },
                { "name": "dxmproject.exe", "browser_download_url": "https://x/p.exe", "size": 8_500_000, "digest": digest },
            ],
        });
        let source = Source { url: "https://x/p.exe".into(), size: 8_500_000, sha256: "ab".repeat(32) };
        let want = Release {
            version: "0.1.2".into(),
            tag: "v0.1.2".into(),
            title: "Small Bugfix Patch".into(),
            notes: "Two fixes".into(),
            page: "https://page".into(),
            way: Way::Quietly,
            program: Some(Program { name: "dxmproject.exe".into(), source }),
        };
        assert_eq!(parse_release(&v, "0.1.0"), Some(want));
        assert_eq!(parse_release(&v, "0.1.2"), None);
    }

    #[test]
    fn missing_parts_are_empty_and_drafts_do_not_count() {
        let r = parse_release(&json!({ "tag_name": "v1.2", "name": "  ", "body": null }), "1.1.0").unwrap();
        assert_eq!((r.version.as_str(), r.title.as_str(), r.notes.as_str(), r.page.as_str()), ("1.2.0", "v1.2", "", ""));
        assert_eq!(r.program, None);
        assert!(r.source().is_err());
        let bare = json!([{ "name": "a.exe", "browser_download_url": "https://x/a.exe" }]);
        let source = Source { url: "https://x/a.exe".into(), size: 0, sha256: String::new() };
        assert_eq!(choose_program(&bare).unwrap().source, source);
        for v in [json!(null), json!([]), json!({}), json!({ "tag_name": 7 }), json!({ "tag_name": "v9.0.0", "draft": true })] {
            assert_eq!(parse_release(&v, "1.0.0"), None, "{v}");
        }
    }

    #[test]
    fn only_a_sha256_counts_as_checksum() {
        assert_eq!(sha256_of(&json!(format!("sha256:{}", "AB".repeat(32)))), Some("ab".repeat(32)));
        assert_eq!(sha256_of(&json!(null)), None);
        for bad in [format!("sha512:{}", "ab".repeat(32)), "sha256:abc".into(), format!("sha256:{}", "xy".repeat(32))] {
            assert_eq!(sha256_of(&json!(bad)), None, "{bad}");
        }
    }

    fn response(text: &str) -> ureq::Response {
        text.parse().unwrap()
    }

    #[test]
    fn answers_of_every_kind_are_understood() {
        let text = "HTTP/1.1 200 OK\r\nETag: W/\"1\"\r\n\r\n{\"tag_name\":\"v9\"}";
        let good = read_answer(Ok(response(text)), None).unwrap().unwrap();
        assert_eq!(good.etag.as_deref(), Some("W/\"1\""));
        assert_eq!(good.json["tag_name"], "v9");

        let same = read_answer(Ok(response("HTTP/1.1 304 Not Modified\r\n\r\n")), Some(good)).unwrap().unwrap();
        assert_eq!(same.json["tag_name"], "v9");
        assert!(read_answer(Ok(response("HTTP/1.1 304 Not Modified\r\n\r\n")), None).is_err());

        let error = |code: u16| Err(ureq::Error::Status(code, ureq::Response::new(code, "No", "").unwrap()));
        assert!(read_answer(error(404), None).unwrap().is_none());
        for code in [403, 429, 500] {
            assert!(read_answer(error(code), None).err().unwrap().contains(&code.to_string()));
        }
        assert!(read_answer(Ok(response("HTTP/1.1 200 OK\r\n\r\n<html>")), None).is_err());
        assert!(read_answer(Ok(response("HTTP/1.1 200 OK\r\n\r\n{}")), None).unwrap().unwrap().etag.is_none());
    }
}
