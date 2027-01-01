// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What the friends page, the profiles and the notifications have in common: how somebody stands to
//! the signed-in account, what they are doing, and the small parts all three are built from.

use std::collections::HashSet;

use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Label, Pos2, Rect, Response, RichText, Sense, Stroke, Ui, Vec2};

use crate::app::{DxmApp, DEMO};
use crate::theme::{bold, lerp_color, pal, text_on, RED};
use crate::types::{Action, Doing, Page, Player, SocialTab};
use crate::ui::icons::{paint_icon, Icon};
use crate::ui::widgets::{doing_color, line, lit, loader, muted, named, paint_remote, pill, Fill};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Relation {
    Me,
    Friend,
    AskedUs,
    Asked,
    Stranger,
}

/// `asked` holds the people this program sent a request to. Requests made elsewhere aren't known.
pub fn relation(id: u64, me: Option<u64>, friends: &[Player], asked_us: &[Player], asked: &HashSet<u64>) -> Relation {
    let among = |list: &[Player]| list.iter().any(|u| u.id == id);
    if me == Some(id) {
        Relation::Me
    } else if among(friends) {
        Relation::Friend
    } else if among(asked_us) {
        Relation::AskedUs
    } else if asked.contains(&id) {
        Relation::Asked
    } else {
        Relation::Stranger
    }
}

impl DxmApp {
    pub fn relation_to(&self, id: u64) -> Relation {
        let asked_us = self.social_lists.get(&SocialTab::Requests).map_or(&[][..], |list| &list.items);
        relation(id, self.me.as_ref().map(|m| m.player.id), &self.friends, asked_us, &self.friend_sent)
    }

    /// Back to the lists on the friends page. What was typed stays.
    pub fn close_friend_search(&mut self) {
        self.friend_searched.clear();
        self.friend_searching = false;
        self.friend_search_results = None;
    }

    /// The demo belongs to nobody at Roblox and leaves the PC alone, so of the actions from `first`
    /// on it drops what would need either.
    pub fn demo_stays_offline(&mut self, acts: &mut Vec<Action>, first: usize) {
        if DEMO && drop_from(acts, first, reaches_out) {
            self.demo_refuses();
        }
    }

    pub fn demo_refuses(&mut self) {
        self.status = "The demo doesn't do that".into();
    }
}

fn drop_from<T>(list: &mut Vec<T>, first: usize, unwanted: impl Fn(&T) -> bool) -> bool {
    let (before, tail) = (list.len(), list.split_off(first.min(list.len())));
    list.extend(tail.into_iter().filter(|x| !unwanted(x)));
    list.len() < before
}

fn reaches_out(act: &Action) -> bool {
    use Action::*;
    matches!(
        act,
        SendFriendRequest(..)
            | AcceptFriendRequest(..)
            | DeclineFriendRequest(..)
            | RefreshSocialTab(_)
            | SaveBio(_)
            | JoinPlace(_)
            | KillRobloxProcesses
    )
}

/// The page behind a Back button. Only one is remembered, so after a detour it can be the very page
/// one is on; `or` is used then.
pub fn way_back(back: &Page, here: &Page, or: Page) -> Page {
    let same = match (back, here) {
        (Page::Friend(a), Page::Friend(b)) => a.id == b.id,
        _ => back == here,
    };
    if same { or } else { back.clone() }
}

fn initial(name: &str) -> String {
    name.trim().chars().next().unwrap_or('?').to_string()
}

/// Colour and words for what somebody is doing; offline has no colour. Every page words being in a
/// game its own way, and gets the name of the place for it, which may be empty.
pub fn presence(user: &Player, in_game: impl Fn(&str) -> String) -> (Option<Color32>, String) {
    let words = match user.now.doing {
        Doing::Online => "Online".into(),
        Doing::Playing => in_game(user.now.at.trim()),
        Doing::Building => "In Studio".into(),
        Doing::Offline => "Offline".into(),
    };
    (doing_color(user.now.doing), words)
}

/// Everything on a page sits in one column in the middle of it.
pub fn column(ui: &mut Ui, widest: f32, add: impl FnOnce(&mut Ui)) {
    let width = ui.available_width().min(widest);
    let side = (ui.available_width() - width) * 0.5;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(side);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.set_width(width);
            add(ui);
        });
    });
}

pub fn back_button(ui: &mut Ui, to: Page, acts: &mut Vec<Action>) {
    if pill(ui, Some(Icon::Back), "Back", Fill::Glass, 36.0).clicked() {
        acts.push(Action::Go(to));
    }
}

/// A round picture. The first letter of the name stands there until it arrives, or if there is none.
pub fn face(ui: &Ui, center: Pos2, size: f32, url: &String, name: &str) {
    let p = pal(ui);
    ui.painter().circle_filled(center, size * 0.5, p.inside.waiting);
    if url.is_empty() {
        ui.painter().text(center, Align2::CENTER_CENTER, initial(name), bold(size * 0.285), p.muted);
    }
    paint_remote(ui, Some(url), Rect::from_center_size(center, Vec2::splat(size)), (size * 0.5) as u8);
}

pub fn text_width(ui: &Ui, text: &str, font: FontId) -> f32 {
    ui.painter().layout_no_wrap(text.to_owned(), font, Color32::WHITE).size().x
}

/// One line that ends in an ellipsis where the room does. All of it shows on hover then.
pub fn cut(ui: &mut Ui, width: f32, text: Label) -> Response {
    ui.scope(|ui| {
        ui.set_max_width(width.max(1.0));
        ui.add(text.truncate().selectable(false))
    })
    .inner
}

fn pill_text(height: f32) -> f32 {
    (height * 0.38).clamp(12.0, 16.0)
}

/// How wide `pill`, `tinted` and `word` come out, for lines that have to share their room.
pub fn pill_width(ui: &Ui, icon: bool, label: &str, height: f32) -> f32 {
    let size = pill_text(height);
    text_width(ui, label, bold(size)) + height * 0.84 + if icon { size + 11.0 } else { 0.0 }
}

/// Icon and text of a pill, in the middle of `rect`.
fn pill_content(ui: &Ui, rect: Rect, icon: Option<Icon>, label: &str, ink: Color32) {
    let size = pill_text(rect.height());
    let text = ui.painter().layout_no_wrap(label.to_owned(), bold(size), ink);
    let lead = if icon.is_some() { size + 11.0 } else { 0.0 };
    let left = rect.center().x - (lead + text.size().x) * 0.5;
    if let Some(icon) = icon {
        paint_icon(ui, icon, pos2(left + (size + 5.0) * 0.5, rect.center().y), size + 5.0, ink);
    }
    ui.painter().galley(pos2(left + lead, rect.center().y - text.size().y * 0.5), text, ink);
}

/// A `pill` in a plain colour that means something. `size` is its height and smallest width.
pub fn tinted(ui: &mut Ui, icon: Option<Icon>, label: &str, fill: Color32, size: Vec2) -> Response {
    let width = pill_width(ui, icon.is_some(), label, size.y).max(size.x);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, size.y), Sense::click());
    let resp = named(resp, egui::Role::Button, label);
    if ui.is_rect_visible(rect) {
        let face = rect.shrink(if resp.is_pointer_button_down_on() { 1.0 } else { 0.0 });
        let shade = if lit(&resp) { lerp_color(fill, Color32::WHITE, 0.16) } else { fill };
        ui.painter().rect_filled(face, size.y * 0.5, shade);
        pill_content(ui, rect, icon, label, text_on(fill));
    }
    resp
}

/// How things stand, said where a button would be otherwise. Without a `back` it starts at the edge.
pub fn word(ui: &mut Ui, icon: Option<Icon>, label: &str, ink: Color32, back: Color32, height: f32) {
    let bare = if back == Color32::TRANSPARENT { height * 0.84 } else { 0.0 };
    let width = pill_width(ui, icon.is_some(), label, height) - bare;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, label));
    ui.painter().rect_filled(rect, height * 0.5, back);
    pill_content(ui, rect, icon, label, ink);
}

/// A small ring and what is being waited for, in the middle of the line.
pub fn waiting(ui: &mut Ui, text: &str) {
    const RING: f32 = 16.0;
    const LEAD: f32 = RING + 10.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
    let font = FontId::proportional(13.0);
    let room = rect.width() - LEAD;
    let left = rect.center().x - (LEAD + text_width(ui, text, font.clone()).min(room)) * 0.5;
    let ring = Rect::from_min_size(pos2(left, rect.center().y - RING * 0.5), Vec2::splat(RING));
    loader(&mut ui.new_child(egui::UiBuilder::new().id_salt("ring").max_rect(ring)), RING);
    line(ui, pos2(left + LEAD, rect.center().y - 8.0), text, font, pal(ui).muted, room);
}

/// An answer that is empty: what there isn't, and what would change that.
pub fn nothing(ui: &mut Ui, title: &str, hint: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(6.0);
        ui.label(RichText::new(title).font(bold(15.0)));
        ui.add_space(2.0);
        ui.label(muted(ui, hint, 12.5));
        ui.add_space(6.0);
    });
}

/// What went wrong, and what can be done about it. Returns the button that was pressed.
pub fn failure(ui: &mut Ui, text: &str, buttons: &[&str]) -> Option<usize> {
    let mut pressed = None;
    ui.vertical(|ui| {
        ui.label(RichText::new(text).color(RED));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for (i, label) in buttons.iter().enumerate() {
                if pill(ui, None, label, Fill::Glass, 30.0).clicked() {
                    pressed = Some(i);
                }
            }
        });
    });
    pressed
}

pub fn ring(ui: &Ui, center: Pos2, size: f32, edge: Stroke) {
    ui.painter().circle_stroke(center, (size - edge.width) * 0.5, edge);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{BLUE, GREEN, ORANGE};
    use crate::types::Now;
    use crate::ui::widgets::bench::{find, Bench};

    fn user(id: u64, doing: Doing, at: &str) -> Player {
        Player { id, now: Now { doing, at: at.into(), place: None }, ..Default::default() }
    }

    #[test]
    fn the_closest_relation_wins() {
        let list = |ids: &[u64]| ids.iter().map(|id| user(*id, Doing::Offline, "")).collect::<Vec<_>>();
        let (friends, asked_us) = (list(&[1, 2]), list(&[1, 2, 3]));
        let asked = HashSet::from([1, 2, 3, 4]);
        let to = |id| relation(id, Some(1), &friends, &asked_us, &asked);
        let want = [Relation::Me, Relation::Friend, Relation::AskedUs, Relation::Asked, Relation::Stranger];
        assert_eq!([1, 2, 3, 4, 5].map(to), want);
        assert_eq!(relation(1, None, &friends, &[], &asked), Relation::Friend, "the own account isn't known yet");
    }

    #[test]
    fn presence_in_colour_and_words() {
        let say = |place: &str| if place.is_empty() { "a game".into() } else { format!("at {place}") };
        for (doing, place, color, words) in [
            (Doing::Online, "", Some(BLUE), "Online"),
            (Doing::Playing, "Kite Hill", Some(GREEN), "at Kite Hill"),
            (Doing::Playing, " ", Some(GREEN), "a game"),
            (Doing::Building, "Kite Hill", Some(ORANGE), "In Studio"),
            (Doing::Offline, "", None, "Offline"),
            (Doing::Offline, "Website", None, "Offline"),
        ] {
            assert_eq!(presence(&user(1, doing, place), say), (color, words.to_owned()));
        }
    }

    #[test]
    fn all_pills_have_one_size() {
        Bench::new(800.0, 300.0).frame(vec![], |ui| {
            for (icon, label, height) in [(None, "Accept", 28.0), (Some(Icon::Play), "Join", 36.0), (Some(Icon::Check), "ก้องภพ", 48.0)] {
                let want = vec2(pill_width(ui, icon.is_some(), label, height), height);
                for size in [
                    pill(ui, icon, label, Fill::Glass, height).rect.size(),
                    tinted(ui, icon, label, BLUE, vec2(0.0, height)).rect.size(),
                    ui.scope(|ui| word(ui, icon, label, GREEN, BLUE, height)).response.rect.size(),
                ] {
                    assert!((size - want).length() < 0.1, "{label}: {size} for {want}");
                }
            }
        });
    }

    #[test]
    fn a_failure_tells_which_button_was_pressed() {
        let text = "HTTP 503, and a good deal more than anybody wants to read about it. ".repeat(4);
        for width in [1200.0, 760.0] {
            let mut bench = Bench::new(width, 400.0);
            let mut pressed = vec![];
            let mut draw = |ui: &mut Ui| {
                pressed.extend(failure(ui, &text, &["Retry", "Back to Lists"]));
                waiting(ui, &text);
                nothing(ui, "Nobody here", &text);
                assert!(ui.min_rect().right() <= width, "wider than the page");
            };
            let out = bench.frame(vec![], &mut draw);
            for label in ["Retry", "Back to Lists"] {
                bench.click(find(&out, label).center(), &mut draw);
            }
            assert_eq!(pressed, [0, 1]);
        }
    }

    #[test]
    fn a_name_has_a_first_letter() {
        assert_eq!(["Lea", "", " ", "ก้อง"].map(initial), ["L", "?", "?", "ก"]);
    }

    #[test]
    fn back_never_leads_to_the_open_page() {
        let here = Page::Friend(user(7, Doing::Playing, "Kite Hill"));
        let seen_earlier = Page::Friend(user(7, Doing::Offline, ""));
        assert_eq!(way_back(&seen_earlier, &here, Page::AddFriend), Page::AddFriend);
        assert_eq!(way_back(&Page::Charts, &here, Page::AddFriend), Page::Charts);
        assert_eq!(way_back(&Page::AddFriend, &Page::AddFriend, Page::Home), Page::Home);
        let other = Page::Friend(user(8, Doing::Offline, ""));
        assert_eq!(way_back(&other, &here, Page::AddFriend), other);
    }

    #[test]
    fn the_demo_drops_only_what_leaves_it() {
        let mut acts =
            vec![Action::SaveBio("earlier, not ours".into()), Action::KillRobloxProcesses, Action::OpenAddFriend];
        assert!(drop_from(&mut acts, 1, reaches_out));
        assert!(matches!(acts[..], [Action::SaveBio(_), Action::OpenAddFriend]));
        assert!(!drop_from(&mut acts, 1, reaches_out) && !drop_from(&mut acts, 9, reaches_out));
        assert!(reaches_out(&Action::SendFriendRequest(1, String::new())) && !reaches_out(&Action::LoadMoreUsers));
    }
}
