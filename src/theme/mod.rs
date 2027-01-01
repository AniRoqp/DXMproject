// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Colours, fonts and egui's style for the whole program.
//!
//! [`apply_theme`] works everything out once, when a setting changes. What runs every frame only
//! copies the result.

mod contrast;
mod fonts;
mod looks;
mod palette;

use eframe::egui::{
    self, ecolor, pos2, style::HandleShape, vec2, Color32, CornerRadius, FontId, Margin, Rect,
    Shadow, Stroke, TextStyle, Theme, Ui, Visuals,
};

#[cfg(test)]
pub(crate) use contrast::contrast;
pub use contrast::{effective_dark_mode, is_dark_color, switch_mode, text_on};
pub use fonts::{bold, install_fonts, read_system_fonts, INTER_SEMIBOLD};
pub use looks::{Look, LOOKS};
pub use palette::{Finish, Palette, Edged};

use crate::types::{Background, Style};
use crate::ui::glass::Card;
use contrast::button_fill;
use palette::{at, hex, mix};

pub const GREEN: Color32 = Color32::from_rgb(50, 215, 96);
pub const BLUE: Color32 = Color32::from_rgb(10, 132, 255);
pub const ORANGE: Color32 = Color32::from_rgb(255, 179, 64);
pub const RED: Color32 = Color32::from_rgb(255, 105, 97);

/// The colours of the last `apply_theme`.
pub fn pal(ui: &Ui) -> Palette {
    // egui keeps one value per type and id, and there is only one palette.
    ui.data(|d| d.get_temp(egui::Id::NULL)).unwrap_or_else(|| Palette::of(ui.visuals().dark_mode))
}

/// Has to run after every change to how the program looks, and after `install_fonts`.
pub fn apply_theme(ctx: &egui::Context, s: &Style) {
    let p = Palette::from_settings(s);
    let theme = Theme::from_dark_mode(effective_dark_mode(s));
    ctx.data_mut(|d| d.insert_temp(egui::Id::NULL, p));
    ctx.set_theme(theme);
    ctx.style_mut_of(theme, |style| {
        style.visuals = visuals(s, &p);
        style.animation_time = 0.16;
        style.text_styles.extend([
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Button, bold(13.0)),
            (TextStyle::Heading, bold(22.0)),
            (TextStyle::Small, FontId::proportional(12.0)),
        ]);
        let spacing = &mut style.spacing;
        spacing.button_padding = vec2(14.0, 7.0);
        spacing.item_spacing = vec2(10.0, 8.0);
        spacing.interact_size.y = 28.0;
        spacing.menu_margin = Margin::same(12);
        spacing.icon_width = 18.0;
        spacing.scroll = egui::style::ScrollStyle::floating();
    });
}

fn visuals(s: &Style, p: &Palette) -> Visuals {
    let accent = theme_accent(s);
    let mut v = Theme::from_dark_mode(effective_dark_mode(s)).default_visuals();

    v.panel_fill = if p.is_glass() { Color32::TRANSPARENT } else { p.page };
    v.window_fill = popup_fill(s, p);
    v.extreme_bg_color = p.inside.field.fill;
    v.faint_bg_color = p.card.fill;
    v.override_text_color = Some(p.text);
    v.text_options.font_hinting = true;
    v.text_options.subpixel_binning = false;
    v.menu_corner_radius = CornerRadius::same(18);
    v.window_corner_radius = CornerRadius::same(p.radius.min(20));
    v.window_stroke = Stroke::new(1.0, p.card.line);
    if s.frost.on {
        let color = Color32::from_black_alpha(if v.dark_mode { 86 } else { 26 });
        v.window_shadow = Shadow { offset: [0, 8], blur: 22, spread: 0, color };
    }
    v.handle_shape = HandleShape::Circle;
    v.slider_trailing_fill = true;
    // egui's spinner redraws the window at full speed for as long as a picture is loading.
    v.image_loading_spinners = false;
    v.selection.bg_fill = at(stored(accent), 55);
    v.selection.stroke = Stroke::new(1.0, accent);

    let w = &mut v.widgets;
    let radius = CornerRadius::same((p.radius - 4).clamp(6, 14));
    let edge = s.frost.on || s.lines.fields.is_some();
    let rest = if edge { Stroke::new(1.0, p.inside.field.line) } else { Stroke::NONE };
    for (state, fill, line) in [
        (&mut w.noninteractive, None, Stroke::new(1.0, p.card.line)),
        (&mut w.inactive, Some(p.inside.button), rest),
        (&mut w.hovered, Some(p.inside.button_hover), Stroke::new(1.0, p.card.line)),
        (&mut w.active, Some(p.inside.chosen), Stroke::new(1.2, p.inside.field.line)),
    ] {
        if let Some(fill) = fill {
            (state.bg_fill, state.weak_bg_fill) = (fill, fill);
        }
        state.bg_stroke = line;
        state.fg_stroke.color = p.text;
        state.corner_radius = radius;
    }
    w.open.corner_radius = radius;
    v
}

/// Menus, tooltips and the colour picker.
fn popup_fill(s: &Style, p: &Palette) -> Color32 {
    if s.frost.on {
        // Like a card, but it has to cover what is under it a little better.
        let [r, g, b, opacity] = p.card.fill.to_srgba_unmultiplied();
        return at([r, g, b], opacity + 24);
    }
    match (s.back.shows, effective_dark_mode(s)) {
        (Background::Waves, _) => p.popup,
        (_, true) => at(mix(hex(0x12161E), s.back.color, 0.14), 244),
        (_, false) => at(mix(hex(0xFCFDFF), s.back.color, 0.08), 246),
    }
}

/// The hue of a solid background if it has one to speak of, otherwise blue.
pub fn theme_accent(s: &Style) -> Color32 {
    let (hue, saturation, _) = ecolor::hsv_from_rgb(s.back.color.map(|c| f32::from(c) / 255.0));
    if s.back.shows != Background::Color || saturation < 0.14 {
        return BLUE;
    }
    let brightness = if effective_dark_mode(s) { 0.88 } else { 0.68 };
    let [r, g, b] = ecolor::rgb_from_hsv((hue, saturation.clamp(0.68, 0.90), brightness));
    let byte = |c: f32| (c * 255.0).round() as u8;
    Color32::from_rgb(byte(r), byte(g), byte(b))
}

/// The accent of the style in use, the same as `theme_accent` once `apply_theme` has run.
pub fn accent_color(ui: &Ui) -> Color32 {
    ui.visuals().selection.stroke.color
}

/// From `a` to the colour of `b`, always as see-through as `a`.
///
/// This moves the stored channels and multiplies them by the opacity once more. Not by the book,
/// but the switches and hovered lines drawn with it are tuned to how that looks.
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    at(mix(stored(a), stored(b), t.clamp(0.0, 1.0)), a.a())
}

/// The channels as egui keeps them: the plain colour only if it is opaque.
fn stored(c: Color32) -> [u8; 3] {
    [c.r(), c.g(), c.b()]
}

/// Short numbers for players, visits and votes: `999`, `1.2K`, `60M`.
pub fn compact(n: u64) -> String {
    let mut n = n as f64;
    for unit in ["", "K", "M"] {
        let shown = (n * 10.0).round() / 10.0;
        if shown < 1000.0 {
            return format!("{shown}{unit}");
        }
        n /= 1000.0;
    }
    format!("{}B", (n * 10.0).round() / 10.0)
}

pub fn card_frame(ui: &Ui, margin: i8) -> Card {
    card_frame_of(ui, margin, pal(ui).card)
}

/// Glass, unless the colours aren't the ones that stand in for glass.
pub fn card_frame_of(ui: &Ui, margin: i8, colors: Edged) -> Card {
    let p = pal(ui);
    let glass = p.is_glass() && colors == p.card;
    Card { margin: Margin::same(margin), flat: (!glass).then_some(colors) }
}

/// Soft light over the top of a frosted card.
pub fn paint_glass_sheen(painter: &egui::Painter, rect: Rect, radius: u8, p: Palette) {
    let Finish::Shiny(sheen) = p.finish else { return };
    if rect.width() < 12.0 || rect.height() < 10.0 {
        return;
    }
    // The band is too low to have the card's round corners itself, so it is cut out of the card.
    let bottom = rect.top() + (rect.height() * 0.28).clamp(8.0, 26.0);
    let band = Rect::from_min_max(rect.min, pos2(rect.right(), bottom));
    painter.with_clip_rect(band).rect_filled(rect, CornerRadius::same(radius), sheen.band);

    let inset = (f32::from(radius) * 0.45).max(4.0).min(rect.width() * 0.25);
    painter.hline(rect.x_range().shrink(inset), rect.top() + 0.8, Stroke::new(1.0, sheen.line));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Backdrop, Frost, Lines};

    fn solid(dark: bool, color: [u8; 3]) -> Style {
        on_back(dark, Background::Color, color)
    }

    fn on_back(dark: bool, shows: Background, color: [u8; 3]) -> Style {
        Style { dark, back: Backdrop { shows, color, ..Backdrop::default() }, ..Style::default() }
    }

    fn frosted(dark: bool) -> Style {
        Style { dark, frost: Frost { on: true, ..Frost::default() }, ..Style::default() }
    }

    /// One frame of a program that has just started with these settings; returns what it painted.
    fn frame(s: &Style, add: impl FnMut(&mut Ui)) -> Vec<egui::epaint::ClippedShape> {
        let ctx = egui::Context::default();
        install_fonts(&ctx, Vec::new());
        apply_theme(&ctx, s);
        let mut out = ctx.run_ui(egui::RawInput::default(), add);
        out.textures_delta.clear();
        out.shapes
    }

    /// See-through text is as strong as it looks.
    fn on(text: Color32, under: Color32) -> f32 {
        contrast(stored(under.blend(text)), stored(under))
    }

    #[test]
    fn text_can_be_read_in_every_look_and_both_modes() {
        // Over the waves, what counts is their brightest spot.
        let waves = image::load_from_memory(include_bytes!("../../assets/wall.webp")).unwrap().into_rgb8();
        let most = |a: &[u8; 3], b: &[u8; 3]| contrast(*a, [0; 3]).total_cmp(&contrast(*b, [0; 3]));
        let waves = waves.pixels().map(|p| p.0).max_by(most).unwrap();

        for look in &LOOKS {
            for dark in [true, false] {
                let mut s = Style::default();
                look.apply(&mut s);
                switch_mode(&mut s, dark);
                let p = Palette::from_settings(&s);
                let page = match (s.back.shows, dark) {
                    (Background::Waves, true) => at(waves, 255),
                    (Background::Waves, false) => p.page,
                    _ => at(s.back.color, 255),
                };
                let card = page.blend(p.card.fill);
                let cards = [card, page.blend(p.profile.fill), page.blend(p.friends.fill)];
                let on_card = [p.inside.tile, p.inside.field.fill, p.inside.button, p.inside.chosen, p.inside.hover, p.inside.button_hover];
                let others = [page, p.popup, card.blend(popup_fill(&s, &p))];
                for c in on_card.map(|c| card.blend(c)).into_iter().chain(cards).chain(others) {
                    assert!(on(p.text, c) >= 4.5, "{}, dark {dark}: {c:?} under text", look.name);
                }
                for c in cards {
                    assert!(on(p.muted, c) >= 4.5, "{}, dark {dark}: {c:?} under muted", look.name);
                }
                if s.back.shows == Background::Color {
                    assert!(on(p.muted, page) >= 4.5, "{}, dark {dark}: muted on the page", look.name);
                }
                assert!(on(p.accent.text, p.accent.fill) >= 4.5, "{}, dark {dark}: accent", look.name);

                s.frost.on = true;
                let p = Palette::from_settings(&s);
                let card = page.blend(p.card.fill);
                for c in [card, card.blend(p.inside.field.fill), card.blend(popup_fill(&s, &p))] {
                    assert!(on(p.text, c) >= 4.5, "{}, dark {dark}, frosted: {c:?} under text", look.name);
                }
            }
        }
    }

    #[test]
    fn the_accent_takes_its_hue_from_a_solid_colour() {
        for (rgb, dark, want) in [
            ([14, 22, 30], true, [72, 148, 224]),
            ([56, 18, 34], true, [224, 72, 136]),
            ([14, 28, 48], true, [65, 131, 224]),
            ([22, 30, 46], true, [72, 123, 224]),
            ([184, 50, 95], true, [224, 61, 116]),
            ([34, 139, 34], true, [55, 224, 55]),
            ([34, 139, 34], false, [42, 173, 42]),
            ([244, 237, 226], false, stored(BLUE)),
            ([128; 3], true, stored(BLUE)),
            ([255; 3], false, stored(BLUE)),
            ([0; 3], true, stored(BLUE)),
        ] {
            let got = stored(theme_accent(&solid(dark, rgb)));
            assert!(got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 1), "{rgb:?}: {got:?}, not {want:?}");
        }
        for (bg_mode, dark) in [(Background::Waves, true), (Background::Waves, false), (Background::Picture, true), (Background::Picture, false)] {
            assert_eq!(theme_accent(&on_back(dark, bg_mode, [56, 18, 34])), BLUE);
        }
    }

    #[test]
    fn short_numbers() {
        for (n, want) in [
            (0, "0"), (999, "999"), (1000, "1K"), (1049, "1K"), (1234, "1.2K"), (1500, "1.5K"), (9999, "10K"),
            (12345, "12.3K"), (100_000, "100K"), (999_949, "999.9K"), (999_999, "1M"), (1_000_000, "1M"),
            (1_234_567, "1.2M"), (2_500_000, "2.5M"), (60_000_000, "60M"), (999_999_999, "1B"), (1_234_567_890, "1.2B"),
        ] {
            assert_eq!(compact(n), want);
        }
    }

    #[test]
    fn mixing_keeps_the_opacity_of_the_first_colour() {
        let grey = Color32::from_gray(0x5A);
        assert_eq!(lerp_color(grey, Color32::WHITE, 0.45), Color32::from_gray(0xA4));
        assert_eq!(lerp_color(grey, Color32::BLACK, 0.5), Color32::from_gray(0x2D));
        for (outside, inside) in [(-1.0, 0.0), (5.0, 1.0)] {
            assert_eq!(lerp_color(grey, RED, outside), lerp_color(grey, RED, inside));
        }
        assert_eq!((lerp_color(grey, RED, 0.0), lerp_color(grey, RED, 1.0)), (grey, RED));
        let on = lerp_color(Color32::from_white_alpha(62), Color32::from_rgb(48, 209, 88), 1.0);
        assert_eq!(on.to_array(), [12, 51, 21, 62]);
    }

    #[test]
    fn pages_read_back_what_was_applied() {
        for s in [Style::default(), Style { dark: false, ..Style::default() }, solid(true, [56, 18, 34]), frosted(false)] {
            frame(&s, |ui| {
                assert_eq!(pal(ui), Palette::from_settings(&s));
                assert_eq!(accent_color(ui), theme_accent(&s));
                assert_eq!(ui.visuals().dark_mode, s.dark);
            });
        }
    }

    #[test]
    fn a_page_drawn_before_any_theme_gets_the_usual_colours() {
        for theme in [Theme::Dark, Theme::Light] {
            let ctx = egui::Context::default();
            ctx.set_theme(theme);
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| assert_eq!(pal(ui), Palette::of(theme == Theme::Dark)));
            out.textures_delta.clear();
        }
    }

    #[test]
    fn applying_again_changes_nothing_and_the_other_mode_is_left_alone() {
        let ctx = egui::Context::default();
        let light = ctx.style_of(Theme::Light);
        apply_theme(&ctx, &frosted(true));
        let once = ctx.style_of(Theme::Dark);
        apply_theme(&ctx, &frosted(true));
        assert!(once == ctx.style_of(Theme::Dark) && light == ctx.style_of(Theme::Light));
    }

    #[test]
    fn popups_cover_what_is_under_them() {
        let fill = |s: &Style| popup_fill(s, &Palette::from_settings(s)).to_array();
        assert_eq!(fill(&frosted(false)), [154; 4], "white, not grey");
        let [r, g, b, a] = fill(&frosted(true));
        assert!(a == 154 && r.abs_diff(16) <= 1 && g.abs_diff(17) <= 1 && b.abs_diff(21) <= 1, "{r} {g} {b}");
        assert_eq!(fill(&Style::default()), [0x1D, 0x24, 0x31, 255]);
        assert_eq!((fill(&solid(true, [0; 3]))[3], fill(&solid(false, [255; 3]))[3]), (244, 246));
    }

    #[test]
    fn the_style_follows_the_settings() {
        let look = |s: &Style| visuals(s, &Palette::from_settings(s));
        for (roundness, widget, window) in [(28, 14, 20), (24, 14, 20), (18, 14, 18), (16, 12, 16), (10, 6, 10), (6, 6, 6)] {
            let v = look(&Style { radius: roundness, ..Style::default() });
            assert_eq!((v.widgets.inactive.corner_radius, v.widgets.open.corner_radius), (CornerRadius::same(widget), CornerRadius::same(widget)));
            assert_eq!(v.window_corner_radius, CornerRadius::same(window));
        }
        let v = look(&Style::default());
        assert_eq!((v.panel_fill, v.widgets.inactive.bg_stroke), (Color32::TRANSPARENT, Stroke::NONE));
        assert_eq!(v.selection.bg_fill.to_array(), [2, 28, 55, 55]);
        assert!(!v.image_loading_spinners, "they never let the CPU rest");
        let p = Palette::from_settings(&frosted(true));
        let v = look(&frosted(true));
        assert_eq!((v.panel_fill, v.widgets.inactive.bg_stroke), (p.page, Stroke::new(1.0, p.inside.field.line)));
        assert_eq!(look(&solid(true, [14, 22, 30])).panel_fill, Color32::TRANSPARENT);
    }

    #[test]
    fn a_card_is_glass_until_it_has_colours_of_its_own() {
        let pink = Color32::from_rgb(255, 118, 168);
        let lines = Lines { all: Some([1, 2, 3]), ..Lines::default() };
        frame(&Style { lines, ..Style::default() }, |ui| {
            let p = pal(ui);
            assert_eq!(card_frame(ui, 20).flat, None);
            assert_eq!(card_frame(ui, 20).margin, Margin::same(20));
            assert_eq!(card_frame_of(ui, 20, p.friends).flat, None);
            let own = Edged { line: pink, ..p.card };
            assert_eq!(card_frame_of(ui, 20, own).flat, Some(own));
        });
        frame(&frosted(true), |ui| {
            let p = pal(ui);
            assert_eq!(card_frame(ui, 20).flat, Some(p.card));
        });
    }

    #[test]
    fn the_sheen_stays_on_its_card() {
        let paint = |s: &Style, size: [f32; 2]| {
            let card = Rect::from_min_size(pos2(20.0, 20.0), size.into());
            let (mut band, mut line) = (0.0, 0.0);
            for s in frame(s, |ui| paint_glass_sheen(ui.painter(), card, 28, pal(ui))) {
                match s.shape {
                    egui::Shape::Rect(r) if r.rect == card => band = s.clip_rect.height(),
                    egui::Shape::LineSegment { points: [a, b], .. } => {
                        assert!(card.left() < a.x && b.x < card.right(), "{size:?}: {a:?} to {b:?}");
                        line = b.x - a.x;
                    }
                    _ => {}
                }
            }
            (band, line)
        };
        // Narrower than 16, the line would have to keep more distance than there is.
        for (size, want) in [
            ([0.0, 50.0], (0.0, 0.0)), ([11.0, 50.0], (0.0, 0.0)), ([600.0, 9.0], (0.0, 0.0)),
            ([12.0, 50.0], (14.0, 6.0)), ([14.0, 50.0], (14.0, 7.0)), ([16.0, 50.0], (14.0, 8.0)),
            ([600.0, 10.0], (8.0, 574.8)), ([600.0, 400.0], (26.0, 574.8)),
        ] {
            let got = paint(&frosted(true), size);
            assert!((got.0 - want.0).abs() < 0.01 && (got.1 - want.1).abs() < 0.01, "{size:?}: {got:?}");
        }
        assert_eq!(paint(&Style::default(), [600.0, 400.0]), (0.0, 0.0));
    }
}
