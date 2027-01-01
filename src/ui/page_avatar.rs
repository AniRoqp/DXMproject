//! Dressing room: the avatar on the left, everything it can wear on the right.

use eframe::egui::{self, pos2, vec2, Color32, FontId, Rect, RichText, Sense, Stroke, Vec2};

use crate::app::DxmApp;
use crate::auth::save_settings;
use crate::avatar_3d::render_avatar_viewport;
use crate::theme::{bold, card_frame, pal, BLUE, GREEN, ORANGE, RED};
use crate::types::{Action, AvatarAsset, AvatarState, AvatarTab, BodyPartFilter, OutfitFilter, OutfitItem};
use crate::ui::icons::{paint_icon, Icon};
use crate::ui::widgets::*;
use crate::wardrobe::{self, Fit, MAX_ACCESSORIES, MAX_LAYERS};

const LEFT_W: f32 = 400.0;
const PARTS: [&str; 6] = ["Head", "Torso", "Right arm", "Left arm", "Right leg", "Left leg"];

/// Columns and width for cards about `want` wide.
fn columns(avail: f32, want: f32) -> (usize, f32) {
    let n = (((avail + GAP) / (want + GAP)).floor() as usize).max(2);
    (n, ((avail - GAP * (n as f32 - 1.0)) / n as f32).floor())
}
const GAP: f32 = 12.0;

/// A tile with a picture, a name and a second line. Only the visible ones cost anything.
fn tile(ui: &mut egui::Ui, w: f32, url: &str, name: &str, sub: &str, on: bool) -> egui::Response {
    let p = pal(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, w + 48.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let hot = resp.hovered() || resp.has_focus();
    ui.painter().rect_filled(rect, 18, if hot { p.widget_hovered } else { p.surface_bg });
    let pic = Rect::from_min_size(rect.min + Vec2::splat(6.0), Vec2::splat(w - 12.0));
    ui.painter().rect_filled(pic, 13, p.placeholder);
    if !url.is_empty() {
        egui::Image::new(url).corner_radius(13).paint_at(ui, pic);
    }
    line(ui, pos2(rect.left() + 10.0, pic.bottom() + 6.0), name, bold(12.5), p.text, w - 20.0);
    line(ui, pos2(rect.left() + 10.0, pic.bottom() + 23.0), sub, FontId::proportional(11.5), p.muted, w - 20.0);
    if on {
        ui.painter().rect_stroke(rect, 18, Stroke::new(2.0, BLUE), egui::StrokeKind::Inside);
        let c = pic.right_top() + vec2(-14.0, 14.0);
        ui.painter().circle_filled(c, 11.0, BLUE);
        paint_icon(ui, Icon::Check, c, 15.0, Color32::WHITE);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn item_grid(ui: &mut egui::Ui, items: &[&AvatarAsset], look: Option<&AvatarState>, acts: &mut Vec<Action>) {
    let (cols, w) = columns(ui.available_width(), 128.0);
    for row in items.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for item in row {
                let on = look.is_some_and(|l| wardrobe::wears(l, item.id));
                let kind = wardrobe::kind_label(&item.asset_type_name);
                let resp = tile(ui, w, &item.thumb, &item.name, &kind, on).on_hover_ui(|ui| {
                    ui.label(RichText::new(&item.name).font(bold(13.0)));
                    if !item.creator_name.is_empty() {
                        ui.label(format!("by {}", item.creator_name));
                    }
                    ui.label(if on { "Click to take off" } else { "Click to put on" });
                });
                if resp.clicked() {
                    acts.push(Action::ToggleWearAsset((*item).clone()));
                }
            }
        });
        ui.add_space(GAP);
    }
}

fn slider(ui: &mut egui::Ui, label: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, shown: impl Fn(f32) -> String) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.add_sized([74.0, 20.0], egui::Label::new(RichText::new(label).size(13.0)).halign(egui::Align::LEFT));
        ui.spacing_mut().slider_width = (ui.available_width() - 74.0).max(80.0);
        changed = ui.add(egui::Slider::new(value, range).show_value(false)).changed();
        small_text(ui, shown(*value));
    });
    changed
}


fn submitted(ui: &egui::Ui, field: &egui::Response) -> bool {
    field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

impl DxmApp {
    pub fn page_avatar(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        if self.me.is_none() {
            card_frame(ui, 24).show(ui, |ui| {
                ui.set_width(ui.available_width());
                match &self.me_err {
                    Some(e) => notice(ui, Icon::Close, "Could not load your profile", e),
                    None => {
                        ui.vertical_centered(|ui| loader(ui, 32.0));
                    }
                }
            });
            return;
        }
        if !ui.ctx().egui_wants_keyboard_input() {
            use egui::{Key, Modifiers};
            let pressed = |m, k| ui.input_mut(|i| i.consume_key(m, k));
            // The longer shortcut first: plain Ctrl+Z would match it too.
            if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || pressed(Modifiers::COMMAND, Key::Y) {
                self.wardrobe.step_forward();
                self.avatar_edited();
            } else if pressed(Modifiers::COMMAND, Key::Z) {
                self.wardrobe.step_back();
                self.avatar_edited();
            }
        }

        let height = (ui.ctx().input(|i| i.content_rect().height()) - 176.0).clamp(420.0, 820.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.vertical(|ui| {
                ui.set_width(LEFT_W);
                let url = self.me.as_ref().map(|m| m.avatar.clone());
                let dark = ui.visuals().dark_mode;
                if render_avatar_viewport(ui, &mut self.avatar_3d, url.as_deref(), vec2(LEFT_W, height - 56.0), dark) {
                    self.avatar_3d.err = None;
                    self.load_avatar_3d();
                }
                ui.add_space(12.0);
                self.avatar_history_bar(ui, acts);
            });
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                self.avatar_problems(ui, acts);
                card_frame(ui, 18).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    self.avatar_head(ui, acts);
                    self.avatar_tab_body(ui, acts);
                });
            });
        });
    }

    /// Undo, redo, and whether Roblox has the look yet.
    fn avatar_history_bar(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let (back, forward) = (self.wardrobe.can_undo(), self.wardrobe.can_redo());
            if ui.add_enabled_ui(back, |ui| icon_button(ui, Icon::Undo, 40.0, "Undo (Ctrl+Z)")).inner.clicked() {
                self.wardrobe.step_back();
                self.avatar_edited();
            }
            if ui.add_enabled_ui(forward, |ui| icon_button(ui, Icon::Redo, 40.0, "Redo (Ctrl+Y)")).inner.clicked() {
                self.wardrobe.step_forward();
                self.avatar_edited();
            }
            let p = pal(ui);
            let busy = self.wardrobe.busy();
            let (color, text) = if self.wardrobe.problem.is_some() {
                (RED, "Not saved")
            } else if busy && !self.settings.avatar_autosave {
                (ORANGE, "Not saved yet")
            } else if busy {
                (ORANGE, "Saving")
            } else if self.avatar_3d.loading {
                (BLUE, "Roblox is drawing it")
            } else if self.wardrobe.look.is_some() {
                (GREEN, "Saved")
            } else {
                (p.muted, "Loading")
            };
            let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 4.5, color);
            ui.label(RichText::new(text).font(bold(13.0)).color(p.muted));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let tip = "Ask Roblox to draw the avatar again, for when its picture is stuck or wrong";
                if pill(ui, Some(Icon::Refresh), "Redraw", Fill::Glass, 40.0).on_hover_text(tip).clicked() {
                    acts.push(Action::RefreshAvatar);
                }
                if busy && !self.settings.avatar_autosave && pill(ui, None, "Save", Fill::Primary, 40.0).clicked() {
                    self.wardrobe.try_again();
                    self.save_avatar(true);
                }
            });
        });
    }

    fn avatar_problems(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let unsaved = self.wardrobe.problem.clone();
        let Some(text) = unsaved.clone().or_else(|| self.avatar_err.clone()) else { return };
        card_frame(ui, 14).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(text).color(RED)).wrap());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if self.wardrobe.look.is_none() {
                    if pill(ui, Some(Icon::Refresh), "Try again", Fill::Primary, 34.0).clicked() {
                        self.load_avatar();
                    }
                } else if unsaved.is_some() && self.wardrobe.unsaved() {
                    if pill(ui, Some(Icon::Refresh), "Send again", Fill::Primary, 34.0).clicked() {
                        self.wardrobe.try_again();
                        self.save_avatar(true);
                    }
                    if pill(ui, None, "Go back to the saved look", Fill::Glass, 34.0).clicked() {
                        self.wardrobe.give_up();
                        self.avatar_edited();
                    }
                } else if pill(ui, None, "OK", Fill::Glass, 34.0).clicked() {
                    self.wardrobe.problem = None;
                    acts.push(Action::DismissAvatarErr);
                }
            });
        });
        ui.add_space(12.0);
    }

    fn avatar_head(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Avatar").font(bold(22.0)));
            ui.add_space(8.0);
            let rig = self.wardrobe.look.as_ref().map(|l| usize::from(l.avatar_type != "R6"));
            if let Some(i) = segmented(ui, &["R6", "R15"], rig.unwrap_or(2)) {
                self.edit_look(1, |l| l.avatar_type = ["R6", "R15"][i].to_owned());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let open = self.avatar_save_outfit_open;
                let fill = if open { Fill::Glass } else { Fill::Primary };
                if pill(ui, Some(if open { Icon::Close } else { Icon::Plus }), "Save outfit", fill, 36.0).clicked() {
                    self.avatar_save_outfit_open = !open;
                }
            });
        });
        if self.avatar_save_outfit_open {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 110.0).max(140.0);
                let field = text_box(ui, &mut self.avatar_save_outfit_name, "Name this outfit", w);
                let enter = submitted(ui, &field);
                let label = if self.avatar_outfit_saving { "Saving" } else { "Save" };
                if (pill(ui, None, label, Fill::Primary, 34.0).clicked() || enter)
                    && !self.avatar_save_outfit_name.trim().is_empty()
                {
                    acts.push(Action::SaveOutfit(self.avatar_save_outfit_name.clone()));
                }
            });
        }
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
            for tab in AvatarTab::ALL {
                if chip(ui, tab.label(), self.avatar_tab == tab).clicked() {
                    acts.push(Action::SelectAvatarTab(tab));
                }
            }
        });
        ui.add_space(14.0);
    }

    fn edit_look(&mut self, key: u64, change: impl FnOnce(&mut AvatarState)) {
        let _ = self.wardrobe.edit(key, |l| {
            change(l);
            Ok::<_, ()>(())
        });
        self.avatar_edited();
    }

    fn avatar_tab_body(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        match self.avatar_tab {
            AvatarTab::Wearing => self.avatar_worn(ui, acts),
            AvatarTab::Body => self.avatar_body(ui),
            AvatarTab::Outfits => self.avatar_outfits_tab(ui, acts),
            tab => self.avatar_items_tab(ui, tab, acts),
        }
    }

    /// What is on now: order of the layers, fit of the accessories, and one-click removal.
    fn avatar_worn(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let Some(look) = self.wardrobe.look.clone() else {
            ui.vertical_centered(|ui| loader(ui, 28.0));
            return;
        };
        let before = (self.settings.avatar_stack, self.settings.avatar_autosave);
        toggle(ui, &mut self.settings.avatar_stack, "Wear several of the same kind together");
        toggle(ui, &mut self.settings.avatar_autosave, "Save every change to Roblox right away");
        if before != (self.settings.avatar_stack, self.settings.avatar_autosave) {
            save_settings(&self.settings);
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 100.0).max(140.0);
            let field = text_box(ui, &mut self.avatar_item_id, "Item ID or catalogue link of something you own", w);
            let enter = submitted(ui, &field);
            let id = wardrobe::asset_id_in(&self.avatar_item_id);
            let label = if self.avatar_item_loading { "Finding" } else { "Wear" };
            let go = ui.add_enabled_ui(id.is_some(), |ui| pill(ui, None, label, Fill::Primary, 34.0)).inner.clicked();
            if let Some(id) = id.filter(|_| go || enter) {
                acts.push(Action::WearAssetId(id));
            }
        });

        let layers = wardrobe::layers(&look);
        let find = |id: &u64| look.wearing.iter().find(|a| a.id == *id);
        if !layers.is_empty() {
            self.worn_heading(ui, &format!("Layers  {}/{MAX_LAYERS}", layers.len()), wardrobe::is_layer);
            hint(ui, "The top one is outermost. Move them to choose what covers what.".into());
            ui.add_space(6.0);
            for (i, a) in layers.iter().filter_map(find).enumerate().collect::<Vec<_>>().into_iter().rev() {
                self.worn_row(ui, a, Some((i + 1 < layers.len(), i > 0)), acts);
            }
        }
        let n = wardrobe::count(&look, wardrobe::is_accessory);
        if n > 0 {
            self.worn_heading(ui, &format!("Accessories  {n}/{MAX_ACCESSORIES}"), wardrobe::is_accessory);
            for a in look.wearing.iter().filter(|a| wardrobe::is_accessory(a.asset_type_id)) {
                self.worn_row(ui, a, None, acts);
            }
        }
        let rest = |a: &&AvatarAsset| !wardrobe::is_accessory(a.asset_type_id) && !wardrobe::is_layer(a.asset_type_id);
        if look.wearing.iter().any(|a| rest(&a)) {
            section(ui, "Everything else");
            for a in look.wearing.iter().filter(rest) {
                self.worn_row(ui, a, None, acts);
            }
        }
        if look.wearing.is_empty() {
            notice(ui, Icon::Shirt, "Nothing on", "Pick something from the tabs above.");
        }
    }

    fn worn_heading(&mut self, ui: &mut egui::Ui, text: &str, group: fn(u64) -> bool) {
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(text).font(bold(16.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if pill(ui, None, "Take all off", Fill::Plain, 30.0).clicked() {
                    self.edit_look(0, |l| l.wearing.retain(|a| !group(a.asset_type_id)));
                }
            });
        });
        ui.add_space(4.0);
    }

    fn worn_row(&mut self, ui: &mut egui::Ui, a: &AvatarAsset, layer: Option<(bool, bool)>, acts: &mut Vec<Action>) {
        let p = pal(ui);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
        ui.painter().rect_filled(rect, 16, p.surface_bg);
        let pic = Rect::from_min_size(rect.min + Vec2::splat(6.0), Vec2::splat(44.0));
        ui.painter().rect_filled(pic, 11, p.placeholder);
        paint_remote(ui, Some(&a.thumb), pic, 11);

        let mut side = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("worn", a.id))
                .max_rect(rect.shrink2(vec2(10.0, 0.0)))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        side.spacing_mut().item_spacing.x = 6.0;
        if icon_button(&mut side, Icon::Close, 32.0, "Take off").clicked() {
            acts.push(Action::ToggleWearAsset(a.clone()));
        }
        if let Some((out, inner)) = layer {
            if side.add_enabled_ui(inner, |ui| icon_button(ui, Icon::Down, 32.0, "Wear further in")).inner.clicked() {
                self.edit_look(0, |l| wardrobe::move_layer(l, a.id, false));
            }
            if side.add_enabled_ui(out, |ui| icon_button(ui, Icon::Up, 32.0, "Wear further out")).inner.clicked() {
                self.edit_look(0, |l| wardrobe::move_layer(l, a.id, true));
            }
        }
        let fitting = self.avatar_fitting == Some(a.id);
        if wardrobe::is_adjustable(a.asset_type_id) {
            let moved = Fit::of(a) != Fit::default();
            let fill = if fitting { Fill::Primary } else { Fill::Glass };
            let r = pill(&mut side, Some(Icon::Sliders), if moved { "Adjusted" } else { "Adjust" }, fill, 32.0);
            if r.clicked() {
                self.avatar_fitting = (!fitting).then_some(a.id);
            }
        }
        let room = side.min_rect().left() - pic.right() - 20.0;
        line(ui, pos2(pic.right() + 12.0, rect.top() + 10.0), &a.name, bold(13.5), p.text, room);
        let kind = wardrobe::kind_label(&a.asset_type_name);
        line(ui, pos2(pic.right() + 12.0, rect.top() + 29.0), &kind, FontId::proportional(12.0), p.muted, room);
        ui.add_space(6.0);
        if fitting && wardrobe::is_adjustable(a.asset_type_id) {
            self.fit_sliders(ui, a);
        }
    }

    fn fit_sliders(&mut self, ui: &mut egui::Ui, a: &AvatarAsset) {
        let mut fit = Fit::of(a);
        let mut changed = false;
        ui.indent(("fit", a.id), |ui| {
            let turn = Fit::turn(a.asset_type_id);
            let places = ["Sideways", "Up, down", "Forward"];
            for (i, name) in places.into_iter().enumerate() {
                changed |= slider(ui, name, &mut fit.position[i], -Fit::MOVE..=Fit::MOVE, |v| format!("{v:+.2}"));
            }
            for (i, name) in ["Tilt", "Turn", "Lean"].into_iter().enumerate() {
                changed |= slider(ui, name, &mut fit.rotation[i], -turn[i]..=turn[i], |v| format!("{v:+.0}°"));
            }
            let mut size = fit.scale.iter().sum::<f32>() / 3.0;
            if slider(ui, "Size", &mut size, Fit::SCALE[0]..=Fit::SCALE[1], |v| format!("{:.0}%", v * 100.0)) {
                fit.scale = [size; 3];
                changed = true;
            }
            if pill(ui, Some(Icon::Undo), "Back to normal", Fill::Glass, 32.0).clicked() {
                fit = Fit::default();
                changed = true;
            }
        });
        ui.add_space(10.0);
        if changed {
            let id = a.id;
            self.edit_look(id, |l| {
                if let Some(a) = l.wearing.iter_mut().find(|a| a.id == id) {
                    fit.put_on(a);
                }
            });
        }
    }

    fn avatar_body(&mut self, ui: &mut egui::Ui) {
        let Some(look) = self.wardrobe.look.clone() else {
            ui.vertical_centered(|ui| loader(ui, 28.0));
            return;
        };
        let p = pal(ui);
        ui.label(RichText::new("Skin colour").font(bold(16.0)));
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
            if chip(ui, "Whole body", self.avatar_part.is_none()).clicked() {
                self.avatar_part = None;
                self.avatar_hex.clear();
            }
            for (i, name) in PARTS.into_iter().enumerate() {
                let r = chip(ui, name, self.avatar_part == Some(i));
                let [red, green, blue] = look.colors.0[i];
                let under = Rect::from_center_size(r.rect.center_bottom() - vec2(0.0, 5.0), vec2(18.0, 3.0));
                ui.painter().rect_filled(under, 2, Color32::from_rgb(red, green, blue));
                if r.clicked() {
                    self.avatar_part = Some(i);
                    self.avatar_hex.clear();
                }
            }
        });
        ui.add_space(12.0);
        let now = look.colors.0[self.avatar_part.unwrap_or(0)];
        let mut picked = None;
        ui.horizontal(|ui| {
            let mut c = now;
            ui.spacing_mut().interact_size = vec2(54.0, 34.0);
            if ui.color_edit_button_srgb(&mut c).on_hover_text("Any colour").changed() {
                picked = Some(c);
            }
            if self.avatar_hex.is_empty() {
                self.avatar_hex = wardrobe::hex(now);
            }
            let field = text_box(ui, &mut self.avatar_hex, "#RRGGBB", 120.0);
            if field.changed() {
                picked = wardrobe::parse_hex(&self.avatar_hex).or(picked);
            } else if !field.has_focus() {
                self.avatar_hex = wardrobe::hex(picked.unwrap_or(now));
            }
            hint(ui, "Any colour works, not only the ones below.".into());
        });
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(7.0);
            for c in &self.avatar_palette {
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
                let [red, green, blue] = c.color;
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, c.color == now, &c.name));
                let r = if resp.hovered() { 15.0 } else { 13.5 };
                ui.painter().circle_filled(rect.center(), r, Color32::from_rgb(red, green, blue));
                let edge = if c.color == now { Stroke::new(2.5, BLUE) } else { Stroke::new(1.0, p.border) };
                ui.painter().circle_stroke(rect.center(), r, edge);
                if resp.on_hover_text(&c.name).clicked() {
                    picked = Some(c.color);
                }
            }
        });
        if let Some(c) = picked {
            let part = self.avatar_part;
            self.edit_look(2, |l| match part {
                Some(i) => l.colors.0[i] = c,
                None => l.colors.0 = [c; 6],
            });
        }

        section(ui, "Body shape");
        if look.avatar_type == "R6" {
            hint(ui, "These only show on R15 avatars.".into());
            ui.add_space(6.0);
        }
        let mut s = look.scales;
        let pct = |v: f32| format!("{:.0}%", v * 100.0);
        let mut changed = slider(ui, "Height", &mut s.height, 0.9..=1.05, pct);
        if slider(ui, "Width", &mut s.width, 0.7..=1.0, pct) {
            // Roblox ties the two together: a thin avatar is also less deep.
            s.depth = 1.0 - (1.0 - s.width) * 0.5;
            changed = true;
        }
        changed |= slider(ui, "Head", &mut s.head, 0.95..=1.0, pct);
        changed |= slider(ui, "Build", &mut s.body_type, 0.0..=1.0, pct);
        changed |= slider(ui, "Proportion", &mut s.proportion, 0.0..=1.0, pct);
        if pill(ui, Some(Icon::Undo), "Back to normal", Fill::Glass, 32.0).clicked() {
            s = crate::types::AvatarScales { height: 1.0, width: 1.0, head: 1.0, depth: 1.0, proportion: 0.0, body_type: 0.0 };
            changed = true;
        }
        if changed {
            self.edit_look(3, |l| l.scales = s);
        }
    }

    fn avatar_outfits_tab(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            let now = OutfitFilter::ALL.iter().position(|f| *f == self.avatar_outfit_filter).unwrap_or(0);
            if let Some(i) = segmented(ui, &OutfitFilter::ALL.map(OutfitFilter::label), now) {
                self.avatar_outfit_filter = OutfitFilter::ALL[i];
            }
            let w = ui.available_width();
            text_box(ui, &mut self.avatar_search, "Find an outfit", w);
        });
        ui.add_space(12.0);
        if let Some(e) = &self.avatar_outfits_err {
            notice(ui, Icon::Close, "Could not load outfits", e);
        }
        let want = self.avatar_search.trim().to_lowercase();
        let shown: Vec<OutfitItem> = self
            .avatar_outfits
            .iter()
            .flatten()
            .filter(|o| match self.avatar_outfit_filter {
                OutfitFilter::All => true,
                OutfitFilter::Saved => o.is_editable,
                OutfitFilter::Characters => !o.is_editable,
            })
            .filter(|o| want.is_empty() || o.name.to_lowercase().contains(&want))
            .cloned()
            .collect();
        if let Some((id, mut name)) = self.avatar_renaming.take() {
            let mut open = true;
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 190.0).max(120.0);
                let field = text_box(ui, &mut name, "New name", w);
                let enter = submitted(ui, &field);
                if pill(ui, None, "Rename", Fill::Primary, 34.0).clicked() || enter {
                    if let Some(o) = shown.iter().find(|o| o.id == id).filter(|_| !name.trim().is_empty()) {
                        acts.push(Action::RenameOutfit(o.clone(), name.clone()));
                        open = false;
                    }
                }
                if pill(ui, None, "Cancel", Fill::Glass, 34.0).clicked() {
                    open = false;
                }
            });
            ui.add_space(12.0);
            self.avatar_renaming = open.then_some((id, name));
        }
        let (cols, w) = columns(ui.available_width(), 128.0);
        for row in shown.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for o in row {
                    let sub = if o.is_editable { "Saved outfit" } else { "Character" };
                    let r = tile(ui, w, &o.thumb, &o.name, sub, false).on_hover_text("Click to wear, right-click for more");
                    if r.clicked() {
                        acts.push(Action::WearOutfit(o.clone()));
                    }
                    r.context_menu(|ui| {
                        if ui.button("Wear").clicked() {
                            acts.push(Action::WearOutfit(o.clone()));
                            ui.close();
                        }
                        if !o.is_editable {
                            return;
                        }
                        if ui.button("Replace with what I wear now").clicked() {
                            acts.push(Action::OverwriteOutfit(o.clone()));
                            ui.close();
                        }
                        if ui.button("Rename").clicked() {
                            self.avatar_renaming = Some((o.id, o.name.clone()));
                            ui.close();
                        }
                        ui.menu_button(RichText::new("Delete").color(RED), |ui| {
                            if ui.button(RichText::new("Yes, delete it for good").color(RED)).clicked() {
                                acts.push(Action::DeleteOutfit(o.clone()));
                                ui.close();
                            }
                        });
                    });
                }
            });
            ui.add_space(GAP);
        }
        if self.avatar_outfits_loading {
            ui.vertical_centered(|ui| loader(ui, 28.0));
        } else if shown.is_empty() && self.avatar_outfits_err.is_none() {
            notice(ui, Icon::Shirt, "No outfits here", "Press Save outfit to keep the look you have on.");
        } else if self.avatar_outfits_more {
            ui.vertical_centered(|ui| {
                if pill(ui, None, "Show more", Fill::Glass, 36.0).clicked() {
                    acts.push(Action::LoadMoreAvatarTab(AvatarTab::Outfits));
                }
            });
        }
    }

    fn avatar_items_tab(&mut self, ui: &mut egui::Ui, tab: AvatarTab, acts: &mut Vec<Action>) {
        if tab == AvatarTab::BodyParts {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                for f in BodyPartFilter::ALL {
                    if chip(ui, f.label(), self.avatar_body_part_filter == f).clicked() {
                        self.avatar_body_part_filter = f;
                    }
                }
            });
            ui.add_space(10.0);
        }
        ui.horizontal(|ui| {
            let w = ui.available_width() - 34.0 - ui.spacing().item_spacing.x;
            text_box(ui, &mut self.avatar_search, "Find in your items", w);
            if icon_button(ui, Icon::Refresh, 34.0, "Load these items again").clicked() {
                acts.push(Action::RefreshAvatarTab(tab));
            }
        });
        ui.add_space(12.0);
        let want = self.avatar_search.trim().to_lowercase();
        let all = self.avatar_items.get(&tab).map(Vec::as_slice).unwrap_or_default();
        let shown: Vec<&AvatarAsset> = all
            .iter()
            .filter(|a| tab != AvatarTab::BodyParts || self.avatar_body_part_filter.matches(a))
            .filter(|a| want.is_empty() || a.name.to_lowercase().contains(&want))
            .collect();
        item_grid(ui, &shown, self.wardrobe.look.as_ref(), acts);
        if self.avatar_items_loading == Some(tab) {
            ui.vertical_centered(|ui| loader(ui, 28.0));
        } else if let Some(e) = &self.avatar_items_err {
            notice(ui, Icon::Close, "Could not load your items", e);
        } else if self.avatar_cursors.get(&tab).is_some_and(Option::is_some) {
            ui.vertical_centered(|ui| {
                if pill(ui, None, "Show more", Fill::Glass, 36.0).clicked() {
                    acts.push(Action::LoadMoreAvatarTab(tab));
                }
            });
        } else if shown.is_empty() {
            notice(ui, Icon::Shirt, "Nothing here", "You own no items like this, or the search matches none.");
        }
    }
}
