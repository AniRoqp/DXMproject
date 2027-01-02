// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Gets the avatar from Roblox: waits until it is drawn, then fetches its shape and its pictures.

use std::io::{Cursor, Read};
use std::thread;
use std::time::Duration;

use serde_json::Value;

use super::read::read_files;
use super::worn::Rack;
use super::{Figure, Loaded, Part};
use crate::api::{both, par_map, Call, SITE, WEB};
use crate::types::AvatarLook;
use crate::wardrobe;

const QUESTIONS: usize = 30;
/// Roblox hands out the old drawing for a while after a change. If it still does after this many
/// answers, the change made no difference to the drawing.
const OLD_ANSWERS: usize = 9;
/// Graphics cards refuse larger pictures, and a refusal takes the window down.
const LARGEST_EDGE: u32 = 4096;

const LOST: &str = "The 3D avatar did not arrive. Check your connection.";
const UNREADABLE: &str = "Roblox sent a 3D avatar that could not be read.";

/// Loads the avatar as Roblox draws it now. `look` is what it should be wearing, if that is known,
/// and `shown` the address of the drawing on screen, if only a newer one will do. Can take half a
/// minute, so never call it from the window's thread.
pub fn load_avatar_3d_data(
    user_id: u64,
    cookie: Option<&str>,
    look: Option<&AvatarLook>,
    shown: Option<&str>,
) -> Result<Loaded, String> {
    let cookie = cookie.ok_or("Sign in to see your avatar in 3D.")?;
    let question = Call::get("thumbnails", format!("v1/users/avatar-3d?userId={user_id}")).cookie(Some(cookie));
    let Some(url) = wait_for_drawing(shown, || Ok(question.json()?), thread::sleep)? else {
        return Ok(Loaded::Same);
    };
    get_figure(url, Some(user_id), look)
}

/// Has Roblox draw a look nobody wears, and loads it like the avatar. Takes as long. When there is
/// more on it than Roblox draws at once, it is drawn in portions. They stand in the same place, so
/// together they are the whole avatar.
pub fn load_look(look: &AvatarLook, cookie: &str) -> Result<Loaded, String> {
    let drawn = par_map(&wardrobe::portions(look), 3, |part| get_figure(wait_for_look(part, cookie, "3d")?, None, Some(look)));
    let mut drawn = drawn.into_iter();
    let mut whole = drawn.next().ok_or(LOST)??;
    for part in drawn {
        if let (Loaded::New { figure: whole, .. }, Loaded::New { figure, .. }) = (&mut whole, part?) {
            whole.add(figure);
        }
    }
    Ok(whole)
}

/// The same as a flat picture: its address. Pictures can't be put together, so it shows only what
/// Roblox draws at once.
pub fn load_flat_look(look: &AvatarLook, cookie: &str) -> Result<String, String> {
    wait_for_look(&wardrobe::for_roblox(look), cookie, "2d")
}

fn wait_for_look(look: &AvatarLook, cookie: &str, kind: &str) -> Result<String, String> {
    // Every question is a request to draw, so there are fewer of them.
    let pause = |time: Duration| thread::sleep(time.max(Duration::from_secs(1)));
    Ok(wait_for_drawing(None, || wardrobe::draw(cookie, look, kind), pause)?.ok_or(LOST)?)
}

fn get_figure(url: String, user_id: Option<u64>, look: Option<&AvatarLook>) -> Result<Loaded, String> {
    // The cookie stays out of everything below: these are plain file servers.
    let sheet: Value = serde_json::from_slice(&fetch(&url).ok_or(LOST)?).map_err(|_| UNREADABLE)?;
    let shape = sheet["obj"].as_str().ok_or(UNREADABLE)?;
    let materials = || fetch(&address(sheet["mtl"].as_str()?));
    let (shape, materials) = both(|| fetch(&address(shape)), materials);
    let sketch = read_files(&sheet, &shape.ok_or(LOST)?, &materials.unwrap_or_default()).ok_or(UNREADABLE)?;
    let pictures = par_map(&sketch.parts, 8, |(name, _)| decode(&fetch(&address(name.as_deref()?))?));
    let parts = sketch.parts.into_iter().zip(pictures).map(|((_, corners), picture)| Part::new(corners, picture));
    let parts: Vec<Part> = parts.collect();
    let corners: Vec<_> = parts.iter().map(Part::corners).collect();
    let rack = Rack::new(sketch.handles, sketch.limbs, &corners, look);
    let figure = Figure::new(parts, sketch.frame, sketch.first_yaw, rack);
    Ok(Loaded::New { user_id, figure, url: Some(url) })
}

/// Asks until there is a drawing other than `shown`, and returns its address. Nothing if `shown` is
/// still right.
fn wait_for_drawing(
    shown: Option<&str>,
    mut ask: impl FnMut() -> Result<Value, String>,
    mut pause: impl FnMut(Duration),
) -> Result<Option<String>, String> {
    let (mut old, mut reason) = (0, String::new());
    for asked in 0..QUESTIONS {
        if asked > 0 {
            pause(Duration::from_millis(if asked < 5 { 450 } else { 900 }));
        }
        let answer = ask()?;
        let state = answer["state"].as_str().unwrap_or("no reason given");
        match answer["imageUrl"].as_str().filter(|url| !url.is_empty()) {
            Some(url) if Some(url) != shown => return Ok(Some(url.to_owned())),
            Some(_) => {
                old += 1;
                reason.clear();
                if old == OLD_ANSWERS {
                    break;
                }
            }
            None if matches!(state, "Pending" | "InReview") => state.clone_into(&mut reason),
            None => return Err(format!("Roblox could not draw this avatar ({state}).")),
        }
    }
    if reason.is_empty() {
        return Ok(None);
    }
    Err(format!("Roblox is taking long to draw this avatar ({reason}). Try again in a moment."))
}

/// Roblox spreads its files over eight servers, and only the right one has the file.
fn address(name: &str) -> String {
    let server = name.bytes().fold(31, |n, byte| n ^ byte) % 8;
    format!("https://t{server}.rbxcdn.com/{name}")
}

/// One file, with a second try: a lost connection shouldn't cost the avatar its face or its shirt.
fn fetch(url: &str) -> Option<Vec<u8>> {
    let once = || {
        let ask = WEB.get(url).set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)");
        let mut bytes = Vec::new();
        ask.set("Referer", SITE).call().ok()?.into_reader().read_to_end(&mut bytes).ok()?;
        unpack(bytes)
    };
    once().or_else(|| {
        thread::sleep(Duration::from_millis(200));
        once()
    })
}

/// A file from Roblox's store of everything people upload. The session only goes to roblox.com, which
/// answers with the address of the file, and that is on a plain file server.
pub(super) fn asset(id: u64, cookie: Option<&str>) -> Result<Vec<u8>, NoFile> {
    let ask = || Call::get("assetdelivery", format!("v2/asset/?id={id}")).cookie(cookie).json();
    let gone = |code: u16| (400..500).contains(&code) && code != 429;
    let answer = ask().or_else(|e| {
        if gone(e.code) {
            return Err(e);
        }
        thread::sleep(Duration::from_millis(300));
        ask()
    });
    let answer = answer.map_err(|e| if gone(e.code) { NoFile::Refused } else { NoFile::Lost })?;
    let place = answer["locations"][0]["location"].as_str().filter(|url| url.starts_with("https://"));
    fetch(place.ok_or(NoFile::Refused)?).ok_or(NoFile::Lost)
}

/// Why a file isn't there.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum NoFile {
    /// Roblox doesn't hand it out, and won't the next time.
    Refused,
    /// It was lost on the way.
    Lost,
}

/// Some files are gzip-packed without a word about it in the answer.
fn unpack(bytes: Vec<u8>) -> Option<Vec<u8>> {
    if bytes.len() <= 2 || !bytes.starts_with(&[0x1f, 0x8b]) {
        return Some(bytes);
    }
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(bytes.as_slice()).read_to_end(&mut out).ok()?;
    Some(out)
}

pub(super) fn decode(bytes: &[u8]) -> Option<image::RgbaImage> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(LARGEST_EDGE), Some(LARGEST_EDGE));
    reader.limits(limits);
    Some(reader.decode().ok()?.into_rgba8()).filter(|p| p.width() > 0 && p.height() > 0)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use serde_json::json;

    use super::*;

    #[test]
    fn every_name_leads_to_its_server() {
        let known = [
            ("", 7),
            ("0", 7),
            ("a", 6),
            ("abc", 7),
            ("abcd", 3),
            ("30DAY-Avatar", 4),
            ("30DAY-0123456789abcdef", 3),
            ("d41d8cd98f00b204e9800998ecf8427e", 6),
            ("0123456789abcdef0123456789abcdef", 7),
        ];
        for (name, server) in known {
            assert_eq!(address(name), format!("https://t{server}.rbxcdn.com/{name}"));
        }
    }

    /// Plays `answers`, the last one for ever. Returns the outcome, the number of questions and the
    /// milliseconds of waiting.
    fn play(shown: Option<&str>, answers: &[Value]) -> (Result<Option<String>, String>, usize, u128) {
        let (mut asked, mut waited) = (0, Duration::ZERO);
        let ask = || {
            asked += 1;
            Ok(answers[(asked - 1).min(answers.len() - 1)].clone())
        };
        let out = wait_for_drawing(shown, ask, |d| waited += d);
        (out, asked, waited.as_millis())
    }

    #[test]
    fn a_new_drawing_is_taken_at_once() {
        let new = json!({ "targetId": 7, "state": "Completed", "imageUrl": "new" });
        let old = json!({ "state": "Completed", "imageUrl": "old" });
        let busy = json!({ "state": "Pending", "imageUrl": null });
        let found = Ok(Some("new".to_owned()));
        assert_eq!(play(None, std::slice::from_ref(&new)), (found.clone(), 1, 0));
        assert_eq!(play(Some("old"), &[json!({ "state": "Error", "imageUrl": "new" })]), (found.clone(), 1, 0));
        let review = json!({ "state": "InReview", "imageUrl": "" });
        assert_eq!(play(Some("old"), &[busy, old, review, new]), (found, 4, 1350));
    }

    #[test]
    fn a_drawing_that_stays_the_same_is_no_failure() {
        let old = json!({ "state": "Completed", "imageUrl": "old" });
        let busy = json!({ "state": "Pending" });
        assert_eq!(play(Some("old"), std::slice::from_ref(&old)), (Ok(None), 9, 5400));
        // Waiting in between doesn't start the count again.
        let mut mixed = vec![old.clone(); 8];
        mixed.extend([busy.clone(), old.clone()]);
        assert_eq!(play(Some("old"), &mixed).1, 10);
        // Few old answers, but the last word is that nothing changed.
        let mut late = vec![busy; 25];
        late.push(old);
        assert_eq!(play(Some("old"), &late), (Ok(None), 30, 24_300));
    }

    #[test]
    fn a_drawing_that_never_comes_is_one() {
        let (out, asked, waited) = play(None, &[json!({ "state": "Pending" })]);
        assert!(out.unwrap_err().contains("Pending"));
        assert_eq!((asked, waited), (30, 24_300));
        for state in ["Error", "Blocked", "Completed"] {
            let (out, asked, _) = play(None, &[json!({ "state": state, "imageUrl": null })]);
            assert!(out.unwrap_err().contains(state));
            assert_eq!(asked, 1);
        }
        assert!(play(None, &[json!([])]).0.is_err());
        let mut asked = 0;
        let refused = wait_for_drawing(None, || { asked += 1; Err("No.".to_owned()) }, |_| {});
        assert_eq!((refused, asked), (Err("No.".to_owned()), 1));
    }

    #[test]
    fn nobody_signed_in_means_no_question() {
        assert!(load_avatar_3d_data(7, None, None, None).is_err());
    }

    #[test]
    fn packed_files_are_recognised() {
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(b"v 1 2 3").unwrap();
        let packed = gz.finish().unwrap();
        assert_eq!(unpack(packed.clone()).unwrap(), b"v 1 2 3");
        assert_eq!(unpack(packed[..packed.len() / 2].to_vec()), None);
        for plain in [&b"v 1 2 3"[..], &[0x1f, 0x8b], &[]] {
            assert_eq!(unpack(plain.to_vec()).unwrap(), plain);
        }
    }

    #[test]
    fn only_pictures_in_use_are_fetched() {
        let sheet = json!({ "textures": ["unused", "broken", "good", "good"] });
        let shape = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nusemtl A\nf 1 2 3\nusemtl B\nf 1 2 3";
        let materials = b"newmtl A\nmap_Kd good\nnewmtl B\nmap_Kd broken";
        let names: Vec<_> = read_files(&sheet, shape, materials).unwrap().parts.into_iter().map(|p| p.0).collect();
        assert_eq!(names, ["broken", "good"].map(|n| Some(n.to_owned())));
    }

    #[test]
    fn a_picture_that_cannot_be_used_is_none() {
        let png = |width, height| {
            let mut out = Cursor::new(Vec::new());
            image::RgbaImage::from_pixel(width, height, image::Rgba([9, 8, 7, 6]))
                .write_to(&mut out, image::ImageFormat::Png)
                .unwrap();
            out.into_inner()
        };
        assert_eq!(decode(&png(3, 2)).unwrap().get_pixel(2, 1).0, [9, 8, 7, 6]);
        assert!(decode(&png(LARGEST_EDGE, 1)).is_some());
        assert!(decode(&png(LARGEST_EDGE + 1, 1)).is_none());
        assert!(decode(b"<html>").is_none());
    }
}
