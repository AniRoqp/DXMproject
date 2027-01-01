use eframe::egui::{self, vec2, Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};

use crate::app::DxmApp;
use crate::theme::{bold, card_frame, pal, GREEN, RED};
use crate::types::{Action, QuickLoginState};
use crate::ui::glass::{self, skin};
use crate::ui::icons::Icon;
use crate::ui::shell::arrive;
use crate::ui::widgets::*;

const CARD_W: f32 = 430.0;

impl DxmApp {
    pub fn page_login(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let logged_in = self.cookie.is_some();
        let guess = match (&self.quick_login, logged_in || self.saved_accounts.is_empty()) {
            (Some(_), _) => 560.0,
            (None, true) => 330.0,
            (None, false) => 380.0 + self.saved_accounts.len().min(4) as f32 * 54.0,
        };
        ui.add_space(((ui.available_height() - guess) * 0.45).max(8.0));
        let (mut start, mut cancel) = (false, false);
        arrive(ui, 0, |ui| {
            ui.vertical_centered(|ui| {
                ui.set_max_width(CARD_W.min(ui.available_width()));
                card_frame(ui, 28).show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.set_width(ui.available_width());
                        login_header(ui, logged_in);
                        match &self.quick_login {
                            Some(ql) => {
                                let copied = quick_login(ui, ql);
                                if copied {
                                    self.status = "Code copied".to_owned();
                                }
                                ui.add_space(18.0);
                                if pill_sized(ui, Some(Icon::Refresh), "New code", Fill::Primary, 44.0, 230.0).clicked() {
                                    start = true;
                                }
                                ui.add_space(2.0);
                                cancel = pill(ui, None, "Cancel", Fill::Plain, 36.0).clicked();
                            }
                            None => {
                                start = pill_sized(
                                    ui, Some(Icon::Roblox), "Sign in with Quick Login", Fill::Primary, 48.0, 270.0,
                                )
                                .clicked();
                                if logged_in {
                                    ui.add_space(2.0);
                                    cancel = pill(ui, None, "Back", Fill::Plain, 36.0).clicked();
                                }
                            }
                        }
                        if !logged_in && !self.saved_accounts.is_empty() {
                            ui.add_space(18.0);
                            small_text(ui, "Or continue as".into());
                            ui.add_space(4.0);
                            for acc in &self.saved_accounts {
                                if account_row(ui, &acc.headshot, &acc.display, &acc.name) {
                                    acts.push(Action::SwitchAccount(acc.id));
                                }
                            }
                        }
                    });
                });
                ui.add_space(14.0);
                small_text(ui, "Talks to roblox.com directly. Your session stays encrypted on this PC.".into());
            });
        });

        if start {
            acts.push(Action::StartQuickLogin);
        } else if cancel {
            self.cancel_quick_login();
            if logged_in {
                acts.push(Action::Go(self.back.clone()));
            }
        }
    }
}

fn login_header(ui: &mut egui::Ui, adding: bool) {
    let p = pal(ui);
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(92.0), Sense::hover());
    ui.painter().add(glass::tile_shape(ui.ctx(), rect, 46, crate::theme::BLUE, 1.0));
    egui::Image::new(&skin(ui.ctx()).face).corner_radius(38).paint_at(ui, rect.shrink(8.0));
    ui.painter().circle_stroke(rect.center(), 44.0, Stroke::new(2.5, Color32::from_rgb(88, 176, 255)));
    ui.add_space(8.0);
    ui.label(RichText::new("DXMproject").font(bold(27.0)));
    let hint = if adding { "Add another Roblox account" } else { "Sign in with your Roblox account" };
    ui.label(RichText::new(hint).color(p.muted));
    ui.add_space(18.0);
}

/// Returns true when the code was copied.
fn quick_login(ui: &mut egui::Ui, ql: &QuickLoginState) -> bool {
    let p = pal(ui);
    if let Some(err) = &ql.error {
        ui.colored_label(RED, err);
        return false;
    }
    if ql.code.is_empty() {
        ui.add_space(20.0);
        loader(ui, 34.0);
        ui.add_space(6.0);
        ui.label(RichText::new(&ql.status_text).color(p.muted));
        ui.add_space(20.0);
        return false;
    }
    if let Some(bytes) = &ql.qr_bytes {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(196.0), Sense::hover());
        ui.painter().rect_filled(rect, 24, Color32::WHITE);
        egui::Image::from_bytes(ql.qr_uri.clone(), bytes.clone())
            .texture_options(egui::TextureOptions::NEAREST)
            .paint_at(ui, rect.shrink(14.0));
        ui.add_space(12.0);
    }
    let copied = code_tiles(ui, &ql.code);
    ui.add_space(8.0);
    let hint = "In the Roblox app: Settings, then Quick sign in. Or open roblox.com/crosslogin.";
    ui.label(RichText::new(hint).size(12.5).color(p.muted));
    ui.add_space(6.0);
    let linked = ql.status_text.contains("Linked") || ql.status_text.contains("Confirm");
    ui.label(RichText::new(&ql.status_text).font(bold(13.0)).color(if linked { GREEN } else { p.text }));
    copied
}

fn code_tiles(ui: &mut egui::Ui, code: &str) -> bool {
    let p = pal(ui);
    let n = code.chars().count() as f32;
    let (tile, gap) = (vec2(38.0, 48.0), 6.0);
    let (row, resp) = ui.allocate_exact_size(vec2(n * (tile.x + gap) - gap, tile.y), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Copy code"));
    for (i, ch) in code.chars().enumerate() {
        let r = Rect::from_min_size(row.min + vec2(i as f32 * (tile.x + gap), 0.0), tile);
        ui.painter().rect_filled(r, 13, if resp.hovered() { p.widget_hovered } else { p.widget_inactive });
        ui.painter().rect_stroke(r, 13, Stroke::new(1.0, p.border), StrokeKind::Inside);
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, ch, bold(22.0), p.text);
    }
    let clicked = resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Click to copy")
        .clicked();
    if clicked {
        ui.ctx().copy_text(code.to_owned());
    }
    clicked
}

fn account_row(ui: &mut egui::Ui, face: &String, display: &str, name: &str) -> bool {
    let p = pal(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let fill = if resp.hovered() { p.widget_hovered } else { p.surface_bg };
    ui.painter().rect_filled(rect, 15, fill);
    let pic = Rect::from_center_size(rect.left_center() + vec2(28.0, 0.0), Vec2::splat(34.0));
    ui.painter().circle_filled(pic.center(), 17.0, p.widget_inactive);
    paint_remote(ui, Some(face), pic, 17);
    let at = egui::pos2(pic.right() + 12.0, rect.top() + 8.0);
    line(ui, at, display, bold(14.0), p.text, rect.width() - 110.0);
    let handle = format!("@{name}");
    line(ui, at + vec2(0.0, 18.0), &handle, FontId::proportional(12.0), p.muted, rect.width() - 110.0);
    crate::ui::icons::paint_icon(ui, Icon::Forward, rect.right_center() - vec2(22.0, 0.0), 18.0, p.muted);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}
