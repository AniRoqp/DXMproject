// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The dressing room: the avatar on the left, everything it can wear on the right.
//!
//! What may be worn together, undo and saving are the business of `wardrobe.rs`. This page shows
//! what it says and hands over the clicks.

pub mod adjust;
mod body;
mod catalog;
mod tiles;
mod worn;

use std::convert::Infallible;

use eframe::egui::{self, vec2, Align, Color32, InputState, Key, Label, Layout, Modifiers, RichText, Sense, Ui, Vec2};

use crate::app::DxmApp;
use crate::avatar_3d::Hold;
use crate::theme::{bold, card_frame, pal, BLUE, GREEN, ORANGE, RED};
use crate::types::{Action, AvatarLook, AvatarTab, Page, Rig};
use crate::ui::icons::Icon;
use crate::ui::widgets::*;
use crate::wardrobe::{self, Fit, Wardrobe};

const GAP: f32 = 16.0;
/// Buttons under the avatar.
const BAR_H: f32 = 40.0;
const RIGS: [Rig; 2] = [Rig::R6, Rig::R15];

/// Changes with the same number in quick succession are one step for undo. Items being fitted use
/// their own number, which is never this low.
const RIG_STEP: u64 = 1;
const COLOR_STEP: u64 = 2;
const SHAPE_STEP: u64 = 3;

/// Every click is a step of its own, however fast the next one comes. No item has a number this high.
fn click_step(ui: &Ui) -> u64 {
    u64::MAX - ui.ctx().cumulative_pass_nr()
}

impl DxmApp {
    pub fn page_avatar(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let Some(me) = &self.me else {
            card_frame(ui, 24).wide(ui, |ui| {
                match &self.me_err {
                    Some(e) => notice(ui, Icon::Close, "Could not load your profile", e),
                    None => ring(ui, 32.0),
                }
            });
            return;
        };
        let flat = Some(me.body.clone()).filter(|url| !url.is_empty());
        if !ui.ctx().egui_wants_keyboard_input()
            && let Some(forward) = ui.input_mut(history_key)
        {
            self.dressing_step(forward);
        }

        let (left, right) = columns(ui.available_width());
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(left);
                let height = (ui.ctx().content_rect().height() - 176.0).clamp(420.0, 820.0);
                let size = vec2(left, height - BAR_H - GAP);
                let beside = egui::Id::unique("height beside the avatar");
                let tall: f32 = ui.data(|d| d.get_temp(beside)).unwrap_or_default();
                ui.add_space(follow(ui.cursor().top(), ui.clip_rect().top(), tall - height));
                self.show_look();
                let told = self.stage.draw(ui, size, flat.as_deref(), self.held_accessory());
                if told.again {
                    self.stage.problem = None;
                    self.load_avatar_3d();
                }
                if let (Some(fit), Some(id)) = (told.fit, self.avatar_fitting.item) {
                    self.dress(id, |look| wardrobe::fit(look, id, fit));
                }
                ui.add_space(12.0);
                self.dressing_history(ui, acts);
            });
            ui.add_space(GAP - ui.spacing().item_spacing.x);
            let list = ui.vertical(|ui| {
                ui.set_width(right);
                self.dressing_problem(ui, acts);
                card_frame(ui, 18).wide(ui, |ui| {
                    self.dressing_head(ui, acts);
                    ui.add_space(14.0);
                    match self.avatar_tab {
                        AvatarTab::Wearing => self.dressing_worn(ui, acts),
                        AvatarTab::Body => self.dressing_body(ui),
                        AvatarTab::Outfits => self.dressing_outfits(ui, acts),
                        tab => self.dressing_items(ui, tab, acts),
                    }
                });
            });
            let beside = egui::Id::unique("height beside the avatar");
            ui.data_mut(|d| d.insert_temp(beside, list.response.rect.height()));
        });
    }

    /// The accessory whose sliders are open, for the handles on the avatar.
    fn held_accessory(&self) -> Option<Hold> {
        let (fitting, look) = (self.avatar_fitting, self.wardrobe.look.as_ref()?);
        let item = look.worn.iter().find(|a| Some(a.id) == fitting.item && self.avatar_tab == AvatarTab::Wearing)?;
        Some(Hold { id: item.id, kind: item.kind.id, fit: Fit::of(item), fitting })
    }

    /// Changes the look. See `RIG_STEP` for what `step` does.
    fn dress(&mut self, step: u64, change: impl FnOnce(&mut AvatarLook)) {
        let Ok(()) = self.wardrobe.edit::<Infallible>(step, |look| {
            change(look);
            Ok(())
        });
        self.avatar_edited();
    }

    fn dressing_step(&mut self, forward: bool) {
        if forward {
            self.wardrobe.step_forward();
        } else {
            self.wardrobe.step_back();
        }
        self.avatar_edited();
    }

    /// Undo, redo, and whether Roblox has the look that is on screen.
    fn dressing_history(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        const SPACE: f32 = 8.0;
        const DOT: f32 = 9.0;
        let p = pal(ui);
        let by_itself = self.settings.avatar.autosave;
        let (color, word) = standing(&self.wardrobe, by_itself, self.stage.loading, self.avatar_err.is_some());
        let unsent = self.wardrobe.busy() && !by_itself;

        // As wide as `pill` makes them.
        let wide = |text: &str, size: f32| ui.painter().layout_no_wrap(text.to_owned(), bold(size), p.text).size().x;
        let pill_w = |text: &str| wide(text, BAR_H * 0.38) + BAR_H * 0.84;
        let save_w = if unsent { pill_w("Save") + SPACE } else { 0.0 };
        let redraw_w = pill_w("Redraw") + BAR_H * 0.38 + 11.0;
        let room = ui.available_width() - 2.0 * (BAR_H + SPACE) - DOT - SPACE - save_w;
        let (with_word, with_label) = what_fits(room, wide(word, 13.0) + SPACE, redraw_w);

        ui.allocate_ui_with_layout(vec2(ui.available_width(), BAR_H), Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = SPACE;
            for (icon, tip, able, forward) in [
                (Icon::Undo, "Undo (Ctrl+Z)", self.wardrobe.can_undo(), false),
                (Icon::Redo, "Redo (Ctrl+Y)", self.wardrobe.can_redo(), true),
            ] {
                if ui.add_enabled_ui(able, |ui| icon_button(ui, icon, BAR_H, tip)).inner.clicked() {
                    self.dressing_step(forward);
                }
            }
            let (spot, dot) = ui.allocate_exact_size(Vec2::splat(DOT), Sense::hover());
            dot.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Status, true, word));
            ui.painter().circle_filled(spot.center(), DOT * 0.5, color.unwrap_or(p.muted));
            if with_word {
                ui.label(RichText::new(word).font(bold(13.0)).color(p.muted));
            } else {
                dot.on_hover_text(word);
            }
            at_end(ui, |ui| {
                const TIP: &str = "Ask Roblox to draw your avatar again, if its picture is old or wrong";
                let redraw = if with_label {
                    pill(ui, Some(Icon::Refresh), "Redraw", Fill::Glass, BAR_H).on_hover_text(TIP)
                } else {
                    icon_button(ui, Icon::Refresh, BAR_H, TIP)
                };
                if redraw.clicked() {
                    acts.push(Action::RefreshAvatar);
                }
                if unsent && pill(ui, None, "Save", Fill::Primary, BAR_H).clicked() {
                    self.wardrobe.try_again();
                    self.save_avatar(true);
                }
            });
        });
    }

    fn dressing_problem(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let Some(text) = self.wardrobe.problem.as_ref().or(self.avatar_err.as_ref()).cloned() else { return };
        card_frame(ui, 14).wide(ui, |ui| {
            ui.add(Label::new(RichText::new(text).color(RED)).wrap());
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| match remedy(&self.wardrobe) {
                Remedy::LoadAgain => {
                    if pill(ui, Some(Icon::Refresh), "Try again", Fill::Primary, 34.0).clicked() {
                        self.load_avatar();
                    }
                }
                Remedy::SendAgain => {
                    if pill(ui, Some(Icon::Refresh), "Send again", Fill::Primary, 34.0).clicked() {
                        self.wardrobe.try_again();
                        self.save_avatar(true);
                    }
                    if pill(ui, None, "Go back to the saved look", Fill::Glass, 34.0).clicked() {
                        self.wardrobe.give_up();
                        self.avatar_edited();
                    }
                }
                Remedy::Dismiss => {
                    // Only what was on screen: the other text has not been read yet.
                    if pill(ui, None, "OK", Fill::Glass, 34.0).clicked() && self.wardrobe.problem.take().is_none() {
                        acts.push(Action::DismissAvatarErr);
                    }
                }
            });
        });
        ui.add_space(12.0);
    }

    fn dressing_head(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 38.0), Layout::left_to_right(Align::Center), |ui| {
            if segmented(ui, &["Marketplace", "Customize"], 1).is_some() {
                acts.push(Action::Go(Page::Shop));
            }
            let rig = self.wardrobe.look.as_ref().map_or(usize::MAX, |look| usize::from(look.rig != RIGS[0]));
            if let Some(i) = segmented(ui, &RIGS.map(Rig::word), rig) {
                self.dress(RIG_STEP, |look| look.rig = RIGS[i]);
            }
            at_end(ui, |ui| {
                let open = &mut self.avatar_save_outfit_open;
                let (icon, fill) = if *open { (Icon::Close, Fill::Glass) } else { (Icon::Plus, Fill::Primary) };
                if pill(ui, Some(icon), "Save outfit", fill, 36.0).clicked() {
                    *open = !*open;
                }
            });
        });
        if self.avatar_save_outfit_open {
            ui.add_space(4.0);
            let busy = self.avatar_outfit_saving;
            let ready = !busy && !self.avatar_save_outfit_name.trim().is_empty();
            let entered = entry(ui, &mut self.avatar_save_outfit_name, "Name this outfit", |ui| {
                let word = if busy { "Saving" } else { "Save" };
                ui.add_enabled_ui(ready, |ui| pill(ui, None, word, Fill::Primary, 34.0)).inner.clicked()
            });
            if entered && ready {
                acts.push(Action::SaveOutfit(self.avatar_save_outfit_name.trim().to_owned()));
            }
        }
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
            for tab in AvatarTab::ALL {
                if chip(ui, tab.label(), self.avatar_tab == tab).clicked() && self.avatar_tab != tab {
                    // Neither of them says which tab it was for.
                    self.avatar_search.clear();
                    self.avatar_items_err = None;
                    acts.push(Action::SelectAvatarTab(tab));
                }
            }
        });
    }

    /// While the look is on its way. Once that has failed there is nothing to wait for, and the red
    /// card says why.
    fn dressing_wait(&self, ui: &mut Ui) {
        if self.avatar_err.is_none() {
            ring(ui, 28.0);
        }
    }
}

/// The avatar gives up its room first, because the title line beside it needs the width.
fn columns(page: f32) -> (f32, f32) {
    let left = (page - GAP - 404.0).clamp(300.0, 400.0);
    (left, page - GAP - left)
}

/// How far down the avatar moves to stay in sight while the page scrolls. `top` is where it would
/// be without that, `seen` the upper edge of what can be seen, `spare` how much longer the list is.
pub fn follow(top: f32, seen: f32, spare: f32) -> f32 {
    const ABOVE: f32 = 10.0;
    (seen + ABOVE - top).min(spare).max(0.0)
}

/// `Some(true)` for redo, `Some(false)` for undo.
pub fn history_key(i: &mut InputState) -> Option<bool> {
    // The longer one first: egui also takes it for Ctrl+Z.
    let redo = i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || i.consume_key(Modifiers::COMMAND, Key::Y);
    (redo || i.consume_key(Modifiers::COMMAND, Key::Z)).then_some(redo)
}

/// Colour and word for how the look on screen stands with Roblox. No colour means a quiet one.
fn standing(w: &Wardrobe, by_itself: bool, drawing: bool, failed: bool) -> (Option<Color32>, &'static str) {
    match () {
        _ if w.problem.is_some() => (Some(RED), "Not saved"),
        _ if w.busy() && !by_itself => (Some(ORANGE), "Not saved yet"),
        _ if w.busy() => (Some(ORANGE), "Saving"),
        _ if drawing => (Some(BLUE), "Roblox is drawing it"),
        _ if w.look.is_some() => (Some(GREEN), "Saved"),
        _ if failed => (None, "Not loaded"),
        _ => (None, "Loading"),
    }
}

/// What the line under the avatar still has room for: the word behind the dot, and the one on
/// the redraw button. The button goes without first, since its icon says the same.
fn what_fits(room: f32, word: f32, redraw: f32) -> (bool, bool) {
    if word + redraw <= room { (true, true) } else { (word + BAR_H <= room, false) }
}

#[derive(PartialEq, Debug)]
enum Remedy {
    LoadAgain,
    SendAgain,
    Dismiss,
}

fn remedy(w: &Wardrobe) -> Remedy {
    match (&w.look, &w.problem) {
        (None, _) => Remedy::LoadAgain,
        (_, Some(_)) if w.unsaved() => Remedy::SendAgain,
        _ => Remedy::Dismiss,
    }
}

fn ring(ui: &mut Ui, size: f32) {
    ui.vertical_centered(|ui| {
        ui.add_space(10.0);
        loader(ui, size);
        ui.add_space(10.0);
    });
}

/// A text field that fills the line up to its buttons. `buttons` says whether the one that does it
/// was clicked; Enter in the field counts too.
fn entry(ui: &mut Ui, text: &mut String, hint: &str, buttons: impl FnOnce(&mut Ui) -> bool) -> bool {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 34.0), Layout::right_to_left(Align::Center), |ui| {
        let clicked = buttons(ui);
        let field = text_box(ui, text, hint, ui.available_width());
        clicked || field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
    })
    .inner
}

/// Puts what can be moved by hand back to how it came.
fn back_to_normal(ui: &mut Ui, moved: bool) -> bool {
    ui.add_enabled_ui(moved, |ui| pill(ui, Some(Icon::Undo), "Back to normal", Fill::Glass, 32.0)).inner.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Style, Wearable};
    use crate::ui::glass;

    pub(super) fn item(id: u64, kind: u64) -> Wearable {
        Wearable { id, kind: wardrobe::kind(kind).unwrap(), name: format!("item {id}"), ..Default::default() }
    }

    pub(super) fn look(worn: &[(u64, u64)]) -> AvatarLook {
        let mut look = AvatarLook::wearing(Vec::new());
        for (id, kind) in worn {
            wardrobe::wear(&mut look, item(*id, *kind), true);
        }
        look
    }

    /// Lets `add` draw a few frames in a window of this size.
    pub(super) fn frames(size: Vec2, mut add: impl FnMut(&mut Ui)) {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx, Vec::new());
        crate::theme::apply_theme(&ctx, &Style::default());
        glass::install(&ctx, glass::SkinPixels::decode());
        for _ in 0..3 {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                add(&mut ui.new_child(egui::UiBuilder::new().max_rect(screen)));
            });
            out.textures_delta.clear();
        }
    }

    fn loaded() -> Wardrobe {
        let mut w = Wardrobe::default();
        w.load(look(&[(1001, 8)]));
        w
    }

    fn change(w: &mut Wardrobe) {
        let Ok(()) = w.edit::<Infallible>(RIG_STEP, |look| {
            look.rig = Rig::R6;
            Ok(())
        });
    }

    #[test]
    fn the_avatar_gives_way_to_the_title_line() {
        assert_eq!(columns(1160.0), (400.0, 744.0));
        assert_eq!(columns(740.0), (320.0, 404.0));
        assert_eq!(columns(720.0), (300.0, 404.0));
        for page in 720..=1180 {
            let (left, right) = columns(page as f32);
            assert!(left + GAP + right == page as f32 && left >= 300.0 && right >= 404.0, "{page}");
        }
    }

    #[test]
    fn the_avatar_stays_in_sight_but_never_makes_the_page_longer() {
        assert_eq!(follow(100.0, 76.0, 900.0), 0.0);
        assert_eq!(follow(-200.0, 76.0, 900.0), 286.0);
        assert_eq!(follow(-2000.0, 76.0, 900.0), 900.0);
        assert_eq!(follow(-200.0, 76.0, -300.0), 0.0);
    }

    #[test]
    fn the_first_reason_wins() {
        let word = |w: &Wardrobe, by_itself, drawing, failed| standing(w, by_itself, drawing, failed).1;
        let mut w = Wardrobe::default();
        assert_eq!(standing(&w, true, false, false), (None, "Loading"));
        assert_eq!(standing(&w, true, false, true), (None, "Not loaded"));
        w = loaded();
        assert_eq!(standing(&w, true, false, false), (Some(GREEN), "Saved"));
        assert_eq!(standing(&w, true, true, false), (Some(BLUE), "Roblox is drawing it"));
        change(&mut w);
        assert_eq!((word(&w, true, true, false), word(&w, false, true, false)), ("Saving", "Not saved yet"));
        w.problem = Some("Too many requests".to_owned());
        assert_eq!((word(&w, true, true, true), word(&w, false, false, false)), ("Not saved", "Not saved"));
    }

    #[test]
    fn every_problem_has_its_way_out() {
        let mut w = Wardrobe::default();
        assert_eq!(remedy(&w), Remedy::LoadAgain);
        w = loaded();
        assert_eq!(remedy(&w), Remedy::Dismiss, "something else went wrong");
        w.problem = Some("Roblox did not let you wear it.".to_owned());
        assert_eq!(remedy(&w), Remedy::Dismiss, "there is nothing left to send");
        change(&mut w);
        assert_eq!(remedy(&w), Remedy::Dismiss, "a change drops the old message");
        w.problem = Some("Too many requests".to_owned());
        assert_eq!(remedy(&w), Remedy::SendAgain);
    }

    #[test]
    fn the_line_under_the_avatar_drops_words_when_it_is_tight() {
        assert_eq!(what_fits(287.0, 48.0, 116.0), (true, true));
        assert_eq!(what_fits(187.0, 140.0, 116.0), (true, false));
        assert_eq!(what_fits(109.0, 96.0, 116.0), (false, false));
    }

    #[test]
    fn the_longer_shortcut_is_not_taken_for_the_shorter() {
        let ctrl = Modifiers { ctrl: true, command: true, ..Default::default() };
        for (key, modifiers, want) in [
            (Key::Z, ctrl, Some(false)),
            (Key::Z, ctrl | Modifiers::SHIFT, Some(true)),
            (Key::Y, ctrl, Some(true)),
            (Key::Z, Modifiers::NONE, None),
            (Key::X, ctrl, None),
        ] {
            let press = egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
            let input = egui::RawInput { events: vec![press], ..Default::default() };
            let mut got = None;
            let mut out = egui::Context::default().run_ui(input, |ui| got = got.or(ui.input_mut(history_key)));
            out.textures_delta.clear();
            assert_eq!(got, want, "{modifiers:?} {key:?}");
        }
    }
}
