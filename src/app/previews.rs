// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The short clip of a game that plays while the mouse rests on its card.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;

use super::questions::Ask;
use super::DxmApp;
use crate::api;
use crate::types::*;
use crate::video_preview::DecodedPreviewVideo;

/// The mouse has to stay this long before anything is loaded.
const REST: Duration = Duration::from_millis(450);
const NEXT_PICTURE: Duration = Duration::from_millis(33);

#[derive(Default)]
pub(super) struct Previews {
    /// Which clip a game has, by universe.
    clip_of: HashMap<u64, u64>,
    /// Clips in memory, the one watched longest ago first.
    clips: Vec<(u64, Arc<DecodedPreviewVideo>)>,
    /// The game under the mouse, and since when.
    under_mouse: Option<(u64, Instant)>,
    playing: Option<Playing>,
}

/// The clip of the game under the mouse.
struct Playing {
    clip: u64,
    since: Instant,
    /// The time in the clip of the picture that is shown.
    shown: u64,
    texture: egui::TextureHandle,
}

impl Previews {
    pub fn learn(&mut self, universe: u64, clip: Option<u64>) {
        if let Some(clip) = clip {
            self.clip_of.insert(universe, clip);
        }
    }

    pub fn clip_under_mouse(&self) -> Option<u64> {
        self.clip_of.get(&self.under_mouse?.0).copied()
    }

    /// Keeps the clips watched last, and always the one that plays.
    pub fn keep(&mut self, most: usize) {
        let playing = self.playing.as_ref().map(|playing| playing.clip);
        let mut extra = self.clips.len().saturating_sub(most);
        self.clips.retain(|(clip, _)| {
            let goes = extra > 0 && Some(*clip) != playing;
            extra -= usize::from(goes);
            !goes
        });
    }

    /// Moves a clip to the end of the line to be thrown away.
    fn take(&mut self, clip: u64) -> Option<Arc<DecodedPreviewVideo>> {
        let at = self.clips.iter().position(|(other, _)| *other == clip)?;
        let found = self.clips.remove(at);
        let video = found.1.clone();
        self.clips.push(found);
        Some(video)
    }
}

/// How many clips may stay in memory. Each takes about 14 MB.
fn clips_kept(ram_limit_mb: Option<u32>) -> usize {
    match ram_limit_mb {
        Some(..=320) => 1,
        None | Some(..=640) => 2,
        Some(_) => 3,
    }
}

impl DxmApp {
    /// Call once per drawn frame with the game under the mouse.
    pub(super) fn follow_mouse(&mut self, universe: Option<u64>, now: Instant) {
        if universe != self.previews.under_mouse.map(|(id, _)| id) {
            self.previews.under_mouse = universe.map(|id| (id, now));
            self.previews.playing = None;
        }
        let Some((id, since)) = self.previews.under_mouse else { return };
        let clip = self.previews.clip_under_mouse();
        if clip.is_some_and(|clip| self.play_clip(clip, now)) {
            return;
        }
        let rested = now.saturating_duration_since(since);
        if rested < REST {
            self.ctx.request_repaint_after(REST - rested);
        } else {
            self.load_clip(id, clip, now);
        }
    }

    /// Finds out which clip it is, then loads it. Whoever moves the mouse over a row of games would
    /// start ten downloads, so there is one at a time.
    fn load_clip(&mut self, id: u64, clip: Option<u64>, now: Instant) {
        let Some(clip) = clip else {
            // No answer and no clip look the same, so after a while this is worth another try.
            if self.asked.may(Ask::ClipOf(id), now) {
                self.ask(
                    Ask::ClipOf(id),
                    move || Ok(api::clip_of(id)),
                    move |clip| Msg::ClipOf { universe: id, clip: clip.ok().flatten() },
                );
            }
            return;
        };
        let loading = self.asked.all_running(now).any(|what| matches!(what, Ask::Clip(_)));
        if !loading && self.asked.may(Ask::Clip(clip), now) {
            let cookie = self.cookie.clone();
            self.ask(
                Ask::Clip(clip),
                move || api::load_clip(clip, api::PREVIEW_WIDTH, cookie.as_deref()),
                move |video| Msg::ClipReady { clip, video: video.map(Arc::new) },
            );
        }
    }

    /// Shows the right picture of a clip that is in memory.
    fn play_clip(&mut self, clip: u64, now: Instant) -> bool {
        let Some(video) = self.previews.take(clip) else { return false };
        let since = self.previews.playing.as_ref().filter(|playing| playing.clip == clip).map_or(now, |playing| playing.since);
        let Some(picture) = video.frame_at(now.saturating_duration_since(since).as_millis() as u64) else { return false };
        match &mut self.previews.playing {
            Some(playing) if playing.clip == clip => {
                if playing.shown != picture.timestamp_ms {
                    playing.shown = picture.timestamp_ms;
                    playing.texture.set(picture.image.clone(), egui::TextureOptions::LINEAR);
                }
            }
            playing => {
                let texture = self.ctx.load_texture("preview", picture.image.clone(), egui::TextureOptions::LINEAR);
                *playing = Some(Playing { clip, since, shown: picture.timestamp_ms, texture });
            }
        }
        self.ctx.request_repaint_after(NEXT_PICTURE);
        true
    }

    pub(super) fn take_in_clip(&mut self, clip: u64, video: Outcome<Arc<DecodedPreviewVideo>>) {
        if let Ok(video) = video {
            self.previews.clips.retain(|(other, _)| *other != clip);
            self.previews.clips.push((clip, video));
            self.trim_clips();
        }
    }

    /// Lets go of the clips that are more than the memory limit allows.
    pub(super) fn trim_clips(&mut self) {
        self.previews.keep(clips_kept(self.settings.limits.ram_mb));
    }

    pub(super) fn drop_clips(&mut self) {
        self.previews.playing = None;
        self.previews.clips.clear();
    }

    /// Nothing while the pointer only passes by, and for a game without a clip.
    pub fn current_card_preview(&self) -> Option<Preview<'_>> {
        let (universe, _) = self.previews.under_mouse?;
        if let Some(playing) = &self.previews.playing {
            return Some(Preview { universe, clip: Clip::Picture(&playing.texture) });
        }
        let now = Instant::now();
        let clip = self.previews.clip_under_mouse().map(Ask::Clip);
        let loading = [Some(Ask::ClipOf(universe)), clip].into_iter().flatten().any(|what| self.asked.running(what, now));
        loading.then_some(Preview { universe, clip: Clip::Loading })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip_of(universe: u64, clip: u64) -> Msg {
        Msg::ClipOf { universe, clip: Some(clip) }
    }

    /// The smallest WebM file with a picture in it: 16 by 16, all black.
    fn clip() -> Arc<DecodedPreviewVideo> {
        fn part(name: &[u8], inside: &[u8]) -> Vec<u8> {
            [name, &(1 << 56 | inside.len() as u64).to_be_bytes(), inside].concat()
        }
        let head = [part(&[0x42, 0x82], b"webm"), part(&[0x42, 0x87], &[2]), part(&[0x42, 0x85], &[2])].concat();
        let unit = part(&[0x2A, 0xD7, 0xB1], &1_000_000_u32.to_be_bytes());
        let info = [unit, part(&[0x4D, 0x80], b"test"), part(&[0x57, 0x41], b"test")].concat();
        let track = [part(&[0xD7], &[1]), part(&[0x73, 0xC5], &[1]), part(&[0x83], &[1]), part(&[0x86], b"V_VP8")];
        let tracks = part(&[0xAE], &track.concat());
        // A key frame in which every choice is the one written as zeros.
        let mut picture = vec![0x81, 0, 0, 0x80, 0x10, 0x04, 0, 0x9D, 0x01, 0x2A, 16, 0, 16, 0];
        picture.resize(picture.len() + 64, 0);
        let cluster = [part(&[0xE7], &[0]), part(&[0xA3], &picture)].concat();
        let all = [
            part(&[0x15, 0x49, 0xA9, 0x66], &info),
            part(&[0x16, 0x54, 0xAE, 0x6B], &tracks),
            part(&[0x1F, 0x43, 0xB6, 0x75], &cluster),
        ];
        let file = [part(&[0x1A, 0x45, 0xDF, 0xA3], &head), part(&[0x18, 0x53, 0x80, 0x67], &all.concat())].concat();
        Arc::new(crate::video_preview::decode_webm(file, 16).unwrap())
    }

    #[test]
    fn nothing_is_loaded_before_the_mouse_rests() {
        let mut app = DxmApp::for_tests();
        let now = Instant::now();
        let after = |ms| now + Duration::from_millis(ms);
        assert_eq!(app.questions(|app| app.follow_mouse(Some(1), now)), 0);
        assert_eq!(app.questions(|app| app.follow_mouse(Some(1), after(440))), 0);
        assert_eq!(app.questions(|app| app.follow_mouse(Some(1), after(450))), 1);
        assert_eq!(app.questions(|app| app.follow_mouse(Some(1), after(460))), 0);
        assert!(matches!(app.current_card_preview(), Some(Preview { universe: 1, clip: Clip::Loading })));
        // On another game the rest begins again.
        assert_eq!(app.questions(|app| app.follow_mouse(Some(2), after(500))), 0);
        app.follow_mouse(None, after(510));
        assert!(app.current_card_preview().is_none());
    }

    #[test]
    fn a_broken_clip_is_left_alone() {
        let mut app = DxmApp::for_tests();
        let now = Instant::now();
        let later = now + REST;
        app.follow_mouse(Some(1), now);
        app.take_in(clip_of(1, 70));
        assert_eq!(app.questions(|app| app.follow_mouse(Some(1), later)), 1);
        app.take_in(Msg::ClipReady { clip: 70, video: Err("broken".into()) });
        assert_eq!(app.questions(|app| app.follow_mouse(Some(1), later)), 0);
        assert!(app.current_card_preview().is_none());
    }

    #[test]
    fn one_clip_is_loaded_at_a_time() {
        let mut app = DxmApp::for_tests();
        let now = Instant::now();
        for (id, clip) in [(1, 70), (2, 71)] {
            app.take_in(clip_of(id, clip));
        }
        app.follow_mouse(Some(1), now);
        assert_eq!(app.questions(|app| app.follow_mouse(Some(1), now + REST)), 1);
        app.follow_mouse(Some(2), now + REST);
        assert_eq!(app.questions(|app| app.follow_mouse(Some(2), now + 2 * REST)), 0);
        app.take_in(Msg::ClipReady { clip: 70, video: Ok(clip()) });
        assert_eq!(app.questions(|app| app.follow_mouse(Some(2), now + 2 * REST)), 1);
        assert!(matches!(app.current_card_preview(), Some(Preview { clip: Clip::Loading, .. })), "the clip was of the other game");
    }

    #[test]
    fn a_clip_in_memory_plays_at_once() {
        let mut app = DxmApp::for_tests();
        app.take_in(clip_of(1, 70));
        app.take_in(Msg::ClipReady { clip: 70, video: Ok(clip()) });
        app.follow_mouse(Some(1), Instant::now());
        assert!(matches!(app.current_card_preview(), Some(Preview { universe: 1, clip: Clip::Picture(_) })));
        app.follow_mouse(None, Instant::now());
        assert!(app.previews.playing.is_none());
    }

    #[test]
    fn the_clip_watched_longest_ago_goes_first() {
        let mut previews = Previews::default();
        previews.clips = (1..=3).map(|id| (id, clip())).collect();
        assert!(previews.take(1).is_some());
        previews.keep(2);
        assert_eq!(previews.clips.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [3, 1]);

        let mut app = DxmApp::for_tests();
        app.settings.limits.ram_mb = Some(1024);
        app.take_in(clip_of(1, 1));
        for id in 1..=3 {
            app.take_in(Msg::ClipReady { clip: id, video: Ok(clip()) });
        }
        app.follow_mouse(Some(1), Instant::now());
        app.take_in(Msg::ClipReady { clip: 4, video: Ok(clip()) });
        let kept: Vec<u64> = app.previews.clips.iter().map(|(id, _)| *id).collect();
        assert!(kept.contains(&1) && !kept.contains(&2), "{kept:?}");
        app.settings.limits.ram_mb = Some(256);
        app.trim_clips();
        assert_eq!(app.previews.clips.len(), 1);
    }

    #[test]
    fn clips_follow_the_memory_limit() {
        for (limit, clips) in [(None, 2), (Some(128), 1), (Some(320), 1), (Some(321), 2), (Some(640), 2), (Some(1024), 3)] {
            assert_eq!(clips_kept(limit), clips, "{limit:?}");
        }
    }
}
