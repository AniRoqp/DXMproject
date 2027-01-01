// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What the avatar has on: layers in their order, accessories with their sliders, and the rest.

use eframe::egui::{self, pos2, vec2, Align, FontId, Layout, Rect, RichText, Sense, Ui, Vec2};

use super::adjust::adjuster;
use super::{click_step, entry};
use crate::app::DxmApp;
use crate::auth::save_settings;
use crate::theme::{bold, pal, ORANGE};
use crate::types::{Action, AvatarLook, Wearable};
use crate::ui::icons::Icon;
use crate::ui::widgets::*;
use crate::wardrobe::{self, Fit, MAX_ACCESSORIES, MAX_LAYERS};

const ROW_H: f32 = 56.0;
const PICTURE: f32 = 44.0;

/// What was asked for in the list. Carried out once the whole list is drawn.
enum Change {
    TakeOff(Wearable),
    TakeAllOff(Vec<u64>),
    Move(u64, bool),
    ShowSliders(u64),
    Fit(u64, Fit),
}

impl DxmApp {
    pub(super) fn dressing_worn(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        if self.wardrobe.look.is_none() {
            self.dressing_wait(ui);
            return;
        }
        let s = &mut self.settings;
        let stack = toggle(ui, &mut s.avatar.stack, "Wear more than one of each kind").changed();
        let save = toggle(ui, &mut s.avatar.autosave, "Save to Roblox after every change").changed();
        if stack || save {
            save_settings(&self.settings);
        }
        ui.add_space(4.0);
        self.dressing_find(ui, acts);

        let Some(look) = &self.wardrobe.look else { return };
        let mut change = None;
        let layers = outside_in(look);
        let accessories: Vec<_> = look.worn.iter().filter(|a| wardrobe::is_accessory(a.kind.id)).collect();
        let grouped = |kind| wardrobe::is_accessory(kind) || wardrobe::is_layer(kind);
        let rest = look.worn.iter().filter(|a| !grouped(a.kind.id));
        let beyond: Vec<u64> = wardrobe::only_here(look).iter().map(|a| a.id).collect();
        let mine = |item: &Wearable| beyond.contains(&item.id);

        if !layers.is_empty() {
            group(ui, "Layers", &layers, MAX_LAYERS, &mut change);
            hint(ui, "The first one is outermost and covers those below it.");
            ui.add_space(4.0);
            for (i, item) in layers.iter().enumerate() {
                row(ui, item, mine(item), Some((i > 0, i + 1 < layers.len())), false, &mut change);
            }
        }
        if !accessories.is_empty() {
            group(ui, "Accessories", &accessories, MAX_ACCESSORIES, &mut change);
            if accessories.iter().any(|a| !wardrobe::is_adjustable(a.kind.id)) {
                hint(ui, "Roblox lets you adjust all of these except hair and what sits on the waist.".to_owned());
                ui.add_space(4.0);
            }
            for item in accessories {
                let open = self.avatar_fitting == Some(item.id) && wardrobe::is_adjustable(item.kind.id);
                row(ui, item, mine(item), None, open, &mut change);
                if open {
                    if let Some(fit) = adjuster(ui, item) {
                        change = Some(Change::Fit(item.id, fit));
                    }
                    ui.add_space(6.0);
                }
            }
        }
        for (i, item) in rest.enumerate() {
            if i == 0 {
                ui.add_space(20.0);
                ui.label(RichText::new("Everything else").font(bold(16.0)));
                ui.add_space(4.0);
            }
            row(ui, item, false, None, false, &mut change);
        }
        if look.worn.is_empty() {
            notice(ui, Icon::Shirt, "Nothing on", "Pick something from the tabs above.");
        }

        match change {
            None => {}
            Some(Change::TakeOff(item)) => acts.push(Action::ToggleWorn(item)),
            Some(Change::TakeAllOff(ids)) => {
                self.dress(click_step(ui), |look| ids.iter().for_each(|id| wardrobe::take_off(look, *id)));
            }
            Some(Change::Move(id, outwards)) => {
                self.dress(click_step(ui), |look| wardrobe::move_layer(look, id, outwards));
            }
            Some(Change::ShowSliders(id)) => {
                self.avatar_fitting = Some(id).filter(|id| self.avatar_fitting != Some(*id));
            }
            Some(Change::Fit(id, fit)) => self.dress(id, |look| {
                if let Some(item) = look.worn.iter_mut().find(|a| a.id == id) {
                    fit.put_on(item);
                }
            }),
        }
    }

    /// Puts on something by its number or link.
    fn dressing_find(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let id = wardrobe::asset_id_in(&self.avatar_item_id);
        // For the app this is a click on the item, which would take it off.
        let worn = id.zip(self.wardrobe.look.as_ref()).is_some_and(|(id, look)| wardrobe::wears(look, id));
        let busy = self.avatar_item_loading;
        let ready = id.filter(|_| !worn && !busy);
        let entered = entry(ui, &mut self.avatar_item_id, "Link or number of an item you own", |ui| {
            let word = if busy { "Finding" } else { "Wear" };
            let wear = ui.add_enabled_ui(ready.is_some(), |ui| pill(ui, None, word, Fill::Primary, 34.0)).inner;
            if worn { wear.on_disabled_hover_text("You have this on already") } else { wear }.clicked()
        });
        if let Some(id) = ready.filter(|_| entered) {
            acts.push(Action::WearItem(id));
        }
    }
}

/// The layers as they are listed: what everybody sees first.
fn outside_in(look: &AvatarLook) -> Vec<&Wearable> {
    let find = |id: u64| look.worn.iter().find(|a| a.id == id);
    wardrobe::layers(look).into_iter().rev().filter_map(find).collect()
}

fn group(ui: &mut Ui, title: &str, items: &[&Wearable], most: usize, change: &mut Option<Change>) {
    ui.add_space(20.0);
    headed(ui, &format!("{title}  {}", items.len()), 16.0, |ui| {
        if pill(ui, None, "Take all off", Fill::Plain, 30.0).clicked() {
            *change = Some(Change::TakeAllOff(items.iter().map(|a| a.id).collect()));
        }
    });
    if items.len() > most {
        hint(ui, format!("Others see the {most} you put on first, which is all Roblox allows. The rest you see here."));
        ui.add_space(4.0);
    }
}

/// `mine`: nobody but the user sees it. `layer` says whether it can go further out, and further in.
fn row(ui: &mut Ui, item: &Wearable, mine: bool, layer: Option<(bool, bool)>, open: bool, change: &mut Option<Change>) {
    let p = pal(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    ui.add_space(6.0);
    if !ui.is_rect_visible(rect) {
        return;
    }
    ui.painter().rect_filled(rect, 16, p.inside.tile);
    let picture = Rect::from_min_size(rect.min + Vec2::splat(6.0), Vec2::splat(PICTURE));
    ui.painter().rect_filled(picture, 11, p.inside.waiting);
    paint_remote(ui, Some(&item.picture), picture, 11);

    let side = egui::UiBuilder::new().id_salt(("worn", item.id)).max_rect(rect.shrink2(vec2(10.0, 0.0)));
    let mut side = ui.new_child(side.layout(Layout::right_to_left(Align::Center)));
    side.spacing_mut().item_spacing.x = 6.0;
    if icon_button(&mut side, Icon::Close, 32.0, "Take off").clicked() {
        *change = Some(Change::TakeOff(item.clone()));
    }
    if let Some((out, further_in)) = layer {
        for (icon, tip, able, outwards) in [
            (Icon::Down, "Wear further in", further_in, false),
            (Icon::Up, "Wear further out", out, true),
        ] {
            if side.add_enabled_ui(able, |ui| icon_button(ui, icon, 32.0, tip)).inner.clicked() {
                *change = Some(Change::Move(item.id, outwards));
            }
        }
    }
    if wardrobe::is_adjustable(item.kind.id) {
        let word = if Fit::of(item) == Fit::default() { "Adjust" } else { "Adjusted" };
        let fill = if open { Fill::Primary } else { Fill::Glass };
        if pill(&mut side, Some(Icon::Sliders), word, fill, 32.0).clicked() {
            *change = Some(Change::ShowSliders(item.id));
        }
    }

    let x = picture.right() + 12.0;
    let room = side.min_rect().left() - 10.0 - x;
    let used = line(ui, pos2(x, rect.top() + 10.0), &item.name, bold(13.5), p.text, room);
    let kind = wardrobe::kind_label(&item.kind.name);
    let (kind, color) = if mine { (format!("{kind}, only you see it"), ORANGE) } else { (kind, p.muted) };
    line(ui, pos2(x, rect.top() + 30.0), &kind, FontId::proportional(12.0), color, room);
    if used > room - 12.0 {
        let words = Rect::from_min_size(pos2(x, rect.top()), vec2(room, ROW_H));
        ui.interact(words, ui.scope_id().with(("whole name", item.id)), Sense::hover()).on_hover_text(&item.name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::page_avatar::tests::{frames, item, look};

    #[test]
    fn layers_are_listed_from_the_outside() {
        // Trousers, shirt and jacket: that is how they lie on the body.
        let look = look(&[(1, 66), (2, 65), (3, 67), (4, 8)]);
        assert_eq!(wardrobe::layers(&look), [1, 2, 3]);
        assert_eq!(outside_in(&look).iter().map(|a| a.id).collect::<Vec<_>>(), [3, 2, 1]);
    }

    #[test]
    fn a_row_fits_beside_the_avatar_in_the_smallest_window() {
        let jacket = Wearable { name: "A name that goes on and on and never seems to end".to_owned(), ..item(1, 67) };
        let mut hat = Wearable { name: jacket.name.clone(), ..item(2, 8) };
        Fit { position: [0.1; 3], ..Default::default() }.put_on(&mut hat);
        frames(vec2(368.0, 900.0), |ui| {
            row(ui, &jacket, false, Some((true, false)), false, &mut None);
            row(ui, &hat, true, None, true, &mut None);
            assert!(ui.min_size().x <= 368.1, "{}", ui.min_size());
        });
    }
}
