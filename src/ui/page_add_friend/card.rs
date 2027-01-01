// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The cards people are shown on, and the grid they stand in.

use std::ops::Range;

use eframe::egui::{self, vec2, Color32, Label, Rangef, Rect, RichText, Sense, Stroke, Ui, UiBuilder, Vec2};

use super::friends_card;
use crate::app::DxmApp;
use crate::theme::{accent_color, bold, pal, GREEN};
use crate::types::{Action, Doing, Player, SocialTab};
use crate::ui::icons::Icon;
use crate::ui::people::{cut, face, presence, ring, tinted, word, Relation};
use crate::ui::widgets::{at_end, lit, muted, named, pill, verified_mark, Fill};

const GAP: f32 = 12.0;
/// A card has at least this much width if the window does.
const CARD_W: f32 = 298.0;
const MARGIN: i8 = 13;
const FACE: f32 = 56.0;
const BUTTON: f32 = 28.0;
const CARD_H: f32 = MARGIN as f32 * 2.0 + FACE + 12.0 + BUTTON;
const PITCH: f32 = CARD_H + GAP;

/// What the left side of a card offers.
#[derive(PartialEq, Debug)]
enum Offer {
    /// Yes or no to a request, in the list of requests.
    Answer,
    Accept,
    Join(u64),
    Friends,
    You,
    Sent,
    Add,
}

/// `tab` is the list the card is in, or `None` for a search result.
fn offer(tab: Option<SocialTab>, user: &Player, relation: Relation) -> Offer {
    match (tab, relation) {
        (Some(SocialTab::Requests), _) => Offer::Answer,
        (Some(SocialTab::Friends), _) => match user.now.place {
            Some(place) if user.now.doing == Doing::Playing => Offer::Join(place),
            _ => Offer::Friends,
        },
        (_, Relation::Me) => Offer::You,
        (_, Relation::Friend) => Offer::Friends,
        (_, Relation::AskedUs) => Offer::Accept,
        (_, Relation::Asked) => Offer::Sent,
        (_, Relation::Stranger) => Offer::Add,
    }
}

/// How many cards stand side by side, and how wide each one is.
fn columns(width: f32) -> (usize, f32) {
    let n = ((width + GAP) / (CARD_W + GAP)).floor().max(1.0);
    (n as usize, (width - GAP * (n - 1.0)) / n)
}

/// The rows that can be seen when the first one starts at `top`.
fn rows_in(seen: Rangef, top: f32, rows: usize) -> Range<usize> {
    let row = |y: f32| ((y - top) / PITCH).max(0.0) as usize;
    let end = if seen.max > top { (row(seen.max) + 1).min(rows) } else { 0 };
    row(seen.min).min(end)..end
}

fn playing(place: &str) -> String {
    format!("Playing {}", if place.is_empty() { "Game" } else { place })
}

impl DxmApp {
    /// There can be hundreds, so only the rows on screen are drawn.
    pub(super) fn people(&self, ui: &mut Ui, list: &[Player], tab: Option<SocialTab>, acts: &mut Vec<Action>) {
        let (cols, width) = columns(ui.available_width());
        let rows = list.len().div_ceil(cols);
        let height = (rows as f32 * PITCH - GAP).max(0.0);
        let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        // The page slides up a little when it opens.
        let seen = ui.clip_rect().y_range().expand(20.0);
        for row in rows_in(seen, all.top(), rows) {
            for (col, user) in list.iter().skip(row * cols).take(cols).enumerate() {
                let at = all.min + vec2(col as f32 * (width + GAP), row as f32 * PITCH);
                let place = Rect::from_min_size(at, vec2(width, CARD_H));
                self.person(&mut ui.new_child(UiBuilder::new().id_salt(user.id).max_rect(place)), user, tab, acts);
            }
        }
    }

    fn person(&self, ui: &mut Ui, user: &Player, tab: Option<SocialTab>, acts: &mut Vec<Action>) {
        let p = pal(ui);
        let name = user.names.best();
        let mut open = false;
        friends_card(ui, MARGIN, |ui| {
            // Rows are as high as what is in them, not as high as a button.
            ui.spacing_mut().interact_size.y = 0.0;
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let (spot, pic) = ui.allocate_exact_size(Vec2::splat(FACE), Sense::click());
                face(ui, spot.center(), FACE, &user.face, name);
                let pic = named(pic, egui::Role::Button, &format!("Profile of {name}"));
                let edge = if lit(&pic) { accent_color(ui) } else { p.friends.line };
                ring(ui, spot.center(), FACE, Stroke::new(1.5, edge));
                open |= pic.on_hover_text("View profile").clicked();
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(5.0, 3.0);
                    ui.add_space(3.0);
                    let room = ui.available_width();
                    ui.horizontal(|ui| {
                        let text = Label::new(RichText::new(name).font(bold(14.5))).sense(Sense::CLICK);
                        let mark = if user.verified { 23.0 } else { 0.0 };
                        open |= cut(ui, room - mark, text).on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
                        if user.verified {
                            verified_mark(ui, "Account", 14.0);
                        }
                    });
                    cut(ui, room, Label::new(muted(ui, format!("@{}", user.names.user), 12.0)));
                    ui.horizontal(|ui| {
                        let (color, text) = presence(user, playing);
                        let color = color.unwrap_or(p.muted);
                        let (dot, _) = ui.allocate_exact_size(vec2(8.0, 12.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 3.5, color);
                        cut(ui, room - 13.0, Label::new(RichText::new(text).size(11.0).color(color)));
                    });
                });
            });
            let left = ui.max_rect().bottom() - BUTTON - ui.cursor().top();
            ui.add_space(left.max(0.0));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                self.offer_button(ui, user, tab, acts);
                at_end(ui, |ui| {
                    let label = if tab == Some(SocialTab::Requests) { "Profile" } else { "View Profile" };
                    open |= pill(ui, None, label, Fill::Glass, BUTTON).clicked();
                });
            });
        });
        if open {
            acts.push(Action::OpenFriend(user.clone()));
        }
    }

    fn offer_button(&self, ui: &mut Ui, user: &Player, tab: Option<SocialTab>, acts: &mut Vec<Action>) {
        let p = pal(ui);
        let size = vec2(0.0, BUTTON);
        let offer = offer(tab, user, self.relation_to(user.id));
        match offer {
            Offer::Answer | Offer::Accept => {
                let busy = self.social_responding.contains(&user.id);
                ui.add_enabled_ui(!busy, |ui| {
                    ui.horizontal(|ui| {
                        if tinted(ui, None, if busy { "Saving..." } else { "Accept" }, p.accent.fill, size).clicked() {
                            acts.push(Action::AcceptFriendRequest(user.id, user.names.user.clone()));
                        }
                        if offer == Offer::Answer && pill(ui, None, "Decline", Fill::Glass, BUTTON).clicked() {
                            acts.push(Action::DeclineFriendRequest(user.id, user.names.user.clone()));
                        }
                    });
                });
            }
            Offer::Join(place) => {
                if tinted(ui, Some(Icon::Play), "Join", p.accent.fill, size).clicked() {
                    acts.push(Action::JoinPlace(place));
                }
            }
            Offer::Friends => word(ui, Some(Icon::Check), "Friends", GREEN, Color32::TRANSPARENT, BUTTON),
            Offer::You => word(ui, None, "You", p.muted, Color32::TRANSPARENT, BUTTON),
            Offer::Sent => word(ui, Some(Icon::Check), "Request Sent", GREEN, p.inside.tile, BUTTON),
            Offer::Add => {
                if tinted(ui, Some(Icon::Plus), "Add Friend", p.accent.fill, size).clicked() {
                    acts.push(Action::SendFriendRequest(user.id, user.names.user.clone()));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Now;

    #[test]
    fn cards_fill_the_width() {
        for (width, cols, card) in [
            (940.0, 3, 305.333),
            (918.0, 3, 298.0),
            (917.0, 2, 452.5),
            (740.0, 2, 364.0),
            (720.0, 2, 354.0),
            (608.0, 2, 298.0),
            (607.0, 1, 607.0),
            (100.0, 1, 100.0),
        ] {
            let (n, w) = columns(width);
            assert!(n == cols && (w - card).abs() < 0.01, "{width}: {n} of {w}");
        }
    }

    #[test]
    fn only_rows_on_screen_are_drawn() {
        let seen = |min, max| rows_in(Rangef::new(min, max), 100.0, 50);
        assert_eq!(seen(0.0, 99.0), 0..0, "the grid starts further down");
        assert_eq!(seen(0.0, 101.0), 0..1);
        assert_eq!(seen(0.0, 100.0 + PITCH * 2.5), 0..3);
        assert_eq!(seen(100.0 + PITCH * 3.5, 100.0 + PITCH * 5.5), 3..6);
        assert_eq!(seen(100.0 + PITCH * 49.5, 1e6), 49..50);
        assert!(seen(100.0 + PITCH * 60.0, 1e6).is_empty());
        assert_eq!(rows_in(Rangef::new(0.0, 500.0), 100.0, 0), 0..0);
    }

    #[test]
    fn what_a_card_offers() {
        let user = |doing, place| Player { now: Now { doing, place, ..Default::default() }, ..Default::default() };
        let (idle, in_game) = (user(Doing::Offline, None), user(Doing::Playing, Some(1818)));
        for (relation, want) in [
            (Relation::Me, Offer::You),
            (Relation::Friend, Offer::Friends),
            (Relation::AskedUs, Offer::Accept),
            (Relation::Asked, Offer::Sent),
            (Relation::Stranger, Offer::Add),
        ] {
            for tab in [None, Some(SocialTab::Followers), Some(SocialTab::Following)] {
                assert_eq!(offer(tab, &in_game, relation), want);
            }
            assert_eq!(offer(Some(SocialTab::Requests), &idle, relation), Offer::Answer);
        }
        let friend = |u: &Player| offer(Some(SocialTab::Friends), u, Relation::Friend);
        assert_eq!(friend(&in_game), Offer::Join(1818));
        assert_eq!(friend(&user(Doing::Playing, None)), Offer::Friends);
        assert_eq!(friend(&user(Doing::Online, Some(1818))), Offer::Friends);
    }

    #[test]
    fn a_game_with_and_without_a_name() {
        assert_eq!([playing("Kite Hill"), playing("")], ["Playing Kite Hill", "Playing Game"]);
    }
}
