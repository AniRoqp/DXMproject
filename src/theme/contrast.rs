// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What can be read on what: light or dark text, and backgrounds that go with the mode.

use eframe::egui::Color32;

use super::palette::{at, mix, Rgb, CHALK, INK};
use super::stored;
use crate::types::{Background, Style};

/// What WCAG asks for normal text, and for large text only.
const GOOD: f32 = 4.5;
const POOR: f32 = 3.0;

/// Whether the program is dark right now. Older versions could save the light mode together with a
/// dark background and the other way round; the background decides then.
pub fn effective_dark_mode(s: &Style) -> bool {
    s.dark ^ (s.back.shows == Background::Color && page_contrast(s.dark, s.back.color) < POOR)
}

/// Light or dark mode. A solid background changes with it where the text lying on it needs that.
/// Saving and `apply_theme` are up to the caller.
pub fn switch_mode(s: &mut Style, dark: bool) {
    s.dark = dark;
    if s.back.shows != Background::Color || page_contrast(dark, s.back.color) >= GOOD {
        return;
    }
    // The same hue, as light as it was dark. Once more gives back the exact colour from before.
    let [r, g, b] = s.back.color.map(i16::from);
    let shift = 255 - r.max(g).max(b) - r.min(g).min(b);
    let page = [r, g, b].map(|c| (c + shift) as u8);
    // Strong colours are neither light nor dark and have to go further.
    s.back.color = towards(page, if dark { [0; 3] } else { [255; 3] }, |page| page_contrast(dark, page));
}

/// Of the text that lies on the page itself when the background is a solid colour.
fn page_contrast(dark: bool, page: Rgb) -> f32 {
    contrast(if dark { CHALK } else { INK }, page)
}

/// Whether text on this colour should be light.
pub fn is_dark_color([r, g, b]: [u8; 3]) -> bool {
    // White reads better on reds than their luminance suggests.
    let reddish = i16::from(r) - i16::from(g) > 35;
    luminance([r, g, b]) < if reddish { 0.28 } else { 0.26 }
}

/// Text on a plain button of this colour.
pub fn text_on(fill: Color32) -> Color32 {
    if is_dark_color(stored(fill)) { Color32::WHITE } else { at(INK, 255) }
}

/// `color` for a button with small text on it: as it is, or just deep enough for white.
pub(super) fn button_fill(color: Color32) -> Color32 {
    let text = stored(text_on(color));
    at(towards(stored(color), [0; 3], |fill| contrast(text, fill)), 255)
}

/// The first colour on the way from `a` to `b` that has enough contrast.
fn towards(a: Rgb, b: Rgb, contrast: impl Fn(Rgb) -> f32) -> Rgb {
    (0..100).map(|i| mix(a, b, i as f32 / 100.0)).find(|c| contrast(*c) >= GOOD).unwrap_or(b)
}

/// From 1 for the same colour to 21 for black on white, as WCAG defines it.
pub(crate) fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (a, b) = (luminance(a) + 0.05, luminance(b) + 0.05);
    a.max(b) / a.min(b)
}

fn luminance(rgb: Rgb) -> f32 {
    let [r, g, b] = rgb.map(|c| {
        let c = f32::from(c) / 255.0;
        if c < 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Backdrop;
    use crate::theme::{palette::Palette, theme_accent, BLUE, GREEN, LOOKS, ORANGE, RED};

    fn solid(dark: bool, color: Rgb) -> Style {
        Style { dark, back: Backdrop { shows: Background::Color, color, ..Backdrop::default() }, ..Style::default() }
    }

    /// Every colour there is, in steps of 17.
    fn all_colours() -> impl Iterator<Item = Rgb> {
        (0..16 * 16 * 16).map(|i| [i / 256, i / 16 % 16, i % 16].map(|c| c as u8 * 17))
    }

    #[test]
    fn dark_colours_get_white_text() {
        for c in [
            [184, 50, 95], [222, 74, 122], [222, 90, 122], [16, 30, 48], [0; 3], [128; 3],
            [255, 0, 0], [0, 0, 255], stored(BLUE), [224, 72, 136], [65, 131, 224],
        ] {
            assert!(is_dark_color(c), "{c:?}");
        }
        for c in [
            [248, 212, 226], [245, 239, 230], [244, 237, 226], [255; 3], [150; 3],
            [0, 255, 0], stored(GREEN), stored(ORANGE), stored(RED), [72, 148, 224],
        ] {
            assert!(!is_dark_color(c), "{c:?}");
        }
        assert_eq!((text_on(BLUE), text_on(GREEN)), (Color32::WHITE, Color32::from_rgb(16, 19, 26)));
    }

    #[test]
    fn looks_have_a_light_and_a_dark_side() {
        for (i, other) in [(2, 0xE1E9F1), (3, 0xEDC7D7), (4, 0xCFDDF1), (5, 0x1D160B)] {
            let mut s = Style::default();
            LOOKS[i].apply(&mut s);
            let dark = s.dark;
            switch_mode(&mut s, !dark);
            assert_eq!((s.dark, s.back.color), (!dark, super::super::hex(other)), "{}", LOOKS[i].name);
            assert!(LOOKS.iter().all(|l| !l.is_on(&s)));
            switch_mode(&mut s, dark);
            assert!(LOOKS[i].is_on(&s), "{} has to come back", LOOKS[i].name);
        }
        let mut s = Style::default();
        switch_mode(&mut s, false);
        assert!(LOOKS[0].is_on(&s) && s.back.color == [22, 30, 46]);
        switch_mode(&mut s, true);
        assert!(LOOKS[1].is_on(&s));
    }

    #[test]
    fn a_page_can_be_read_after_any_switch() {
        for c in all_colours() {
            for dark in [true, false] {
                let mut s = solid(!dark, c);
                switch_mode(&mut s, dark);
                assert_eq!(effective_dark_mode(&s), dark);
                let text = stored(Palette::from_settings(&s).text);
                assert!(contrast(text, s.back.color) >= 4.5, "{c:?} became {:?}", s.back.color);
                let before = s.back.color;
                switch_mode(&mut s, dark);
                assert_eq!(s.back.color, before, "nothing left to do");
            }
        }
    }

    #[test]
    fn the_mode_gives_way_only_to_a_background_it_cannot_be_read_on() {
        for c in all_colours() {
            let usual = is_dark_color(c);
            assert_eq!(effective_dark_mode(&solid(usual, c)), usual, "{c:?} as Settings picks it");
            for dark in [true, false] {
                let mut s = solid(dark, c);
                assert!(page_contrast(effective_dark_mode(&s), c) >= POOR, "{c:?}");
                // With any other background the setting is what counts.
                s.back.shows = Background::Picture;
                assert_eq!(effective_dark_mode(&s), dark);
            }
        }
        let p = Palette::from_settings(&solid(false, [14, 22, 30]));
        assert_eq!(p, Palette::from_settings(&solid(true, [14, 22, 30])));
    }

    #[test]
    fn small_text_can_be_read_on_every_accent() {
        for c in all_colours() {
            for dark in [true, false] {
                let s = solid(dark, c);
                let p = Palette::from_settings(&s);
                let (fill, accent) = (stored(p.accent.fill), stored(theme_accent(&s)));
                assert!(contrast(stored(p.accent.text), fill) >= 4.5, "{c:?}: {fill:?}");
                assert!(accent.iter().zip(fill).all(|(a, b)| a.abs_diff(b) <= 50), "{accent:?} became {fill:?}");
            }
        }
        assert_eq!(stored(button_fill(BLUE)), [9, 117, 227]);
        assert_eq!(button_fill(GREEN), GREEN, "dark text was fine already");
    }
}
