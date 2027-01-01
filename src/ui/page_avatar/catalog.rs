// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What there is to put on: saved outfits and characters, and the items of every other tab.

use eframe::egui::{vec2, Align, Layout, RichText, Ui, Vec2};

use super::tiles::{tiles, Face};
use super::{entry, ring};
use crate::app::DxmApp;
use crate::theme::{bold, pal, RED};
use crate::types::{Action, AvatarTab, BodyPartFilter, Outfit, OutfitFilter, Wearable};
use crate::ui::icons::Icon;
use crate::ui::widgets::*;
use crate::wardrobe;

/// The search field shares a line with the filter only if this much is left for it.
const FIELD: f32 = 200.0;

impl DxmApp {
    pub(super) fn dressing_outfits(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let filter = |app: &mut Self, ui: &mut Ui| {
            let now = OutfitFilter::ALL.iter().position(|f| *f == app.avatar_outfit_filter).unwrap_or(0);
            if let Some(i) = segmented(ui, &OutfitFilter::ALL.map(OutfitFilter::label), now) {
                app.avatar_outfit_filter = OutfitFilter::ALL[i];
            }
            let room = ui.available_width();
            text_box(ui, &mut app.avatar_search, "Find an outfit", room);
        };
        if ui.available_width() >= 240.0 + FIELD {
            ui.horizontal(|ui| filter(self, ui));
        } else {
            ui.vertical(|ui| filter(self, ui));
        }
        self.dressing_rename(ui, acts);
        ui.add_space(6.0);

        if let Some(e) = &self.avatar_outfits_err {
            notice(ui, Icon::Close, "Could not load outfits", e);
        }
        let find = Find::new(&self.avatar_search);
        let all = self.avatar_outfits.as_ref().map_or(&[][..], |known| &known.items);
        let shown: Vec<&Outfit> =
            all.iter().filter(|o| belongs(self.avatar_outfit_filter, o) && find.hits(&o.name)).collect();
        let mut rename = None;
        tiles(
            ui,
            &shown,
            |o| Face {
                picture: &o.picture,
                name: &o.name,
                about: if o.own { "Saved outfit" } else { "Character" }.to_owned(),
                marked: false,
            },
            |o, resp| {
                resp.context_menu(|ui| {
                    if let Some(wish) = outfit_menu(ui, o) {
                        ui.close();
                        match wish {
                            Wish::Do(action) => acts.push(action),
                            Wish::Rename => rename = Some((o.id, o.name.clone())),
                        }
                    }
                });
                if resp.on_hover_text("Click to wear it, right-click for more").clicked() {
                    acts.push(Action::WearOutfit((*o).clone()));
                }
            },
        );

        let end = End {
            loading: self.avatar_outfits_loading,
            failed: self.avatar_outfits_err.is_some(),
            more: self.avatar_outfits.as_ref().is_some_and(|known| known.next.is_some()),
            shown: shown.len(),
        };
        let about = match find.is_empty() {
            true => "\"Save outfit\" keeps what you have on now.",
            false => "None of those loaded so far has that in its name.",
        };
        if end.show(ui, "No outfits here", about) {
            acts.push(Action::LoadMoreAvatarTab(AvatarTab::Outfits));
        }
        if rename.is_some() {
            self.avatar_renaming = rename;
        }
    }

    fn dressing_rename(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let Some((id, name)) = &mut self.avatar_renaming else { return };
        let (mut cancel, ready) = (false, !name.trim().is_empty());
        let entered = entry(ui, name, "New name", |ui| {
            cancel = pill(ui, None, "Cancel", Fill::Glass, 34.0).clicked();
            ui.add_enabled_ui(ready, |ui| pill(ui, None, "Rename", Fill::Primary, 34.0)).inner.clicked()
        });
        // Looked up among all outfits: the search may be hiding it by now.
        let outfit = self.avatar_outfits.iter().flat_map(|known| &known.items).find(|o| o.id == *id);
        if let Some(outfit) = outfit.filter(|_| entered && ready && !cancel) {
            acts.push(Action::RenameOutfit(outfit.clone(), name.trim().to_owned()));
            cancel = true;
        }
        if cancel || outfit.is_none() {
            self.avatar_renaming = None;
        }
    }

    /// Every tab that shows what the user owns of some kind.
    pub(super) fn dressing_items(&mut self, ui: &mut Ui, tab: AvatarTab, acts: &mut Vec<Action>) {
        if tab == AvatarTab::BodyParts {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                for part in BodyPartFilter::ALL {
                    if chip(ui, part.label(), self.avatar_body_part_filter == part).clicked() {
                        self.avatar_body_part_filter = part;
                    }
                }
            });
            ui.add_space(4.0);
        }
        let mut again = false;
        entry(ui, &mut self.avatar_search, "Find in your items", |ui| {
            again = icon_button(ui, Icon::Refresh, 34.0, "Load them again").clicked();
            false
        });
        ui.add_space(6.0);

        let p = pal(ui);
        let find = Find::new(&self.avatar_search);
        let known = self.avatar_items.get(&tab);
        let all = known.map_or(&[][..], |known| &known.items);
        let part = |a: &Wearable| tab != AvatarTab::BodyParts || self.avatar_body_part_filter.matches(&a.kind);
        let shown: Vec<_> = all.iter().filter(|a| part(a) && find.hits(&a.name)).collect();
        let look = self.wardrobe.look.as_ref();
        let worn = |id| look.is_some_and(|look| wardrobe::wears(look, id));
        tiles(
            ui,
            &shown,
            |a| Face {
                picture: &a.picture,
                name: &a.name,
                about: wardrobe::kind_label(&a.kind.name),
                marked: worn(a.id),
            },
            |a, resp| {
                let resp = resp.on_hover_ui(|ui| {
                    ui.label(RichText::new(&a.name).font(bold(13.0)));
                    if !a.creator.name.is_empty() {
                        ui.label(RichText::new(format!("by {}", a.creator.name)).color(p.muted));
                    }
                    ui.label(if worn(a.id) { "Click to take it off" } else { "Click to put it on" });
                });
                if resp.clicked() {
                    acts.push(Action::ToggleWorn((*a).clone()));
                }
            },
        );

        let more = known.is_some_and(|known| known.next.is_some());
        let loading = self.avatar_items_loading == Some(tab);
        let err = self.avatar_items_err.as_ref().filter(|_| !loading);
        if let Some(e) = err {
            notice(ui, Icon::Close, "Could not load your items", e);
        }
        let about = match find.is_empty() {
            true => "You don't own anything of this kind yet.",
            false => "None of those loaded so far has that in its name.",
        };
        let end = End { loading, failed: err.is_some(), more, shown: shown.len() };
        if end.show(ui, "Nothing here", about) {
            acts.push(Action::LoadMoreAvatarTab(tab));
        } else if again {
            acts.push(Action::RefreshAvatarTab(tab));
        }
    }
}

/// Looks for the searched words in names, whatever their case.
struct Find(String);

impl Find {
    fn new(text: &str) -> Self {
        Self(text.trim().to_lowercase())
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn hits(&self, name: &str) -> bool {
        self.is_empty() || name.to_lowercase().contains(&self.0)
    }
}

fn belongs(filter: OutfitFilter, o: &Outfit) -> bool {
    match filter {
        OutfitFilter::All => true,
        OutfitFilter::Saved => o.own,
        OutfitFilter::Characters => !o.own,
    }
}

enum Wish {
    Do(Action),
    Rename,
}

fn outfit_menu(ui: &mut Ui, o: &Outfit) -> Option<Wish> {
    let mut wish = None;
    if ui.button("Wear").clicked() {
        wish = Some(Wish::Do(Action::WearOutfit(o.clone())));
    }
    if o.own {
        if ui.button("Replace with what I wear now").clicked() {
            wish = Some(Wish::Do(Action::OverwriteOutfit(o.clone())));
        }
        if ui.button("Rename").clicked() {
            wish = Some(Wish::Rename);
        }
        ui.menu_button(RichText::new("Delete").color(RED), |ui| {
            if ui.button(RichText::new("Yes, delete it for good").color(RED)).clicked() {
                wish = Some(Wish::Do(Action::DeleteOutfit(o.clone())));
            }
        });
    }
    wish
}

/// How a list of tiles ends.
struct End {
    loading: bool,
    /// The reason is on screen already.
    failed: bool,
    more: bool,
    shown: usize,
}

impl End {
    /// Returns whether more was asked for. What the filter hides may be on the next page, so that
    /// button is there even when nothing else is.
    fn show(self, ui: &mut Ui, title: &str, about: &str) -> bool {
        ui.add_space(4.0);
        if self.loading {
            ring(ui, 28.0);
            return false;
        }
        if self.shown == 0 && !self.failed {
            notice(ui, Icon::Shirt, title, about);
        }
        if !self.more {
            return false;
        }
        let row = vec2(ui.available_width(), 36.0);
        let centred = Layout::top_down(Align::Center);
        ui.allocate_ui_with_layout(row, centred, |ui| pill(ui, None, "Show more", Fill::Glass, 36.0)).inner.clicked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn searching_ignores_case_and_outer_spaces() {
        assert!(Find::new(" Cat ").hits("Black cat"));
        assert!(Find::new("").hits("Anything") && Find::new("  ").hits(""));
        assert!(Find::new("แมว").hits("หมวกแมวดำ"));
        assert!(!Find::new("dog").hits("Black cat"));
    }

    #[test]
    fn outfits_are_saved_ones_or_characters() {
        let outfit = |own| Outfit { id: 1, name: String::new(), picture: String::new(), own };
        let shown = |filter| [true, false].map(|saved| belongs(filter, &outfit(saved)));
        assert_eq!(OutfitFilter::ALL.map(shown), [[true, true], [true, false], [false, true]]);
    }
}
