// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The colours every page reads, worked out from the settings.
//!
//! `Color32` keeps its channels multiplied by the opacity. Recipes therefore mix plain `Rgb`
//! colours and add the opacity last, through [`at`].

use eframe::egui::Color32;

use super::{button_fill, effective_dark_mode, text_on, theme_accent};
use crate::types::{Background, Style};

pub(super) type Rgb = [u8; 3];

const WHITE: Rgb = [255; 3];
/// Text over pictures and solid colours, in dark and in light mode.
pub(super) const CHALK: Rgb = hex(0xFCFDFF);
pub(super) const INK: Rgb = hex(0x10131A);

pub(super) const fn hex(rgb: u32) -> Rgb {
    let [_, r, g, b] = rgb.to_be_bytes();
    [r, g, b]
}

/// `c` at an opacity out of 255.
pub(super) const fn at([r, g, b]: Rgb, opacity: u8) -> Color32 {
    Color32::from_rgba_unmultiplied_const(r, g, b, opacity)
}

/// The way from `a` to `b`, where 0.2 is a fifth of it.
pub(super) fn mix(a: Rgb, b: Rgb, share: f32) -> Rgb {
    std::array::from_fn(|i| (f32::from(a[i]) * (1.0 - share) + f32::from(b[i]) * share).round() as u8)
}

/// Said by what a colour is for, not by what it looks like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// Flat window background. See-through when the window shows the user's colour or picture.
    pub page: Color32,
    /// Popups, dialogs and toasts. They lie over other content, so this is never see-through.
    pub popup: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Accent,

    pub card: Edged,
    /// Cards about a player, and about friends. The user can give each a colour of its own.
    pub profile: Edged,
    pub friends: Edged,
    /// Around pictures of games.
    pub game_line: Color32,
    pub inside: Inside,
    /// Of a card's corners.
    pub radius: u8,
    pub finish: Finish,
}

/// A fill and the line around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edged {
    pub fill: Color32,
    pub line: Color32,
}

/// A solid button, a little deeper than the accent itself so that small text on it can be read, and
/// that text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Accent {
    pub fill: Color32,
    pub text: Color32,
}

/// What lies on a card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inside {
    /// Boxes: rows, chips, plain buttons.
    pub tile: Color32,
    /// Under the mouse, and after a click.
    pub hover: Color32,
    pub chosen: Color32,
    /// Stands in for a picture that hasn't arrived.
    pub waiting: Color32,
    pub button: Color32,
    pub button_hover: Color32,
    /// Text fields. They have a stronger line than everything else.
    pub field: Edged,
}

/// How cards are painted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Finish {
    Flat,
    /// Lit glass. The colours of a card only stand in for it.
    Glass,
    /// Flat, with light on top.
    Shiny(Sheen),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sheen {
    pub band: Color32,
    pub line: Color32,
}

const DARK: Palette = Palette {
    page: at(hex(0x05070B), 255),
    text: at(hex(0xF4F6FA), 255),
    muted: at(hex(0xA9B1C0), 255),
    inside: Inside {
        tile: at(WHITE, 20),
        hover: at(WHITE, 18),
        chosen: at(WHITE, 43),
        waiting: at(WHITE, 14),
        button: at(WHITE, 31),
        button_hover: at(WHITE, 46),
        field: Edged { fill: at(hex(0x03060C), 128), line: at(WHITE, 31) },
    },
    ..PICTURE_DARK.cards(at(hex(0x262B35), 128), at(WHITE, 23))
};

const LIGHT: Palette = Palette {
    page: at(hex(0xEEF2F9), 255),
    text: at(hex(0x191919), 255),
    muted: at(hex(0x606162), 255),
    inside: Inside {
        tile: at(hex(0xF1F3F5), 255),
        hover: at(hex(0xF3F5F7), 255),
        chosen: at(hex(0xE8EBEF), 255),
        waiting: at(hex(0xE9ECEF), 255),
        button: at(hex(0xEBEEF1), 255),
        button_hover: at(hex(0xDEE2E6), 255),
        field: Edged { fill: at(hex(0xF1F3F5), 255), line: at(hex(0xCCD2DE), 255) },
    },
    ..PICTURE_LIGHT.cards(at(WHITE, 255), at(hex(0xD9E0EC), 255))
};

const PICTURE_DARK: Palette = Palette {
    finish: Finish::Glass,
    ..Palette::over_picture(
        at(hex(0x1D2431), 255),
        CHALK,
        208,
        Edged { fill: at(hex(0x10131B), 214), line: at(WHITE, 42) },
        Inside {
            tile: at(WHITE, 28),
            hover: at(WHITE, 22),
            chosen: at(WHITE, 42),
            waiting: at(WHITE, 22),
            button: at(WHITE, 28),
            button_hover: at(WHITE, 46),
            field: Edged { fill: at(hex(0x0E1118), 210), line: at(WHITE, 62) },
        },
    )
};

const PICTURE_LIGHT: Palette = Palette::over_picture(
    at(WHITE, 255),
    INK,
    188,
    Edged { fill: at(WHITE, 226), line: at(INK, 42) },
    Inside {
        tile: at(INK, 20),
        hover: at(INK, 16),
        chosen: at(INK, 32),
        waiting: at(INK, 22),
        button: at(INK, 18),
        button_hover: at(INK, 34),
        field: Edged { fill: at(WHITE, 220), line: at(INK, 62) },
    },
);

impl Palette {
    /// The colours of a fresh install, before anything the user picked.
    pub const fn of(dark: bool) -> Self {
        if dark { DARK } else { LIGHT }
    }

    pub fn from_settings(s: &Style) -> Self {
        let dark = effective_dark_mode(s);
        let mut p = match (s.back.shows, dark) {
            (Background::Waves, _) => Self::of(dark),
            (Background::Picture, true) => PICTURE_DARK,
            (Background::Picture, false) => PICTURE_LIGHT,
            (Background::Color, _) => Self::over(dark, s.back.color),
        };
        p.radius = s.radius.clamp(6, 28);
        if s.frost.on {
            p = p.frosted(dark, s);
        }
        let fill = button_fill(theme_accent(s));
        p.accent = Accent { fill, text: text_on(fill) };
        p.outlined(dark, s)
    }

    pub fn is_glass(&self) -> bool {
        self.finish == Finish::Glass
    }

    /// Nothing of the page itself is seen. `quiet` is how strong muted text is, out of 255.
    const fn over_picture(popup: Color32, ink: Rgb, quiet: u8, card: Edged, inside: Inside) -> Self {
        Self {
            page: Color32::TRANSPARENT,
            popup,
            text: at(ink, 255),
            muted: at(ink, quiet),
            accent: Accent { fill: at([9, 117, 227], 255), text: Color32::WHITE },
            card,
            profile: card,
            friends: card,
            game_line: card.line,
            inside,
            radius: 24,
            finish: Finish::Flat,
        }
    }

    /// The same fill for all three kinds of card, and the same line for them and the games.
    const fn cards(mut self, fill: Color32, line: Color32) -> Self {
        self.card = Edged { fill, line };
        (self.profile, self.friends, self.game_line) = (self.card, self.card, line);
        self
    }

    /// Everything takes on a little of the solid colour `c` behind it.
    fn over(dark: bool, c: Rgb) -> Self {
        let tint = |base: Rgb, share: f32, opacity: u8| at(mix(base, c, share), opacity);
        if dark {
            let line = mix(c, hex(0xEEF2FA), 0.48);
            let inside = Inside {
                tile: tint(WHITE, 0.22, 34),
                hover: tint(WHITE, 0.20, 26),
                chosen: tint(WHITE, 0.25, 48),
                waiting: tint(hex(0x181C26), 0.25, 180),
                button: tint(WHITE, 0.20, 32),
                button_hover: tint(WHITE, 0.26, 52),
                field: Edged { fill: tint(hex(0x0D0F15), 0.16, 216), line: at(mix(line, WHITE, 0.22), 118) },
            };
            Self { inside, finish: Finish::Flat, ..PICTURE_DARK }.cards(tint(hex(0x0F1118), 0.20, 218), at(line, 84))
        } else {
            let shade = hex(0x10141E);
            let line = mix(c, hex(0x222836), 0.42);
            let inside = Inside {
                tile: tint(shade, 0.34, 26),
                hover: tint(shade, 0.25, 20),
                chosen: tint(shade, 0.30, 38),
                waiting: tint(hex(0xE8ECF2), 0.28, 210),
                button: tint(shade, 0.30, 22),
                button_hover: tint(shade, 0.36, 38),
                field: Edged { fill: tint(WHITE, 0.10, 228), line: at(mix(line, hex(0x181C26), 0.22), 118) },
            };
            Self { inside, ..PICTURE_LIGHT }.cards(tint(WHITE, 0.14, 232), at(line, 86))
        }
    }

    /// "Frosted cards": how see-through they are and how much light they catch is up to the user.
    fn frosted(self, dark: bool, s: &Style) -> Self {
        let (opacity, light) = (s.frost.opacity.clamp(0.20, 0.92), s.frost.light.clamp(0.0, 1.0));
        let step = |from: f32, per: f32, by: f32| (from + per * by).round() as u8;
        let card = step(38.0, 165.0, opacity);
        let surface = step(24.0, 92.0, opacity);
        let rim = step(58.0, 118.0, light);
        let own = (s.back.shows == Background::Color).then_some(s.back.color);

        let band = at(WHITE, step(0.0, 18.0, light).max(4));
        let shine = Sheen { band, line: at(WHITE, step(55.0, 95.0, light)) };
        let finish = if light > 0.01 { Finish::Shiny(shine) } else { Finish::Flat };
        if dark {
            let fill = own.map_or(hex(0x1A1C22), |c| mix(hex(0x14161C), c, 0.16));
            let inside = Inside {
                tile: at(WHITE, surface),
                hover: at(WHITE, surface - 6),
                chosen: at(WHITE, surface + 26),
                waiting: at(WHITE, 24),
                button: at(WHITE, surface),
                button_hover: at(WHITE, surface + 28),
                field: Edged { fill: at(hex(0x121419), card + 24), line: at(WHITE, rim) },
            };
            Self { inside, finish, ..self }.cards(at(fill, card), at(WHITE, rim))
        } else {
            let shade = hex(0x12141A);
            let line = at(mix(hex(0xC6CCD6), WHITE, light * 0.4), rim + 28);
            let inside = Inside {
                tile: at(shade, surface / 2),
                hover: at(shade, 22),
                chosen: at(shade, 40),
                waiting: at(shade, 26),
                button: at(shade, surface / 2),
                button_hover: at(shade, 44),
                field: Edged { fill: at(WHITE, card + 20), line },
            };
            Self { inside, finish, ..self }.cards(at(own.map_or(WHITE, |c| mix(WHITE, c, 0.10)), card), line)
        }
    }

    /// The lines the user picked. One for all comes first, and those for one thing win over it.
    fn outlined(mut self, dark: bool, s: &Style) -> Self {
        let share = if dark { 0.16 } else { 0.11 };
        let own = |c: Rgb, card: Edged| Edged { fill: tinted(card.fill, c, share), line: at(c, 255) };
        if let Some(c) = s.lines.all {
            self = self.cards(self.card.fill, at(c, 255));
            self.inside.field.line = at(c, 255);
        }
        self.profile = s.lines.profile.map_or(self.profile, |c| own(c, self.card));
        self.friends = s.lines.friends.map_or(self.friends, |c| own(c, self.card));
        self.game_line = s.lines.games.map_or(self.game_line, |c| at(c, 255));
        self.inside.field.line = s.lines.fields.map_or(self.inside.field.line, |c| at(c, 255));
        self
    }
}

/// A card with some of the user's colour in it, as see-through as before.
fn tinted(card: Color32, c: Rgb, share: f32) -> Color32 {
    let [r, g, b, opacity] = card.to_srgba_unmultiplied();
    at(mix([r, g, b], c, share), opacity)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Backdrop, Frost, Lines};
    use crate::theme::LOOKS;

    /// The page, the card, a tile, the lines, the text, and then what is inside a card.
    fn all(p: &Palette) -> [Color32; 14] {
        let Inside { tile, hover, chosen, waiting, button, button_hover, field } = p.inside;
        [
            p.page, p.card.fill, tile, p.card.line, field.line, p.text, p.muted,
            waiting, chosen, hover, field.fill, button, button_hover, p.popup,
        ]
    }

    /// "#262B35 @ 128", or `-` for nothing at all.
    fn read(text: &str) -> Color32 {
        if text == "-" {
            return Color32::TRANSPARENT;
        }
        let (rgb, opacity) = text.split_once('@').unwrap_or((text, "255"));
        at(hex(u32::from_str_radix(rgb.trim().trim_start_matches('#'), 16).unwrap()), opacity.trim().parse().unwrap())
    }

    fn check(p: &Palette, want: [&str; 14]) {
        for (i, (got, want)) in all(p).into_iter().zip(want).enumerate() {
            assert_eq!(got, read(want), "colour {i}");
        }
        assert!(p.profile == p.card && p.friends == p.card && p.game_line == p.card.line);
        assert_eq!(p.radius, 24);
    }

    fn close(a: Color32, b: Color32) -> bool {
        a.to_array().iter().zip(b.to_array()).all(|(a, b)| a.abs_diff(b) <= 1)
    }

    fn on(shows: Background, dark: bool) -> Style {
        Style { dark, back: Backdrop { shows, ..Backdrop::default() }, ..Style::default() }
    }

    fn solid(dark: bool, color: Rgb) -> Style {
        let mut s = on(Background::Color, dark);
        s.back.color = color;
        s
    }

    fn frosted(opacity: f32, light: f32) -> Style {
        Style { frost: Frost { on: true, opacity, light }, ..Style::default() }
    }

    #[test]
    #[rustfmt::skip]
    fn the_four_fixed_palettes() {
        let dark = [
            "#05070B", "#262B35 @ 128", "#FFFFFF @ 20", "#FFFFFF @ 23", "#FFFFFF @ 31", "#F4F6FA", "#A9B1C0",
            "#FFFFFF @ 14", "#FFFFFF @ 43", "#FFFFFF @ 18", "#03060C @ 128", "#FFFFFF @ 31", "#FFFFFF @ 46", "#1D2431",
        ];
        let light = [
            "#EEF2F9", "#FFFFFF", "#F1F3F5", "#D9E0EC", "#CCD2DE", "#191919", "#606162",
            "#E9ECEF", "#E8EBEF", "#F3F5F7", "#F1F3F5", "#EBEEF1", "#DEE2E6", "#FFFFFF",
        ];
        let picture_dark = [
            "-", "#10131B @ 214", "#FFFFFF @ 28", "#FFFFFF @ 42", "#FFFFFF @ 62", "#FCFDFF", "#FCFDFF @ 208",
            "#FFFFFF @ 22", "#FFFFFF @ 42", "#FFFFFF @ 22", "#0E1118 @ 210", "#FFFFFF @ 28", "#FFFFFF @ 46", "#1D2431",
        ];
        let picture_light = [
            "-", "#FFFFFF @ 226", "#10131A @ 20", "#10131A @ 42", "#10131A @ 62", "#10131A", "#10131A @ 188",
            "#10131A @ 22", "#10131A @ 32", "#10131A @ 16", "#FFFFFF @ 220", "#10131A @ 18", "#10131A @ 34", "#FFFFFF",
        ];
        check(&Palette::of(true), dark);
        check(&Palette::of(false), light);
        for (bg_mode, dark, want) in [
            (Background::Waves, true, dark),
            (Background::Waves, false, light),
            (Background::Picture, true, picture_dark),
            (Background::Picture, false, picture_light),
        ] {
            let p = Palette::from_settings(&on(bg_mode, dark));
            check(&p, want);
            assert_eq!(p.finish, if dark { Finish::Glass } else { Finish::Flat });
        }
        assert_eq!(Palette::from_settings(&Style::default()), Palette::of(true));
    }

    #[test]
    fn a_solid_colour_shines_through() {
        // Stored bytes of card, surface, text field, button, profile card and friends card.
        for (name, want) in [
            ("Mint", [[13, 15, 21, 218], [27, 27, 27, 34], [11, 14, 19, 216], [26, 26, 26, 32], [11, 42, 38, 218], [18, 44, 41, 218]]),
            ("Rose", [[20, 15, 22, 218], [28, 27, 27, 34], [17, 13, 19, 216], [27, 26, 26, 32], [52, 29, 41, 218], [51, 31, 43, 218]]),
            ("Ocean", [[13, 16, 25, 218], [27, 27, 28, 34], [11, 14, 21, 216], [26, 26, 27, 32], [21, 40, 56, 218], [24, 42, 56, 218]]),
            ("Sand", [[230, 229, 228, 232], [10, 10, 10, 26], [227, 226, 225, 228], [7, 7, 8, 22], [220, 216, 212, 232], [218, 219, 215, 232]]),
        ] {
            let mut s = Style::default();
            LOOKS.iter().find(|l| l.name == name).unwrap().apply(&mut s);
            let p = Palette::from_settings(&s);
            let got = [p.card.fill, p.inside.tile, p.inside.field.fill, p.inside.button, p.profile.fill, p.friends.fill];
            for (got, [r, g, b, a]) in got.into_iter().zip(want) {
                assert!(close(got, Color32::from_rgba_premultiplied(r, g, b, a)), "{name}: {got:?}, not {r} {g} {b} {a}");
            }
            assert_eq!((p.finish, p.page), (Finish::Flat, Color32::TRANSPARENT));
        }
        // Black leaves only the base of each recipe.
        let p = Palette::from_settings(&solid(true, [0; 3]));
        assert!(close(p.card.line, read("#727478 @ 84")) && close(p.inside.field.line, read("#919396 @ 118")), "{p:?}");
        assert!(close(p.inside.chosen, read("#BFBFBF @ 48")) && close(p.inside.waiting, read("#12151D @ 180")));
        let p = Palette::from_settings(&solid(false, [255; 3]));
        assert!(close(p.card.line, read("#A2A5AB @ 86")) && close(p.inside.field.line, read("#848790 @ 118")), "{p:?}");
        assert!(close(p.inside.hover, read("#4C4F56 @ 20")) && close(p.inside.button_hover, read("#666970 @ 38")));
    }

    #[test]
    fn the_users_own_lines_win() {
        let lines = |p: &Palette| [p.card.line, p.profile.line, p.friends.line, p.game_line, p.inside.field.line];
        let (one, five) = (hex(0x010203), [0xF0D2DC, 0xFF82AF, 0x6EDCAA, 0x78B9FF, 0xFFEB82].map(hex));
        let [all, profile, friends, games, fields] = five.map(Some);
        let mut s = solid(true, [184, 50, 95]);
        s.lines = Lines { all, profile, friends, games, fields };
        for frosted in [false, true] {
            s.frost.on = frosted;
            let p = Palette::from_settings(&s);
            assert_eq!(lines(&p), five.map(|c| at(c, 255)));
            assert!(p.card.fill.r() > p.card.fill.g());
            assert!(p.profile.fill != p.card.fill && p.profile.fill.a() == p.card.fill.a());
        }
        let only_one = Lines { all: Some(one), ..Lines::default() };
        let p = Palette::from_settings(&Style { lines: only_one, ..Style::default() });
        assert_eq!(lines(&p), [at(one, 255); 5]);
        assert_eq!((p.finish, p.card.fill), (Finish::Glass, DARK.card.fill));
    }

    #[test]
    fn frosted_cards_follow_both_sliders() {
        for (opacity, light, card, surface, rim) in
            [(0.56, 0.72, 130, 76, 143), (0.45, 0.85, 112, 65, 158), (0.20, 0.0, 71, 42, 58), (0.92, 1.0, 190, 109, 176)]
        {
            let mut s = frosted(opacity, light);
            let p = Palette::from_settings(&s);
            let i = p.inside;
            assert_eq!((p.card.fill, i.tile, p.card.line), (at(hex(0x1A1C22), card), at(WHITE, surface), at(WHITE, rim)));
            assert_eq!((i.field.fill.a(), i.chosen.a(), i.hover.a()), (card + 24, surface + 26, surface - 6));
            assert_eq!((i.button_hover.a(), i.field.line), (surface + 28, p.card.line));
            assert_ne!(p.finish, Finish::Glass);
            let fixed = |p: &Palette| (p.page, p.text, p.muted, p.popup);
            assert_eq!(fixed(&p), fixed(&Palette::of(true)));

            s.dark = false;
            let p = Palette::from_settings(&s);
            assert_eq!((p.card.fill, p.inside.field.fill), (at(WHITE, card), at(WHITE, card + 20)));
            assert_eq!((p.inside.tile, p.card.line.a()), (at(hex(0x12141A), surface / 2), rim + 28));
            assert_eq!(fixed(&p), fixed(&Palette::of(false)));
        }
    }

    #[test]
    fn light_on_frosted_cards() {
        let sheen = |on, light| {
            let mut s = frosted(0.56, light);
            s.frost.on = on;
            match Palette::from_settings(&s).finish {
                Finish::Shiny(light) => Some((light.band.a(), light.line.a())),
                _ => None,
            }
        };
        assert_eq!(sheen(true, 0.72), Some((13, 123)));
        assert_eq!(sheen(true, 0.05), Some((4, 60)));
        assert_eq!((sheen(true, 0.01), sheen(false, 1.0)), (None, None));
    }

    #[test]
    fn numbers_out_of_range_are_brought_back() {
        let radius = |n| Palette::from_settings(&Style { radius: n, ..Style::default() }).radius;
        assert_eq!([0, 6, 17, 28, 200].map(radius), [6, 6, 17, 28, 28]);
        let frosted = |opacity, light| Palette::from_settings(&frosted(opacity, light));
        assert_eq!(frosted(5.0, 7.0), frosted(0.92, 1.0));
        assert_eq!(frosted(-1.0, -1.0), frosted(0.2, 0.0));
    }

    #[test]
    fn popups_and_dialogs_never_show_what_is_under_them() {
        for bg_mode in [Background::Waves, Background::Color, Background::Picture] {
            for (dark, frost) in [(true, true), (true, false), (false, true), (false, false)] {
                let mut s = on(bg_mode, dark);
                s.frost.on = frost;
                assert!(Palette::from_settings(&s).popup.is_opaque());
            }
        }
    }
}
