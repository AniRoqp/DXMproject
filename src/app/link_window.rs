// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The window that opens, plays or keeps a game from its link.

use std::time::Instant;

use eframe::egui::{self, vec2, Color32, Frame, Id, Key, Label, RichText, Stroke, Ui};

use super::questions::Ask;
use super::{DxmApp, DEMO};
use crate::api::{self, GameLink, LinkTo};
use crate::roblox_process::Seat;
use crate::theme::{pal, Palette, GREEN, RED};
use crate::types::*;
use crate::ui::icons::Icon;
use crate::ui::widgets::{headed, icon_button, loader, pill, text_box, Fill};

const MARGIN: i8 = 20;

#[derive(Default)]
pub(super) struct LinkWindow {
    /// Stays when the window is closed, in case that was an accident.
    text: String,
    /// What was recognised in it.
    link: Option<GameLink>,
    /// Why the last try didn't work.
    error: Option<String>,
    /// The cursor belongs in the field: the window has just been opened.
    opening: bool,
}

enum Wish {
    Close,
    LookUp(LinkUse),
}

impl LinkWindow {
    /// What the text is taken for, and whether it will do. `None`: there is no text.
    fn recognised(&self) -> Option<(String, bool)> {
        if self.text.trim().is_empty() {
            return None;
        }
        Some(match &self.link {
            Some(GameLink { to: LinkTo::Place(place), private_server }) => {
                let private = if private_server.is_some() { ", with a private server" } else { "" };
                (format!("Detected Place ID {place}{private}"), true)
            }
            Some(_) => ("This is a share link. The game is looked up when you choose a button.".to_owned(), true),
            None => ("Not a game link yet. 2753915549 or roblox.com/games/2753915549 would work.".to_owned(), false),
        })
    }

    fn is_private(&self) -> bool {
        self.link.as_ref().is_some_and(|link| link.private_server.is_some())
    }
}

impl DxmApp {
    pub(super) fn open_link_window(&mut self) {
        self.manual_game_open = true;
        self.link.opening = true;
        self.link.error = None;
    }

    /// Also while a link is being looked up; the answer is not wanted any more then.
    fn close_link_window(&mut self) {
        self.manual_game_open = false;
        self.give_up(Ask::LinkWindow);
    }

    fn look_up_link(&mut self, wanted: LinkUse) {
        let text = self.link.text.trim().to_owned();
        if text.is_empty() {
            self.link.error = Some("Paste a link or a place number first.".to_owned());
            return;
        }
        self.link.error = None;
        let cookie = self.cookie.clone();
        self.ask(
            Ask::LinkWindow,
            move || api::follow_link(&text, cookie.as_deref()),
            move |found| Msg::LinkInWindow { wanted, found },
        );
    }

    pub(super) fn link_found(&mut self, wanted: LinkUse, found: Outcome<LinkedGame>) {
        let found = match found {
            Ok(found) if self.manual_game_open => found,
            Ok(_) => return,
            Err(e) => {
                self.link.error = Some(e);
                return;
            }
        };
        self.manual_game_open = false;
        self.link = LinkWindow::default();
        self.request_thumbs([found.game.universe]);
        match wanted {
            LinkUse::Open => self.open_link(found),
            LinkUse::Favorite => self.add_fav(&found.game),
            LinkUse::Play if DEMO => self.demo_refuses(),
            LinkUse::Play => {
                let seat = found.private_server.map_or(Seat::Any, Seat::Private);
                self.join(found.place, Some(found.game), seat);
            }
        }
    }

    /// Call this before anything else in the frame looks at the keys: one Escape closes one thing.
    pub(super) fn close_link_window_with_escape(&mut self, ctx: &egui::Context) {
        if self.manual_game_open && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
            self.close_link_window();
        }
    }

    pub(super) fn link_window(&mut self, ctx: &egui::Context) {
        let screen = ctx.input(|i| i.content_rect());
        if !self.manual_game_open || !self.is_signed_in() || !screen.is_positive() {
            return;
        }
        let p = Palette::of(ctx.global_style().visuals.dark_mode);
        let width = (screen.width() - 48.0).clamp(320.0, 480.0) - f32::from(MARGIN) * 2.0;
        let card = Frame::new()
            .fill(p.popup)
            .stroke(Stroke::new(1.0, p.card.line))
            .corner_radius(p.radius)
            .inner_margin(MARGIN);
        let busy = self.asked.running(Ask::LinkWindow, Instant::now());
        let modal = egui::Modal::new(Id::NULL.with("link window"))
            .backdrop_color(Color32::from_black_alpha(140))
            .frame(card)
            .show(ctx, |ui| {
                ui.set_width(width);
                self.link.card(ui, width, busy)
            });
        let away = modal.backdrop_response.clicked().then_some(Wish::Close);
        match modal.inner.or(away) {
            Some(Wish::Close) => self.close_link_window(),
            Some(Wish::LookUp(wanted)) => self.look_up_link(wanted),
            None => {}
        }
    }
}

impl LinkWindow {
    fn card(&mut self, ui: &mut Ui, width: f32, busy: bool) -> Option<Wish> {
        let p = pal(ui);
        let mut wish = None;
        let small = |text: &str, color| Label::new(RichText::new(text).size(12.0).color(color)).wrap();

        headed(ui, "Open or Add Game by Link", 18.0, |ui| {
            if icon_button(ui, Icon::Close, 30.0, "Close").clicked() {
                wish = Some(Wish::Close);
            }
        });
        ui.add(small("A link to a game, a private server or a share link, or just the place number.", p.muted));
        ui.add_space(8.0);

        let hint = "https://www.roblox.com/games/2753915549 or 2753915549";
        let field = ui.add_enabled_ui(!busy, |ui| text_box(ui, &mut self.text, hint, width)).inner;
        if std::mem::take(&mut self.opening) {
            field.request_focus();
        }
        if field.changed() {
            self.link = api::parse_game_link(&self.text);
            self.error = None;
        }
        if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            wish = Some(Wish::LookUp(LinkUse::Open));
        }
        if let Some((text, good)) = self.recognised() {
            ui.add(small(&text, if good { GREEN } else { p.muted }));
        }
        if let Some(e) = &self.error {
            ui.add(small(e, RED));
        }
        ui.add_space(8.0);

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            let play = if self.is_private() { "Join Private Server" } else { "Play" };
            let buttons = [
                (Icon::Play, play, Fill::Primary, LinkUse::Play),
                (Icon::Star, "Put in Favorites", Fill::Glass, LinkUse::Favorite),
                (Icon::Forward, "Open Page", Fill::Glass, LinkUse::Open),
            ];
            for (icon, label, fill, wanted) in buttons {
                if ui.add_enabled_ui(!busy, |ui| pill(ui, Some(icon), label, fill, 34.0)).inner.clicked() {
                    wish = Some(Wish::LookUp(wanted));
                }
            }
            if busy {
                loader(ui, 16.0);
            }
        });
        wish
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::game;
    use crate::ui::widgets::bench::Bench;

    fn typed(text: &str) -> LinkWindow {
        LinkWindow { text: text.to_owned(), link: api::parse_game_link(text), ..LinkWindow::default() }
    }

    fn found(code: Option<&str>) -> LinkedGame {
        LinkedGame { game: game(5), place: 77, private_server: code.map(str::to_owned) }
    }

    fn answer(app: &mut DxmApp, wanted: LinkUse, found: Outcome<LinkedGame>) {
        app.do_action(Action::OpenManualGame);
        app.link.text = "77".into();
        app.look_up_link(wanted);
        app.take_in(Msg::LinkInWindow { wanted, found });
    }

    #[test]
    fn it_says_what_it_recognised() {
        let says = |text: &str| typed(text).recognised().unwrap_or_default();
        assert_eq!(says("  "), (String::new(), false));
        assert_eq!(says("2753915549"), ("Detected Place ID 2753915549".to_owned(), true));
        let (text, good) = says("https://www.roblox.com/games/2753915549/x?privateServerLinkCode=123");
        assert!(good && text.contains("2753915549") && text.contains("private"));
        let (text, good) = says("https://www.roblox.com/share?code=abc123&type=Server");
        assert!(good && text.contains("share link"));
        assert!(!says("hello there").1);
    }

    #[test]
    fn a_link_without_an_answer_can_be_closed() {
        let mut app = DxmApp::for_tests();
        app.do_action(Action::OpenManualGame);
        assert_eq!(app.questions(|app| app.look_up_link(LinkUse::Open)), 0, "no text");
        assert!(app.link.error.is_some());
        app.link.text = "77".into();
        assert_eq!(app.questions(|app| app.look_up_link(LinkUse::Open)), 1);
        app.close_link_window();
        assert!(!app.asked.running(Ask::LinkWindow, Instant::now()));
        app.take_in(Msg::LinkInWindow { wanted: LinkUse::Open, found: Ok(found(None)) });
        assert_eq!((&app.page, app.link.text.as_str()), (&Page::Home, "77"));
    }

    #[test]
    fn every_button_does_what_it_says() {
        let mut app = DxmApp::for_tests();
        answer(&mut app, LinkUse::Open, Err("There is no such place.".into()));
        assert!(app.manual_game_open);
        assert_eq!(app.link.error.as_deref(), Some("There is no such place."));

        answer(&mut app, LinkUse::Open, Ok(found(Some("abc"))));
        assert!(!app.manual_game_open && app.link.text.is_empty());
        assert!(matches!(&app.page, Page::Game(game) if game.universe == 5));
        assert_eq!(app.active_private_server, Some((5, 77, "abc".into())));

        answer(&mut app, LinkUse::Favorite, Ok(found(None)));
        assert_eq!(app.fav_ids, [50]);
        answer(&mut app, LinkUse::Favorite, Ok(found(None)));
        assert!(app.status.contains("already"), "{}", app.status);

        answer(&mut app, LinkUse::Play, Ok(found(None)));
        let started: Vec<u64> = app.just_launched.iter().map(|(place, _)| *place).collect();
        assert_eq!(started, if DEMO { vec![] } else { vec![77] }, "the place of the link, not that of the game");
    }

    #[test]
    fn escape_closes_it_before_anybody_else_hears_of_it() {
        let mut app = DxmApp::for_tests();
        app.do_action(Action::OpenManualGame);
        let mut bench = Bench::new(700.0, 500.0);
        bench.settle(|ui| app.link_window(ui.ctx()));
        assert!(app.manual_game_open);
        let escape = egui::Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let mut left = true;
        bench.frame(vec![escape], |ui| {
            app.close_link_window_with_escape(ui.ctx());
            left = ui.input(|i| i.key_pressed(Key::Escape));
        });
        assert!(!app.manual_game_open && !left);
    }
}
