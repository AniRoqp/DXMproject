// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The small window that shows an update. Always dark, and never more than one thing at a time.

use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{
    self, text::LayoutJob, vec2, Align, Button, Color32, CornerRadius, CursorIcon, FontId, Label,
    Layout, Margin, PointerButton, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2,
    ViewportBuilder, ViewportCommand,
};

use super::job::{Job, Stage};
use super::launch::Order;
use crate::auth::load_settings;
use crate::graphics::{open_window, with_logo};
use crate::theme::{apply_theme, bold, install_fonts, read_system_fonts, theme_accent};
use crate::ui::frame::round_corners;

const SIZE: Vec2 = vec2(404.0, 290.0);
const BACK: Color32 = Color32::from_rgb(0x1B, 0x1E, 0x24);
const LINE: Color32 = Color32::from_rgb(0x34, 0x39, 0x44);
const TRACK: Color32 = Color32::from_rgb(0x2C, 0x31, 0x3B);
const TEXT: Color32 = Color32::from_rgb(0xF2, 0xF4, 0xF8);
const QUIET: Color32 = Color32::from_rgb(0xA4, 0xAB, 0xB8);
const ERROR: Color32 = Color32::from_rgb(0xF8, 0x71, 0x71);

pub fn run_updater_window(order: Order) -> eframe::Result<()> {
    let job = Job::new(order);
    let style = load_settings().style;
    let viewport = ViewportBuilder::default()
        .with_title("Updating DXMproject")
        .with_inner_size(SIZE)
        .with_resizable(false)
        .with_maximize_button(false)
        .with_decorations(false);
    let options = eframe::NativeOptions { viewport: with_logo(viewport), centered: true, ..Default::default() };
    let result = open_window(options, &[], |cc| {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        install_fonts(&cc.egui_ctx, read_system_fonts());
        apply_theme(&cc.egui_ctx, &style);
        round_corners(cc);
        Window { job: job.clone(), accent: theme_accent(&style), title: bold(18.0), filled: 0.0 }
    });
    job.close(Duration::from_secs(2));
    result
}

struct Window {
    job: Arc<Job>,
    accent: Color32,
    title: FontId,
    /// How much of the bar is drawn. It follows the real progress a little behind.
    filled: f32,
}

impl eframe::App for Window {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        match &*self.job.stage() {
            Stage::Started => ctx.send_viewport_cmd(ViewportCommand::Close),
            Stage::Failed(_) => {}
            _ => ctx.request_repaint_after(Duration::from_millis(16)),
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.job.begin();
        self.draw(ui);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        BACK.to_normalized_gamma_f32()
    }
}

impl Window {
    fn draw(&mut self, ui: &mut Ui) {
        let all = ui.max_rect();
        ui.painter().rect(all, 0, BACK, Stroke::new(1.0, LINE), StrokeKind::Inside);
        // First, so that the buttons lie above it.
        if ui.interact(all, egui::Id::NULL.with("window-drag"), Sense::drag()).drag_started_by(PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        ui.style_mut().interaction.selectable_labels = false;
        ui.spacing_mut().item_spacing = Vec2::ZERO;

        egui::Frame::new().inner_margin(Margin::symmetric(22, 16)).show(ui, |ui| {
            ui.with_layout(Layout::top_down(Align::Max), |ui| {
                let cross = Button::new(RichText::new("\u{d7}").size(15.0).color(QUIET)).frame(false).min_size(vec2(20.0, 20.0));
                if ui.add(cross).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                }
            });
            ui.add_space(8.0);
            ui.vertical_centered(|ui| {
                self.logo(ui);
                ui.add_space(18.0);
                ui.label(RichText::new("Updating DXMproject").font(self.title.clone()).color(TEXT));
                ui.add_space(4.0);
                let Order { from, to, .. } = &self.job.order;
                ui.label(RichText::new(format!("v{from}  ->  v{to}")).size(12.5).color(QUIET));
                let stage = self.job.stage().clone();
                match &stage {
                    Stage::Failed(why) => self.failure(ui, why),
                    stage => self.progress(ui, stage),
                }
            });
        });
    }

    fn logo(&self, ui: &mut Ui) {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
        let breath = (ui.input(|i| i.time) * std::f64::consts::TAU / 2.6).sin() as f32;
        ui.painter().circle_filled(rect.center(), 28.0, self.accent.gamma_multiply(0.105 + 0.035 * breath));
        egui::Image::new(egui::include_image!("../../assets/logo.png")).corner_radius(10).paint_at(ui, rect);
    }

    fn progress(&mut self, ui: &mut Ui, stage: &Stage) {
        let (done, total) = self.job.progress.now();
        let (goal, text) = state_of(stage, done, total);
        self.filled += (goal - self.filled) * 9.0 * ui.input(|i| i.stable_dt).min(0.05);

        ui.add_space(34.0);
        let (track, _) = ui.allocate_exact_size(vec2(296.0, 7.0), Sense::hover());
        let fill = Rect::from_min_size(track.min, vec2((track.width() * self.filled).max(8.0), track.height()));
        ui.painter().rect_filled(track, CornerRadius::same(4), TRACK);
        ui.painter().rect_filled(fill, CornerRadius::same(4), self.accent);
        ui.add_space(12.0);
        ui.label(RichText::new(text).size(12.0).color(QUIET));
    }

    fn failure(&mut self, ui: &mut Ui, why: &str) {
        ui.add_space(14.0);
        let mut text = LayoutJob::simple(why.to_owned(), FontId::proportional(11.5), ERROR, ui.available_width());
        text.halign = Align::Center;
        // A very long folder name must not push the buttons out of the window.
        text.wrap.max_rows = 4;
        ui.add(Label::new(text));
        ui.add_space(14.0);

        const BUTTON: Vec2 = vec2(136.0, 30.0);
        const GAP: f32 = 8.0;
        ui.allocate_ui_with_layout(vec2(BUTTON.x * 2.0 + GAP, BUTTON.y), Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            if button(ui, "Try again", self.accent, BUTTON) {
                self.job.try_again();
                self.filled = 0.0;
                ui.ctx().request_repaint();
            }
            if button(ui, "Open the old one", TRACK, BUTTON) && self.job.open_old() {
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
        });
    }
}

fn button(ui: &mut Ui, text: &str, fill: Color32, size: Vec2) -> bool {
    let states = &mut ui.visuals_mut().widgets;
    for (state, light) in [(&mut states.inactive, 0.0), (&mut states.hovered, 0.1), (&mut states.active, 0.2)] {
        state.weak_bg_fill = fill.lerp_to_gamma(Color32::WHITE, light);
        state.bg_stroke = Stroke::new(1.0, Color32::from_white_alpha(26));
        state.expansion = 0.0;
    }
    let label = RichText::new(text).size(12.5).color(Color32::WHITE);
    let pill = Button::new(label).corner_radius(CornerRadius::same(15)).min_size(size);
    ui.add(pill).on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// How far the bar should be, and the line below it.
fn state_of(stage: &Stage, done: u64, total: u64) -> (f32, String) {
    match stage {
        Stage::Downloading if total == 0 => (0.22, "Downloading\u{2026}".into()),
        Stage::Downloading => {
            let part = (done as f64 / total as f64).min(1.0);
            let mb = |bytes: u64| bytes as f64 / 1_048_576.0;
            let text = format!("Downloading  {:.1} / {:.1} MB ({:.0}%)", mb(done), mb(total), part * 100.0);
            (part.clamp(0.03, 0.9) as f32, text)
        }
        Stage::Installing => (0.95, "Putting it in place\u{2026}".into()),
        _ => (1.0, "Opening DXMproject\u{2026}".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_and_its_line_follow_the_work() {
        let down = |done, total| state_of(&Stage::Downloading, done, total);
        let (part, text) = down(3_565_158, 10_276_045);
        assert!((part - 0.347).abs() < 0.001 && text.ends_with("3.4 / 9.8 MB (35%)"), "{part} {text}");
        assert_eq!(down(0, 10_276_045).0, 0.03);
        let (part, text) = down(20_000_000, 10_276_045);
        assert!(part == 0.9 && text.ends_with("(100%)"), "{part} {text}");
        let (part, text) = down(5_000_000, 0);
        assert!(part == 0.22 && !text.contains(|c: char| c.is_ascii_digit()), "{part} {text}");
        assert_eq!(state_of(&Stage::Installing, 0, 0).0, 0.95);
        assert_eq!(state_of(&Stage::Starting, 0, 0).0, 1.0);
    }

    #[test]
    fn everything_fits_even_with_a_long_message() {
        let source = crate::updater::Source::default();
        let job = Job::new(Order { program: "p.exe".into(), from: "1.0.0".into(), to: "1.1.0".into(), source });
        let mut window = Window { job, accent: Color32::WHITE, title: FontId::proportional(18.0), filled: 0.0 };
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let screen = Rect::from_min_size(egui::Pos2::ZERO, SIZE);
        let why = "A folder with a name that goes on and on. ".repeat(20);
        for stage in [Stage::Downloading, Stage::Failed(why)] {
            *window.job.stage() = stage.clone();
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                window.draw(ui);
                assert!(ui.min_rect().height() <= SIZE.y, "{stage:?} needs {}", ui.min_rect().height());
            });
            assert!(out.shapes.len() > 6);
            out.textures_delta.clear();
        }
    }
}
