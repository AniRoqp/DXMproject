// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Games: a picture with the name and two numbers below it, in a grid or in a row.

use std::collections::HashMap;

use eframe::egui::{self, pos2, vec2, Color32, FontId, Id, Rect, Role, Sense, Stroke, StrokeKind, Ui, Vec2};

use super::pictures::paint_media;
use super::row::{grid, shelf, GAP};
use super::{line, lit, named};
use crate::app::DxmApp;
use crate::theme::{bold, compact, pal, BLUE, GREEN};
use crate::types::{Action, Clip, Game, Preview};
use crate::ui::icons::{paint_icon, Icon};

/// Below the picture, for the name and the numbers.
const CAPTION: f32 = 52.0;
const USUAL_WIDTH: f32 = 236.0;
const RADIUS: u8 = 18;

/// How many cards go side by side, and the size of the picture on each. They fill the row, all alike.
fn fit(available: f32) -> (usize, Vec2) {
    let cols = ((available + GAP) / (USUAL_WIDTH + GAP)).round().max(1.0);
    let width = ((available + GAP) / cols - GAP).floor().max(1.0);
    (cols as usize, vec2(width, (width * 9.0 / 16.0).floor()))
}

/// At least `least` cards, rounded up so that the last row has no gap.
pub fn whole_rows(available: f32, least: usize) -> usize {
    least.next_multiple_of(fit(available).0)
}

fn with_caption(picture: Vec2) -> Vec2 {
    picture + vec2(0.0, CAPTION)
}

/// What is the same for all cards in one place.
pub struct Cards<'a> {
    pictures: &'a HashMap<u64, String>,
    preview: Option<Preview<'a>>,
}

impl<'a> Cards<'a> {
    /// With the wide pictures, which is what every page but the first has.
    pub fn of(app: &'a DxmApp) -> Self {
        Self { pictures: &app.covers.wide, preview: app.current_card_preview() }
    }

    /// All games.
    pub fn grid(&self, ui: &mut Ui, games: &[Game], acts: &mut Vec<Action>) {
        let (cols, picture) = fit(ui.available_width());
        grid(ui, cols, games.len(), with_caption(picture), |ui, i, rect, id| self.draw(ui, &games[i], rect, id, acts));
    }

    /// One row with pictures of this size. `id` tells the rows of a page apart.
    fn row(&self, ui: &mut Ui, id: &str, games: &[Game], picture: Vec2, acts: &mut Vec<Action>) {
        let draw = |ui: &mut Ui, i: usize, rect, id| self.draw(ui, &games[i], rect, id, acts);
        shelf(ui, id, games.len(), with_caption(picture), picture.y * 0.5, draw);
    }

    fn draw(&self, ui: &Ui, game: &Game, rect: Rect, id: Id, acts: &mut Vec<Action>) {
        let p = pal(ui);
        let resp = named(ui.interact(rect, id, Sense::click()), Role::Button, &game.name);
        if resp.hovered() {
            // In every frame: the first one without it ends the preview.
            acts.push(Action::HoverGame(game.universe));
        }
        if resp.clicked() {
            acts.push(Action::Open(game.clone()));
        }

        let lift = ui.ctx().animate_bool_with_time(id.with("lift"), lit(&resp), 0.12);
        let still = Rect::from_min_max(rect.min, rect.max - vec2(0.0, CAPTION));
        let picture = still.translate(vec2(0.0, lift * -3.0));
        let url = self.pictures.get(&game.universe).filter(|u| !u.is_empty());
        let clip = self.preview.and_then(|p| p.of(game.universe));
        paint_media(ui, url, clip, picture, RADIUS);
        if url.is_none() && !matches!(clip, Some(Clip::Picture(_))) {
            paint_icon(ui, Icon::Photo, picture.center(), 30.0, p.muted.gamma_multiply(0.5));
        }
        let edge = p.game_line.lerp_to_gamma(Color32::from_white_alpha(120), lift);
        ui.painter().rect_stroke(picture, RADIUS, Stroke::new(1.0, edge), StrokeKind::Inside);

        let at = still.left_bottom() + vec2(2.0, 9.0);
        let room = rect.width() - 4.0;
        let name = line(ui, at, &game.name, bold(14.0), p.text, room - if game.creator.verified { 20.0 } else { 0.0 });
        if game.creator.verified {
            paint_icon(ui, Icon::Verified, at + vec2(name + 11.0, 8.5), 15.0, BLUE);
        }
        game_numbers(ui, at + vec2(0.0, 21.0), game, "", FontId::proportional(12.5), p.muted, room);
    }
}

/// How well a game is liked and how many play it, which is left out when nobody does or it won't fit.
pub(in crate::ui) fn game_numbers(ui: &Ui, at: egui::Pos2, game: &Game, after: &str, font: FontId, ink: Color32, room: f32) {
    let icon = (font.size * 1.26).floor();
    let middle = at.y + font.size * 0.6;
    paint_icon(ui, Icon::Like, pos2(at.x + icon * 0.5 - 0.5, middle), icon, ink);
    let rating = icon + 3.0;
    let used = rating + line(ui, pos2(at.x + rating, at.y), &game.votes.rating(), font.clone(), ink, room - rating);
    let playing = used + icon * 1.55;
    if game.playing > 0 && room - playing >= 30.0 {
        ui.painter().circle_filled(pos2(at.x + playing - icon * 0.58, middle), icon * 0.22, GREEN);
        line(ui, pos2(at.x + playing, at.y), &format!("{}{after}", compact(game.playing)), font, ink, room - playing);
    }
}

// ---- For the home page and the charts, until they use `Cards` themselves ----

type Pictures = HashMap<u64, String>;

pub fn wide_grid(ui: &mut Ui, games: &[Game], pictures: &Pictures, preview: Option<Preview<'_>>, acts: &mut Vec<Action>) {
    Cards { pictures, preview }.grid(ui, games, acts);
}

pub fn wide_row(ui: &mut Ui, id: &str, games: &[Game], pictures: &Pictures, preview: Option<Preview<'_>>, acts: &mut Vec<Action>) {
    let size = fit(ui.available_width()).1;
    Cards { pictures, preview }.row(ui, id, games, size, acts);
}

pub fn icon_row(ui: &mut Ui, id: &str, games: &[Game], pictures: &Pictures, preview: Option<Preview<'_>>, acts: &mut Vec<Action>) {
    Cards { pictures, preview }.row(ui, id, games, Vec2::splat(132.0), acts);
}

/// Stands in for a grid that is loading, in the same size so that nothing jumps when it arrives.
pub fn skeleton_grid(ui: &mut Ui, rows: usize) {
    let grey = pal(ui).inside.waiting;
    let (cols, picture) = fit(ui.available_width());
    grid(ui, cols, cols * rows, with_caption(picture), |ui, _, rect, _| {
        ui.painter().rect_filled(Rect::from_min_size(rect.min, picture), RADIUS, grey);
        for (below, share, high) in [(12.0, 0.7, 11.0), (33.0, 0.4, 9.0)] {
            let at = rect.min + vec2(2.0, picture.y + below);
            ui.painter().rect_filled(Rect::from_min_size(at, vec2(picture.x * share, high)), high * 0.5, grey);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::super::bench::{find, texts, Bench};
    use super::*;
    use crate::types::{Creator, Votes};

    fn games(n: u64) -> Vec<Game> {
        (1..=n)
            .map(|id| Game { universe: id, name: format!("Game {id}"), votes: Votes { up: 92, down: 8 }, playing: 758_500, ..Default::default() })
            .collect()
    }

    #[test]
    fn a_grid_ends_with_a_whole_row() {
        for available in [700.0, 940.0, 1180.0, 1400.0] {
            let (cols, n) = (fit(available).0, whole_rows(available, 12));
            assert!(n % cols == 0 && (12..12 + cols).contains(&n), "{n} in rows of {cols}");
        }
    }

    #[test]
    fn cards_fill_the_row() {
        for (available, cols, width, height) in [
            (320.0, 1, 320.0, 180.0),
            (394.0, 2, 189.0, 106.0),
            (700.0, 3, 222.0, 124.0),
            (740.0, 3, 236.0, 132.0),
            (1080.0, 4, 258.0, 145.0),
            (1160.0, 5, 219.0, 123.0),
            (1180.0, 5, 223.0, 125.0),
        ] {
            assert_eq!(fit(available), (cols, vec2(width, height)), "{available}");
        }
        for available in (150..=2000).map(|w| w as f32) {
            let (cols, picture) = fit(available);
            let row = cols as f32 * (picture.x + GAP) - GAP;
            assert!(row <= available && available - row < cols as f32, "{available}: {cols} of {picture:?}");
            // One card alone goes on growing until there is room for the second.
            assert!((150.0..=361.0).contains(&picture.x), "{available}: {picture:?}");
        }
        assert_eq!(fit(0.0).0, 1);
    }

    #[test]
    fn a_card_opens_its_game_and_asks_for_the_preview_while_the_pointer_rests() {
        let (games, mut acts) = (games(3), Vec::new());
        let mut b = Bench::new(740.0, 400.0);
        b.point(pos2(350.0, 160.0), |ui| wide_grid(ui, &games, &HashMap::new(), None, &mut acts));
        for _ in 0..3 {
            acts.clear();
            b.frame(vec![], |ui| wide_grid(ui, &games, &HashMap::new(), None, &mut acts));
            assert!(matches!(acts[..], [Action::HoverGame(2)]));
        }
        acts.clear();
        b.click(pos2(350.0, 160.0), |ui| wide_grid(ui, &games, &HashMap::new(), None, &mut acts));
        let opened: Vec<_> = acts.iter().filter_map(|a| if let Action::Open(g) = a { Some(g.universe) } else { None }).collect();
        assert_eq!(opened, [2]);
    }

    #[test]
    fn a_card_at_rest_lets_the_window_sleep() {
        let games = games(300);
        let mut b = Bench::new(740.0, 390.0);
        let out = b.settle(|ui| wide_grid(ui, &games, &HashMap::new(), None, &mut Vec::new()));
        assert!(b.wait > std::time::Duration::from_secs(60), "{:?}", b.wait);
        assert_eq!(texts(&out).iter().filter(|t| t.starts_with("Game")).count(), 6, "two rows are in sight");
    }

    #[test]
    fn the_number_of_players_gives_way() {
        let shown = |game: &Game, room| {
            let font = FontId::proportional(12.5);
            texts(&Bench::new(400.0, 100.0).frame(vec![], |ui| game_numbers(ui, pos2(0.0, 0.0), game, " playing", font.clone(), GREEN, room)))
        };
        let mut g = games(1).remove(0);
        assert_eq!(shown(&g, 200.0), ["92%", "758.5K playing"]);
        assert_eq!(shown(&g, 90.0), ["92%"]);
        g.playing = 0;
        g.votes = Votes::default();
        assert_eq!(shown(&g, 200.0), ["--"]);
    }

    #[test]
    fn a_long_name_stays_on_its_card_and_leaves_room_for_the_mark() {
        for verified in [false, true] {
            let creator = Creator { verified, ..Default::default() };
            let game = Game { name: "Words without an end ".repeat(9), creator, ..Default::default() };
            let out = Bench::new(132.0, 300.0).frame(vec![], |ui| icon_row(ui, "one", &[game.clone()], &HashMap::new(), None, &mut vec![]));
            let limit = if verified { 110.0 } else { 130.0 };
            let name = find(&out, &game.name);
            assert!(name.right() <= limit + 1.0, "{name:?}");
        }
    }

    #[test]
    fn what_stands_in_is_as_large_as_what_comes() {
        for width in [720.0, 1160.0] {
            let high = |games: &[Game]| {
                let mut h = 0.0;
                Bench::new(width, 800.0).frame(vec![], |ui| {
                    if games.is_empty() { skeleton_grid(ui, 2) } else { wide_grid(ui, games, &HashMap::new(), None, &mut vec![]) }
                    h = ui.min_rect().height();
                });
                h
            };
            assert_eq!(high(&[]), high(&games(fit(width).0 as u64 * 2)));
        }
    }
}
