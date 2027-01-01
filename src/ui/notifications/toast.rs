// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Pop-ups: cards that slide in at the top of the window and leave by themselves.

use std::collections::HashMap;
use std::time::Duration;

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, Label, Margin, Rect, RichText, Sense, Shadow,
    Stroke, Ui, Vec2,
};

use super::Look;
use crate::app::DxmApp;
use crate::theme::{bold, pal};
use crate::types::{Action, Notice};
use crate::ui::icons::{paint_icon, Icon};
use crate::ui::people::{cut, face, ring};
use crate::ui::shell::BAR_H;
use crate::ui::widgets::{at_end, muted, pill, Fill};

const WIDTH: f32 = 350.0;
const GAP: f32 = 8.0;
const CORNER: u8 = 22;
const IN: f64 = 0.28;
const OUT: f64 = 0.20;
const SLIDE: f32 = 72.0;
/// Often enough for the line that runs out.
const TICK: f64 = 0.1;
/// The window was hidden if a frame took longer than this. That time doesn't count.
const LONGEST_FRAME: f64 = 0.25;

/// Where a pop-up is on its way in, through its time, and out. It starts with the first frame that
/// shows the pop-up and only moves with frames, so one made in the tray waits for the window.
#[derive(Clone, Copy, Default, Debug)]
struct Clock {
    /// Since it began to slide in.
    shown: f64,
    /// The part of that which counted. Under the pointer it stands still.
    spent: f64,
    /// Since it began to leave.
    leaving: Option<f64>,
    under_pointer: bool,
}

impl Clock {
    /// Lets time go by for a pop-up that stays this long.
    fn pass(&mut self, dt: f64, stays: f64) {
        if let Some(t) = &mut self.leaving {
            *t += dt;
            return;
        }
        self.shown += dt;
        if !self.under_pointer {
            self.spent += dt;
        }
        if self.spent >= stays {
            self.leaving = Some(self.spent - stays);
        }
    }

    fn close(&mut self) {
        self.leaving.get_or_insert(0.0);
    }

    fn gone(&self) -> bool {
        self.leaving.is_some_and(|t| t >= OUT)
    }

    /// How far above its place it is, and how much of it can be seen.
    fn pose(&self) -> (f32, f32) {
        if let Some(t) = self.leaving {
            let t = (t / OUT).min(1.0) as f32;
            return (SLIDE * t * t, 1.0 - t * t);
        }
        let t = (self.shown / IN).min(1.0) as f32;
        // Goes past its place by a twentieth of the way, then settles.
        let u = t - 1.0;
        (SLIDE * -(2.2 * u * u * u + 1.2 * u * u), t)
    }

    /// What is left of its time, from 1 to 0.
    fn left(&self, stays: f64) -> f32 {
        (1.0 - self.spent / stays).clamp(0.0, 1.0) as f32
    }

    /// Until something about it changes, if nobody touches it.
    fn next_frame(&self, stays: f64) -> Option<Duration> {
        if self.leaving.is_some() || self.shown < IN {
            Some(Duration::ZERO)
        } else if self.under_pointer {
            None
        } else {
            Some(Duration::from_secs_f64(TICK.min((stays - self.spent).max(0.0))))
        }
    }
}

type Clocks = HashMap<u64, Clock>;

enum Press {
    Close,
    Run(Action),
}

impl DxmApp {
    /// Runs once a frame, over every page.
    pub fn draw_toasts(&mut self, ctx: &egui::Context, acts: &mut Vec<Action>) {
        if self.settings.silent {
            self.toasts.clear();
        }
        let hidden = ctx.input(|i| i.viewport().minimized == Some(true));
        if self.toasts.is_empty() || hidden {
            return;
        }
        let first = acts.len();
        let id = egui::Id::NULL.with("toasts");
        let old: Clocks = ctx.data_mut(|d| d.remove_temp(id)).unwrap_or_default();
        let mut clocks = Clocks::new();
        let dt = ctx.input(|i| f64::from(i.unstable_dt)).min(LONGEST_FRAME);
        let (middle, below_bar) = (ctx.content_rect().center().x, self.header_h() + 14.0);
        // Without an account there is no bar, only the strip with the window buttons.
        let mut y = if self.cookie.is_some() { below_bar } else { self.header_h() - BAR_H + 16.0 };

        for toast in self.toasts.iter().rev() {
            let stays = Look::of(toast.kind).stays;
            let mut clock = old.get(&toast.id).copied().unwrap_or_default();
            if old.contains_key(&toast.id) {
                clock.pass(dt, stays);
            }
            if clock.gone() {
                ctx.request_repaint();
                continue;
            }
            let (above, seen) = clock.pose();
            let place = ctx.animate_value_with_time(id.with(toast.id), y, 0.16);
            let area = egui::Area::new(id.with(("card", toast.id)))
                .order(egui::Order::Foreground)
                .constrain(false)
                .fade_in(false)
                .fixed_pos(pos2(middle - WIDTH * 0.5, place - above))
                .show(ctx, |ui| {
                    ui.set_opacity(seen);
                    self.toast_card(ui, toast, clock.left(stays))
                });
            let card = area.response.rect;
            clock.under_pointer = ctx.input(|i| i.pointer.hover_pos()).is_some_and(|at| card.contains(at));
            // It can still be hit while it leaves, and a double click would do everything twice.
            if let (Some(press), None) = (area.inner, clock.leaving) {
                clock.close();
                if let Press::Run(action) = press {
                    acts.push(action);
                }
            }
            if let Some(wait) = clock.next_frame(stays) {
                ctx.request_repaint_after(wait);
            }
            clocks.insert(toast.id, clock);
            y += card.height() + GAP;
        }

        self.toasts.retain(|t| clocks.contains_key(&t.id));
        ctx.data_mut(|d| d.insert_temp(id, clocks));
        self.demo_stays_offline(acts, first);
    }

    fn toast_card(&self, ui: &mut Ui, toast: &Notice, left: f32) -> Option<Press> {
        const FACE: f32 = 34.0;
        let p = pal(ui);
        let look = Look::of(toast.kind);
        let color = look.color(ui);
        let mut press = None;
        let shadow = Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(110) };
        let card = egui::Frame::new()
            .fill(p.popup)
            .stroke(Stroke::new(1.0, p.card.line))
            .corner_radius(CornerRadius::same(CORNER))
            .shadow(shadow)
            .inner_margin(Margin { left: 13, right: 11, top: 11, bottom: 13 })
            .show(ui, |ui| {
                ui.set_width(WIDTH - 26.0);
                ui.spacing_mut().interact_size.y = 0.0;
                ui.horizontal_top(|ui| {
                    let (spot, _) = ui.allocate_exact_size(Vec2::splat(FACE), Sense::hover());
                    match &toast.picture {
                        Some(url) => {
                            face(ui, spot.center(), FACE, url, &toast.title);
                            ring(ui, spot.center(), FACE, Stroke::new(1.5, color));
                        }
                        None => sign(ui, spot, look.sign, color),
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.horizontal(|ui| {
                            let room = ui.available_width() - 30.0;
                            cut(ui, room, Label::new(RichText::new(&toast.title).font(bold(13.0))));
                            at_end(ui, |ui| {
                                let close = pill(ui, Some(Icon::Close), "", Fill::Plain, 24.0);
                                close.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Close"));
                                if close.clicked() {
                                    press = Some(Press::Close);
                                }
                            });
                        });
                        ui.label(muted(ui, &toast.body, 11.5));
                        let buttons = self.open_buttons(toast);
                        if !buttons.is_empty() {
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                                if let Some(action) = self.notice_buttons(ui, &buttons, color) {
                                    press = Some(Press::Run(action));
                                }
                            });
                        }
                    });
                });
            });
        // Kept away from the corners, which would cut it.
        let rect = card.response.rect.shrink2(vec2(f32::from(CORNER) * 0.8, 1.0));
        let line = Rect::from_min_size(pos2(rect.left(), rect.bottom() - 2.0), vec2(rect.width() * left, 2.0));
        ui.painter().rect_filled(line, 1, color);
        press
    }
}

fn sign(ui: &Ui, spot: Rect, sign: Option<Icon>, color: Color32) {
    ui.painter().circle_filled(spot.center(), 14.0, color.gamma_multiply(0.13));
    match sign {
        Some(icon) => paint_icon(ui, icon, spot.center(), 17.0, color),
        None => _ = ui.painter().text(spot.center(), Align2::CENTER_CENTER, "!", bold(17.0), color),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The clock `t` seconds after the first frame, at 50 frames a second, with the pointer on the
    /// card during `held`.
    fn at(t: f64, stays: f64, held: std::ops::Range<f64>) -> Clock {
        let mut c = Clock::default();
        for i in 0..(t * 50.0).round() as u64 {
            c.under_pointer = held.contains(&(i as f64 / 50.0 + 1e-6));
            c.pass(0.02, stays);
        }
        c
    }

    const NEVER: std::ops::Range<f64> = 0.0..0.0;

    #[test]
    fn a_life_nobody_touches() {
        let t = |t| at(t, 8.5, NEVER);
        assert_eq!(t(0.0).pose(), (SLIDE, 0.0));
        assert!(t(0.26).pose().1 < 1.0);
        let (above, seen) = t(0.28).pose();
        assert!(above.abs() < 0.01 && seen > 0.999);
        assert!(t(8.48).leaving.is_none() && t(8.52).leaving.is_some());
        assert!(!t(8.68).gone() && t(8.72).gone());
        assert!((t(4.25).left(8.5) - 0.5).abs() < 0.01);
    }

    #[test]
    fn its_time_stands_still_under_the_pointer() {
        let t = |t| at(t, 8.5, 3.0..10.0);
        assert!((t(9.0).spent - 3.0).abs() < 0.03 && t(15.4).leaving.is_none() && t(15.56).leaving.is_some());
        assert_eq!(t(9.0).left(8.5), t(4.0).left(8.5));
    }

    #[test]
    fn the_slide_goes_on_under_the_pointer() {
        let c = at(0.3, 5.0, 0.0..99.0);
        let (above, seen) = c.pose();
        assert!(above.abs() < 0.01 && seen > 0.999 && c.spent == 0.0);
        assert_eq!(c.next_frame(5.0), None, "nothing moves, so nothing has to be drawn");
        assert!(at(60.0, 5.0, 0.0..99.0).leaving.is_none());
    }

    #[test]
    fn it_overshoots_a_little_and_leaves_upwards() {
        let most = (0..=28).map(|i| -at(f64::from(i) * 0.01, 5.0, NEVER).pose().0).fold(0.0, f32::max);
        assert!(most > 0.0 && most < 6.0, "{most}");
        let mut c = at(1.0, 5.0, NEVER);
        c.close();
        let (above, seen) = c.pose();
        assert!(above == 0.0 && seen == 1.0);
        c.pass(0.1, 5.0);
        c.close();
        assert_eq!(c.leaving, Some(0.1), "closing twice doesn't start over");
        assert!(c.pose().0 < SLIDE * 0.3, "slow at first");
        c.pass(0.1, 5.0);
        assert!(c.gone() && (c.pose().0 - SLIDE).abs() < 0.01 && c.pose().1 < 0.01);
    }

    #[test]
    fn frames_only_as_needed() {
        let wait = |t| at(t, 5.0, NEVER).next_frame(5.0).map(|d| d.as_secs_f64());
        assert_eq!((wait(0.1), wait(5.1)), (Some(0.0), Some(0.0)));
        assert_eq!(wait(2.0), Some(TICK));
        assert!(wait(4.96).is_some_and(|w| w < 0.05));
    }
}
