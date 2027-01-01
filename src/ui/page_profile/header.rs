// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The card at the top of a profile: face, name, numbers, buttons, and the bio with its editor.

use eframe::egui::{self, pos2, vec2, Color32, FontId, Label, Popup, RichText, Sense, SetOpenCommand, Stroke, Ui, Vec2};

use crate::api::format_commas;
use crate::app::DxmApp;
use crate::theme::{accent_color, bold, card_frame_of, compact, pal, GREEN, RED};
use crate::types::{Action, BioDraft, Page, Player, Profile};
use crate::ui::icons::Icon;
use crate::ui::people::{cut, face, pill_width, presence, ring, text_width, tinted, word, Relation};
use crate::ui::widgets::{at_end, line, muted, pill, verified_mark, Fill};

const FACE: f32 = 156.0;
const BUTTON: f32 = 30.0;
/// Between the buttons, and between name, mark and presence.
const GAP: f32 = 8.0;
const MARK: f32 = 20.0;
/// Roblox takes no longer bio than this.
const BIO_MAX: usize = 1000;

/// What stands on the right of the name.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    Join(u64),
    Customize,
    Edit,
    CloseEditor,
    Friends,
    Sent,
    Accept,
    Add,
    More,
}

/// From left to right.
fn parts(own: bool, editing: bool, relation: Relation, place: Option<u64>) -> Vec<Part> {
    if own {
        return vec![Part::Customize, if editing { Part::CloseEditor } else { Part::Edit }, Part::More];
    }
    let friend = match relation {
        Relation::Me => None,
        Relation::Friend => Some(Part::Friends),
        Relation::AskedUs => Some(Part::Accept),
        Relation::Asked => Some(Part::Sent),
        Relation::Stranger => Some(Part::Add),
    };
    place.map(Part::Join).into_iter().chain(friend).chain([Part::More]).collect()
}

impl Part {
    fn label(self) -> &'static str {
        match self {
            Part::Join(_) => "Join Game",
            Part::Customize => "Customize Avatar",
            Part::Edit => "Edit bio",
            Part::CloseEditor => "Close editor",
            Part::Friends => "Friends",
            Part::Sent => "Request Sent",
            Part::Accept => "Accept",
            Part::Add => "Add Friend",
            Part::More => "•••",
        }
    }

    /// What a click on it asks for. Nothing for those that only tell something, or that the header
    /// sees to by itself.
    fn action(self, who: &Player) -> Option<Action> {
        let name = || who.names.user.clone();
        match self {
            Part::Join(place) => Some(Action::JoinPlace(place)),
            Part::Customize => Some(Action::Go(Page::Avatar)),
            Part::Accept => Some(Action::AcceptFriendRequest(who.id, name())),
            Part::Add => Some(Action::SendFriendRequest(who.id, name())),
            Part::Edit | Part::CloseEditor | Part::Friends | Part::Sent | Part::More => None,
        }
    }

    fn icon(self) -> Option<Icon> {
        match self {
            Part::Join(_) => Some(Icon::Play),
            Part::Friends | Part::Sent => Some(Icon::Check),
            Part::Add => Some(Icon::Plus),
            _ => None,
        }
    }
}

/// Widths in the first row, and whether the buttons fit into it as well.
#[derive(PartialEq, Debug)]
struct Row {
    name: f32,
    state: f32,
    buttons_too: bool,
}

/// The name of the place gives way first, then the buttons go to a row of their own, and only then
/// the name is cut. `mark` is what the verified badge takes.
fn share(room: f32, name: f32, mark: f32, state: f32, buttons: f32) -> Row {
    const SHORT: f32 = 130.0;
    let least = state.min(SHORT);
    let beside = room - buttons - GAP * 2.0;
    let buttons_too = name + mark + GAP + least <= beside;
    let room = if buttons_too { beside } else { room } - mark - GAP;
    let name = name.min(room - least).max(0.0);
    Row { name, state: state.min(room - name), buttons_too }
}

/// What is shown of a long bio at first, or `None` if that is all of it.
fn folded(bio: &str) -> Option<String> {
    const LINES: usize = 3;
    const CHARS: usize = 220;
    const DOTS: &str = "...";
    let lines: Vec<&str> = bio.trim_end().lines().collect();
    let head = lines[..lines.len().min(LINES)].join("\n");
    if head.chars().count() > CHARS {
        Some(head.chars().take(CHARS - DOTS.len()).chain(DOTS.chars()).collect())
    } else {
        (lines.len() > LINES).then(|| head + DOTS)
    }
}

fn in_game(place: &str) -> String {
    if place.is_empty() { "In Game".into() } else { format!("In Game • {place}") }
}

fn profile_link(id: u64) -> String {
    format!("https://www.roblox.com/users/{id}/profile")
}

impl DxmApp {
    pub(super) fn profile_header(&mut self, ui: &mut Ui, who: &Profile, own: bool, acts: &mut Vec<Action>) {
        let p = pal(ui);
        card_frame_of(ui, 20, p.profile).wide(ui, |ui| {
            ui.horizontal_top(|ui| {
                portrait(ui, who);
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    self.name_row(ui, who, own, acts);
                    self.facts(ui, who);
                    let n = [(who.circle.friends, "Friends"), (who.circle.followers, "Followers"), (who.circle.following, "Following")];
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(8.0);
                        n.into_iter().for_each(|(n, what)| number(ui, n, what));
                    });
                    ui.add(egui::Separator::default().spacing(4.0));
                    match self.bio_draft.as_mut().filter(|_| own) {
                        Some(draft) => {
                            if write_bio(ui, draft, self.bio_is_sent, acts) {
                                self.bio_draft = None;
                            }
                        }
                        None => bio(ui, who, own),
                    }
                });
            });
        });
    }

    fn name_row(&mut self, ui: &mut Ui, who: &Profile, own: bool, acts: &mut Vec<Action>) {
        let (user, p) = (&who.player, pal(ui));
        let name = user.names.best();
        let (color, state) = presence(user, in_game);
        let parts = parts(own, self.bio_draft.is_some(), self.relation_to(user.id), user.now.place);
        let buttons = parts.iter().map(|b| pill_width(ui, b.icon().is_some(), b.label(), BUTTON) + GAP).sum::<f32>() - GAP;
        let row = share(
            ui.available_width(),
            text_width(ui, name, bold(24.0)).ceil() + 1.0,
            if user.verified { MARK + GAP } else { 0.0 },
            text_width(ui, &state, FontId::proportional(12.5)).ceil() + STATE_EXTRA,
            buttons,
        );
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            cut(ui, row.name, Label::new(RichText::new(name).font(bold(24.0))));
            if user.verified {
                verified_mark(ui, "Account", MARK / 1.2);
            }
            state_pill(ui, color.unwrap_or(p.muted), &state, row.state);
            if row.buttons_too {
                at_end(ui, |ui| {
                    parts.iter().rev().for_each(|part| self.header_part(ui, *part, who, own, acts));
                });
            }
        });
        if !row.buttons_too {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                parts.iter().for_each(|part| self.header_part(ui, *part, who, own, acts));
            });
        }
    }

    fn header_part(&mut self, ui: &mut Ui, part: Part, who: &Profile, own: bool, acts: &mut Vec<Action>) {
        let id = who.player.id;
        let (icon, label, p) = (part.icon(), part.label(), pal(ui));
        let button = match part {
            Part::Friends => return word(ui, icon, label, GREEN, p.inside.tile, BUTTON),
            Part::Sent => return word(ui, icon, label, p.muted, p.inside.tile, BUTTON),
            Part::Join(_) | Part::Customize | Part::Accept => {
                let free = part != Part::Accept || !self.social_responding.contains(&id);
                ui.add_enabled_ui(free, |ui| tinted(ui, icon, label, p.accent.fill, vec2(0.0, BUTTON))).inner
            }
            _ => pill(ui, icon, label, Fill::Glass, BUTTON),
        };
        if part == Part::More {
            let pressed = button.clicked() || button.secondary_clicked();
            Popup::menu(&button.on_hover_text("More options"))
                .open_memory(pressed.then_some(SetOpenCommand::Toggle))
                .show(|ui| self.more_menu(ui, id, own, acts));
        } else if button.clicked() {
            match part {
                Part::Edit => self.bio_draft = Some(BioDraft { text: who.bio.clone(), refused: None }),
                Part::CloseEditor => self.bio_draft = None,
                _ => acts.extend(part.action(&who.player)),
            }
        }
    }

    fn more_menu(&mut self, ui: &mut Ui, id: u64, own: bool, acts: &mut Vec<Action>) {
        ui.set_min_width(160.0);
        let address = profile_link(id);
        if ui.button("Copy profile link").clicked() {
            ui.ctx().copy_text(address.clone());
            self.status = "Profile link copied".into();
        }
        if ui.button("Copy user ID").clicked() {
            self.copy_id(ui, id);
        }
        let outside = ui.button("Open in browser").clicked();
        let again = own && {
            ui.separator();
            ui.button("Refresh profile").clicked()
        };
        acts.extend(outside.then_some(Action::OpenUrl(address)));
        acts.extend(again.then_some(Action::RefreshMyProfile));
    }

    fn copy_id(&mut self, ui: &Ui, id: u64) {
        ui.ctx().copy_text(id.to_string());
        self.status = format!("User ID {id} copied");
    }

    fn facts(&mut self, ui: &mut Ui, who: &Profile) {
        let text = |s: String| Label::new(muted(ui, s, 13.0)).selectable(false);
        let (name, joined, id) = (
            text(format!("@{}", who.player.names.user)),
            text(format!("•  Joined {}", who.joined)),
            text(format!("ID {}", who.player.id)),
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
            ui.spacing_mut().interact_size.y = 20.0;
            ui.add(name);
            if !who.joined.is_empty() {
                ui.add(joined);
            }
            ui.label(muted(ui, "•", 13.0));
            let id = ui.add(id.sense(Sense::click())).on_hover_text("Click to copy");
            if id.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.copy_id(ui, who.player.id);
            }
        });
    }
}

/// The editor of the bio. True when the user has had enough of it.
fn write_bio(ui: &mut Ui, draft: &mut BioDraft, sent: bool, acts: &mut Vec<Action>) -> bool {
    let field = egui::TextEdit::multiline(&mut draft.text).hint_text("Write something about yourself");
    ui.add(field.desired_width(f32::INFINITY).desired_rows(3));
    let row = ui.horizontal_wrapped(|ui| {
        let (label, blue) = (if sent { "Saving..." } else { "Save bio" }, pal(ui).accent.fill);
        if ui.add_enabled_ui(!sent, |ui| tinted(ui, None, label, blue, vec2(0.0, BUTTON))).inner.clicked() {
            acts.push(Action::SaveBio(draft.text.clone()));
        }
        let enough = pill(ui, None, "Cancel", Fill::Glass, BUTTON).clicked();
        let n = draft.text.chars().count();
        let count = muted(ui, format!("{n} / {BIO_MAX}"), 12.0);
        ui.label(if n > BIO_MAX { count.color(RED) } else { count });
        if let Some(why) = &draft.refused {
            ui.label(RichText::new(why).size(12.5).color(RED));
        }
        enough
    });
    row.inner
}

fn portrait(ui: &mut Ui, who: &Profile) {
    let p = pal(ui);
    let (spot, _) = ui.allocate_exact_size(Vec2::splat(FACE), Sense::hover());
    let center = spot.center();
    let picture = if who.player.face.is_empty() { &who.body } else { &who.player.face };
    face(ui, center, FACE - 8.0, picture, who.player.names.best());
    ring(ui, center, FACE, Stroke::new(2.0, p.profile.line));
    if let (Some(color), _) = presence(&who.player, in_game) {
        let at = center + Vec2::splat(FACE * 0.5 * std::f32::consts::FRAC_1_SQRT_2);
        ui.painter().circle_filled(at, 11.0, p.popup);
        ui.painter().circle_filled(at, 8.0, color);
    }
}

/// What `state_pill` needs besides its text.
const STATE_EXTRA: f32 = 32.0;

fn state_pill(ui: &mut Ui, color: Color32, text: &str, width: f32) {
    let p = pal(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 36.0), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    ui.painter().rect_filled(rect, 14, p.inside.tile);
    ui.painter().circle_filled(pos2(rect.left() + 13.0, rect.center().y), 4.0, color);
    let font = FontId::proportional(12.5);
    let room = width - STATE_EXTRA + 1.0;
    line(ui, pos2(rect.left() + 22.0, rect.center().y - 8.0), text, font.clone(), p.text, room);
    if text_width(ui, text, font) > room {
        resp.on_hover_text(text);
    }
}

fn number(ui: &mut Ui, n: u64, what: &str) {
    const SIDE: f32 = 13.0;
    let p = pal(ui);
    let count = ui.painter().layout_no_wrap(compact(n), bold(14.0), p.text);
    let word = ui.painter().layout_no_wrap(what.to_owned(), FontId::proportional(13.0), p.muted);
    let width = count.size().x + 5.0 + word.size().x + SIDE * 2.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 42.0), Sense::hover());
    let full = format!("{} {what}", format_commas(n));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &full));
    ui.painter().rect_filled(rect, 14, p.inside.tile);
    let mid = |h: f32| rect.center().y - h * 0.5;
    let (left, after) = (rect.left() + SIDE, count.size().x + 5.0);
    ui.painter().galley(pos2(left, mid(count.size().y)), count, p.text);
    ui.painter().galley(pos2(left + after, mid(word.size().y)), word, p.muted);
    resp.on_hover_text(full);
}

fn bio(ui: &mut Ui, who: &Profile, own: bool) {
    let text = who.bio.trim_end();
    if text.is_empty() {
        let text = if own { "You have no bio yet." } else { "This player has no bio." };
        ui.label(muted(ui, text, 13.0));
        return;
    }
    // Whose bio is unfolded; another profile starts folded again.
    let id = egui::Id::NULL.with("bio_unfolded");
    let open = ui.data(|d| d.get_temp::<u64>(id)) == Some(who.player.id);
    let short = folded(text);
    ui.label(RichText::new(short.as_deref().filter(|_| !open).unwrap_or(text)).size(13.0));
    if short.is_some() {
        let more = RichText::new(if open { "Show less" } else { "Show more" }).size(12.5).color(accent_color(ui));
        let link = ui.add(Label::new(more).selectable(false).sense(Sense::click()));
        if link.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            let whose = if open { 0 } else { who.player.id };
            ui.data_mut(|d| d.insert_temp(id, whose));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_bios_are_folded() {
        let (x, line) = ("x".repeat(220), "y".repeat(80));
        for (bio, want) in [
            ("".to_owned(), None),
            (x.clone(), None),
            (format!("{x}\n"), None),
            (format!("{x}x"), Some(format!("{}...", &x[..217]))),
            ("a\nb\nc".into(), None),
            ("a\nb\nc\n".into(), None),
            ("a\r\nb\r\nc\r\n".into(), None),
            ("a\nb\nc\nd".into(), Some("a\nb\nc...".into())),
            ("a\n\n\nb".into(), Some("a\n\n...".into())),
            ([&*line; 3].join("\n"), Some(format!("{line}\n{line}\n{}...", &line[..55]))),
            ("ก".repeat(221), Some("ก".repeat(217) + "...")),
        ] {
            assert_eq!(folded(&bio), want, "{bio:?}");
        }
    }

    #[test]
    fn buttons_for_everybody() {
        let others = |relation, place| parts(false, true, relation, place);
        assert_eq!(others(Relation::Friend, Some(5)), [Part::Join(5), Part::Friends, Part::More]);
        assert_eq!(others(Relation::AskedUs, None), [Part::Accept, Part::More]);
        assert_eq!(others(Relation::Asked, None), [Part::Sent, Part::More]);
        assert_eq!(others(Relation::Stranger, None), [Part::Add, Part::More]);
        assert_eq!(others(Relation::Me, None), [Part::More]);
        let own = |editing| parts(true, editing, Relation::Me, Some(5));
        assert_eq!(own(false), [Part::Customize, Part::Edit, Part::More]);
        assert_eq!(own(true), [Part::Customize, Part::CloseEditor, Part::More]);
    }

    #[test]
    fn the_first_row_never_runs_over() {
        let sides = [0.0, 90.0, 250.0, 420.0];
        for room in [460.0, 522.0, 762.0_f32] {
            for (name, mark, state) in
                sides.into_iter().flat_map(|n| [0.0, 28.0].into_iter().flat_map(move |m| sides.map(|s| (n, m, s))))
            {
                for buttons in [50.0, 240.0, 330.0] {
                    let row = share(room, name, mark, state, buttons);
                    let used = row.name + mark + GAP + row.state + if row.buttons_too { GAP * 2.0 + buttons } else { 0.0 };
                    assert!(used <= room + 0.01, "{room}: {name} {mark} {state} {buttons} gives {row:?}");
                    assert!(row.name == name || !row.buttons_too, "the name is cut last");
                }
            }
        }
        let roomy = share(762.0, 90.0, 28.0, 80.0, 270.0);
        assert_eq!(roomy, Row { name: 90.0, state: 80.0, buttons_too: true });
        let long_place = share(762.0, 90.0, 0.0, 600.0, 240.0);
        assert!(long_place.buttons_too && long_place.name == 90.0 && long_place.state > 300.0);
        assert_eq!(share(522.0, 280.0, 28.0, 300.0, 240.0), Row { name: 280.0, state: 206.0, buttons_too: false });
    }

    #[test]
    fn links_and_words() {
        assert_eq!(profile_link(7), "https://www.roblox.com/users/7/profile");
        assert_eq!([in_game("Kite Hill"), in_game("")], ["In Game • Kite Hill", "In Game"]);
    }
}
