// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Colours, background and cards.

use std::ops::RangeInclusive;

use eframe::egui::{
    self, pos2, vec2, CollapsingHeader, Color32, FontId, Frame, RichText, Sense, Stroke, StrokeKind,
    Ui, WidgetInfo,
};

use super::{card, choice, heading, let_go, row, rule, slider};
use crate::app::{DxmApp, Wallpaper};
use crate::auth::save_settings;
use crate::theme::{
    accent_color, apply_theme, bold, effective_dark_mode, is_dark_color, pal, switch_mode, Look, Palette, LOOKS, RED,
};
use crate::types::{Action, Background, Lines, Rgb, Style, TextColor};
use crate::ui::widgets::{muted, pill, toggle, Fill};

pub(super) fn show(app: &mut DxmApp, ui: &mut Ui, _: &mut Vec<Action>) {
    let mut changed = false;
    card(ui, |ui| {
        heading(ui, "Theme", |ui| {
            if differs(&app.settings.style) && ui.button("Reset to Default").clicked() {
                reset(&mut app.settings.style);
                changed = true;
            }
        });
        ui.add_space(8.0);
        changed |= looks(ui, &mut app.settings.style);
        ui.add_space(8.0);
        let before = app.settings.style.back.shows;
        changed |= mode_and_background(ui, &mut app.settings.style);
        let to_picture = before != Background::Picture && app.settings.style.back.shows == Background::Picture;
        if to_picture && app.wallpaper.picture().is_none() && !app.settings.style.back.picture.is_empty() {
            app.load_wallpaper();
        }
        changed |= match app.settings.style.back.shows {
            Background::Waves => false,
            Background::Color => solid(ui, &mut app.settings.style),
            Background::Picture => wallpaper(ui, app),
        };
        changed |= frosted(ui, &mut app.settings.style);
        rule(ui);
        row(ui, 31.0, 10.0, |ui| {
            ui.label("Card roundness:");
            changed |= ui.add(slider(&mut app.settings.style.radius, 6..=28).suffix(" px")).changed();
        });
        ui.add_space(4.0);
        CollapsingHeader::new(muted(ui, "Border Colors (optional)", 13.0).font(FontId::proportional(13.0)))
            .id_salt("outlines")
            .show(ui, |ui| changed |= outline_colors(ui, &mut app.settings.style));
    });
    if changed {
        apply_theme(ui.ctx(), &app.settings.style);
    }
    if let_go(ui, "look", changed) {
        save_settings(&app.settings);
    }
}

// ---- The rows of choices ----

fn looks(ui: &mut Ui, s: &mut Style) -> bool {
    let mut changed = false;
    row(ui, 39.0, 8.0, |ui| {
        ui.label("Style:");
        for look in &LOOKS {
            if look_button(ui, look, look.is_on(s)).clicked() {
                look.apply(s);
                changed = true;
            }
        }
    });
    changed
}

fn look_button(ui: &mut Ui, look: &Look, on: bool) -> egui::Response {
    const SIDE: f32 = 12.0;
    const DOT: f32 = 9.0;
    let p = pal(ui);
    let name = ui.painter().layout_no_wrap(look.name.to_owned(), bold(12.5), p.text);
    let (rect, resp) = ui.allocate_exact_size(vec2(SIDE + DOT + 8.0 + name.size().x + SIDE, 39.0), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), on, look.name));
    let hot = resp.hovered() || resp.has_focus();
    let fill = if on { p.inside.chosen } else if hot { p.inside.button_hover } else { p.inside.tile };
    let line = if on { Stroke::new(1.5, accent_color(ui)) } else { Stroke::new(1.0, p.card.line) };
    let at = rect.left_center() + vec2(SIDE, 0.0);
    ui.painter().rect(rect, 14, fill, line, StrokeKind::Inside);
    ui.painter().circle_filled(at + vec2(DOT * 0.5, 0.0), DOT * 0.5, look.dot);
    ui.painter().galley(pos2(at.x + DOT + 8.0, at.y - name.size().y * 0.5), name, p.text);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn mode_and_background(ui: &mut Ui, s: &mut Style) -> bool {
    let mut changed = false;
    row(ui, 29.0, 8.0, |ui| {
        ui.label("Mode:");
        for (dark, name) in [(false, "Light"), (true, "Dark")] {
            if choice(ui, name, 12.5, effective_dark_mode(s) == dark) {
                set_mode(s, dark);
                changed = true;
            }
        }
        ui.add_space(10.0);
        ui.label("Background:");
        for mode in Background::ALL {
            if choice(ui, mode.label(), 12.5, s.back.shows == mode) {
                set_background(s, mode);
                changed = true;
            }
        }
    });
    changed
}

fn set_mode(s: &mut Style, dark: bool) {
    switch_mode(s, dark);
    s.text = TextColor::Auto;
}

/// A solid colour brings its own mode with it, or its text could not be read.
fn set_background(s: &mut Style, mode: Background) {
    s.back.shows = mode;
    s.text = TextColor::Auto;
    if mode == Background::Color {
        s.dark = is_dark_color(s.back.color);
    }
}

// ---- What belongs to one background ----

fn solid(ui: &mut Ui, s: &mut Style) -> bool {
    let mut changed = false;
    row(ui, 28.0, 10.0, |ui| {
        ui.label("Background color:");
        changed = ui.color_edit_button_srgb(&mut s.back.color).changed();
        ui.label(muted(ui, hex(s.back.color), 12.0).monospace());
    });
    if changed {
        set_background(s, Background::Color);
    }
    changed
}

fn hex([r, g, b]: Rgb) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn wallpaper(ui: &mut Ui, app: &mut DxmApp) -> bool {
    let mut changed = false;
    row(ui, 31.0, 10.0, |ui| {
        if ui.button("Choose Image...").clicked() {
            app.open_wallpaper_picker();
        }
        if !app.settings.style.back.picture.is_empty() && ui.button("Clear").clicked() {
            app.settings.style.back.picture.clear();
            app.wallpaper = Wallpaper::default();
            set_background(&mut app.settings.style, Background::Waves);
            changed = true;
        }
        ui.label("Dim:");
        changed |= percent(ui, &mut app.settings.style.back.dim, 0..=85);
    });
    if let Some(Err(error)) = &app.wallpaper.shown {
        ui.label(RichText::new(error).color(RED));
    }
    changed
}

// ---- Cards and outlines ----

/// Over waves and pictures the cards of the dark mode are glass already, and this changes nothing.
fn frosted(ui: &mut Ui, s: &mut Style) -> bool {
    if pal(ui).is_glass() && !s.frost.on {
        return false;
    }
    let mut changed = toggle(ui, &mut s.frost.on, "Frosted cards").changed();
    if s.frost.on {
        Frame::new().fill(pal(ui).inside.tile).corner_radius(14).inner_margin(12).show(ui, |ui| {
            row(ui, 31.0, 10.0, |ui| {
                ui.label("Glass frost:");
                changed |= percent(ui, &mut s.frost.opacity, 20..=92);
                ui.add_space(10.0);
                ui.label("Liquid sheen:");
                changed |= percent(ui, &mut s.frost.light, 0..=100);
            });
        });
    }
    changed
}

/// A slider in whole percent for a value from 0 to 1.
fn percent(ui: &mut Ui, value: &mut f32, range: RangeInclusive<i32>) -> bool {
    let mut shown = (*value * 100.0).round() as i32;
    let changed = ui.add(slider(&mut shown, range).suffix("%")).changed();
    if changed {
        *value = shown as f32 / 100.0;
    }
    changed
}

/// The outlines: their name, their colour, and what they look like without one.
fn outlines<'a>(own: &'a mut Lines, p: &Palette) -> [(&'static str, &'a mut Option<Rgb>, Color32); 5] {
    [
        ("Borders", &mut own.all, p.card.line),
        ("Profile", &mut own.profile, p.profile.line),
        ("Friends", &mut own.friends, p.friends.line),
        ("Games", &mut own.games, p.game_line),
        ("Text boxes", &mut own.fields, p.inside.field.line),
    ]
}

fn outline_colors(ui: &mut Ui, s: &mut Style) -> bool {
    let mut changed = false;
    for (name, own, usual) in outlines(&mut s.lines, &pal(ui)) {
        ui.horizontal(|ui| {
            ui.scope(|ui| {
                ui.set_min_width(90.0);
                ui.label(name);
            });
            // The theme's lines are see-through; what counts here is the colour they would have without that.
            let [r, g, b, _] = usual.to_srgba_unmultiplied();
            let mut color = own.unwrap_or([r, g, b]);
            if ui.color_edit_button_srgb(&mut color).changed() {
                *own = Some(color);
                changed = true;
            }
            if own.is_some() && pill(ui, None, "Reset", Fill::Glass, 28.0).clicked() {
                *own = None;
                changed = true;
            }
        });
    }
    changed
}

/// Whether there is something to reset. Light or dark alone is no reason.
fn differs(s: &Style) -> bool {
    let usual = Style::default();
    s.back.shows != usual.back.shows
        || s.frost.on
        || (s.radius, s.text, &s.lines) != (usual.radius, usual.text, &usual.lines)
}

/// Keeps the mode, and the colour and the picture of the other backgrounds for a way back.
fn reset(s: &mut Style) {
    let Style { back, frost, radius, lines, text, .. } = Style::default();
    s.back.shows = back.shows;
    (s.frost, s.radius, s.lines, s.text) = (frost, radius, lines, text);
}

#[cfg(test)]
mod tests {
    use eframe::egui::RawInput;

    use super::super::tests::{frame, press, window};
    use super::*;
    use crate::types::{Backdrop, Frost};

    #[test]
    fn reset_shows_when_it_would_change_something_to_see() {
        let usual = Style::default();
        assert!(!differs(&usual) && !differs(&Style { dark: false, ..usual.clone() }));
        let frost = Frost { opacity: 0.3, ..usual.frost.clone() };
        assert!(!differs(&Style { frost, ..usual.clone() }), "not seen while the cards are not frosted");
        let changes: [fn(&mut Style); 6] = [
            |s| s.radius = 23,
            |s| s.frost.on = true,
            |s| s.back.shows = Background::Color,
            |s| s.text = TextColor::Green,
            |s| s.lines.all = Some([1, 2, 3]),
            |s| s.lines.fields = Some([1, 2, 3]),
        ];
        for change in changes {
            let mut s = usual.clone();
            change(&mut s);
            assert!(differs(&s));
            reset(&mut s);
            assert_eq!(s, usual);
        }
    }

    #[test]
    fn reset_keeps_the_mode_and_what_the_other_backgrounds_had() {
        let back = Backdrop { color: [1, 2, 3], picture: "a.png".to_owned(), dim: 0.1, ..Backdrop::default() };
        let kept = Style { dark: false, back, ..Style::default() };
        let mut s = kept.clone();
        (s.back.shows, s.frost.light, s.lines.games) = (Background::Picture, 0.0, Some([9; 3]));
        reset(&mut s);
        assert_eq!(s, kept);
    }

    #[test]
    fn a_solid_background_decides_the_mode_and_the_mode_keeps_the_text_readable() {
        let mut s = Style { text: TextColor::Green, ..Style::default() };
        s.back.color = [244, 237, 226];
        set_background(&mut s, Background::Color);
        assert_eq!((s.dark, s.text), (false, TextColor::Auto));
        for dark in [true, false] {
            set_mode(&mut s, dark);
            assert_eq!((s.dark, effective_dark_mode(&s)), (dark, dark));
        }
        set_background(&mut s, Background::Waves);
        assert!(!s.dark, "only a colour has a say in that");
    }

    #[test]
    fn colours_are_written_like_on_the_web() {
        assert_eq!((hex([22, 30, 46]).as_str(), hex([0, 10, 255]).as_str()), ("#161E2E", "#000AFF"));
    }

    #[test]
    fn the_rows_fit_into_the_narrowest_window_and_a_click_picks_a_look() {
        // What a card leaves over in windows of 1200 and 760.
        for width in [744.0, 684.0] {
            let (ctx, input) = window(width);
            let mut s = Style::default();
            let at = pos2(75.0, 20.0);
            let steps = [vec![], vec![egui::Event::PointerMoved(at)], vec![press(at, true)], vec![press(at, false)]];
            for events in steps {
                let right = frame(&ctx, RawInput { events, ..input.clone() }, |ui| {
                    looks(ui, &mut s);
                    mode_and_background(ui, &mut s);
                    solid(ui, &mut s);
                });
                assert!(right <= width, "{right} of {width}");
            }
            assert!(LOOKS[0].is_on(&s), "the first one is under the pointer");
        }
    }
}
