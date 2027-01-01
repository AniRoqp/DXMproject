// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Skin colours and the shape of the body.

use eframe::egui::{self, pos2, vec2, Rect, RichText, Sense, Stroke, Ui, Vec2};

use super::adjust::{slider, Lead::Name, Unit};
use super::{back_to_normal, COLOR_STEP, SHAPE_STEP};
use crate::app::DxmApp;
use crate::theme::{bold, pal, BLUE};
use crate::types::{Build, Rig};
use crate::ui::widgets::*;
use crate::wardrobe::{hex, parse_hex};

/// In the order of `BodyColors`.
const PARTS: [&str; 6] = ["Head", "Torso", "Right arm", "Left arm", "Right leg", "Left leg"];

impl DxmApp {
    pub(super) fn dressing_body(&mut self, ui: &mut Ui) {
        let Some(look) = &self.wardrobe.look else {
            self.dressing_wait(ui);
            return;
        };
        let (colors, before, rig) = (look.colors.0, look.build, look.rig);
        self.dressing_skin(ui, colors);

        section(ui, "Body shape");
        if rig == Rig::R6 {
            hint(ui, "An R6 body keeps its shape. This shows once you switch to R15.");
            ui.add_space(4.0);
        }
        let mut shape = before;
        let mut moved = slider(ui, Name("Height"), &mut shape.height, 0.90..=1.05, Unit::PERCENT);
        if slider(ui, Name("Width"), &mut shape.width, 0.70..=1.00, Unit::PERCENT) {
            shape.depth = depth_for(shape.width);
            moved = true;
        }
        moved |= slider(ui, Name("Head"), &mut shape.head, 0.95..=1.00, Unit::PERCENT);
        moved |= slider(ui, Name("Build"), &mut shape.body_type, 0.0..=1.0, Unit::PERCENT);
        moved |= slider(ui, Name("Proportion"), &mut shape.proportion, 0.0..=1.0, Unit::PERCENT);
        ui.add_space(4.0);
        if back_to_normal(ui, before != Build::NORMAL) {
            shape = Build::NORMAL;
            moved = true;
        }
        if moved {
            self.dress(SHAPE_STEP, |look| look.build = shape);
        }
    }

    fn dressing_skin(&mut self, ui: &mut Ui, colors: [[u8; 3]; 6]) {
        let p = pal(ui);
        ui.label(RichText::new("Skin colour").font(bold(16.0)));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
            if chip(ui, "Whole body", self.avatar_part.is_none()).clicked() {
                self.avatar_part = None;
            }
            for (i, (name, [r, g, b])) in PARTS.into_iter().zip(colors).enumerate() {
                let part = chip(ui, name, self.avatar_part == Some(i));
                let bar = Rect::from_center_size(pos2(part.rect.center().x, part.rect.bottom() - 5.0), vec2(18.0, 3.0));
                ui.painter().rect_filled(bar, 1, egui::Color32::from_rgb(r, g, b));
                if part.clicked() {
                    self.avatar_part = Some(i);
                }
            }
        });
        ui.add_space(8.0);

        let now = colors[self.avatar_part.unwrap_or(0).min(PARTS.len() - 1)];
        let mut picked = None;
        ui.horizontal(|ui| {
            let mut mixed = now;
            ui.scope(|ui| {
                ui.spacing_mut().interact_size = vec2(54.0, 34.0);
                if ui.color_edit_button_srgb(&mut mixed).on_hover_text("Mix a colour").changed() {
                    picked = Some(mixed);
                }
            });
            let field = text_box(ui, &mut self.avatar_hex, "#RRGGBB", 120.0);
            if field.has_focus() {
                picked = picked.or_else(|| parse_hex(&self.avatar_hex).filter(|_| field.changed()));
            } else if self.avatar_hex != hex(now) {
                // Another part or colour was chosen. It can only be seen in the next frame.
                self.avatar_hex = hex(now);
                ui.ctx().request_repaint();
            }
            hint(ui, "Any colour works, not only the ones below.");
        });
        ui.add_space(8.0);

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(7.0);
            for c in &self.avatar_palette {
                let (cell, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, c.color == now, &c.name));
                let radius = if resp.hovered() || resp.has_focus() { 15.0 } else { 13.5 };
                let [r, g, b] = c.color;
                let ring = if c.color == now { Stroke::new(2.5, BLUE) } else { Stroke::new(1.0, p.card.line) };
                // The line lies half outside the circle it is given.
                ui.painter().circle(cell.center(), radius - ring.width * 0.5, egui::Color32::from_rgb(r, g, b), ring);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(&c.name).clicked() {
                    picked = Some(c.color);
                }
            }
        });

        if let Some(color) = picked.filter(|c| *c != now || self.avatar_part.is_none()) {
            let part = self.avatar_part;
            self.dress(COLOR_STEP, |look| match part.and_then(|i| look.colors.0.get_mut(i)) {
                Some(one) => *one = color,
                None => look.colors.0 = [color; 6],
            });
        }
    }
}

/// Roblox ties the depth of a body to its width, at half the rate.
fn depth_for(width: f32) -> f32 {
    (1.0 + width) * 0.5
}

#[cfg(test)]
mod tests {
    use super::depth_for;

    #[test]
    fn the_depth_loses_half_of_what_the_width_loses() {
        for (width, depth) in [(1.0, 1.0), (0.8, 0.9), (0.7, 0.85)] {
            assert!((depth_for(width) - depth).abs() < 1e-6, "{width}");
        }
    }
}
