// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Where pictures of games are, and the picture behind everything. `images` loads what is shown.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use eframe::egui;

use super::questions::Ask;
use super::DxmApp;
use crate::api;
use crate::types::*;

/// An address that is known is asked for again after this long.
const RENEW: Duration = Duration::from_secs(300);
/// Pictures Roblox is still making are asked for this often without anybody else wanting them.
const TRIES: u32 = 3;
const WALLPAPER_SIZE: [u32; 2] = [1920, 1080];

/// The user's own picture behind the pages.
#[derive(Default)]
pub struct Wallpaper {
    /// The last one that was read, or why it couldn't be.
    pub shown: Option<Outcome<egui::TextureHandle>>,
    /// The path that is being read.
    coming: Option<String>,
}

impl Wallpaper {
    pub fn picture(&self) -> Option<&egui::TextureHandle> {
        self.shown.as_ref()?.as_ref().ok()
    }
}

impl DxmApp {
    /// Asks where the pictures of these games are, unless that was done a moment ago.
    pub(super) fn request_thumbs(&mut self, universes: impl IntoIterator<Item = u64>) {
        let now = Instant::now();
        let (mut wide, mut icon) = (Vec::new(), Vec::new());
        for id in universes.into_iter().filter(|id| *id != 0) {
            for (what, list) in [(Ask::Wide(id), &mut wide), (Ask::Icon(id), &mut icon)] {
                if self.asked.due(what, now, RENEW) {
                    self.asked.begin(what, now);
                    list.push(id);
                }
            }
        }
        // Groups, so that a slow one only holds up itself.
        for ids in wide.chunks(api::THUMB_BATCH) {
            self.ask_thumbs(ids.to_vec(), true);
        }
        for ids in icon.chunks(api::THUMB_BATCH) {
            self.ask_thumbs(ids.to_vec(), false);
        }
    }

    fn ask_thumbs(&mut self, ids: Vec<u64>, wide: bool) {
        let asked = ids.clone();
        let fetch = if wide { api::wide_covers } else { api::icon_covers };
        self.workers.question(
            Ask::Wide(0),
            move |_| Ok(fetch(&ids)),
            move |found| {
                let mut found = found.unwrap_or_default();
                // An empty address says that there is none, which is an answer as well.
                let all = asked.into_iter().map(|id| (id, found.remove(&id).unwrap_or_default())).collect();
                let none = HashMap::new();
                Msg::Pictures(if wide { Covers { wide: all, icon: none } } else { Covers { wide: none, icon: all } })
            },
        );
    }

    pub(super) fn take_in_thumbs(&mut self, found: Covers) {
        let now = Instant::now();
        let shown = [self.playing.and_then(|(place, _)| Some(self.known_game(place)?.universe)), Some(self.shown_game)];
        let matters = found.icon.keys().any(|id| shown.contains(&Some(*id)));
        let all = &mut self.covers;
        let kinds: [(_, fn(u64) -> Ask, _); 2] =
            [(found.wide, Ask::Wide, &mut all.wide), (found.icon, Ask::Icon, &mut all.icon)];
        for (found, what, known) in kinds {
            for (id, address) in found {
                self.asked.end(what(id), now, address.is_empty().then_some("There is no picture yet."));
                if address.is_empty() {
                    continue;
                }
                if let Some(old) = known.get(&id).filter(|old| **old != address) {
                    self.ctx.forget_image(old);
                }
                known.insert(id, address);
            }
        }
        self.home_unsaved = true;
        if matters {
            self.sync_discord_presence();
        }
    }

    /// As if none had ever been asked for. Those on their way are still waited for.
    pub(super) fn forget_thumbs(&mut self) {
        let under_way: HashSet<Ask> = self.asked.all_running(Instant::now()).collect();
        self.asked.forget(|what| matches!(what, Ask::Wide(_) | Ask::Icon(_)) && !under_way.contains(&what));
    }

    /// Asks again for pictures that were not ready, and says when the next ones are due.
    pub(super) fn retry_thumbs(&mut self, now: Instant) -> Option<Instant> {
        let (mut due, mut next) = (Vec::new(), None::<Instant>);
        for (what, at) in self.asked.failed(TRIES) {
            let (Ask::Wide(id) | Ask::Icon(id)) = what else { continue };
            if at <= now {
                due.push(id);
            } else {
                next = Some(next.map_or(at, |next| next.min(at)));
            }
        }
        self.request_thumbs(due);
        next
    }

    /// Reads the picture the settings name. When they name none, the one that is there goes away.
    pub fn load_wallpaper(&mut self) {
        let path = self.settings.style.back.picture.trim().to_owned();
        if path.is_empty() {
            self.wallpaper = Wallpaper::default();
            self.give_up(Ask::Wallpaper);
            return;
        }
        // The old one stays until the new one is here.
        self.wallpaper.shown.take_if(|shown| shown.is_err());
        self.wallpaper.coming = Some(path.clone());
        let file = path.clone();
        self.ask(Ask::Wallpaper, move || read_wallpaper(&file), move |picture| Msg::Wallpaper { path, picture });
    }

    pub(super) fn take_in_wallpaper(&mut self, path: String, picture: Outcome<egui::ColorImage>) {
        // The user may have chosen another one or none since.
        if self.wallpaper.coming.as_ref() != Some(&path) || self.settings.style.back.picture.trim() != path {
            return;
        }
        let shown = picture.map(|picture| self.ctx.load_texture(path, picture, egui::TextureOptions::LINEAR));
        self.wallpaper = Wallpaper { shown: Some(shown), coming: None };
    }
}

fn read_wallpaper(path: &str) -> Result<egui::ColorImage, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("The picture could not be read: {e}"))?;
    let picture = image::load_from_memory(&bytes).map_err(|_| "This file is not a picture that can be shown.".to_owned())?;
    let [width, height] = WALLPAPER_SIZE;
    let picture = if picture.width() > width || picture.height() > height {
        picture.resize(width, height, image::imageops::FilterType::Triangle)
    } else {
        picture
    };
    let picture = picture.into_rgba8();
    let size = [picture.width() as usize, picture.height() as usize];
    Ok(egui::ColorImage::from_rgba_unmultiplied(size, picture.as_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(ids: &[(u64, &str)]) -> HashMap<u64, String> {
        ids.iter().map(|(id, address)| (*id, (*address).to_owned())).collect()
    }

    fn asked(app: &mut DxmApp, ids: impl IntoIterator<Item = u64>) -> u64 {
        app.questions(|app| app.request_thumbs(ids))
    }

    #[test]
    fn every_picture_is_asked_for_once() {
        let mut app = DxmApp::for_tests();
        assert_eq!(asked(&mut app, [0, 5, 5, 7]), 4, "two pictures each of 5 and 7");
        assert_eq!(asked(&mut app, [5, 7]), 0);
        app.take_in_thumbs(Covers { wide: found(&[(5, "a"), (7, "b")]), icon: found(&[(5, ""), (7, "c")]) });
        assert_eq!((app.covers.wide.len(), app.covers.icon.len()), (2, 1));
        assert_eq!(asked(&mut app, [5, 7]), 0, "one is missing, but that was only just found out");
    }

    #[test]
    fn missing_pictures_are_due_sooner_than_known_ones() {
        let mut app = DxmApp::for_tests();
        let now = Instant::now();
        app.asked.end(Ask::Wide(5), now, None);
        app.asked.end(Ask::Icon(5), now, Some("none"));
        let after = |secs| now + Duration::from_secs(secs);
        assert!(!app.asked.due(Ask::Icon(5), after(25), RENEW));
        assert!(app.asked.due(Ask::Icon(5), after(30), RENEW));
        assert!(!app.asked.due(Ask::Wide(5), after(299), RENEW));
        assert!(app.asked.due(Ask::Wide(5), after(300), RENEW));
        assert_eq!(app.retry_thumbs(now), Some(after(30)));
        assert_eq!(app.questions(|app| _ = app.retry_thumbs(after(30))), 0, "the clock of the question is the real one");
    }

    #[test]
    fn a_hundred_and_twenty_games_make_six_requests() {
        thread_local!(static JOBS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) });
        let mut app = DxmApp::for_tests();
        app.workers = super::super::workers::Workers::new(app.ctx.clone(), |_| JOBS.set(JOBS.get() + 1));
        app.request_thumbs(1..=120);
        assert_eq!(JOBS.get(), 6);
    }

    #[test]
    fn a_wallpaper_only_counts_while_it_is_wanted() {
        let mut app = DxmApp::for_tests();
        let picture = || Ok(egui::ColorImage::filled([2, 2], egui::Color32::RED));
        app.settings.style.back.picture = " C:\\a.png ".into();
        app.load_wallpaper();
        app.take_in_wallpaper("C:\\b.png".into(), picture());
        assert!(app.wallpaper.shown.is_none());
        app.take_in_wallpaper("C:\\a.png".into(), picture());
        assert_eq!(app.wallpaper.picture().unwrap().name(), "C:\\a.png");
        app.load_wallpaper();
        assert!(app.wallpaper.picture().is_some(), "until the new one is here");
        app.take_in_wallpaper("C:\\a.png".into(), Err("gone".into()));
        assert!(matches!(app.wallpaper.shown, Some(Err(_))));
        app.settings.style.back.picture = "  ".into();
        app.load_wallpaper();
        assert!(app.wallpaper.shown.is_none() && app.wallpaper.coming.is_none());
    }

    #[test]
    fn large_wallpapers_are_made_to_fit() {
        let path = std::env::temp_dir().join(format!("dxmproject-wallpaper-{}.png", std::process::id()));
        image::RgbImage::new(4000, 1000).save(&path).unwrap();
        let picture = read_wallpaper(path.to_str().unwrap());
        std::fs::write(&path, "not a picture").unwrap();
        let broken = read_wallpaper(path.to_str().unwrap());
        let _ = std::fs::remove_file(&path);
        assert_eq!(picture.unwrap().size, [1920, 480]);
        assert!(broken.is_err() && read_wallpaper("").is_err());
    }
}
