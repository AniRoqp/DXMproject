// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Where an accessory sits, how it is turned and how large it is, on the three axes Roblox uses.
//! Every value can be dragged, or typed as a number.

use std::ops::RangeInclusive;

use eframe::egui::{self, vec2, Align2, Color32, DragValue, Margin, Sense, Slider};

use crate::avatar_3d::{Fitting, Tool, AXES};
use crate::theme::{bold, pal};
use crate::types::Wearable;
use crate::ui::icons::Icon;
use crate::ui::widgets::*;
use crate::wardrobe::Fit;

/// How a number is written, and what it counts for.
#[derive(Clone, Copy)]
pub(super) struct Unit {
    /// Written behind the number.
    sign: &'static str,
    /// What is stored times this is what is shown.
    times: f64,
    decimals: usize,
}

impl Unit {
    /// Roblox measures in studs. An avatar is about five of them high.
    const STUDS: Self = Self { sign: "", times: 1.0, decimals: 2 };
    const DEGREES: Self = Self { sign: "°", times: 1.0, decimals: 1 };
    pub(super) const PERCENT: Self = Self { sign: "%", times: 100.0, decimals: 0 };

    fn write(self, value: f64) -> String {
        // Adding 0 takes the minus off a number that is rounded to nothing.
        let step = 10_f64.powi(self.decimals as i32);
        let shown = (value * self.times * step).round() / step + 0.0;
        let text = format!("{shown:.*}", self.decimals);
        // Whole degrees are the usual ones, and the box is narrow.
        text.trim_end_matches(".0").to_owned() + self.sign
    }

    /// Takes a number with or without the sign, and with a comma too.
    fn read(self, text: &str) -> Option<f64> {
        let number = text.trim().trim_end_matches(self.sign).trim().replace(',', ".").replace('−', "-");
        number.parse().ok().filter(|n: &f64| n.is_finite()).map(|n| n / self.times)
    }

    /// The nearest number that can be shown.
    fn snap(self, value: f32) -> f32 {
        let steps = 10_f64.powi(self.decimals as i32) * self.times;
        ((f64::from(value) * steps).round() / steps) as f32
    }

    /// The smallest change that can be seen.
    fn step(self) -> f64 {
        0.1_f64.powi(self.decimals as i32) / self.times
    }
}

/// What stands in front of a slider.
#[derive(Clone, Copy)]
pub(super) enum Lead {
    Name(&'static str),
    /// The number of the axis, and the two ways along it: the lower end first.
    Axis(usize, &'static str),
}

/// A slider with its name in front and its number behind, which can be typed over. Returns whether
/// it was changed.
pub(super) fn slider(ui: &mut egui::Ui, lead: Lead, value: &mut f32, range: RangeInclusive<f32>, unit: Unit) -> bool {
    const LEAD: f32 = 118.0;
    const NUMBER: f32 = 58.0;
    const HEIGHT: f32 = 28.0;
    ui.horizontal(|ui| {
        let p = pal(ui);
        let (at, label) = ui.allocate_exact_size(vec2(LEAD, HEIGHT), Sense::hover());
        let (name, left) = match lead {
            Lead::Name(name) => (name.to_owned(), 0.0),
            Lead::Axis(axis, ways) => {
                let (letter, color) = AXES[axis];
                // Light letters are hard to read on white.
                let ink = if ui.visuals().dark_mode { color } else { color.lerp_to_gamma(Color32::BLACK, 0.3) };
                let plate = egui::Rect::from_min_size(at.min + vec2(0.0, 4.0), vec2(20.0, 20.0));
                ui.painter().rect_filled(plate, 6, color.gamma_multiply(0.22));
                ui.painter().text(plate.center(), Align2::CENTER_CENTER, letter, bold(12.0), ink);
                (ways.to_owned(), 27.0)
            }
        };
        let (size, color) = if left > 0.0 { (12.0, p.muted) } else { (13.5, p.text) };
        line(ui, at.min + vec2(left, (HEIGHT - size) * 0.5 - 1.0), &name, egui::FontId::proportional(size), color, LEAD - left);
        label.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &name));

        ui.spacing_mut().button_padding = vec2(6.0, 3.0);
        ui.spacing_mut().slider_width = ui.available_width() - NUMBER - ui.spacing().item_spacing.x;
        // The slider puts what it is given on the nearest step and calls that a change, which would
        // alter an item as soon as somebody looks at it. So it gets a copy that is on a step already.
        let before = unit.snap(*value);
        let mut now = before;
        // On an axis the middle is where nothing has been changed, so nothing fills up from the left.
        let from_middle = !matches!(lead, Lead::Name(_));
        let bar = Slider::new(&mut now, range.clone()).step_by(unit.step()).show_value(false);
        let bar = ui.add(bar.trailing_fill(!from_middle)).labelled_by(label.id).rect;
        if from_middle && before != (range.start() + range.end()) * 0.5 {
            ui.painter().vline(bar.center().x, bar.center().y - 6.0..=bar.center().y + 6.0, (2.0, p.muted));
        }
        // Typing must not put on every number on the way: 1 comes before 15.
        let number = DragValue::new(&mut now)
            .range(range)
            .speed(unit.step())
            .custom_formatter(move |n, _| unit.write(n))
            .custom_parser(move |text| unit.read(text))
            .update_while_editing(false);
        let number = ui.add_sized([NUMBER, 24.0], number).labelled_by(label.id);
        number.on_hover_text("Click to type a number, or drag");
        let changed = f64::from((now - before).abs()) > unit.step() * 0.5;
        if changed {
            *value = unit.snap(now);
        }
        changed
    })
    .inner
}

/// One kind of change with its three axes.
struct Group {
    tool: Tool,
    title: &'static str,
    unit: Unit,
    ways: [&'static str; 3],
}

// Measured in Studio: a positive number moves an item to the avatar's right, up and back, tips it
// backwards, and turns and leans it to the avatar's left.
const GROUPS: [Group; 3] = [
    Group { tool: Tool::Move, title: "Move", unit: Unit::STUDS, ways: ["left, right", "down, up", "front, back"] },
    Group { tool: Tool::Turn, title: "Rotate", unit: Unit::DEGREES, ways: ["tip front, back", "turn right, left", "lean right, left"] },
    Group { tool: Tool::Size, title: "Scale", unit: Unit::PERCENT, ways: ["width", "height", "depth"] },
];

impl Group {
    fn rows(&self, ui: &mut egui::Ui, values: &mut [f32; 3], ends: [[f32; 2]; 3]) -> bool {
        let mut moved = false;
        for (axis, [low, high]) in ends.into_iter().enumerate() {
            moved |= slider(ui, Lead::Axis(axis, self.ways[axis]), &mut values[axis], low..=high, self.unit);
        }
        moved
    }
}

/// Everything about one accessory that can be changed, one tool at a time like in Roblox's own
/// editor. Returns the new fit, if it was changed.
pub fn adjuster(ui: &mut egui::Ui, item: &Wearable, fitting: &mut Fitting) -> Option<Fit> {
    let now = Fit::of(item);
    let mut fit = now;
    let frame = egui::Frame::new().inner_margin(Margin { left: 14, right: 8, top: 8, bottom: 12 });
    frame.show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let chosen = GROUPS.iter().position(|group| group.tool == fitting.tool).unwrap_or(0);
        if let Some(i) = segmented(ui, &GROUPS.each_ref().map(|group| group.title), chosen) {
            fitting.tool = GROUPS[i].tool;
        }
        ui.add_space(6.0);
        let group = &GROUPS[chosen];
        let [low, high] = Fit::SCALE;
        // Three rows in every case, so that nothing below them moves when the tool is changed.
        match group.tool {
            Tool::Move => drop(group.rows(ui, &mut fit.position, [[-Fit::MOVE, Fit::MOVE]; 3])),
            Tool::Turn => drop(group.rows(ui, &mut fit.rotation, Fit::turn(item.kind.id).map(|most| [-most, most]))),
            Tool::Size => {
                let before = fit.scale;
                group.rows(ui, &mut fit.scale, [[low, high]; 3]);
                if let Some(axis) = (0..3).find(|axis| fit.scale[*axis] != before[*axis])
                    && fitting.even
                    && before == [before[0]; 3]
                {
                    fit.scale = [fit.scale[axis]; 3];
                }
            }
        }
        ui.add_space(4.0);
        let limits = match (group.tool, Fit::turn(item.kind.id)) {
            (Tool::Move, _) => format!("Roblox allows {} studs each way.", Fit::MOVE),
            (Tool::Turn, [x, y, _]) if x != y => format!("Roblox allows {y}° each way, and {x}° for X."),
            (Tool::Turn, [x, ..]) => format!("Roblox allows {x}° each way."),
            (Tool::Size, _) => format!("Roblox allows {} to {}.", percent(low), percent(high)),
        };
        if group.tool == Tool::Size {
            hint(ui, limits);
            let was = fitting.even;
            toggle(ui, &mut fitting.even, "Keep its shape");
            if fitting.even && !was {
                // It counts from now on, also for what has been stretched already.
                fit.scale = [((fit.scale.iter().sum::<f32>() / 3.0) * 100.0).round() / 100.0; 3];
            }
        } else {
            hint(ui, format!("Left and right are the avatar's own. {limits}"));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if pill(ui, Some(Icon::Check), "Apply", Fill::Primary, 34.0).on_hover_text("Done with this one").clicked() {
                fitting.item = None;
            }
            let moved = now != Fit::default();
            let reset = ui.add_enabled_ui(moved, |ui| pill(ui, Some(Icon::Undo), "Reset", Fill::Glass, 34.0)).inner;
            if reset.on_hover_text("Back to where its maker put it").clicked() {
                fit = Fit::default();
            }
        });
    });
    (fit != now).then_some(fit)
}

fn percent(value: f32) -> String {
    Unit::PERCENT.write(value.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::page_avatar::tests::{frames, item};

    #[test]
    fn numbers_are_written_and_read_the_same_way() {
        for (unit, value, text) in [
            (Unit::STUDS, 0.1, "0.10"),
            (Unit::STUDS, -0.25, "-0.25"),
            (Unit::STUDS, -0.001, "0.00"),
            (Unit::DEGREES, -30.0, "-30°"),
            (Unit::DEGREES, 17.4, "17.4°"),
            (Unit::DEGREES, -0.02, "0°"),
            (Unit::PERCENT, 1.1, "110%"),
            (Unit::PERCENT, 0.8, "80%"),
        ] {
            assert_eq!(unit.write(value), text);
            assert!((unit.read(text).unwrap() - value).abs() < 0.021, "{text}");
        }
        for (unit, text, value) in [
            (Unit::STUDS, " 0,2 ", Some(0.2)),
            (Unit::STUDS, "−.1", Some(-0.1)),
            (Unit::DEGREES, "15", Some(15.0)),
            (Unit::PERCENT, "115 %", Some(1.15)),
            (Unit::PERCENT, "115", Some(1.15)),
            (Unit::STUDS, "", None),
            (Unit::STUDS, "far", None),
            (Unit::STUDS, "inf", None),
        ] {
            assert_eq!(unit.read(text), value, "{text}");
        }
    }

    #[test]
    fn one_step_is_the_last_digit_shown() {
        for (unit, step) in [(Unit::STUDS, 0.01), (Unit::DEGREES, 0.1), (Unit::PERCENT, 0.01)] {
            assert!((unit.step() - step).abs() < 1e-9);
        }
    }

    #[test]
    fn looking_at_it_changes_nothing() {
        let mut cape = item(2, 46);
        let fits = [
            Fit::default(),
            Fit { position: [0.1, -0.25, 0.0], rotation: [15.0, -30.0, 7.55], scale: [1.1, 0.9, 1.0] },
            Fit { scale: [0.87; 3], ..Fit::default() },
        ];
        for fit in fits {
            fit.put_on(&mut cape);
            for tool in [Tool::Move, Tool::Turn, Tool::Size] {
                let mut fitting = Fitting { item: Some(2), tool, even: false };
                frames(vec2(700.0, 900.0), |ui| assert_eq!(adjuster(ui, &cape, &mut fitting), None));
            }
        }
    }

    /// What becomes of a value when the mouse goes down at the first place and up at the last.
    fn dragged(mut value: f32, range: RangeInclusive<f32>, unit: Unit, way: &[f32]) -> f32 {
        let ctx = egui::Context::default();
        let at = |x: f32| egui::pos2(x, 14.0);
        let button = |x: f32, pressed| {
            let (button, modifiers) = (egui::PointerButton::Primary, egui::Modifiers::NONE);
            egui::Event::PointerButton { pos: at(x), button, pressed, modifiers }
        };
        let mut steps = vec![vec![], vec![egui::Event::PointerMoved(at(way[0]))], vec![button(way[0], true)]];
        steps.extend(way.iter().map(|x| vec![egui::Event::PointerMoved(at(*x))]));
        steps.push(vec![button(*way.last().unwrap(), false)]);
        for events in steps {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 100.0));
            let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                slider(&mut ui.new_child(egui::UiBuilder::new().max_rect(screen)), Lead::Axis(0, ""), &mut value, range.clone(), unit);
            });
            out.textures_delta.clear();
        }
        value
    }

    #[test]
    fn the_mouse_sets_whole_steps() {
        // Between the letter and the number the slider goes from about 126 to 334.
        assert_eq!(dragged(0.0, -0.25..=0.25, Unit::STUDS, &[230.0, 300.0, 340.0]), 0.25);
        assert_eq!(dragged(0.0, -0.25..=0.25, Unit::STUDS, &[230.0, 180.0, 100.0]), -0.25);
        assert_eq!(dragged(1.0, 0.8..=1.2, Unit::PERCENT, &[230.0, 340.0]), 1.2);
        let some = dragged(0.0, -30.0..=30.0, Unit::DEGREES, &[230.0, 250.0, 262.0]);
        assert!((some * 10.0).fract().abs() < 1e-4 && (5.0..15.0).contains(&some), "{some}");
        assert_eq!(dragged(7.55, -30.0..=30.0, Unit::DEGREES, &[20.0, 30.0]), 7.55, "the mouse was on the name");
    }

    #[test]
    fn it_fits_beside_the_avatar_in_the_smallest_window() {
        let mut hat = item(2, 8);
        Fit { scale: [1.1, 0.9, 1.0], ..Fit::default() }.put_on(&mut hat);
        frames(vec2(368.0, 900.0), |ui| {
            adjuster(ui, &hat, &mut Fitting::default());
            assert!(ui.min_size().x <= 368.1, "{}", ui.min_size());
        });
    }
}
