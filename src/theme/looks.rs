// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The ready-made looks that Settings offers.

use eframe::egui::Color32;

use super::effective_dark_mode;
use super::palette::{at, hex, Rgb};
use crate::types::{Background, Lines, Style, TextColor};

pub struct Look {
    pub name: &'static str,
    /// The dot on its button.
    pub dot: Color32,
    dark: bool,
    /// Background, then the lines around cards, profile, friends, games and text fields.
    /// `None` is the look of a fresh install in that mode.
    own: Option<[Rgb; 6]>,
}

#[rustfmt::skip]
pub static LOOKS: [Look; 6] = [
    look("Light", 0x0094FF, false, None),
    look("Waves", 0x0A84FF, true,  None),
    look("Mint",  0x00D68F, true,  Some([0x0E161E, 0x22C594, 0x00D68F, 0x38E0A8, 0x1CAA84, 0x30D2A0])),
    look("Rose",  0xFF76A8, true,  Some([0x381222, 0xE85C8E, 0xFF76A8, 0xF88AB4, 0xD44C80, 0xF47AA8])),
    look("Ocean", 0x4CC2FF, true,  Some([0x0E1C30, 0x3EA2F0, 0x4CC2FF, 0x60D2FF, 0x3492E0, 0x56BCFF])),
    look("Sand",  0x987C5E, false, Some([0xF4EDE2, 0xB29C82, 0x987C5E, 0x869C76, 0xA89076, 0x9A846A])),
];

const fn look(name: &'static str, dot: u32, dark: bool, own: Option<[u32; 6]>) -> Look {
    let own = match own {
        Some([a, b, c, d, e, f]) => Some([hex(a), hex(b), hex(c), hex(d), hex(e), hex(f)]),
        None => None,
    };
    Look { name, dot: at(hex(dot), 255), dark, own }
}

impl Look {
    /// Changes the settings only; saving them and `apply_theme` are up to the caller.
    /// Frosted cards and the roundness stay as they are.
    pub fn apply(&self, s: &mut Style) {
        s.dark = self.dark;
        s.text = TextColor::Auto;
        s.back.shows = Background::Waves;
        if let Some([background, ..]) = self.own {
            (s.back.shows, s.back.color) = (Background::Color, background);
        }
        s.lines = self.lines();
    }

    /// Whether the program looks like this right now.
    pub fn is_on(&self, s: &Style) -> bool {
        let background = match self.own {
            None => s.back.shows == Background::Waves,
            Some([c, ..]) => s.back.shows == Background::Color && s.back.color == c,
        };
        background && effective_dark_mode(s) == self.dark && s.lines == self.lines()
    }

    fn lines(&self) -> Lines {
        let Some([_, all, profile, friends, games, fields]) = self.own.map(|colors| colors.map(Some)) else {
            return Lines::default();
        };
        Lines { all, profile, friends, games, fields }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::switch_mode;

    #[test]
    fn a_look_that_was_picked_is_the_only_one_that_is_on() {
        for look in &LOOKS {
            // From the busiest settings there are, so nothing of them may be left over.
            let mut s = Style { text: TextColor::Green, radius: 9, ..Style::default() };
            s.frost.on = true;
            LOOKS[3].apply(&mut s);
            look.apply(&mut s);
            let on: Vec<_> = LOOKS.iter().filter(|l| l.is_on(&s)).map(|l| l.name).collect();
            assert_eq!(on, [look.name]);
            assert_eq!((s.text, s.frost.on, s.radius), (TextColor::Auto, true, 9));
        }
    }

    #[test]
    fn a_fresh_install_has_waves_and_any_change_ends_a_look() {
        let on = |s: &Style| LOOKS.iter().find(|l| l.is_on(s)).map(|l| l.name);
        let mut s = Style::default();
        assert_eq!(on(&s), Some("Waves"));
        s.back.shows = Background::Picture;
        assert_eq!(on(&s), None);
        LOOKS[2].apply(&mut s);
        let changes: [fn(&mut Style); 4] = [
            |s| switch_mode(s, false),
            |s| s.back.color[0] += 1,
            |s| s.lines.friends = None,
            |s| s.lines.fields = Some([1, 2, 3]),
        ];
        for change in changes {
            let mut s = s.clone();
            change(&mut s);
            assert_eq!(on(&s), None);
        }
    }

    #[test]
    fn the_fixed_looks_leave_the_chosen_colour_alone() {
        let mut s = Style::default();
        s.back.color = [1, 2, 3];
        LOOKS[0].apply(&mut s);
        assert_eq!((s.back.color, s.back.shows, s.dark), ([1, 2, 3], Background::Waves, false));
        LOOKS[2].apply(&mut s);
        assert_eq!((s.back.color, s.lines.profile, s.dark), ([14, 22, 30], Some([0, 214, 143]), true));
    }
}
