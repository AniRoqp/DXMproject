// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The settings page: a row of chips, and one card for every part.
//!
//! There is no Save button. A card changes the setting, saves, and then tells the rest of the
//! program, in this order, because some of that reads the file again.

mod about;
mod accounts;
mod advanced;
mod discord;
mod fastflags;
mod look;
mod overlay;
mod roblox;
mod studio;
mod tray;
mod updates;

use std::ops::RangeInclusive;

use eframe::egui::{
    self, emath::Numeric, vec2, Button, Color32, Response, RichText, Sense, Slider, SliderClamping,
    Stroke, StrokeKind, Ui, WidgetInfo,
};

use crate::app::{DxmApp, DEMO};
use crate::theme::{bold, card_frame, pal};
use crate::types::Action;
use crate::ui::widgets::{chip, headed, page_title};
use crate::updater::RELEASES_REPO;

type Show = fn(&mut DxmApp, &mut Ui, &mut Vec<Action>);

/// The parts in the order of their chips. In `settings_part` they count from 1; 0 is all of them.
const PARTS: [(&str, Show); 13] = [
    ("Accounts", accounts::show),
    ("Updates", updates::show),
    ("Look", look::show),
    ("Roblox", roblox::show),
    ("Studio", studio::show),
    ("Layout", |app, ui, acts| app.settings_layout_card(ui, acts)),
    ("Overlay", overlay::show),
    ("Servers", |app, ui, _| app.settings_servers_card(ui)),
    ("Discord", discord::show),
    ("Tray", tray::show),
    ("FastFlags", fastflags::show),
    ("Advanced", advanced::show),
    ("About", about::show),
];

impl DxmApp {
    pub fn page_settings(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let parts = || (1..).zip(&PARTS).filter(|(_, part)| part.0 != "Updates" || RELEASES_REPO.is_some());
        let width = ui.available_width().min(780.0);
        let side = (ui.available_width() - width) * 0.5;
        ui.horizontal_top(|ui| {
            ui.add_space(side);
            ui.vertical(|ui| {
                ui.set_width(width);
                page_title(ui, "Settings");
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for (i, name) in std::iter::once((0, "Everything")).chain(parts().map(|(i, part)| (i, part.0))) {
                        if chip(ui, name, self.settings_part == i).clicked() {
                            self.settings_part = i;
                        }
                    }
                });
                for (i, (_, show)) in parts() {
                    if [0, i].contains(&self.settings_part) {
                        ui.add_space(12.0);
                        show(self, ui, acts);
                    }
                }
                ui.add_space(24.0);
            });
        });
    }
}

// ---- What the cards are made of ----

fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    card_frame(ui, 18).wide(ui, |ui| {
        add(ui);
    });
}

const TITLE: f32 = 17.0;

fn title(text: &str) -> RichText {
    RichText::new(text).font(bold(TITLE))
}

/// The first line of a card. `right` fills it from its right end.
fn heading(ui: &mut Ui, text: &str, right: impl FnOnce(&mut Ui)) {
    headed(ui, text, TITLE, right);
}

fn rule(ui: &mut Ui) {
    ui.add_space(11.0);
    ui.separator();
    ui.add_space(8.0);
}

/// Things next to each other that go on in the next line when there is no more room. What is
/// lower than `height` stands in the middle of it, which egui only does when it knows beforehand.
fn row(ui: &mut Ui, height: f32, gap: f32, add: impl FnOnce(&mut Ui)) {
    ui.scope(|ui| {
        let usual = std::mem::replace(&mut ui.spacing_mut().interact_size.y, height);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().interact_size.y = usual;
            ui.spacing_mut().item_spacing.x = gap;
            add(ui);
        });
    });
}

/// A word in a small box. `edge` draws a thin line in the colour of the word around it.
fn badge(ui: &mut Ui, text: &str, size: f32, color: Color32, edge: bool) {
    let word = ui.painter().layout_no_wrap(text.to_owned(), bold(size), color);
    let (rect, resp) = ui.allocate_exact_size(vec2(word.size().x + 18.0, 28.0), Sense::hover());
    resp.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, text));
    let line = if edge { Stroke::new(1.0, color.gamma_multiply(0.5)) } else { Stroke::NONE };
    ui.painter().rect(rect, 14, pal(ui).inside.tile, line, StrokeKind::Inside);
    ui.painter().galley(rect.center() - word.size() * 0.5, word, color);
}

/// A small round button, in the accent colour when it is `strong`.
fn small_button(ui: &mut Ui, label: &str, size: f32, strong: bool) -> Response {
    let p = pal(ui);
    let (fill, text) = if strong { (p.accent.fill, p.accent.text) } else { (p.inside.tile, p.text) };
    ui.add(Button::new(RichText::new(label).font(bold(size)).color(text)).fill(fill).corner_radius(14))
}

/// One of several buttons that exclude each other. Says when another one than before is wanted.
fn choice(ui: &mut Ui, label: &str, size: f32, on: bool) -> bool {
    small_button(ui, label, size, on).clicked() && !on
}

/// Typed numbers count when they are finished. One from a file that was edited by hand and lies
/// outside of the range stays until the slider is moved.
fn slider<N: Numeric>(value: &mut N, range: RangeInclusive<N>) -> Slider<'_> {
    Slider::new(value, range).clamping(SliderClamping::Edits).update_while_editing(false)
}

/// Whether a change is final, which is when the settings are saved: never while a slider or a colour
/// is still being dragged. `what` keeps the cards apart.
fn let_go(ui: &Ui, what: &str, changed: bool) -> bool {
    let key = egui::Id::NULL.with(("settings-changed", what));
    let waiting = changed || ui.data(|d| d.get_temp(key).unwrap_or(false));
    let held = ui.input(|i| i.pointer.any_down());
    ui.data_mut(|d| d.insert_temp(key, waiting && held));
    waiting && !held
}

/// The demo leaves this PC and the account alone. In it, this says so.
fn in_demo(app: &mut DxmApp) -> bool {
    if DEMO {
        app.status = "The demo only shows this. Nothing on your PC was changed.".to_owned();
    }
    DEMO
}

#[cfg(test)]
mod tests {
    use eframe::egui::{pos2, Event, Modifiers, PointerButton, Pos2, RawInput, Rect};

    use super::*;
    use crate::theme::{apply_theme, install_fonts};
    use crate::types::Style;

    /// A context that looks like the program, and a window of this width.
    pub(super) fn window(width: f32) -> (egui::Context, RawInput) {
        let ctx = egui::Context::default();
        install_fonts(&ctx, Vec::new());
        apply_theme(&ctx, &Style::default());
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(width, 700.0));
        (ctx, RawInput { screen_rect: Some(screen), ..Default::default() })
    }

    pub(super) fn press(at: Pos2, pressed: bool) -> Event {
        Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
    }

    /// Draws one frame and tells how far to the right it goes.
    pub(super) fn frame(ctx: &egui::Context, input: RawInput, mut add: impl FnMut(&mut Ui)) -> f32 {
        let mut right = 0.0;
        let mut out = ctx.run_ui(input, |ui| {
            add(ui);
            right = ui.min_rect().right();
        });
        out.textures_delta.clear();
        right
    }

    #[test]
    fn a_slider_is_saved_once_when_it_is_let_go() {
        let (ctx, input) = window(400.0);
        let mut saves = 0;
        let mut value = 24_u8;
        let steps = [
            vec![Event::PointerMoved(pos2(60.0, 10.0))],
            vec![press(pos2(60.0, 10.0), true)],
            vec![Event::PointerMoved(pos2(70.0, 10.0))],
            vec![],
            vec![Event::PointerMoved(pos2(80.0, 10.0))],
            vec![press(pos2(80.0, 10.0), false)],
            vec![],
        ];
        let mut seen = Vec::new();
        for events in steps {
            frame(&ctx, RawInput { events, ..input.clone() }, |ui| {
                let changed = ui.add(slider(&mut value, 6..=28)).changed();
                saves += u32::from(let_go(ui, "test", changed));
            });
            seen.push((value, saves));
        }
        assert!(seen[1].0 != seen[4].0, "it follows the pointer: {seen:?}");
        assert!(seen[..5].iter().all(|s| s.1 == 0), "nothing is written on the way: {seen:?}");
        assert_eq!(seen[6].1, 1);
    }

    #[test]
    fn a_change_without_the_mouse_is_final_at_once() {
        let (ctx, input) = window(400.0);
        for (changed, final_) in [(false, false), (true, true), (false, false)] {
            frame(&ctx, input.clone(), |ui| assert_eq!(let_go(ui, "test", changed), final_));
        }
    }

    #[test]
    fn the_chosen_button_cannot_be_chosen_again() {
        for (on, wanted) in [(false, 1), (true, 0)] {
            let (ctx, input) = window(400.0);
            let mut clicks = 0;
            let at = pos2(20.0, 20.0);
            for events in [vec![Event::PointerMoved(at)], vec![press(at, true)], vec![press(at, false)]] {
                frame(&ctx, RawInput { events, ..input.clone() }, |ui| clicks += u32::from(choice(ui, "Dark", 12.5, on)));
            }
            assert_eq!(clicks, wanted);
        }
    }
}
