// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The short clip a game card plays under the mouse: a WebM file as a list of small pictures.
//!
//! The pictures of a whole clip stay in memory while its card may be played again, so there are
//! few of them and they are narrow. That is what the limits below are for.

use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::ops::Range;
use std::panic;

use eframe::egui::{Color32, ColorImage};
use matroska_demuxer::{Frame, MatroskaFile, TrackType};
use vp8_decoder::{Picture, DEFAULT_MAX_PIXELS};

/// Time between two kept pictures, at least. Twelve a second still look like a film.
const GAP_MS: u64 = 80;
const MAX_PICTURES: usize = 60;
/// A ceiling of 32 MB for clips in an odd shape. Sixty pictures 320 wide only reach it when they are
/// more than 436 high.
const MAX_PIXELS: usize = 8 << 20;
/// How long the last picture stays before the clip starts again.
const LAST_MS: u64 = 66;
const SHORTEST_CLIP_MS: u64 = 500;

pub struct VideoFrame {
    /// Counted from the first picture. No two pictures of a clip have the same.
    pub timestamp_ms: u64,
    pub image: ColorImage,
}

/// A clip that can be shown. It has at least one picture.
pub struct DecodedPreviewVideo {
    frames: Vec<VideoFrame>,
    length_ms: u64,
}

impl DecodedPreviewVideo {
    /// The picture to show this long after the start. The clip repeats without end.
    pub fn frame_at(&self, elapsed_ms: u64) -> Option<&VideoFrame> {
        let now = elapsed_ms.checked_rem(self.length_ms).unwrap_or(0);
        let begun = self.frames.partition_point(|f| f.timestamp_ms <= now);
        self.frames.get(begun.saturating_sub(1))
    }
}

/// Turns a WebM file into pictures no wider than `max_width`. The start of a file will do: what is
/// there is played. Slow; not for the UI thread.
pub fn decode_webm(mut bytes: Vec<u8>, max_width: usize) -> Result<DecodedPreviewVideo, String> {
    if bytes.is_empty() {
        return Err("The preview is an empty file".to_owned());
    }
    if max_width == 0 {
        return Err("A preview needs some width".to_owned());
    }
    hide_contents(&mut bytes);
    // The file comes from the network, and the demuxer panics on a few that were made to hurt.
    panic::catch_unwind(|| decode(&bytes, max_width)).unwrap_or_else(|_| Err("The preview is too damaged to read".to_owned()))
}

fn decode(bytes: &[u8], max_width: usize) -> Result<DecodedPreviewVideo, String> {
    let mut file = MatroskaFile::open(Patience::with(bytes)).map_err(|e| format!("The preview is not a readable video: {e}"))?;
    let video = file.tracks().iter().find(|t| t.track_type() == TrackType::Video).ok_or("The preview has no video in it")?;
    let mut decoder = Decoder::of(video.codec_id())?;
    let track = video.track_number().get();
    let unit_ns = file.info().timestamp_scale().get();

    let mut clock = Clock::default();
    let mut frames = Vec::new();
    let mut room = MAX_PIXELS;
    let mut packet = Frame::default();
    // An error means the rest of the file is damaged. What came before it is still a clip.
    while frames.len() < MAX_PICTURES && room > 0 && matches!(file.next_frame(&mut packet), Ok(true)) {
        if packet.track != track {
            continue;
        }
        // Every one has to be decoded, also those that are not kept: the next ones build on it.
        let keep = || (!packet.is_invisible).then(|| clock.keep(milliseconds(packet.timestamp, unit_ns))).flatten();
        let Some((timestamp_ms, image)) = decoder.next(&packet.data, max_width, keep) else { continue };
        room = room.saturating_sub(image.pixels.len());
        frames.push(VideoFrame { timestamp_ms, image });
    }
    let last = frames.last().ok_or("No picture of the preview could be read")?;
    Ok(DecodedPreviewVideo { length_ms: clip_length(last.timestamp_ms), frames })
}

/// A file names the places of its parts up front, and its index is at the very end. The demuxer looks
/// there first and gives up on a file that is only a start. Under another name the list is passed
/// over, and the parts are found one after another.
fn hide_contents(bytes: &mut [u8]) {
    const CONTENTS: [u8; 4] = [0x11, 0x4D, 0x9B, 0x74];
    const ATTACHMENTS: [u8; 4] = [0x19, 0x41, 0xA4, 0x69];
    let start = bytes.len().min(256);
    if let Some(at) = bytes[..start].windows(4).position(|name| name == CONTENTS) {
        bytes[at..at + 4].copy_from_slice(&ATTACHMENTS);
    }
}

/// Roblox's clips are VP9. Some of the old ones were VP8.
enum Decoder {
    Vp8(vp8_decoder::Decoder),
    Vp9(Box<filmcraft_vp9::Decoder>),
}

impl Decoder {
    fn of(codec: &str) -> Result<Self, String> {
        match codec {
            "V_VP8" => Ok(Self::Vp8(vp8_decoder::Decoder::new())),
            // One thread: a clip under the mouse is no reason to wake every core.
            "V_VP9" => Ok(Self::Vp9(Box::new(filmcraft_vp9::Decoder::with_threads(1)))),
            _ => Err(format!("The preview is a {codec} video, and only VP8 and VP9 can be played")),
        }
    }

    /// Takes in a packet. `keep` is asked only when there is a picture to show.
    fn next(&mut self, packet: &[u8], max_width: usize, keep: impl FnOnce() -> Option<u64>) -> Option<(u64, ColorImage)> {
        match self {
            Self::Vp8(decoder) => {
                let picture = decoder.decode(packet).ok()??;
                Some((keep()?, to_image(&picture, Colours::BT601, max_width)))
            }
            Self::Vp9(decoder) => {
                // The VP8 decoder has this limit built in. A picture beyond it is made to eat memory.
                if filmcraft_vp9::keyframe_info(packet).is_some_and(|i| u64::from(i.width) * u64::from(i.height) > DEFAULT_MAX_PIXELS) {
                    return None;
                }
                let picture = decoder.decode(packet, 0).ok()?.pop()?;
                let colours = Colours::of(picture.color);
                // Roblox makes them all in eight bits with colours at half size, the one form drawn here.
                let (true, true) = (picture.subsampling_x, picture.subsampling_y) else { return None };
                let picture = Picture {
                    width: picture.width,
                    height: picture.height,
                    y: picture.y.as_u8()?,
                    u: picture.u.as_u8()?,
                    v: picture.v.as_u8()?,
                    y_stride: picture.y_stride,
                    uv_stride: picture.uv_stride,
                };
                Some((keep()?, to_image(&picture, colours, max_width)))
            }
        }
    }
}

/// A file in memory that refuses to be read for ever: some damaged files send the demuxer round in
/// circles. A good one is read about once, a few bytes at a time at worst.
struct Patience<'a> {
    file: Cursor<&'a [u8]>,
    reads_left: usize,
}

impl<'a> Patience<'a> {
    fn with(bytes: &'a [u8]) -> Self {
        Self { file: Cursor::new(bytes), reads_left: bytes.len().saturating_mul(4) }
    }
}

impl Read for Patience<'_> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        self.reads_left = self.reads_left.checked_sub(1).ok_or_else(|| io::Error::other("it never ends"))?;
        self.file.read(into)
    }
}

impl Seek for Patience<'_> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.file.seek(to)
    }
}

// ---------------------------------------------------------------- times

/// A file counts time in a unit of its own, nearly always a millisecond.
fn milliseconds(time: u64, unit_ns: u64) -> u64 {
    u64::try_from(u128::from(time) * u128::from(unit_ns) / 1_000_000).unwrap_or(u64::MAX)
}

/// Decides which pictures are kept.
#[derive(Default)]
struct Clock {
    first: u64,
    last: Option<u64>,
}

impl Clock {
    /// The place of a picture in the clip, or `None` when it comes too soon after the last one.
    fn keep(&mut self, now: u64) -> Option<u64> {
        match self.last {
            // Time running backwards in a damaged file counts as too soon.
            Some(last) => _ = now.checked_sub(last).filter(|gap| *gap >= GAP_MS)?,
            None => self.first = now,
        }
        self.last = Some(now);
        Some(now - self.first)
    }
}

fn clip_length(last_ms: u64) -> u64 {
    last_ms.saturating_add(LAST_MS).max(SHORTEST_CLIP_MS)
}

// ---------------------------------------------------------------- pictures

/// The size a picture is kept in: never larger than it is, and never without a height.
fn fit([w, h]: [usize; 2], max_width: usize) -> [usize; 2] {
    match [w, h] {
        [0, _] | [_, 0] => [0, 0],
        _ if w <= max_width => [w, h],
        _ => [max_width, ((2 * h * max_width + w) / (2 * w)).max(1)],
    }
}

/// How brightness and two differences become red, green and blue.
#[derive(Clone, Copy)]
struct Colours {
    /// The brightness that is black.
    black: f32,
    brightness: f32,
    red: f32,
    green: [f32; 2],
    blue: f32,
}

impl Colours {
    /// That of small and old videos.
    const BT601: Self = Self { black: 16.0, brightness: 1.164, red: 1.596, green: [0.392, 0.813], blue: 2.017 };
    /// That of all others.
    const BT709: Self = Self { black: 16.0, brightness: 1.164, red: 1.793, green: [0.213, 0.533], blue: 2.112 };

    fn of(color: filmcraft_vp9::ColorInfo) -> Self {
        let colours = if matches!(color.color_space, 1 | 3) { Self::BT601 } else { Self::BT709 };
        if color.full_range { colours.stretched() } else { colours }
    }

    /// For a video that uses every number there is. The others leave some free at both ends.
    fn stretched(self) -> Self {
        let less = |x: f32| x * 224.0 / 255.0;
        Self { black: 0.0, brightness: 1.0, red: less(self.red), green: self.green.map(less), blue: less(self.blue) }
    }
}

/// Shrinks a picture and turns it into RGB.
fn to_image(picture: &Picture, colours: Colours, max_width: usize) -> ColorImage {
    let source = [picture.width as usize, picture.height as usize];
    let size = fit(source, max_width);
    // The source points that end up in one point of the picture.
    let under = |i: usize, axis: usize| i * source[axis] / size[axis]..(i + 1) * source[axis] / size[axis];
    // The colour planes have half the width and height.
    let half = |r: &Range<usize>| r.start / 2..r.end.div_ceil(2);
    // `as` stops at 0 and 255.
    let byte = |c: f32| (c + 0.5) as u8;

    let mut pixels = Vec::with_capacity(size[0] * size[1]);
    for rows in (0..size[1]).map(|y| under(y, 1)) {
        for cols in (0..size[0]).map(|x| under(x, 0)) {
            let y = (mean(picture.y, picture.y_stride, &rows, &cols, 0) - colours.black) * colours.brightness;
            let [u, v] = [picture.u, picture.v].map(|plane| mean(plane, picture.uv_stride, &half(&rows), &half(&cols), 128) - 128.0);
            let green = y - colours.green[0] * u - colours.green[1] * v;
            pixels.push(Color32::from_rgb(byte(y + colours.red * v), byte(green), byte(y + colours.blue * u)));
        }
    }
    ColorImage::new(size, pixels)
}

/// The average of a part of a plane. Taking one point of it instead would make moving edges flicker.
fn mean(plane: &[u8], stride: usize, rows: &Range<usize>, cols: &Range<usize>, missing: u8) -> f32 {
    let points = rows.clone().flat_map(|row| cols.clone().map(move |col| row * stride + col));
    let sum: u32 = points.map(|i| u32::from(plane.get(i).copied().unwrap_or(missing))).sum();
    sum as f32 / (rows.len() * cols.len()) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What BT.601 looks like when nothing is left free: easy to check by hand.
    const FULL: Colours = Colours { black: 0.0, brightness: 1.0, red: 1.402, green: [0.344, 0.714], blue: 1.772 };

    // A WebM file is made of nested elements: a name, a length, and what is inside.

    fn element(name: u32, inside: &[u8]) -> Vec<u8> {
        let name = name.to_be_bytes();
        let name = &name[name.iter().take_while(|b| **b == 0).count()..];
        let length = (1 << 56 | inside.len() as u64).to_be_bytes();
        [name, &length, inside].concat()
    }

    fn number(name: u32, n: u64) -> Vec<u8> {
        element(name, &n.to_be_bytes())
    }

    fn webm(segment: &[Vec<u8>]) -> Vec<u8> {
        let head = [element(0x4282, b"webm"), number(0x4287, 2), number(0x4285, 2)].concat();
        [element(0x1A45_DFA3, &head), element(0x1853_8067, &segment.concat())].concat()
    }

    fn info(unit_ns: u64) -> Vec<u8> {
        element(0x1549_A966, &[number(0x2A_D7B1, unit_ns), element(0x4D80, b"test"), element(0x5741, b"test")].concat())
    }

    fn track(id: u64, kind: u64, codec: &str) -> Vec<u8> {
        element(0xAE, &[number(0xD7, id), number(0x73C5, id), number(0x83, kind), element(0x86, codec.as_bytes())].concat())
    }

    fn tracks(all: &[Vec<u8>]) -> Vec<u8> {
        element(0x1654_AE6B, &all.concat())
    }

    /// One frame of one track, in a cluster of its own.
    fn cluster(track: u8, time: u64, data: &[u8]) -> Vec<u8> {
        let block = element(0xA3, &[&[0x80 | track, 0, 0, 0x80], data].concat());
        element(0x1F43_B675, &[number(0xE7, time), block].concat())
    }

    /// A file with one VP8 track that counts in milliseconds.
    fn vp8(frames: impl IntoIterator<Item = (u64, Vec<u8>)>) -> Vec<u8> {
        let clusters = frames.into_iter().map(|(time, data)| cluster(1, time, &data));
        webm(&[info(1_000_000), tracks(&[track(1, 1, "V_VP8")])].into_iter().chain(clusters).collect::<Vec<_>>())
    }

    /// The simplest VP8 frame there is: every choice in it is the one written as zeros.
    fn vp8_frame(key: Option<[u16; 2]>, shown: bool) -> Vec<u8> {
        const FIRST_PART: u32 = 32;
        let tag = u32::from(key.is_none()) | u32::from(shown) << 4 | FIRST_PART << 5;
        let mut data = tag.to_le_bytes()[..3].to_vec();
        if let Some([w, h]) = key {
            data.extend([0x9D, 0x01, 0x2A]);
            data.extend([w, h].map(u16::to_le_bytes).concat());
        }
        data.resize(data.len() + 64, 0);
        data
    }

    fn key(w: u16, h: u16) -> Vec<u8> {
        vp8_frame(Some([w, h]), true)
    }

    fn next() -> Vec<u8> {
        vp8_frame(None, true)
    }

    fn times(clip: &DecodedPreviewVideo) -> Vec<u64> {
        clip.frames.iter().map(|f| f.timestamp_ms).collect()
    }

    fn kept(source: impl IntoIterator<Item = u64>) -> Vec<u64> {
        let mut clock = Clock::default();
        source.into_iter().filter_map(|t| clock.keep(t)).take(MAX_PICTURES).collect()
    }

    fn play(bytes: &[u8], max_width: usize) -> Result<DecodedPreviewVideo, String> {
        decode_webm(bytes.to_vec(), max_width)
    }

    fn error(bytes: &[u8]) -> String {
        play(bytes, 320).err().expect("an error")
    }

    #[test]
    fn a_moving_clip_has_up_to_twelve_pictures_a_second() {
        #[rustfmt::skip]
        let cases = [
            (10, [0, 100, 200, 300], 5900, 5966),
            (15, [0, 133, 266, 400], 7866, 7932),
            (20, [0, 100, 200, 300], 5900, 5966),
            (24, [0, 83, 166, 250], 4916, 4982),
            (25, [0, 80, 160, 240], 4720, 4786),
            (30, [0, 100, 200, 300], 5900, 5966),
            (50, [0, 80, 160, 240], 4720, 4786),
            (60, [0, 83, 166, 250], 4916, 4982),
        ];
        for (fps, start, last, length) in cases {
            let got = kept((0..).map(|i| i * 1000 / fps));
            assert_eq!((&got[..4], got.len(), got[59], clip_length(got[59])), (&start[..], 60, last, length), "{fps} fps");
        }
    }

    #[test]
    fn times_start_at_zero_and_always_rise() {
        let cases: [(&[u64], &[u64], u64); 8] = [
            (&[0], &[0], 500),
            (&[1000, 1040, 1080], &[0, 80], 500),
            (&[0, 79, 80, 159, 160], &[0, 80, 160], 500),
            (&[0, 500, 1000], &[0, 500, 1000], 1066),
            (&[200, 634], &[0, 434], 500),
            (&[200, 635], &[0, 435], 501),
            (&[500, 100, 0, 580, 580], &[0, 80], 500),
            (&[0, u64::MAX, u64::MAX], &[0, u64::MAX], u64::MAX),
        ];
        for (source, want, length) in cases {
            let got = kept(source.iter().copied());
            assert_eq!((got.as_slice(), clip_length(*got.last().unwrap())), (want, length), "{source:?}");
        }
    }

    #[test]
    fn the_unit_of_the_file_is_respected() {
        assert_eq!(milliseconds(40, 1_000_000), 40);
        assert_eq!(milliseconds(81, 500_000), 40);
        assert_eq!(milliseconds(40_000_000, 1), 40);
        assert_eq!(milliseconds(u64::MAX, u64::MAX), u64::MAX);
        let head = [info(500_000), tracks(&[track(1, 1, "V_VP8")])];
        let frames = [(0, key(16, 16)), (100, next()), (200, next())].map(|(time, data)| cluster(1, time, &data));
        let clip = play(&webm(&[&head[..], &frames].concat()), 320).unwrap();
        assert_eq!(times(&clip), [0, 100]);
    }

    #[test]
    fn a_long_clip_becomes_sixty_pictures() {
        let frames = (0..200).map(|i| (1000 + i * 40, if i == 0 { key(64, 36) } else { next() }));
        let clip = play(&vp8(frames), 32).unwrap();
        assert_eq!(times(&clip), (0..60).map(|i| i * 80).collect::<Vec<_>>());
        assert_eq!(clip.length_ms, 4786);
        assert!(clip.frames.iter().all(|f| f.image.size == [32, 18]));
    }

    #[test]
    fn a_very_tall_clip_gets_fewer_pictures() {
        let frames = (0..60).map(|i| (i * 100, if i == 0 { key(320, 4096) } else { next() }));
        let clip = play(&vp8(frames), 320).unwrap();
        assert_eq!(clip.frames.len(), 7);
    }

    #[test]
    fn hidden_and_broken_frames_are_skipped() {
        let hidden = || vp8_frame(None, false);
        let clip = [
            (0, next()), // nothing to build on yet
            (100, key(16, 16)),
            (200, hidden()),
            (300, b"garbage".to_vec()),
            (400, next()),
            (500, Vec::new()),
            (600, next()),
            (700, key(32, 20)), // another size in the middle
            (800, next()),
        ];
        let clip = play(&vp8(clip), 320).unwrap();
        let sizes: Vec<_> = clip.frames.iter().map(|f| (f.timestamp_ms, f.image.size)).collect();
        // Whether a frame after a broken one can be used is up to the decoder.
        assert_eq!((sizes[0], *sizes.last().unwrap()), ((0, [16, 16]), (700, [32, 20])), "{sizes:?}");
        assert!(sizes.iter().all(|(t, _)| ![100, 200, 400].contains(t)), "{sizes:?}");
    }

    /// A red and then a blue picture in VP9, 16 by 16.
    fn vp9() -> [Vec<Vec<u8>>; 2] {
        #[rustfmt::skip]
        let frames = [
            vec![
                0x82, 0x49, 0x83, 0x42, 0x20, 0x00, 0xF0, 0x00, 0xF0, 0x46, 0x14, 0x00, 0x00, 0x02, 0x20, 0x00,
                0x13, 0xEF, 0xF2, 0xBC, 0x0A, 0x7F, 0xF5, 0x77, 0xFF, 0xFF, 0xD6, 0x38, 0x00,
            ],
            vec![
                0x86, 0x00, 0x40, 0x90, 0x00, 0x07, 0x80, 0x07, 0xB8, 0x70, 0x28, 0x00, 0x00, 0x06, 0x20, 0x00,
                0x00, 0x03, 0x13, 0xFF, 0xFE, 0x97, 0xBF, 0xFF, 0xBB, 0xEF, 0xFF, 0xEE, 0xFB, 0xFE, 0x90, 0x3F,
                0xFF, 0xFF, 0xFF, 0x61, 0x8F, 0xFF, 0xFF, 0xFF, 0xC9, 0xB0, 0x00,
            ],
        ];
        let head = vec![info(1_000_000), tracks(&[track(1, 1, "V_VP9")])];
        [head, frames.iter().zip([0, 400]).map(|(data, time)| cluster(1, time, data)).collect()]
    }

    #[test]
    fn vp9_is_played_too() {
        let clip = play(&webm(&vp9().concat()), 8).unwrap();
        assert_eq!((times(&clip), clip.frames[0].image.size), (vec![0, 400], [8, 8]));
        let [r, g, b, _] = clip.frames[0].image.pixels[9].to_array();
        assert!(r > 230 && g < 25 && b < 25, "{r} {g} {b}");
        let [r, g, b, _] = clip.frames[1].image.pixels[9].to_array();
        assert!(r < 25 && g < 25 && b > 230, "{r} {g} {b}");
    }

    #[test]
    fn a_start_is_enough_although_the_index_is_missing() {
        // Its contents say that the index comes far behind what there is.
        let seek = element(0x4DBB, &[element(0x53AB, &[0x1C, 0x53, 0xBB, 0x6B]), number(0x53AC, 5_000_000)].concat());
        let [head, frames] = vp9();
        let file = webm(&[vec![element(0x114D_9B74, &seek)], head, frames].concat());
        assert_eq!(play(&file, 320).unwrap().frames.len(), 2);
        assert_eq!(play(&file[..file.len() - 20], 320).unwrap().frames.len(), 1);
    }

    #[test]
    fn every_kind_of_colours_keeps_black_white_and_grey() {
        for colours in [Colours::BT601, Colours::BT709] {
            for (colours, black, white) in [(colours, 16, 235), (colours.stretched(), 0, 255)] {
                for (y, want) in [(black, 0), (white, 255)] {
                    let image = to_image(&Picture::from_i420(&[y, 128, 128], 1, 1).unwrap(), colours, 320);
                    assert_eq!(image.pixels[0], Color32::from_gray(want));
                }
            }
        }
        // The red of an HD video.
        let image = to_image(&Picture::from_i420(&[63, 102, 240], 1, 1).unwrap(), Colours::BT709, 320);
        let [r, g, b, _] = image.pixels[0].to_array();
        assert!(r > 250 && g < 4 && b < 4, "{r} {g} {b}");
    }

    #[test]
    fn only_the_first_video_track_is_used() {
        let all = tracks(&[track(1, 2, "A_VORBIS"), track(2, 1, "V_VP8"), track(3, 1, "V_VP8")]);
        let file = webm(&[info(1_000_000), all, cluster(1, 0, b"sound"), cluster(3, 50, &key(32, 32)), cluster(2, 100, &key(16, 16))]);
        let clip = play(&file, 320).unwrap();
        assert_eq!((clip.frames.len(), clip.frames[0].image.size, clip.length_ms), (1, [16, 16], 500));
    }

    #[test]
    fn a_file_that_breaks_off_is_played_as_far_as_it_goes() {
        let file = vp8((0..10).map(|i| (i * 100, if i == 0 { key(16, 16) } else { next() })));
        let cut = play(&file[..file.len() - 30], 320);
        assert_eq!(cut.unwrap().frames.len(), 9);
    }

    #[test]
    fn unusable_files_are_refused() {
        assert!(error(b"").contains("empty"));
        for bytes in [&b"<html>404</html>"[..], &[0; 64], &vp8([])[..30]] {
            assert!(error(bytes).contains("not a readable video"));
        }
        let with = |all: &[Vec<u8>]| webm(&[info(1_000_000), tracks(all), cluster(1, 0, &key(16, 16))]);
        assert!(error(&with(&[track(1, 2, "A_OPUS")])).contains("no video"));
        assert!(error(&with(&[track(1, 1, "V_AV1")])).contains("V_AV1"));
        assert!(error(&with(&[track(1, 1, "V_VP9")])).contains("No picture"));
        assert!(error(&vp8([(0, b"garbage".to_vec()), (40, next())])).contains("No picture"));
        assert!(play(&vp8([(0, key(16, 16))]), 0).is_err());
    }

    #[test]
    fn files_made_to_hurt_end_in_an_error() {
        let rest = || [info(1_000_000), tracks(&[track(1, 1, "V_VP8")]), cluster(1, 0, &key(16, 16))].concat();
        let seek_to_index = |times: usize| {
            let seek = element(0x4DBB, &[element(0x53AB, &[0x11, 0x4D, 0x9B, 0x74]), number(0x53AC, 0)].concat());
            element(0x114D_9B74, &seek.repeat(times))
        };
        // Each of these makes the demuxer go round in circles, or would without `hide_contents`.
        assert!(!error(&webm(&[element(0xBF, &[0; 4]), rest()])).is_empty());
        for first in [seek_to_index(1), seek_to_index(2)] {
            assert_eq!(play(&webm(&[first, rest()]), 320).unwrap().frames.len(), 1);
        }
    }

    #[test]
    fn damaged_bytes_never_panic() {
        let old = vp8((0..4).map(|i| (i * 100, if i % 2 == 0 { key(40, 24) } else { next() })));
        let new = webm(&vp9().concat());
        let mut dice = 1_u32;
        let mut roll = |below: usize| {
            dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (dice >> 8) as usize % below
        };
        for i in 0..600 {
            let mut bad = if i % 2 == 0 { old.clone() } else { new.clone() };
            for _ in 0..1 + roll(4) {
                let at = roll(bad.len());
                bad[at] = roll(256) as u8;
            }
            if let Ok(clip) = play(&bad, 320) {
                assert!(clip.frames.is_sorted_by(|a, b| a.timestamp_ms < b.timestamp_ms));
            }
        }
    }

    #[test]
    fn pictures_shrink_to_the_width_and_never_grow() {
        let cases = [
            ([1280, 720], [320, 180]),
            ([1920, 1080], [320, 180]),
            ([640, 360], [320, 180]),
            ([640, 361], [320, 181]),
            ([854, 480], [320, 180]),
            ([640, 480], [320, 240]),
            ([321, 203], [320, 202]),
            ([360, 640], [320, 569]),
            ([320, 640], [320, 640]),
            ([240, 135], [240, 135]),
            ([1920, 2], [320, 1]),
            ([0, 9], [0, 0]),
            ([9, 0], [0, 0]),
        ];
        for (source, want) in cases {
            assert_eq!(fit(source, 320), want, "{source:?}");
        }
    }

    #[test]
    fn colours_are_those_of_bt601() {
        #[rustfmt::skip]
        let cases = [
            ([0, 128, 128], [0, 0, 0]),
            ([16, 128, 128], [16, 16, 16]),
            ([128, 128, 128], [128, 128, 128]),
            ([235, 128, 128], [235, 235, 235]),
            ([255, 128, 128], [255, 255, 255]),
            ([76, 85, 255], [254, 0, 0]),
            ([150, 44, 21], [0, 255, 1]),
            ([29, 255, 107], [0, 1, 254]),
            ([128, 0, 128], [128, 172, 0]),
            ([128, 255, 128], [128, 85, 255]),
            ([128, 128, 0], [0, 220, 128]),
            ([128, 128, 255], [255, 38, 128]),
        ];
        for (yuv, rgb) in cases {
            let image = to_image(&Picture::from_i420(&yuv, 1, 1).unwrap(), FULL, 320);
            let got = image.pixels[0].to_array();
            assert!(got[..3].iter().zip(rgb).all(|(a, b)| a.abs_diff(b) <= 1) && got[3] == 255, "{yuv:?} gave {got:?}");
        }
    }

    #[test]
    fn shrinking_takes_the_average() {
        #[rustfmt::skip]
        let data = [
            0, 20, 100, 100,
            40, 60, 100, 100,
            128, 128, // u
            128, 255, // v
        ];
        let image = to_image(&Picture::from_i420(&data, 4, 2).unwrap(), FULL, 2);
        assert_eq!(image.size, [2, 1]);
        assert_eq!(image.pixels, [Color32::from_gray(30), Color32::from_rgb(255, 9, 100)]);
        // Not shrunk, every point stays what it is, also with an odd size.
        let data: Vec<u8> = (0..15).chain([128; 12]).collect();
        let image = to_image(&Picture::from_i420(&data, 5, 3).unwrap(), FULL, 5);
        assert_eq!(image.pixels, (0..15).map(Color32::from_gray).collect::<Vec<_>>());
    }

    #[test]
    fn planes_that_are_too_short_are_filled_up() {
        let picture = Picture { width: 4, height: 4, y: &[200; 4], u: &[], v: &[128], y_stride: 4, uv_stride: 2 };
        let image = to_image(&picture, FULL, 320);
        assert_eq!(image.size, [4, 4]);
        assert!(image.pixels[..4].iter().all(|c| *c == Color32::from_gray(200)));
        assert!(image.pixels[4..].iter().all(|c| *c == Color32::BLACK));
        let nothing = Picture { width: 0, ..picture };
        assert_eq!(to_image(&nothing, FULL, 320).size, [0, 0]);
    }

    #[test]
    fn a_clip_repeats_without_end() {
        let clip = |times: &[u64], length_ms| DecodedPreviewVideo {
            frames: times.iter().map(|t| VideoFrame { timestamp_ms: *t, image: ColorImage::default() }).collect(),
            length_ms,
        };
        let two = clip(&[0, 500], 1000);
        for (elapsed, shown) in [(0, 0), (250, 0), (499, 0), (500, 500), (800, 500), (999, 500), (1000, 0), (1250, 0), (1500, 500)] {
            assert_eq!(two.frame_at(elapsed).map(|f| f.timestamp_ms), Some(shown), "{elapsed}");
        }
        assert!(two.frame_at(u64::MAX).is_some());
        assert!(clip(&[], 500).frame_at(3).is_none());
        assert_eq!(clip(&[0, 90], 0).frame_at(95).map(|f| f.timestamp_ms), Some(0));
    }

    #[test]
    fn a_clip_can_be_shared_between_threads() {
        fn shared<T: Send + Sync>() {}
        shared::<DecodedPreviewVideo>();
    }
}
