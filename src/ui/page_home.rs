// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The home page: the blocks the user chose, in the order they were put in.

use eframe::egui::{
    text::{LayoutJob, TextWrapping}, pos2, vec2, Align, Color32, FontId, Id, Layout, Rect, RichText,
    Role, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};

use crate::api::format_commas;
use crate::app::DxmApp;
use crate::layout::{Block, HomeItem};
use crate::theme::{bold, card_frame_of, compact, paint_glass_sheen, pal, BLUE};
use crate::types::{Action, Doing, Game, Me, Now, Page, Player, Sort};
use crate::ui::glass;
use crate::ui::icons::{icon, paint_icon, Icon};
use crate::ui::shell::arrive;
use crate::ui::widgets::*;

const GAP: f32 = 16.0;
const HERO_H: f32 = 236.0;
/// Below this width the two cards at the top no longer fit side by side.
const HERO_SPLIT: f32 = 840.0;
/// Games in one row. The rest of a chart is on its own page.
const ROW: usize = 24;
/// A longer row is a grid that begins with this many, and grows by as many again.
const GRID: usize = 12;

/// What is on the page. Without a game to go back to, the row for that isn't there at all.
fn shown(home: &[HomeItem], no_recent: bool) -> impl Iterator<Item = &HomeItem> {
    home.iter().filter(move |item| item.shown && !(no_recent && item.block == Block::Recent))
}

/// Rows of games bring the space above their heading themselves.
fn begins_with_heading(block: &Block) -> bool {
    matches!(block, Block::Recent | Block::Favorites | Block::ForYou | Block::Charts)
}

/// The game for the large card, and the words above it.
fn headline<'a>(recent: &'a [Game], sorts: &'a Option<Result<Vec<Sort>, String>>) -> Option<(&'static str, &'a Game)> {
    let popular = || sorts.as_ref()?.as_ref().ok()?.first()?.games.first();
    recent.first().map(|g| ("Continue playing", g)).or_else(|| Some(("Popular right now", popular()?)))
}

fn name_of(player: &Player) -> &str {
    match player.names.best() {
        "" => "Player",
        name => name,
    }
}

/// The line below a friend's name.
fn doing(now: &Now) -> &str {
    match now.doing {
        Doing::Online => "Online",
        Doing::Playing if now.at.is_empty() => "In a game",
        Doing::Playing => &now.at,
        Doing::Building => "In Studio",
        Doing::Offline => "",
    }
}

fn friend_tip(f: &Player) -> String {
    let playing = f.now.place.is_some() && !f.now.at.is_empty();
    if playing { format!("@{}\nPlaying {}", f.names.user, f.now.at) } else { format!("@{}", f.names.user) }
}

impl DxmApp {
    pub fn page_home(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        if self.editor.open {
            self.customize_card(ui, acts);
            ui.add_space(GAP);
        }
        let (mut again, mut longer) = (false, false);
        let mut count = 0;
        for (step, item) in shown(&self.settings.layout.home, self.recent.is_empty()).enumerate() {
            count += 1;
            if step > 0 && !begins_with_heading(&item.block) {
                ui.add_space(GAP);
            }
            // Ids that go with the block: a row stays where it was scrolled to when the blocks are moved.
            ui.scope_builder(UiBuilder::new().scope_id(Id::NULL.with(("home-block", item.id))), |ui| {
                arrive(ui, step, |ui| match &item.block {
                    Block::Hero => self.hero(ui, acts),
                    Block::Friends => self.friends_card(ui, acts),
                    Block::Recent => {
                        section(ui, "Jump back in");
                        let games = &self.recent[..self.recent.len().min(ROW)];
                        icon_row(ui, "recent", games, &self.covers.icon, self.current_card_preview(), acts);
                    }
                    Block::Favorites => self.favorites(ui, acts),
                    Block::ForYou => longer |= self.for_you(ui, acts),
                    Block::Charts => again |= self.charts(ui, acts),
                    Block::Text(_) | Block::Links { .. } | Block::Picture { .. } => self.own_block(ui, item, acts),
                });
            });
        }
        if count == 0 {
            notice(ui, Icon::Home, "An empty page", "Everything here is hidden. Customise the page to bring something back.");
        }
        self.home_grid += usize::from(longer);
        if again {
            self.sorts = None;
            self.force_refresh_games();
        }
        if !self.editor.open {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                if pill(ui, Some(Icon::Edit), "Customise this page", Fill::Plain, 36.0).clicked() {
                    acts.push(Action::Customize);
                }
            });
        }
    }

    fn hero(&self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let all = ui.available_width();
        let (layout, left, right) = if all >= HERO_SPLIT {
            let left = ((all - GAP) * 0.62).floor();
            (Layout::left_to_right(Align::Min), left, all - GAP - left)
        } else {
            (Layout::top_down(Align::Min), all, all)
        };
        ui.with_layout(layout, |ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(GAP);
            let game = headline(&self.recent, &self.sorts);
            let cover = game.and_then(|(_, g)| self.covers.wide.get(&g.universe));
            game_card(ui, vec2(left, HERO_H), game, cover, acts);
            let online = self.friends.iter().filter(|f| f.now.doing != Doing::Offline).count();
            me_card(ui, vec2(right, HERO_H), self.me.as_ref(), online, acts);
        });
    }

    fn friends_card(&self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let p = pal(ui);
        card_frame_of(ui, 20, p.friends).wide(ui, |ui| {
            heading(ui, None, "Friends", 30.0, |ui| {
                if pill(ui, Some(Icon::Forward), "See all", Fill::Plain, 30.0).clicked() {
                    acts.push(Action::OpenAddFriend);
                }
            });
            ui.add_space(8.0);
            bubble_shelf(ui, "friends", self.friends.len() + 1, |ui, i| {
                let Some(friend) = i.checked_sub(1).map(|i| &self.friends[i]) else {
                    let add = bubble(ui, Inside::Plus, "Add friend", "", Doing::Offline).on_hover_text("Look for somebody, or answer requests");
                    if add.clicked() {
                        acts.push(Action::OpenAddFriend);
                    }
                    return;
                };
                friend_bubble(ui, friend, acts);
            });
        });
    }

    fn favorites(&self, ui: &mut Ui, acts: &mut Vec<Action>) {
        ui.add_space(ABOVE_SECTION);
        heading(ui, Some((Icon::Star, Color32::from_rgb(255, 210, 90))), "Favorites", 32.0, |ui| {
            let add = pill(ui, Some(Icon::Plus), "Add by link", Fill::Glass, 32.0);
            if add.on_hover_text("Open, play or keep a game by its link or place number").clicked() {
                acts.push(Action::OpenManualGame);
            }
        });
        // The line is higher than a plain heading, and some of the space is inside it.
        ui.add_space(5.0);
        if self.favs.is_empty() {
            remark(ui, "Nothing here yet. Add a game by its link, or press the star on its page.");
        } else {
            icon_row(ui, "favorites", &self.favs, &self.covers.icon, self.current_card_preview(), acts);
        }
    }

    /// The rows of the player's own page on Roblox, in Roblox's order. True when the grid should grow.
    fn for_you(&self, ui: &mut Ui, acts: &mut Vec<Action>) -> bool {
        let rows = self.sorts.iter().flatten().flatten().enumerate().filter(|(_, row)| row.home);
        let (mut any, mut longer) = (false, false);
        for (i, row) in rows {
            any = true;
            if section_link(ui, &row.title) {
                acts.push(Action::GoChart(i));
            }
            if row.games.len() <= ROW {
                wide_row(ui, &format!("own-{i}"), &row.games, &self.covers.wide, self.current_card_preview(), acts);
                continue;
            }
            let step = whole_rows(ui.available_width(), GRID);
            let shown = (step * (self.home_grid + 1)).min(row.games.len());
            wide_grid(ui, &row.games[..shown], &self.covers.wide, self.current_card_preview(), acts);
            if shown < row.games.len() {
                ui.add_space(GAP);
                let label = format!("Show {} more", step.min(row.games.len() - shown));
                longer |= ui.vertical_centered(|ui| pill(ui, Some(Icon::Down), &label, Fill::Glass, 38.0)).inner.clicked();
            }
        }
        // They come after the charts. Without their space, the page would jump under the pointer.
        if !any && Self::is_sync_active(&self.sorts_sync_started) {
            ui.add_space(ABOVE_SECTION);
            skeleton_grid(ui, 1);
        }
        longer
    }

    /// True when the charts should be asked for once more.
    fn charts(&self, ui: &mut Ui, acts: &mut Vec<Action>) -> bool {
        let sorts = match &self.sorts {
            None => {
                ui.add_space(ABOVE_SECTION);
                skeleton_grid(ui, 2);
                return false;
            }
            Some(Err(why)) => {
                notice(ui, Icon::Globe, "Could not reach Roblox", why);
                return ui.vertical_centered(|ui| pill(ui, Some(Icon::Refresh), "Try again", Fill::Primary, 40.0).clicked()).inner;
            }
            Some(Ok(sorts)) => sorts,
        };
        for (i, sort) in sorts.iter().enumerate().filter(|(_, sort)| !sort.home) {
            if section_link(ui, &sort.title) {
                acts.push(Action::GoChart(i));
            }
            let games = &sort.games[..sort.games.len().min(ROW)];
            wide_row(ui, &format!("chart-{i}"), games, &self.covers.wide, self.current_card_preview(), acts);
        }
        false
    }
}

/// A heading with something at the other end of its line.
fn heading(ui: &mut Ui, mark: Option<(Icon, Color32)>, text: &str, high: f32, end: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), high), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(high);
        ui.spacing_mut().item_spacing.x = 6.0;
        if let Some((mark, color)) = mark {
            icon(ui, mark, 20.0, color);
        }
        ui.label(RichText::new(text).font(bold(18.0)).color(pal(ui).text));
        at_end(ui, end);
    });
}

fn glass_card(ui: &Ui, rect: Rect) {
    let p = pal(ui);
    ui.painter().add(glass::card_shape(ui.ctx(), &p, rect, p.radius));
    paint_glass_sheen(ui.painter(), rect, p.radius, p);
}

/// The last game, large, with a button to go on with it.
fn game_card(ui: &mut Ui, size: Vec2, game: Option<(&str, &Game)>, cover: Option<&String>, acts: &mut Vec<Action>) {
    const INSET: f32 = 28.0;
    let Some((above, game)) = game else {
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        return glass_card(ui, rect);
    };
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = named(resp, Role::Button, &game.name);
    let spot = Rect::from_min_max(pos2(rect.left() + INSET, rect.bottom() - 70.0), rect.max - Vec2::splat(26.0));
    let mut corner = ui.new_child(UiBuilder::new().max_rect(spot));
    if !ui.is_rect_visible(rect) {
        return;
    }

    let radius = pal(ui).radius;
    ui.painter().rect_filled(rect, radius, Color32::from_rgb(10, 15, 25));
    paint_remote(ui, cover, rect, radius);
    ui.painter().add(glass::scrim_shape(ui.ctx(), rect, radius));
    let edge = Color32::from_white_alpha(if lit(&resp) { 90 } else { 34 });
    ui.painter().rect_stroke(rect, radius, Stroke::new(1.0, edge), StrokeKind::Inside);

    // The picture is dark on this side in every mode, so the words have colours of their own.
    let quiet = Color32::from_rgb(200, 208, 222);
    let room = (size.x * 0.66).min(size.x - INSET * 2.0);
    let at = rect.min + vec2(INSET, 26.0);
    line(ui, at, above, bold(13.0), Color32::from_rgb(124, 192, 255), room);
    let mut name = LayoutJob::simple(game.name.clone(), bold(27.0), Color32::from_rgb(244, 246, 250), room);
    name.wrap = TextWrapping { max_width: room, max_rows: 2, ..Default::default() };
    let name = ui.painter().layout_job(name);
    let mut at = at + vec2(0.0, 22.0);
    ui.painter().galley(at, name.clone(), quiet);
    at.y += name.size().y + 6.0;
    if !game.creator.name.is_empty() {
        line(ui, at, &format!("by {}", game.creator.name), FontId::proportional(13.5), quiet, room);
        at.y += 21.0;
    }
    game_numbers(ui, at, game, " playing", bold(13.5), quiet, room);

    if pill_sized(&mut corner, Some(Icon::Play), "Play", Fill::Primary, 44.0, 124.0).clicked() {
        acts.push(Action::Play(game.clone()));
    } else if resp.clicked() {
        acts.push(Action::Open(game.clone()));
    }
}

/// Who is signed in, with a few numbers.
fn me_card(ui: &mut Ui, size: Vec2, me: Option<&Me>, online: usize, acts: &mut Vec<Action>) {
    const INSET: f32 = 26.0;
    const FACE: f32 = 68.0;
    let p = pal(ui);
    let (rect, resp) = ui.allocate_exact_size(size, if me.is_some() { Sense::click() } else { Sense::hover() });
    if !ui.is_rect_visible(rect) {
        return;
    }
    glass_card(ui, rect);
    let face = Rect::from_min_size(rect.min + Vec2::splat(INSET), Vec2::splat(FACE));
    let words = pos2(face.right() + 16.0, rect.top() + 36.0);
    let Some(me) = me else {
        ui.painter().circle_filled(face.center(), FACE * 0.5, p.inside.waiting);
        for (below, wide, high) in [(6.0, 130.0, 13.0), (30.0, 84.0, 10.0)] {
            ui.painter().rect_filled(Rect::from_min_size(words + vec2(0.0, below), vec2(wide, high)), high * 0.5, p.inside.waiting);
        }
        return;
    };
    let resp = named(resp, Role::Button, "Your profile");
    let hot = lit(&resp);

    // Stands on the lower edge, and everything else goes over it.
    let body = Rect::from_min_size(pos2(rect.right() - 246.0, rect.top() + 10.0), Vec2::splat(240.0));
    let mut behind = ui.new_child(UiBuilder::new().max_rect(rect));
    behind.shrink_clip_rect(rect);
    paint_remote(&behind, Some(&me.body), body, 0);

    ui.painter().circle_filled(face.center(), FACE * 0.5, p.inside.button);
    if me.player.face.is_empty() {
        paint_icon(ui, Icon::Player, face.center(), 34.0, p.muted);
    }
    paint_remote(ui, Some(&me.player.face), face, (FACE * 0.5) as u8);

    let out = pos2(rect.right() - 30.0, rect.top() + 32.0);
    paint_icon(ui, Icon::Out, out, 18.0, if hot { p.text } else { p.muted });
    let room = out.x - 16.0 - words.x;
    let name = line(ui, words, name_of(&me.player), bold(19.0), p.text, room - if me.player.verified { 24.0 } else { 0.0 });
    if me.player.verified {
        paint_icon(ui, Icon::Verified, words + vec2(name + 13.0, 12.5), 18.0, BLUE);
    }
    paint_icon(ui, Icon::Roblox, words + vec2(8.0, 35.5), 18.0, p.muted);
    line(ui, words + vec2(21.0, 27.0), &format!("@{}", me.player.names.user), FontId::proportional(13.0), p.muted, room - 21.0);

    let numbers = [
        (Some(format_commas(me.friends)), "friends"),
        (Some(online.to_string()), "online"),
        (me.robux.map(compact), "Robux"),
    ];
    let mut at = pos2(rect.left() + INSET + 2.0, rect.bottom() - 77.0);
    for (number, what) in numbers.into_iter().filter_map(|(n, what)| Some((n?, what))) {
        let room = rect.right() - INSET - at.x;
        let wide = line(ui, at, &number, bold(23.0), p.text, room);
        at.x += wide.max(line(ui, at + vec2(0.0, 30.0), what, FontId::proportional(13.0), p.muted, room)) + 24.0;
    }
    if resp.on_hover_text("Open your profile").clicked() {
        acts.push(Action::Go(Page::Profile));
    }
}

fn friend_bubble(ui: &mut Ui, f: &Player, acts: &mut Vec<Action>) {
    let resp = bubble(ui, Inside::Face(&f.face), name_of(f), doing(&f.now), f.now.doing).on_hover_text(friend_tip(f));
    let mut open = resp.clicked();
    resp.context_menu(|ui| {
        if ui.button("View profile").clicked() {
            open = true;
            ui.close();
        }
        if let Some(place) = f.now.place
            && ui.button("Join game").clicked()
        {
            acts.push(Action::JoinPlace(place));
            ui.close();
        }
    });
    if open {
        acts.push(Action::OpenFriend(f.clone()));
    }
}

#[cfg(test)]
mod tests {
    use crate::layout::Layout as Blocks;

    use super::bench::{find, texts, Bench};
    use super::*;
    use crate::types::{Creator, Names, Votes};

    fn game(name: &str) -> Game {
        Game { universe: 1, name: name.to_owned(), votes: Votes { up: 97, down: 3 }, playing: 105_800, ..Default::default() }
    }

    fn user(display: &str, name: &str) -> Player {
        Player { names: Names::new(name, display), ..Default::default() }
    }

    fn me() -> Me {
        Me { player: Player { verified: true, ..user("Demo Player", "demo") }, friends: 12_345, body: String::new(), robux: Some(12_345) }
    }

    #[test]
    fn blocks_come_in_the_users_order_without_the_hidden_ones() {
        let mut home = Blocks::default().home;
        let recent = home.remove(2);
        home.insert(0, recent);
        home.iter_mut().find(|h| h.block == Block::Friends).unwrap().shown = false;
        let names = |no_recent| shown(&home, no_recent).map(|h| h.block.name()).collect::<Vec<_>>();
        assert_eq!(names(false), ["Jump back in", "Continue playing and you", "Favorites", "Recommended by Roblox", "Charts"]);
        assert_eq!(names(true), ["Continue playing and you", "Favorites", "Recommended by Roblox", "Charts"]);
        home.retain(|h| h.block == Block::Recent);
        assert_eq!(shown(&home, true).count(), 0, "a page with nothing but that is empty");
    }

    #[test]
    fn what_a_friend_does() {
        for (what, at, want) in [
            (Doing::Playing, "Crossroads", "Crossroads"),
            (Doing::Playing, "", "In a game"),
            (Doing::Online, "x", "Online"),
            (Doing::Building, "", "In Studio"),
            (Doing::Offline, "", ""),
            (Doing::Offline, "x", ""),
        ] {
            let now = Now { doing: what, at: at.to_owned(), place: None };
            assert_eq!(doing(&now), want, "{now:?}");
        }
    }

    #[test]
    fn everybody_has_a_name() {
        assert_eq!([name_of(&user("A", "b")), name_of(&user("", "b")), name_of(&user("", ""))], ["A", "b", "Player"]);
    }

    #[test]
    fn a_tip_names_the_game_only_when_it_can_be_joined() {
        let at = |place, at: &str| {
            friend_tip(&Player { now: Now { doing: Doing::Playing, at: at.to_owned(), place }, ..user("A", "b") })
        };
        assert_eq!(at(Some(5), "Crossroads"), "@b\nPlaying Crossroads");
        assert_eq!([at(None, "Crossroads"), at(Some(5), "")], ["@b", "@b"]);
    }

    #[test]
    fn the_large_card_falls_back_to_the_charts() {
        let sorts = |games: Vec<Game>| Some(Ok(vec![Sort { title: "Top".to_owned(), games, ..Sort::default() }]));
        fn name(recent: &[Game], sorts: &Option<Result<Vec<Sort>, String>>) -> Option<(&'static str, String)> {
            headline(recent, sorts).map(|(above, g)| (above, g.name.clone()))
        }
        assert_eq!(name(&[game("Mine")], &sorts(vec![game("Theirs")])), Some(("Continue playing", "Mine".to_owned())));
        assert_eq!(name(&[], &sorts(vec![game("Theirs")])), Some(("Popular right now", "Theirs".to_owned())));
        for none in [None, Some(Err("offline".to_owned())), Some(Ok(vec![])), sorts(vec![])] {
            assert_eq!(name(&[], &none), None);
        }
    }

    #[test]
    fn play_does_not_open_the_page_as_well() {
        let g = game("CALAMITY");
        for (at, play) in [(pos2(100.0, 190.0), true), (pos2(400.0, 190.0), false), (pos2(100.0, 60.0), false)] {
            let mut acts = Vec::new();
            Bench::new(720.0, 300.0).click(at, |ui| game_card(ui, vec2(709.0, HERO_H), Some(("Continue playing", &g)), None, &mut acts));
            assert!(if play { matches!(acts[..], [Action::Play(_)]) } else { matches!(acts[..], [Action::Open(_)]) }, "{at:?}");
        }
    }

    #[test]
    fn a_long_name_ends_on_the_second_line_above_the_button() {
        let g = Game { creator: Creator { name: "Somebody".to_owned(), verified: false }, ..game(&"A very long name for a game ".repeat(6)) };
        for width in [480.0, 720.0] {
            let out = Bench::new(width, 300.0).frame(vec![], |ui| game_card(ui, vec2(width, HERO_H), Some(("Now", &g)), None, &mut vec![]));
            let name = find(&out, &g.name);
            assert!(name.right() <= 28.0 + width * 0.66 && name.height() < 70.0, "{name:?}");
            assert!(find(&out, "105.8K playing").bottom() < HERO_H - 70.0);
        }
    }

    #[test]
    fn the_users_card_leads_to_the_profile_once_it_is_known() {
        let mut acts = Vec::new();
        let mut b = Bench::new(460.0, 300.0);
        b.click(pos2(200.0, 100.0), |ui| me_card(ui, vec2(435.0, HERO_H), None, 0, &mut acts));
        assert!(acts.is_empty());
        let out = b.settle(|ui| me_card(ui, vec2(435.0, HERO_H), Some(&me()), 3, &mut vec![]));
        assert_eq!(texts(&out), ["Demo Player", "@demo", "12,345", "friends", "3", "online", "12.3K", "Robux"]);
        b.click(pos2(200.0, 100.0), |ui| me_card(ui, vec2(435.0, HERO_H), Some(&me()), 3, &mut acts));
        assert!(matches!(acts[..], [Action::Go(Page::Profile)]));
    }

    #[test]
    fn robux_are_left_out_until_they_are_known() {
        let me = Me { robux: None, ..me() };
        let out = Bench::new(460.0, 300.0).frame(vec![], |ui| me_card(ui, vec2(313.0, HERO_H), Some(&me), 0, &mut vec![]));
        assert!(!texts(&out).iter().any(|t| t == "Robux"));
    }
}
