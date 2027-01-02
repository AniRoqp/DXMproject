// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The avatar beside the shelves, with everything on that is tried, and the way to the checkout.

use eframe::egui::{vec2, Align, Layout, Rect, Ui, UiBuilder};

use super::GAP;
use crate::app::DxmApp;
use crate::avatar_3d::Hold;
use crate::shop::{View, Wish};
use crate::types::{Action, AvatarLook};
use crate::ui::icons::Icon;
use crate::ui::page_avatar::{follow, history_key};
use crate::ui::widgets::*;
use crate::wardrobe::Fit;

const BAR_H: f32 = 42.0;

impl DxmApp {
    /// `beside` is how high the shelves are, along which it moves to stay in sight.
    pub(super) fn beside_the_shelves(&mut self, ui: &mut Ui, look: Option<&AvatarLook>, beside: f32, acts: &mut Vec<Action>) {
        let height = (ui.ctx().content_rect().height() - 150.0).clamp(380.0, 900.0);
        ui.add_space(follow(ui.cursor().top(), ui.clip_rect().top(), beside - height));
        let size = vec2(ui.available_width(), height - BAR_H - 12.0);
        let place = Rect::from_min_size(ui.cursor().min, size);

        let hold = look.and_then(|look| self.held_in_shop(look));
        let own = self.me.as_ref().map(|me| me.body.clone()).filter(|url| !url.is_empty());
        let flat = if self.shop.tried.is_empty() { own } else { self.shop.flat.clone() };
        let told = self.shop.stage.draw(ui, size, flat.as_deref(), hold);
        if told.again {
            acts.push(Action::Shop(Wish::Redraw));
        }
        if let (Some(fit), Some(hold)) = (told.fit, hold) {
            acts.push(Action::Shop(Wish::Fit(hold.id, fit)));
        }
        if self.shop.stage.is_empty() && flat.is_none() {
            let middle = UiBuilder::new().max_rect(place.shrink(24.0)).layout(Layout::top_down(Align::Center));
            let ui = &mut ui.new_child(middle);
            ui.add_space(size.y * 0.5 - 60.0);
            match self.shop.stage.problem.as_ref().or(self.avatar_err.as_ref()) {
                Some(e) => notice(ui, Icon::Shirt, "Roblox could not draw your avatar", e),
                None => {
                    loader(ui, 34.0);
                }
            }
        }
        ui.add_space(12.0);
        self.shop_bar(ui, acts);

        if !ui.ctx().egui_wants_keyboard_input()
            && let Some(forward) = ui.input_mut(history_key)
        {
            acts.push(Action::Shop(if forward { Wish::Redo } else { Wish::Undo }));
        }
    }

    /// The accessory whose sliders are open, for the handles on the avatar.
    fn held_in_shop(&self, look: &AvatarLook) -> Option<Hold> {
        let fitting = self.shop.fitting;
        let item = look.worn.iter().find(|a| Some(a.id) == fitting.item)?;
        matches!(self.shop.open.last(), Some(View::Adjust)).then(|| Hold { id: item.id, kind: item.kind.id, fit: Fit::of(item), fitting })
    }

    fn shop_bar(&self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let shop = &self.shop;
        let line = vec2(ui.available_width(), BAR_H);
        ui.allocate_ui_with_layout(line, Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for (icon, tip, able, wish) in [
                (Icon::Undo, "Undo (Ctrl+Z)", shop.can_undo(), Wish::Undo),
                (Icon::Redo, "Redo (Ctrl+Y)", shop.can_redo(), Wish::Redo),
            ] {
                if ui.add_enabled_ui(able, |ui| icon_button(ui, icon, BAR_H - 4.0, tip)).inner.clicked() {
                    acts.push(Action::Shop(wish));
                }
            }
            if shop.tried.is_empty() {
                let room = ui.available_width() - 4.0;
                ui.add_space(4.0);
                ui.allocate_ui(vec2(room, BAR_H), |ui| remark(ui, "Click something to try it on."));
                return;
            }
            if let Some((piece, _)) = shop.tried.adjustable().last()
                && icon_button(ui, Icon::Sliders, BAR_H - 4.0, "Move, turn and resize what you try on").clicked()
            {
                acts.push(Action::Shop(Wish::Adjust(piece.id)));
            }
            at_end(ui, |ui| {
                if icon_button(ui, Icon::Trash, BAR_H - 4.0, "Take everything off").clicked() {
                    acts.push(Action::Shop(Wish::Undress));
                }
                let label = format!("Checkout ({})", shop.tried.items.len());
                let open = matches!(shop.open.last(), Some(View::Checkout));
                let go = ui.add_enabled_ui(!open, |ui| pill_sized(ui, None, &label, Fill::Primary, BAR_H, ui.available_width() - GAP * 0.25)).inner;
                if go.clicked() {
                    acts.push(Action::Shop(Wish::Checkout));
                }
            });
        });
    }
}
