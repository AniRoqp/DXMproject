// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The page of one game: its pictures, the card to play, rate and keep it, and the three tabs
//! below. The Servers tab is drawn by `servers_tab.rs`.

use eframe::egui::{
    self, pos2, vec2, Align, Color32, FontId, Label, Layout, Margin, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};

use crate::api::format_commas;
use crate::app::{DxmApp, DEMO};
use crate::studio::Target;
use crate::theme::{accent_color, bold, card_frame, compact, pal, BLUE, GREEN, RED};
use crate::types::{Action, Game, GameFacts, GamePass, GameTab, Offer, Vote};
use crate::ui::icons::{paint_icon, Icon};
use crate::ui::widgets::*;

const PAGE: f32 = 1080.0;
/// Free space inside the cards.
const PAD: f32 = 18.0;
/// Between the pictures and the card beside them.
const GAP: f32 = 26.0;
const TABS: [GameTab; 3] = [GameTab::About, GameTab::Store, GameTab::Servers];
const FACTS_PER_LINE: usize = 5;
const PASS_GAP: f32 = 12.0;

impl DxmApp {
    pub fn page_game(&mut self, ui: &mut Ui, g: &Game, acts: &mut Vec<Action>) {
        let width = ui.available_width().min(PAGE);
        let side = (ui.available_width() - width) * 0.5;
        ui.add_space(10.0);
        ui.horizontal_top(|ui| {
            ui.add_space(side);
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    if pill(ui, Some(Icon::Back), "Back", Fill::Glass, 36.0).clicked() {
                        acts.push(Action::Go(self.back.clone()));
                    }
                    at_end(ui, |ui| {
                        if pill(ui, Some(Icon::Out), "roblox.com", Fill::Plain, 36.0).clicked() {
                            acts.push(Action::OpenUrl(format!("https://www.roblox.com/games/{}", g.place)));
                        }
                    });
                });
                ui.add_space(12.0);
                self.game_page_top(ui, g, width, acts);
                ui.add_space(18.0);

                let chosen = TABS.iter().position(|t| *t == self.game_tab).unwrap_or(0);
                if let Some(i) = segmented(ui, &TABS.map(GameTab::label), chosen) {
                    acts.push(Action::SelectGameTab(TABS[i]));
                }
                ui.add_space(12.0);
                match self.game_tab {
                    GameTab::About => about(ui, g, self.facts_of(g)),
                    GameTab::Store => self.game_page_store(ui, g, acts),
                    GameTab::Servers => self.servers_tab(ui, g, acts),
                }
                ui.add_space(20.0);
            });
        });
    }

    /// What Roblox said about this game, and not about the one that was open before.
    pub(super) fn facts_of(&self, g: &Game) -> Option<&GameFacts> {
        self.game_facts.as_ref().filter(|x| x.universe == g.universe)
    }

    fn game_page_top(&mut self, ui: &mut Ui, g: &Game, width: f32, acts: &mut Vec<Action>) {
        let extra = self.facts_of(g);
        let (picture, card) = columns(width);
        let facts = Side {
            game: g,
            extra,
            favorite: is_favorite(extra, &self.fav_ids, g.place),
            editable: self.workshop.can_edit(g.universe),
            private: self.active_private_server.as_ref().filter(|s| s.0 == g.universe).map(|s| (s.1, s.2.as_str())),
        };
        let mut wanted = Vec::new();
        ui.horizontal_top(|ui| {
            self.game_page_pictures(ui, g, extra, picture, acts);
            ui.add_space(GAP - ui.spacing().item_spacing.x);
            ui.vertical(|ui| side_card(ui, &facts, vec2(card, picture.y), &mut wanted));
        });
        if DEMO && wanted.iter().any(|a| matches!(a, Action::Vote(..) | Action::ToggleFav(_))) {
            self.status = "The demo has no account, so it does not vote or keep favorites.".to_owned();
            wanted.clear();
        }
        acts.append(&mut wanted);
    }

    fn game_page_pictures(&self, ui: &mut Ui, g: &Game, extra: Option<&GameFacts>, size: Vec2, acts: &mut Vec<Action>) {
        let media = match extra {
            Some(x) if !x.gallery.pictures.is_empty() => x.gallery.pictures.as_slice(),
            _ => self.covers.wide.get(&g.universe).map(std::slice::from_ref).unwrap_or_default(),
        };
        let shown = picture_at(self.game_media_idx, media.len());

        // Whoever steps through the pictures wants to see them, so from the first step on the video
        // stays away until the pointer has left.
        let stepped_id = egui::Id::NULL.with(("game pictures stepped", g.universe));
        let mut stepped: bool = ui.data(|d| d.get_temp(stepped_id)).unwrap_or(false);
        let clip = self.current_card_preview().filter(|_| !stepped).and_then(|p| p.of(g.universe));
        let pic = picture(ui, shown.map(|i| &media[i]), clip, size, 22);
        let name = format!("Picture of {}", g.name);
        pic.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &name));

        match shown {
            Some(now) if media.len() > 1 => {
                if let Some(step) = picture_controls(ui, &pic, media.len(), now) {
                    stepped = true;
                    acts.push(step);
                }
            }
            // The hand would promise that a click does something.
            _ => {
                let _ = pic.clone().on_hover_cursor(egui::CursorIcon::Default);
            }
        }
        // Not `hovered()`: on an arrow or a dot the pointer is still on the picture.
        let here = ui.rect_contains_pointer(pic.rect);
        stepped &= here;
        ui.data_mut(|d| d.insert_temp(stepped_id, stepped));
        if here && !stepped {
            acts.push(Action::HoverGame(g.universe));
        }
    }

    fn game_page_store(&self, ui: &mut Ui, g: &Game, acts: &mut Vec<Action>) {
        let p = pal(ui);
        card(ui, |ui| {
            ui.label(RichText::new("Passes").font(bold(17.0)));
            ui.add_space(8.0);
            let (loading, err) = (self.game_passes_loading, self.game_passes_err.as_deref());
            let state = store_state(loading, err, self.facts_of(g).is_some(), self.game_passes.as_deref());
            match state {
                Store::Waiting | Store::Missing => {
                    if matches!(state, Store::Missing) {
                        acts.push(Action::SelectGameTab(GameTab::Store));
                    }
                    ui.horizontal(|ui| {
                        loader(ui, 16.0);
                        ui.label(RichText::new("Getting the passes").color(p.muted));
                    });
                }
                Store::Failed(why) => {
                    ui.label(RichText::new(format!("The passes could not be loaded: {why}")).color(RED));
                    ui.add_space(4.0);
                    if pill(ui, Some(Icon::Refresh), "Try again", Fill::Glass, 34.0).clicked() {
                        acts.push(Action::SelectGameTab(GameTab::Store));
                    }
                }
                Store::Empty => {
                    ui.label(RichText::new("This game sells no passes.").color(p.muted));
                }
                Store::Passes(passes) => pass_grid(ui, passes, acts),
            }
        });
    }
}

/// Size of the pictures, and width of the card that gets the rest of the page.
fn columns(page: f32) -> (Vec2, f32) {
    let w = (page * 0.59).round();
    (vec2(w, (w * 9.0 / 16.0).round()), page - w - GAP)
}

/// The app only counts up and down, so the number may belong to a game with more pictures.
fn picture_at(index: usize, count: usize) -> Option<usize> {
    index.checked_rem(count)
}

/// Arrows, dots and a click on the picture itself: whichever was used.
fn picture_controls(ui: &Ui, pic: &egui::Response, count: usize, now: usize) -> Option<Action> {
    let mut step = pic.clicked().then_some(Action::GameMediaStep(1));
    let area = pic.rect;
    let button = |spot: Rect, name: &str| {
        let resp = ui.interact(spot, pic.id.with(name), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
        let hot = resp.hovered() || resp.has_focus();
        (resp.clicked(), hot)
    };

    let arrow = Vec2::splat(34.0);
    let inset = 10.0 + arrow.x * 0.5;
    for (icon, x, by, name) in [
        (Icon::Back, area.left() + inset, -1, "Previous picture"),
        (Icon::Forward, area.right() - inset, 1, "Next picture"),
    ] {
        let spot = Rect::from_center_size(pos2(x, area.center().y), arrow);
        let (clicked, hot) = button(spot, name);
        let opacity = if hot { 235 } else { 190 };
        ui.painter().circle_filled(spot.center(), arrow.x * 0.5, Color32::from_rgba_unmultiplied(15, 18, 24, opacity));
        paint_icon(ui, icon, spot.center(), 22.0, Color32::WHITE);
        if clicked {
            step = Some(Action::GameMediaStep(by));
        }
    }
    for (i, dot) in dots(pos2(area.center().x, area.bottom() - 16.0), count, now).into_iter().enumerate() {
        let (clicked, hot) = button(dot.expand(3.0), &format!("Picture {} of {count}", i + 1));
        let opacity = if i == now { 255 } else if hot { 200 } else { 120 };
        ui.painter().rect_filled(dot, 4, Color32::from_white_alpha(opacity));
        if clicked {
            step = Some(Action::GameMediaSelect(i));
        }
    }
    step
}

/// One dot for each picture, side by side around `middle`. The current one is longer.
fn dots(middle: Pos2, count: usize, now: usize) -> Vec<Rect> {
    const DOT: f32 = 8.0;
    const LONG: f32 = 18.0;
    const SPACE: f32 = 6.0;
    let total = count as f32 * (DOT + SPACE) - SPACE + LONG - DOT;
    let mut x = middle.x - total * 0.5;
    let place = |i| {
        let dot = Rect::from_min_size(pos2(x, middle.y - DOT * 0.5), vec2(if i == now { LONG } else { DOT }, DOT));
        x = dot.right() + SPACE;
        dot
    };
    (0..count).map(place).collect()
}

/// What the card beside the pictures has to know.
struct Side<'a> {
    game: &'a Game,
    extra: Option<&'a GameFacts>,
    favorite: bool,
    /// The user made this game, or may edit it.
    editable: bool,
    /// Place and code of a private server whose link was pasted.
    private: Option<(u64, &'a str)>,
}

/// `size` is the least it takes: a long name makes it higher than the pictures, never wider.
fn side_card(ui: &mut Ui, s: &Side, size: Vec2, acts: &mut Vec<Action>) {
    let (p, g) = (pal(ui), s.game);
    card_frame(ui, PAD as i8).show(ui, |ui| {
        let width = size.x - PAD * 2.0;
        ui.set_width(width);
        ui.set_min_height(size.y - PAD * 2.0);

        ui.add(Label::new(RichText::new(&g.name).font(bold(24.0))).wrap());
        if !g.creator.name.is_empty() {
            ui.horizontal(|ui| {
                let verified = g.creator.verified || s.extra.is_some_and(|x| x.creator_verified);
                let room = if verified { width - 28.0 } else { width };
                ui.scope(|ui| {
                    ui.set_max_width(room);
                    ui.add(Label::new(muted(ui, format!("By {}", g.creator.name), 13.0)).truncate());
                });
                if verified {
                    verified_mark(ui, "Creator", 14.0);
                }
            });
        }
        if let Some(x) = s.extra.filter(|x| !x.maturity.label.is_empty()) {
            ui.label(muted(ui, &x.maturity.label, 12.0));
        }

        ui.add_space(16.0);
        if pill_sized(ui, Some(Icon::Play), "Play", Fill::Primary, 48.0, width).clicked() {
            acts.push(Action::Play(g.clone()));
        }
        if s.editable && pill_sized(ui, Some(Icon::Cube), "Edit in Studio", Fill::Glass, 38.0, width).clicked() {
            acts.push(Action::OpenInStudio(Target::Place { place: g.place, universe: g.universe }));
        }
        if let Some((place, code)) = s.private {
            let button = egui::Button::new(RichText::new("Join Private Server Link").font(bold(13.0)))
                .fill(p.inside.tile)
                .stroke(Stroke::new(1.0, accent_color(ui)))
                .corner_radius(16);
            if ui.add_sized(vec2(width, 32.0), button).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                acts.push(Action::JoinPrivateServer(place, code.to_owned()));
            }
        }

        ui.add_space(10.0);
        rating(ui, s, width, acts);
    });
}

/// Favorite, the two votes, and how they stand.
fn rating(ui: &mut Ui, s: &Side, width: f32, acts: &mut Vec<Action>) {
    const SPACE: f32 = 6.0;
    let (p, g) = (pal(ui), s.game);
    let w = (width - SPACE * 2.0) / 3.0;
    let plain = [p.inside.tile, p.card.line, p.muted, p.text];

    // Beside narrow pictures there is only room for the star. Both words come and go together.
    let longest = ui.painter().layout_no_wrap("Favorited".to_owned(), FontId::proportional(12.0), p.text).size().x;
    let word = if s.favorite { "Favorited" } else { "Favorite" };
    let text = if Mark::ICON + Mark::SPACE + longest + 16.0 <= w { word } else { "" };

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SPACE;
        let look = if s.favorite { [p.inside.tile, RED, RED, RED] } else { plain };
        let star = Mark { icon: Icon::Star, text, name: word, on: s.favorite, look, usable: true }.show(ui, w);
        if star.clicked() {
            acts.push(Action::ToggleFav(g.clone()));
        }
        if text.is_empty() {
            star.on_hover_text(word);
        }

        let (own, usable) = s.extra.map_or((None, false), |x| (x.mine.vote, x.mine.may_vote));
        for (way, icon, votes, color, name) in [
            (Vote::Up, Icon::Like, g.votes.up, GREEN, "Vote up on Roblox"),
            (Vote::Down, Icon::Dislike, g.votes.down, RED, "Vote down on Roblox"),
        ] {
            let on = own == Some(way);
            let look = match (on, usable) {
                (true, _) => [color, color, Color32::WHITE, Color32::WHITE],
                (false, true) => plain,
                (false, false) => [p.inside.tile, p.card.line, p.muted, p.muted],
            };
            let button = Mark { icon, text: &compact(votes), name, on, look, usable }.show(ui, w);
            if button.clicked() {
                acts.push(Action::Vote(g.universe, vote_after(own, way)));
            }
            button.on_hover_text(match (usable, on) {
                (false, _) => "To vote, sign in and play this game once",
                (true, true) => "Take your vote back",
                (true, false) => name,
            });
        }
    });
    if let Some(share) = g.votes.share_up() {
        ui.add_space(SPACE);
        let (bar, _) = ui.allocate_exact_size(vec2(width, 4.0), Sense::hover());
        ui.painter().rect_filled(bar, 2, p.card.line);
        ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(width * share, 4.0)), 2, GREEN);
    }
}

/// One of the three buttons for favorite and votes.
struct Mark<'a> {
    icon: Icon,
    /// Left away when empty.
    text: &'a str,
    /// What screen readers say.
    name: &'a str,
    on: bool,
    /// Behind it, its edge, icon and text.
    look: [Color32; 4],
    usable: bool,
}

impl Mark<'_> {
    const ICON: f32 = 17.6;
    const SPACE: f32 = 6.0;

    fn show(self, ui: &mut Ui, width: f32) -> egui::Response {
        let sense = if self.usable { Sense::click() } else { Sense::hover() };
        let (rect, mut resp) = ui.allocate_exact_size(vec2(width, 32.0), sense);
        resp.widget_info(|| {
            let name = format!("{} {}", self.name, self.text);
            egui::WidgetInfo::selected(egui::Role::Button, self.usable, self.on, name.trim())
        });
        let [mut fill, edge, icon, ink] = self.look;
        if self.usable {
            resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            if fill == pal(ui).inside.tile && (resp.hovered() || resp.has_focus()) {
                fill = pal(ui).inside.button_hover;
            }
        }
        ui.painter().rect(rect, 14, fill, Stroke::new(1.0, edge), StrokeKind::Inside);

        let text = ui.painter().layout_no_wrap(self.text.to_owned(), FontId::proportional(12.0), ink);
        let behind = if self.text.is_empty() { 0.0 } else { Self::SPACE + text.size().x };
        let x = rect.center().x - (Self::ICON + behind) * 0.5;
        paint_icon(ui, self.icon, pos2(x + Self::ICON * 0.5, rect.center().y), Self::ICON, icon);
        ui.painter().galley(pos2(x + Self::ICON + Self::SPACE, rect.center().y - text.size().y * 0.5), text, ink);
        resp
    }
}

/// Roblox knows best. Until it has answered, what this PC remembers counts.
fn is_favorite(extra: Option<&GameFacts>, here: &[u64], place: u64) -> bool {
    extra.and_then(|x| x.mine.favorite).unwrap_or_else(|| here.contains(&place))
}

/// Voting the same way again takes the vote back.
fn vote_after(own: Option<Vote>, clicked: Vote) -> Option<Vote> {
    (own != Some(clicked)).then_some(clicked)
}

/// A card over the whole width of the page.
fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    card_frame(ui, PAD as i8).wide(ui, |ui| {
        add(ui);
    });
}

fn about(ui: &mut Ui, g: &Game, extra: Option<&GameFacts>) {
    let p = pal(ui);
    card(ui, |ui| {
        ui.label(RichText::new("Description").font(bold(17.0)));
        ui.add_space(8.0);
        let text = match g.about.trim() {
            "" => RichText::new("Its makers have not written anything about it.").color(p.muted),
            text => RichText::new(text),
        };
        ui.add(Label::new(text.size(13.5)).wrap());

        if let Some(x) = extra.filter(|x| !x.maturity.label.is_empty()) {
            ui.add_space(8.0);
            let edge = Stroke::new(1.0, p.card.line);
            let frame = egui::Frame::new().fill(p.inside.tile).stroke(edge).corner_radius(14);
            frame.inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&x.maturity.label).font(bold(13.0)));
                    ui.label(muted(ui, &x.maturity.reasons, 13.0));
                });
            });
        }

        ui.add_space(4.0);
        ui.separator();
        ui.add_space(4.0);
        ui.spacing_mut().item_spacing = Vec2::splat(10.0);
        let w = ((ui.available_width() + 10.0) / FACTS_PER_LINE as f32 - 10.0).floor();
        for line in facts(g, extra).chunks(FACTS_PER_LINE) {
            ui.horizontal_top(|ui| {
                for (name, value) in line {
                    ui.allocate_ui_with_layout(vec2(w, 46.0), Layout::top_down(Align::Center), |ui| {
                        ui.set_min_size(vec2(w, 46.0));
                        ui.spacing_mut().item_spacing.y = 5.0;
                        ui.add_space(4.0);
                        // A label that had to be cut shows all of itself on hover.
                        ui.add(Label::new(muted(ui, *name, 11.5)).truncate());
                        ui.add(Label::new(RichText::new(value).font(bold(13.5))).truncate());
                    });
                }
            });
        }
    });
}

/// The numbers under the description. `--` stands for everything that isn't known.
fn facts(g: &Game, extra: Option<&GameFacts>) -> [(&'static str, String); 10] {
    let known = |read: fn(&GameFacts) -> String| {
        extra.map(read).filter(|text| !text.is_empty()).unwrap_or_else(|| "--".to_owned())
    };
    fn supported(v: Option<bool>) -> String {
        v.map_or("", |v| if v { "Supported" } else { "Not Supported" }).to_owned()
    }
    [
        ("Active", compact(g.playing)),
        ("Favorites", known(|x| format_commas(x.favorites))),
        ("Visits", known(|x| compact(x.visits) + "+")),
        ("Voice Chat", known(|x| supported(x.chat.voice))),
        ("Camera", known(|x| supported(x.chat.camera))),
        ("Created", known(|x| x.dates.created.clone().unwrap_or_default())),
        ("Updated", known(|x| x.dates.updated.clone().unwrap_or_default())),
        ("Server Size", known(|x| if x.server_size > 0 { x.server_size.to_string() } else { String::new() })),
        ("Genre", known(|x| x.genre.main.clone())),
        ("Subgenre", known(|x| x.genre.sub.clone())),
    ]
}

enum Store<'a> {
    /// Something is on its way.
    Waiting,
    /// Nobody has asked for the passes, or the answer got lost when the game was loaded again.
    Missing,
    Failed(&'a str),
    Empty,
    Passes(&'a [GamePass]),
}

/// `game_known` is false as long as nothing was heard about the game itself.
fn store_state<'a>(
    loading: bool,
    err: Option<&'a str>,
    game_known: bool,
    passes: Option<&'a [GamePass]>,
) -> Store<'a> {
    match (err, passes) {
        _ if loading => Store::Waiting,
        (Some(why), _) => Store::Failed(why),
        _ if !game_known => Store::Waiting,
        (_, None) => Store::Missing,
        (_, Some([])) => Store::Empty,
        (_, Some(passes)) => Store::Passes(passes),
    }
}

/// How many passes go in a line, and how wide they are. They always fill it.
fn pass_columns(room: f32) -> (usize, f32) {
    let n = ((room + PASS_GAP) / (168.0 + PASS_GAP)).round().max(2.0);
    (n as usize, ((room + PASS_GAP) / n - PASS_GAP).floor())
}

fn price_text(offer: Offer) -> String {
    match offer {
        Offer::Owned => "Owned ✓".to_owned(),
        Offer::ForSale(price) => format!("R$ {}", format_commas(price)),
        Offer::NotForSale => "Off Sale".to_owned(),
    }
}

fn pass_grid(ui: &mut Ui, passes: &[GamePass], acts: &mut Vec<Action>) {
    let (columns, w) = pass_columns(ui.available_width());
    ui.spacing_mut().item_spacing = Vec2::splat(PASS_GAP);
    for line in passes.chunks(columns) {
        ui.horizontal_top(|ui| {
            for pass in line {
                pass_tile(ui, pass, w, acts);
            }
        });
    }
}

fn pass_tile(ui: &mut Ui, pass: &GamePass, w: f32, acts: &mut Vec<Action>) {
    const INSET: f32 = 8.0;
    let p = pal(ui);
    let side = w - INSET * 2.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, side + 92.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let owned = pass.offer == Offer::Owned;
    let edge = if owned { GREEN } else { p.card.line };
    ui.painter().rect(rect, 14, p.inside.tile, Stroke::new(1.0, edge), StrokeKind::Inside);

    let inside = egui::UiBuilder::new().id_salt(("pass", pass.id)).max_rect(rect.shrink(INSET));
    let mut ui = ui.new_child(inside.layout(Layout::top_down(Align::Center)));
    ui.spacing_mut().item_spacing.y = 4.0;
    let about = |resp: egui::Response| match pass.about.trim() {
        "" => resp,
        text => resp.on_hover_text(text),
    };
    let image = picture(&mut ui, Some(&pass.picture), None, Vec2::splat(side), 8);
    image.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &pass.name));
    let mut open = about(image).clicked();
    ui.add_space(2.0);
    about(ui.add(Label::new(RichText::new(&pass.name).font(bold(13.0))).truncate().selectable(false)));
    let color = if owned { GREEN } else { p.muted };
    ui.add(Label::new(RichText::new(price_text(pass.offer)).size(12.5).color(color)).truncate());

    let (word, fill, ink) = match pass.offer {
        Offer::ForSale(_) => ("Buy Pass ↗", BLUE, Color32::WHITE),
        Offer::Owned | Offer::NotForSale => ("View Pass ↗", p.card.line, p.text),
    };
    let text = RichText::new(word).font(bold(12.0)).color(ink);
    let button = egui::Button::new(text).small().fill(fill).stroke(Stroke::NONE).corner_radius(10).min_size(vec2(side, 26.0));
    let spot = Rect::from_min_max(pos2(rect.left() + INSET, rect.bottom() - INSET - 26.0), rect.max - Vec2::splat(INSET));
    open |= ui.put(spot, button).on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
    if open {
        acts.push(Action::OpenUrl(format!("https://www.roblox.com/game-pass/{}", pass.id)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Chat, Creator, Dates, Genre, Maturity, Opinion, Style, Votes};
    use crate::ui::glass;

    fn game() -> Game {
        Game {
            universe: 1,
            place: 2,
            name: "[UPDATE] A game with a name that is longer than any card is wide".to_owned(),
            creator: Creator { name: "A studio that also took its time to find a good name".to_owned(), verified: false },
            playing: 758_500,
            votes: Votes { up: 13_100_000, down: 1_100_000 },
            ..Default::default()
        }
    }

    fn extra() -> GameFacts {
        GameFacts {
            universe: 1,
            creator_verified: true,
            genre: Genre { main: "Roleplay & Avatar Sim".to_owned(), ..Default::default() },
            dates: Dates { created: Some("Jan 16, 2019".to_owned()), updated: Some("Dec 25, 2026".to_owned()) },
            visits: 1_234_567,
            favorites: 1_234_567,
            server_size: 12,
            chat: Chat { voice: Some(false), camera: Some(true) },
            maturity: Maturity {
                label: "Maturity: Mild".to_owned(),
                reasons: "Violence (Mild/Repeated), Blood (Unrealistic/Light), Fear (Mild)".to_owned(),
            },
            mine: Opinion { vote: Some(Vote::Up), may_vote: true, ..Default::default() },
            ..Default::default()
        }
    }

    fn pass(offer: Offer) -> GamePass {
        let name = "A pass with quite a long name".to_owned();
        GamePass { id: 7, name, about: String::new(), picture: String::new(), offer }
    }

    /// Lets `add` draw a few frames in this much room, and returns the room it took.
    fn took(room: f32, mut add: impl FnMut(&mut Ui)) -> Vec2 {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx, Vec::new());
        crate::theme::apply_theme(&ctx, &Style::default());
        glass::install(&ctx, glass::SkinPixels::decode());
        let mut size = Vec2::ZERO;
        for _ in 0..3 {
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 2000.0));
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                let inside = Rect::from_min_size(Pos2::ZERO, vec2(room, 2000.0));
                let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inside));
                add(&mut ui);
                size = ui.min_size();
            });
            out.textures_delta.clear();
        }
        size
    }

    #[test]
    fn the_picture_number_always_fits() {
        assert_eq!((picture_at(9, 8), picture_at(7, 8), picture_at(0, 1)), (Some(1), Some(7), Some(0)));
        assert_eq!(picture_at(3, 0), None);
    }

    #[test]
    fn dots_are_centred_and_the_current_one_is_longer() {
        let all = dots(pos2(200.0, 50.0), 8, 2);
        assert_eq!(all.len(), 8);
        assert_eq!(all[0].left() + all[7].right(), 400.0);
        assert!(all.iter().enumerate().all(|(i, d)| d.width() == if i == 2 { 18.0 } else { 8.0 } && d.center().y == 50.0));
        assert!(all.windows(2).all(|d| d[1].left() - d[0].right() == 6.0));
    }

    #[test]
    fn the_top_fills_the_page_exactly() {
        for (page, picture, beside) in [
            (1080.0, vec2(637.0, 358.0), 417.0),
            (1000.0, vec2(590.0, 332.0), 384.0),
            (740.0, vec2(437.0, 246.0), 277.0),
            (720.0, vec2(425.0, 239.0), 269.0),
        ] {
            assert_eq!(columns(page), (picture, beside));
        }
    }

    #[test]
    fn nothing_is_wider_than_the_page() {
        let (g, x) = (game(), extra());
        let passes = vec![pass(Offer::ForSale(1234)); 9];
        for page in [720.0, 740.0, 1000.0, 1080.0] {
            let (picture, beside) = columns(page);
            for favorite in [false, true] {
                let side = Side { game: &g, extra: Some(&x), favorite, editable: true, private: Some((2, "code")) };
                let size = took(beside, |ui| side_card(ui, &side, vec2(beside, picture.y), &mut Vec::new()));
                assert!(size.x <= beside + 0.1, "card at {page}: {size}");
            }
            let size = took(page, |ui| about(ui, &g, Some(&x)));
            assert!(size.x <= page + 0.1, "about at {page}: {size}");
            let size = took(page, |ui| card(ui, |ui| pass_grid(ui, &passes, &mut Vec::new())));
            assert!(size.x <= page + 0.1, "passes at {page}: {size}");
        }
    }

    #[test]
    fn a_short_card_is_as_high_as_the_pictures() {
        let g = Game { name: "Short".to_owned(), ..Default::default() };
        let side = Side { game: &g, extra: None, favorite: false, editable: false, private: None };
        let size = took(417.0, |ui| side_card(ui, &side, vec2(417.0, 358.0), &mut Vec::new()));
        assert!((size - vec2(417.0, 358.0)).length() < 0.1, "{size}");
    }

    #[test]
    fn facts_that_are_not_known_are_dashes() {
        let values = facts(&game(), None).map(|f| f.1);
        assert_eq!(values[0], "758.5K");
        assert!(values[1..].iter().all(|v| v == "--"));
    }

    #[test]
    fn facts_read_like_words() {
        let of = |name: &str, x: &GameFacts| facts(&game(), Some(x)).into_iter().find(|f| f.0 == name).unwrap().1;
        let mut x = extra();
        for (name, value) in [
            ("Favorites", "1,234,567"),
            ("Visits", "1.2M+"),
            ("Voice Chat", "Not Supported"),
            ("Camera", "Supported"),
            ("Created", "Jan 16, 2019"),
            ("Server Size", "12"),
            ("Subgenre", "--"),
        ] {
            assert_eq!(of(name, &x), value, "{name}");
        }
        // What is there when Roblox did not answer.
        (x.chat.camera, x.server_size) = (None, 0);
        assert_eq!((of("Camera", &x), of("Server Size", &x)), ("--".to_owned(), "--".to_owned()));
    }

    #[test]
    fn price_texts() {
        for (offer, text) in [
            (Offer::Owned, "Owned ✓"),
            (Offer::NotForSale, "Off Sale"),
            (Offer::ForSale(1234), "R$ 1,234"),
            (Offer::ForSale(0), "R$ 0"),
        ] {
            assert_eq!(price_text(offer), text);
        }
    }

    #[test]
    fn passes_fill_the_line() {
        assert_eq!([1044.0, 704.0, 684.0, 200.0].map(|room| pass_columns(room).0), [6, 4, 4, 2]);
        for room in 684..=1044 {
            let (n, w) = pass_columns(room as f32);
            let used = n as f32 * (w + PASS_GAP) - PASS_GAP;
            assert!((130.0..=190.0).contains(&w) && used <= room as f32 && used > room as f32 - n as f32, "{room}: {n} of {w}");
        }
    }

    #[test]
    fn no_passes_is_only_said_when_they_were_read() {
        let name = |s: Store| match s {
            Store::Waiting => "waiting",
            Store::Missing => "missing",
            Store::Failed(_) => "failed",
            Store::Empty => "empty",
            Store::Passes(_) => "passes",
        };
        let (none, some): (&[GamePass], _) = (&[], [pass(Offer::NotForSale)]);
        for (loading, err, game_known, passes, state) in [
            (true, None, true, Some(none), "waiting"),
            (true, None, true, None, "waiting"),
            (false, None, false, None, "waiting"),
            (false, None, false, Some(&some[..]), "waiting"),
            (false, None, true, None, "missing"),
            (false, Some("HTTP 500"), true, None, "failed"),
            (false, None, true, Some(none), "empty"),
            (false, None, true, Some(&some[..]), "passes"),
        ] {
            assert_eq!(name(store_state(loading, err, game_known, passes)), state);
        }
    }

    #[test]
    fn a_second_click_takes_the_vote_back() {
        assert_eq!(vote_after(Some(Vote::Up), Vote::Up), None);
        assert_eq!(vote_after(Some(Vote::Up), Vote::Down), Some(Vote::Down));
        assert_eq!(vote_after(None, Vote::Up), Some(Vote::Up));
    }

    #[test]
    fn roblox_has_the_last_word_on_favorites() {
        let with = |favorite| GameFacts { mine: Opinion { favorite, ..Default::default() }, ..extra() };
        assert!(!is_favorite(Some(&with(Some(false))), &[2], 2));
        assert!(is_favorite(Some(&with(Some(true))), &[], 2));
        assert!(is_favorite(Some(&with(None)), &[2], 2));
        assert!(is_favorite(None, &[2], 2) && !is_favorite(None, &[1], 2));
    }
}
