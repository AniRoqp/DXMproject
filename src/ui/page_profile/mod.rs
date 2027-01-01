// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The profile page, one's own and other people's.

mod header;
mod shelf;

use eframe::egui::{self, vec2, Color32, Label, RichText, Sense, Ui};

use crate::app::DxmApp;
use crate::theme::{bold, card_frame_of, compact, pal, GREEN};
use crate::types::{Action, Game, Page, Player, Profile};
use crate::ui::icons::Icon;
use crate::ui::people::{back_button, column, cut, failure, nothing, tinted, waiting, way_back};
use crate::ui::shell::arrive;
use crate::ui::widgets::{at_end, muted, picture, Cards};

const WIDTH: f32 = 980.0;
/// Roblox is never asked for more favourites, badges or creations than this.
const MOST: usize = 12;

impl DxmApp {
    pub fn page_my_profile(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let first = acts.len();
        column(ui, WIDTH, |ui| self.my_profile_states(ui, acts));
        self.demo_stays_offline(acts, first);
    }

    pub fn page_friend(&mut self, ui: &mut Ui, user: &Player, acts: &mut Vec<Action>) {
        let first = acts.len();
        column(ui, WIDTH, |ui| {
            back_button(ui, way_back(&self.back, &Page::Friend(user.clone()), Page::AddFriend), acts);
            ui.add_space(6.0);
            // A search finds the own account as well.
            if self.me.as_ref().is_some_and(|m| m.player.id == user.id) {
                return self.my_profile_states(ui, acts);
            }
            // The profile is moved out while it is drawn, so that the page can change the rest.
            if let Some(profile) = self.friend_profile.take_if(|p| p.player.id == user.id) {
                self.profile(ui, &profile, false, acts);
                self.friend_profile = Some(profile);
                return;
            }
            ui.add_space(40.0);
            match &self.friend_err {
                Some(e) if !self.friend_loading => card(ui, |ui| {
                    if failure(ui, &format!("This profile could not be loaded: {e}"), &["Retry"]).is_some() {
                        acts.push(Action::OpenFriend(user.clone()));
                    }
                }),
                _ => {
                    // The page was left and opened again while its answer was under way.
                    if !self.friend_loading {
                        acts.push(Action::OpenFriend(user.clone()));
                    }
                    waiting(ui, &format!("Loading the profile of {}...", user.names.best()));
                }
            }
        });
        self.demo_stays_offline(acts, first);
    }

    fn my_profile_states(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        if let Some(profile) = self.my_profile.take() {
            self.profile(ui, &profile, true, acts);
            self.my_profile = Some(profile);
            return;
        }
        // Asking clears the error, so after a failure only the button asks again.
        if !self.my_profile_loading && self.my_profile_err.is_none() {
            self.ensure_my_profile_loaded();
        }
        ui.add_space(70.0);
        if self.my_profile_loading {
            waiting(ui, "Loading your profile...");
        } else if let Some(e) = &self.my_profile_err {
            card(ui, |ui| {
                if failure(ui, &format!("Your profile could not be loaded: {e}"), &["Retry"]).is_some() {
                    acts.push(Action::RefreshMyProfile);
                }
            });
        } else {
            nothing(ui, "There is no profile yet", "It shows up as soon as Roblox says who you are.");
        }
    }

    fn profile(&mut self, ui: &mut Ui, who: &Profile, own: bool, acts: &mut Vec<Action>) {
        arrive(ui, 0, |ui| self.profile_header(ui, who, own, acts));
        if let Some(game) = &who.games.playing {
            arrive(ui, 1, |ui| {
                heading(ui, Some(GREEN), "Currently Playing", String::new());
                self.playing_card(ui, game, who.player.now.place, acts);
            });
        }
        arrive(ui, 2, |ui| {
            let worn = &who.worn;
            heading(ui, None, "Currently Wearing", if worn.is_empty() { String::new() } else { worn.len().to_string() });
            if worn.is_empty() {
                empty(ui, "No items to see here");
            } else {
                shelf::worn(ui, worn, acts);
            }
        });
        arrive(ui, 3, |ui| {
            heading(ui, None, "Favorites", count(who.games.liked.len()));
            if who.games.liked.is_empty() {
                empty(ui, "No public favorites to see here");
            } else {
                Cards::of(self).grid(ui, &who.games.liked, acts);
            }
        });
        arrive(ui, 4, |ui| {
            heading(ui, None, "Badges", count(who.badges.len()));
            if who.badges.is_empty() {
                empty(ui, "No public badges to see here");
            } else {
                shelf::badges(ui, &who.badges, acts);
            }
        });
        if !who.games.made.is_empty() {
            arrive(ui, 5, |ui| {
                heading(ui, None, "Creations", count(who.games.made.len()));
                Cards::of(self).grid(ui, &who.games.made, acts);
            });
        }
        ui.add_space(28.0);
    }

    fn playing_card(&self, ui: &mut Ui, game: &Game, place: Option<u64>, acts: &mut Vec<Action>) {
        const JOIN: egui::Vec2 = vec2(92.0, 36.0);
        let p = pal(ui);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                let image = picture(ui, self.covers.wide.get(&game.universe), None, vec2(176.0, 100.0), 14);
                ui.add_space(6.0);
                let room = ui.available_width() - if place.is_some() { JOIN.x + 20.0 } else { 0.0 };
                let mut open = image.clicked();
                ui.vertical(|ui| {
                    ui.set_width(room);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let name = Label::new(RichText::new(&game.name).font(bold(16.5))).wrap().selectable(false);
                    open |= ui.add(name.sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
                    if !game.creator.name.is_empty() {
                        cut(ui, room, Label::new(muted(ui, format!("By {}", game.creator.name), 13.0)));
                    }
                    if game.playing > 0 {
                        ui.label(RichText::new(format!("{} active", compact(game.playing))).font(bold(12.5)).color(GREEN));
                    }
                });
                if open {
                    acts.push(Action::Open(game.clone()));
                }
                if let Some(place) = place {
                    at_end(ui, |ui| {
                        if tinted(ui, Some(Icon::Play), "Join", p.accent.fill, JOIN).clicked() {
                            acts.push(Action::JoinPlace(place));
                        }
                    });
                }
            });
        });
    }
}

fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let p = pal(ui);
    card_frame_of(ui, 16, p.profile).wide(ui, |ui| {
        add(ui);
    });
}

fn heading(ui: &mut Ui, dot: Option<Color32>, text: &str, count: String) {
    ui.add_space(18.0);
    ui.horizontal(|ui| {
        if let Some(color) = dot {
            let (spot, _) = ui.allocate_exact_size(vec2(8.0, 16.0), Sense::hover());
            ui.painter().circle_filled(spot.center(), 4.0, color);
        }
        ui.label(RichText::new(text).font(bold(16.5)));
        if !count.is_empty() {
            ui.label(muted(ui, count, 12.5));
        }
    });
    ui.add_space(4.0);
}

/// Hidden, really empty and failed look the same from here, so the text claims no more than that.
fn empty(ui: &mut Ui, text: &str) {
    card(ui, |ui| _ = ui.label(muted(ui, text, 13.0)));
}

fn count(n: usize) -> String {
    match n {
        0 => String::new(),
        MOST.. => format!("{MOST}+"),
        _ => n.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::count;

    #[test]
    fn a_full_list_may_go_on() {
        assert_eq!([0, 1, 11, 12].map(count), ["", "1", "11", "12+"]);
    }
}
