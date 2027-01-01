// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Part of the menu under the user's picture: live numbers, and the two limits.

use std::ops::RangeInclusive;
use std::time::Duration;

use eframe::egui::{self, vec2, Align, CornerRadius, Layout, Rect, RichText, Sense, Slider, SliderClamping, Ui};

use super::{compute_cpu_percentages, current_process_ram_mb, read_raw_cpu_times, read_system_memory, CpuRawTimes};
use crate::theme::{accent_color, bold, pal};
use crate::types::{Action, Limits};
use crate::ui::widgets::{at_end, muted, pill, segmented, Fill};

/// Changes the limits itself, and leaves the rest to the app.
pub fn panel(ui: &mut Ui, limits: &mut Limits, acts: &mut Vec<Action>) {
    let muted = pal(ui).muted;
    let small = |text: String| RichText::new(text).size(12.0).color(muted);
    ui.set_width(330.0);
    ui.spacing_mut().item_spacing.y = 8.0;

    let now = measure(ui.ctx());
    // This program rarely needs more than a quarter of the CPU. A bar for all of it would look empty.
    meter(ui, "DXMproject CPU", format!("{:.1}%", now.own_cpu), now.own_cpu / 25.0);
    let most = limits.ram_mb.unwrap_or(1024).max(1);
    meter(ui, "DXMproject RAM", format!("{:.0} MB", now.own_ram_mb), now.own_ram_mb / most as f32);
    let (pct, used, total) = now.ram;
    ui.label(small(format!("Whole PC: {:.0}% CPU, {used:.1} of {total:.1} GB RAM ({pct:.0}%)", now.pc_cpu)));
    ui.separator();

    let before = limits.clone();
    RAM.choose(ui, &mut limits.ram_mb);
    let trim = across(ui, 30.0, |ui| {
        let trim = pill(ui, None, "Trim now", Fill::Glass, 30.0)
            .on_hover_text("Lets go of cached pictures and previews and gives their RAM back to Windows");
        RAM.slide(ui, &mut limits.ram_mb);
        trim.clicked()
    });

    let mut cpu = limits.cpu_percent.map(u32::from);
    CPU.choose(ui, &mut cpu);
    across(ui, 20.0, |ui| CPU.slide(ui, &mut cpu));
    limits.cpu_percent = cpu.and_then(|pct| u8::try_from(pct).ok()).filter(|pct| *pct < 100);
    ui.label(small("Both limits are for DXMproject alone. Roblox and Studio keep everything they need.".into()));

    if *limits != before {
        acts.push(Action::ApplyLimits);
    }
    if trim {
        acts.push(Action::FreeMemory);
    }
}

// ---- The live numbers ----

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Numbers {
    pc_cpu: f32,
    own_cpu: f32,
    own_ram_mb: f32,
    /// Percent in use, GB in use, GB there is.
    ram: (f32, f32, f32),
}

/// Kept with the egui context, and only touched while the panel is open.
#[derive(Clone, Default)]
struct Gauge {
    shown: Numbers,
    /// When the numbers were last renewed, and the last look at the CPU with its time. In seconds.
    renewed: Option<f64>,
    cpu: Option<(f64, CpuRawTimes)>,
}

impl Gauge {
    /// Renews the numbers once a second. Returns the seconds until that is due again.
    fn renew(&mut self, now: f64, look: impl FnOnce() -> Option<CpuRawTimes>) -> f64 {
        let age = self.renewed.map_or(f64::MAX, |at| now - at);
        // A frame that comes a little early counts as on time, or there would be another right after.
        if age < 0.95 {
            return 1.0 - age;
        }
        self.renewed = Some(now);
        if let Some(cpu) = look() {
            // After a break the average would be about the time the panel was closed.
            if let Some((_, before)) = self.cpu.filter(|(at, _)| now - at <= 5.0) {
                (self.shown.pc_cpu, self.shown.own_cpu) = compute_cpu_percentages(before, cpu);
            }
            self.cpu = Some((now, cpu));
        }
        self.shown.own_ram_mb = current_process_ram_mb().unwrap_or(self.shown.own_ram_mb);
        self.shown.ram = read_system_memory().unwrap_or(self.shown.ram);
        1.0
    }
}

fn measure(ctx: &egui::Context) -> Numbers {
    let now = ctx.input(|i| i.time);
    let (numbers, due) = ctx.data_mut(|d| {
        let gauge = d.get_temp_mut_or_default::<Gauge>(egui::Id::NULL.with("perf_gauge"));
        let due = gauge.renew(now, read_raw_cpu_times);
        (gauge.shown, due)
    });
    ctx.request_repaint_after(Duration::from_secs_f64(due));
    numbers
}

/// A name, its number, and below them a bar that is `full` from 0 to 1.
fn meter(ui: &mut Ui, name: &str, value: String, full: f32) {
    let (track, fill) = (pal(ui).inside.button, accent_color(ui));
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 5.0;
        let name = muted(ui, name, 13.0);
        ends(ui, name, RichText::new(value).font(bold(13.0)));
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), BAR), Sense::hover());
        let filled = Rect::from_min_size(bar.min, vec2(filled_width(bar.width(), full), BAR));
        ui.painter().rect_filled(bar, CornerRadius::same(3), track);
        ui.painter().rect_filled(filled, CornerRadius::same(3), fill);
    });
}

const BAR: f32 = 5.0;

/// Never shorter than the bar is high, so its round ends stay round.
fn filled_width(whole: f32, full: f32) -> f32 {
    (whole * full).min(whole).max(BAR)
}

// ---- The limits ----

/// One of the two limits. `None` is no limit.
struct Limit {
    name: &'static str,
    none: &'static str,
    unit: &'static str,
    usual: &'static [(&'static str, Option<u32>)],
    range: RangeInclusive<u32>,
    step: f64,
    /// Where the slider stands without a limit.
    rest: u32,
}

const RAM: Limit = Limit {
    name: "RAM limit",
    none: "Automatic",
    unit: " MB",
    usual: &[("Auto", None), ("192M", Some(192)), ("256M", Some(256)), ("512M", Some(512)), ("1G", Some(1024))],
    range: 128..=2048,
    step: 32.0,
    rest: 512,
};

const CPU: Limit = Limit {
    name: "CPU limit",
    none: "Unlimited",
    unit: "%",
    usual: &[("Unlimited", None), ("25%", Some(25)), ("50%", Some(50)), ("75%", Some(75))],
    range: 15..=100,
    step: 5.0,
    rest: 100,
};

impl Limit {
    fn text(&self, limit: Option<u32>) -> String {
        limit.map_or(self.none.to_owned(), |v| format!("{v}{}", self.unit))
    }

    /// The usual limit that is set, if it is one of them.
    fn chosen(&self, limit: Option<u32>) -> Option<usize> {
        self.usual.iter().position(|u| u.1 == limit)
    }

    fn choose(&self, ui: &mut Ui, limit: &mut Option<u32>) {
        let value = RichText::new(self.text(*limit)).color(pal(ui).muted);
        ends(ui, RichText::new(self.name).font(bold(13.5)), value);
        // No segment has this number, so none is lit for a limit in between.
        let lit = self.chosen(*limit).unwrap_or(usize::MAX);
        let labels: Vec<&str> = self.usual.iter().map(|u| u.0).collect();
        if let Some(i) = segmented(ui, &labels, lit) {
            *limit = self.usual[i].1;
        }
    }

    fn slide(&self, ui: &mut Ui, limit: &mut Option<u32>) {
        let mut at = limit.unwrap_or(self.rest);
        ui.spacing_mut().slider_width = ui.available_width();
        // The value is shown above. A limit the slider cannot reach stays until it is moved.
        let slider = Slider::new(&mut at, self.range.clone())
            .step_by(self.step)
            .clamping(SliderClamping::Edits)
            .show_value(false);
        if ui.add(slider).changed() {
            *limit = Some(at);
        }
    }
}

/// A row that is filled from its right end.
fn across<R>(ui: &mut Ui, height: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), height), Layout::right_to_left(Align::Center), add).inner
}

fn ends(ui: &mut Ui, left: RichText, right: RichText) {
    ui.horizontal(|ui| {
        ui.label(left);
        at_end(ui, |ui| ui.label(right));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn busy(share: u64, secs: u64) -> Option<CpuRawTimes> {
        Some(CpuRawTimes { idle: secs * (100 - share), kernel: secs * 100, user: 0, own_kernel: secs * share, own_user: 0 })
    }

    #[test]
    fn the_counters_are_looked_at_once_a_second() {
        let mut g = Gauge::default();
        let mut looks = 0;
        for at in [10.0, 10.0, 10.5, 11.0, 11.9, 12.0] {
            g.renew(at, || {
                looks += 1;
                busy(20, at as u64)
            });
        }
        assert_eq!(looks, 3);
        assert_eq!((g.shown.pc_cpu, g.shown.own_cpu), (20.0, 20.0));
        assert_eq!(g.renew(12.25, || unreachable!()), 0.75);
    }

    #[test]
    fn the_first_second_shows_memory_but_no_cpu() {
        let mut g = Gauge::default();
        g.renew(3.0, || busy(20, 3));
        assert_eq!(g.shown.pc_cpu, 0.0);
        assert!(g.shown.own_ram_mb > 0.0 && g.shown.ram.2 > 0.0);
    }

    #[test]
    fn time_with_the_panel_closed_is_not_averaged() {
        let mut g = Gauge::default();
        g.renew(1.0, || busy(20, 1));
        g.renew(2.0, || busy(20, 2));
        g.renew(60.0, || busy(90, 60));
        assert_eq!(g.shown.pc_cpu, 20.0);
        g.renew(61.0, || busy(90, 61));
        assert_eq!(g.shown.pc_cpu, 90.0);
    }

    #[test]
    fn a_failed_look_keeps_the_numbers() {
        let mut g = Gauge::default();
        g.renew(1.0, || busy(20, 1));
        g.renew(2.0, || busy(20, 2));
        g.renew(3.0, || None);
        assert_eq!(g.shown.pc_cpu, 20.0);
        g.renew(4.0, || busy(20, 4));
        assert_eq!(g.shown.pc_cpu, 20.0);
    }

    #[test]
    fn bars_stay_inside_their_track() {
        assert_eq!([0.0, 0.5, 1.0, 7.0].map(|full| filled_width(100.0, full)), [5.0, 50.0, 100.0, 100.0]);
    }

    #[test]
    fn limits_are_named_and_only_usual_ones_light_up() {
        assert_eq!((RAM.text(None), RAM.text(Some(256))), ("Automatic".into(), "256 MB".into()));
        assert_eq!((CPU.text(None), CPU.text(Some(50))), ("Unlimited".into(), "50%".into()));
        assert_eq!([None, Some(192), Some(1024), Some(320)].map(|v| RAM.chosen(v)), [Some(0), Some(1), Some(4), None]);
        assert_eq!([None, Some(75), Some(30)].map(|v| CPU.chosen(v)), [Some(0), Some(3), None]);
    }
}
