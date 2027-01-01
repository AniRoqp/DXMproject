// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Roblox Studio: what can be edited, and the place files that were open on this PC.

use std::time::SystemTime;

use eframe::egui::{self, pos2, vec2, Color32, FontId, Rect, RichText, Sense, Ui, Vec2};

use crate::app::DxmApp;
use crate::studio::{ago, Creation, Target, CREATOR_HUB, INSTALLER};
use crate::theme::{bold, card_frame, pal, GREEN, ORANGE};
use crate::types::{Action, Game};
use crate::ui::glass;
use crate::ui::icons::{paint_icon, Icon};
use crate::ui::shell::arrive;
use crate::ui::widgets::*;

const GAP: f32 = 16.0;
const CAPTION_H: f32 = 54.0;

impl DxmApp {
    pub fn page_studio(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        if self.workshop.local.is_none() && !self.workshop.loading {
            acts.push(Action::LoadStudio);
        }
        let width = ui.available_width().min(960.0);
        let side = (ui.available_width() - width) * 0.5;
        ui.horizontal_top(|ui| {
            ui.add_space(side);
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    page_title(ui, "Studio");
                    at_end(ui, |ui| {
                        if self.workshop.loading {
                            loader(ui, 24.0);
                        } else if icon_button(ui, Icon::Refresh, 38.0, "Look again").clicked() {
                            acts.push(Action::LoadStudio);
                        }
                    });
                });
                ui.add_space(12.0);
                arrive(ui, 0, |ui| self.studio_card(ui, acts));
                ui.add_space(20.0);
                arrive(ui, 1, |ui| self.creations(ui, acts));
                ui.add_space(8.0);
                arrive(ui, 2, |ui| self.place_files(ui, acts));
                ui.add_space(24.0);
            });
        });
    }

    fn studio_card(&self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let p = pal(ui);
        let Some(local) = &self.workshop.local else {
            card_frame(ui, 22).wide(ui, |ui| {
                ui.vertical_centered(|ui| loader(ui, 30.0));
            });
            return;
        };
        card_frame(ui, 22).wide(ui, |ui| {
            let (about, color) = match (&local.exe, &self.workshop.newest) {
                (None, _) => ("Not on this PC yet".to_owned(), ORANGE),
                (_, Some(Ok(n))) if n.here => (format!("Version {}, the current release", short_version(&n.version)), p.muted),
                (_, Some(Ok(n))) => {
                    (format!("Version {} is out. Studio installs it when it opens.", short_version(&n.version)), ORANGE)
                }
                (_, Some(Err(_))) => ("Roblox did not say whether there is a newer version".to_owned(), p.muted),
                (_, None) => ("Checking the version...".to_owned(), p.muted),
            };
            ui.horizontal(|ui| {
                let (tile, _) = ui.allocate_exact_size(Vec2::splat(58.0), Sense::hover());
                let blue = Color32::from_rgb(31, 139, 255);
                ui.painter().add(glass::tile_shape(ui.ctx(), tile, 17, blue, 1.0));
                paint_icon(ui, Icon::Cube, tile.center(), 34.0, Color32::from_rgb(140, 200, 255));
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Roblox Studio").font(bold(21.0)));
                        if self.workshop.running > 0 {
                            let (dot, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
                            ui.painter().circle_filled(dot.center() + vec2(0.0, 2.0), 4.0, GREEN);
                            ui.label(RichText::new("Open").font(bold(13.0)).color(GREEN));
                        }
                    });
                    ui.label(RichText::new(about).color(color));
                });
            });
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                if local.exe.is_some() {
                    if pill(ui, Some(Icon::Play), "Open Studio", Fill::Primary, 42.0).clicked() {
                        acts.push(Action::OpenInStudio(Target::Start));
                    }
                    if pill(ui, None, "Open a file", Fill::Glass, 42.0).on_hover_text("Or drop a .rbxl file on this page").clicked() {
                        acts.push(Action::ChoosePlaceFile);
                    }
                } else if pill(ui, Some(Icon::Download), "Download from Roblox", Fill::Primary, 42.0).clicked() {
                    acts.push(Action::OpenUrl(INSTALLER.into()));
                }
                if pill(ui, Some(Icon::Out), "Creator Hub", Fill::Glass, 42.0).clicked() {
                    acts.push(Action::OpenUrl(CREATOR_HUB.into()));
                }
            });
            if let Some((other, me)) = local.last_account.as_ref().zip(self.me.as_ref()) {
                ui.add_space(6.0);
                hint(
                    ui,
                    format!(
                        "Studio signs in by itself and was last used as @{other}. If it can't open something of @{}, switch \
                         accounts inside Studio.",
                        me.player.names.user
                    ),
                );
            }
        });
    }

    fn creations(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let all = match &self.workshop.creations {
            Some(Ok(all)) => all,
            Some(Err(e)) => {
                notice(ui, Icon::Cube, "Your experiences could not be read", e);
                return;
            }
            None => {
                skeleton_grid(ui, 1);
                return;
            }
        };
        let (groups, failed, any) = (all.groups.clone(), all.failed, !all.list.is_empty());
        headed(ui, "Your experiences", 18.0, |ui| {
            if any {
                text_box(ui, &mut self.workshop.find, "Find one", 190.0);
            }
        });
        if !groups.is_empty() {
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                let own = [(None, "All"), (Some(0), "Mine")];
                for (id, name) in own.into_iter().chain(groups.iter().map(|g| (Some(g.0), g.1.as_str()))) {
                    if chip(ui, name, self.workshop.group == id).clicked() {
                        self.workshop.group = id;
                    }
                }
            });
        }
        ui.add_space(12.0);
        let shown = self.workshop.shown();
        if shown.is_empty() {
            let (title, text) = match any {
                true => ("Nothing by that name", ""),
                false => ("Nothing to edit yet", "Places you publish from Studio show up here."),
            };
            notice(ui, Icon::Cube, title, text);
        }
        let cols = (((ui.available_width() + GAP) / (236.0 + GAP)).round() as usize).max(1);
        let w = ((ui.available_width() - GAP * (cols as f32 - 1.0)) / cols as f32).floor();
        let size = vec2(w, (w * 9.0 / 16.0).floor() + CAPTION_H);
        let now = SystemTime::now();
        for row in shown.chunks(cols) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for c in row {
                    let group = groups.iter().find(|g| g.0 == c.group).map(|g| g.1.as_str());
                    self.creation(ui, c, group, size, now, acts);
                }
            });
            ui.add_space(8.0);
        }
        if failed > 0 {
            ui.label(muted(ui, "Roblox did not answer for every group, so some may be missing.", 12.5));
        }
    }

    fn creation(&self, ui: &mut Ui, c: &Creation, group: Option<&str>, size: Vec2, now: SystemTime, acts: &mut Vec<Action>) {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        if !ui.is_rect_visible(rect) {
            return;
        }
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Edit {} in Studio", c.name)));
        let p = pal(ui);
        let hot = resp.hovered() || resp.has_focus();
        let lift = ui.ctx().animate_bool_with_time(resp.id.with("lift"), hot, 0.12);
        let pic = Rect::from_min_size(rect.min - vec2(0.0, lift * 3.0), vec2(size.x, size.y - CAPTION_H));
        ui.painter().rect_filled(pic, 18, p.inside.waiting);
        paint_remote(ui, self.covers.wide.get(&c.universe), pic, 18);
        if lift > 0.0 {
            ui.painter().rect_filled(pic, 18, Color32::from_black_alpha((120.0 * lift) as u8));
            let label = ui.painter().layout_no_wrap("Edit in Studio".to_owned(), bold(13.5), Color32::WHITE.gamma_multiply(lift));
            let button = Rect::from_center_size(pic.center(), vec2(label.size().x + 52.0, 38.0));
            ui.painter().add(glass::primary_shape(ui.ctx(), button, 19, false));
            paint_icon(ui, Icon::Cube, pos2(button.left() + 21.0, button.center().y), 19.0, Color32::WHITE.gamma_multiply(lift));
            ui.painter().galley(pos2(button.left() + 36.0, button.center().y - label.size().y * 0.5), label, Color32::WHITE);
        }
        let y = pic.bottom() + 9.0 + lift * 3.0;
        line(ui, pos2(rect.left() + 2.0, y), &c.name, bold(14.0), p.text, size.x - 4.0);
        let when = match (self.workshop.opened(c.universe), c.updated) {
            (Some(t), _) => format!("Opened {}", ago(t, now)),
            (None, Some(t)) => format!("Updated {}", ago(t, now)),
            (None, None) => String::new(),
        };
        let owner = if c.by.is_empty() { group.unwrap_or_default() } else { &c.by };
        let state = if c.public { "" } else { "Private" };
        let about = [state, &when, owner].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  ·  ");
        line(ui, pos2(rect.left() + 2.0, y + 20.0), &about, FontId::proportional(12.5), p.muted, size.x - 4.0);

        let target = Target::Place { place: c.place, universe: c.universe };
        resp.context_menu(|ui| {
            if ui.button("Edit in Studio").clicked() {
                acts.push(Action::OpenInStudio(target.clone()));
                ui.close();
            }
            if ui.button("Open its page").clicked() {
                let (universe, place, name) = (c.universe, c.place, c.name.clone());
                acts.push(Action::Open(Game { universe, place, name, ..Default::default() }));
                ui.close();
            }
            if ui.button("Manage on Creator Hub").clicked() {
                acts.push(Action::OpenUrl(format!("{CREATOR_HUB}/experiences/{}/overview", c.universe)));
                ui.close();
            }
            if ui.button("Copy Place ID").clicked() {
                ui.ctx().copy_text(c.place.to_string());
                ui.close();
            }
        });
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            acts.push(Action::OpenInStudio(target));
        }
    }

    fn place_files(&self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let Some(local) = &self.workshop.local else { return };
        let p = pal(ui);
        section(ui, "Files on this PC");
        if local.files.is_empty() {
            hint(ui, "Place files that Studio had open show up here. You can also drop one on this page.");
            return;
        }
        let now = SystemTime::now();
        for file in &local.files {
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::click());
            ui.add_space(6.0);
            let name = file.path.file_stem().unwrap_or_default().to_string_lossy();
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Open {name} in Studio")));
            let hot = resp.hovered() || resp.has_focus();
            ui.painter().rect_filled(rect, 16, if hot { p.inside.hover } else { p.inside.tile });
            paint_icon(ui, Icon::Cube, pos2(rect.left() + 32.0, rect.center().y), 24.0, p.muted);
            let w = rect.width() - 260.0;
            line(ui, pos2(rect.left() + 62.0, rect.top() + 11.0), &name, bold(15.0), p.text, w);
            let folder = file.path.parent().unwrap_or(&file.path).display().to_string();
            line(ui, pos2(rect.left() + 62.0, rect.top() + 33.0), &folder, FontId::proportional(12.0), p.muted, w);
            if let Some(t) = file.opened {
                let at = pos2(rect.right() - 66.0, rect.center().y);
                ui.painter().text(at, egui::Align2::RIGHT_CENTER, ago(t, now), FontId::proportional(12.5), p.muted);
            }
            let spot = Rect::from_center_size(pos2(rect.right() - 32.0, rect.center().y), Vec2::splat(36.0));
            let show = ui.interact(spot, resp.id.with("folder"), Sense::click()).on_hover_text("Open its folder");
            show.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Open the folder of {name}")));
            paint_icon(ui, Icon::Out, spot.center(), 18.0, if show.hovered() { p.text } else { p.muted });
            if show.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                if let Some(dir) = file.path.parent() {
                    acts.push(Action::ShowFolder(dir.to_path_buf()));
                }
            } else if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                acts.push(Action::OpenInStudio(Target::File(file.path.clone())));
            }
        }
    }
}

/// `0.751.0.7511608` is 0.751 to everybody.
fn short_version(v: &str) -> String {
    v.split('.').take(2).collect::<Vec<_>>().join(".")
}
