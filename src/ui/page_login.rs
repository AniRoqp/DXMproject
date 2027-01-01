// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Signing in with a code that is approved on a phone, or with an account this PC knows already.

use eframe::egui::{
    self, load::SizedTexture, pos2, vec2, Align, Align2, Color32, FontId, Id, Key, Layout, Rect,
    Response, RichText, Role, Sense, Stroke, TextureOptions, Ui, UiBuilder, Vec2,
};

use crate::app::{DxmApp, DEMO};
use crate::auth::SavedAccount;
use crate::theme::{bold, card_frame, pal, BLUE, GREEN, RED};
use crate::types::{Action, LoginCode, Page, SignInStep, Typed};
use crate::ui::glass;
use crate::ui::icons::{paint_icon, Icon};
use crate::ui::shell::arrive;
use crate::ui::widgets::*;

const CARD_W: f32 = 430.0;

/// What was clicked, to be done once the page is drawn.
enum Wish {
    SignIn,
    Leave,
    Copy(String),
    Switch(u64),
}

/// How far down something `tall` begins, a little above the middle.
fn top_of(tall: f32, room: f32) -> f32 {
    ((room - tall) * 0.45).max(8.0)
}

impl DxmApp {
    pub fn page_login(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let known = self.cookie.is_some();
        let width = ui.available_width().min(CARD_W);
        // Only known once it is drawn. When it turns out to be another, egui draws the frame again
        // before anybody sees it.
        let id = Id::NULL.with("login-height");
        let tall: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(330.0);
        let corner = ui.cursor().min + vec2((ui.available_width() - width) * 0.5, top_of(tall, ui.available_height()));
        let spot = Rect::from_min_size(corner, vec2(width, tall));

        let mut wish = None;
        let block = ui.scope_builder(UiBuilder::new().max_rect(spot).layout(Layout::top_down(Align::Center)), |ui| {
            arrive(ui, 0, |ui| {
                card_frame(ui, 28).show(ui, |ui| {
                    ui.set_width(width - 56.0);
                    heading(ui, known);
                    match &self.sign_in {
                        None => {
                            ui.add_space(18.0);
                            if pill_sized(ui, Some(Icon::Roblox), "Sign in with Quick Login", Fill::Primary, 48.0, 270.0).clicked() {
                                wish = Some(Wish::SignIn);
                            }
                            if known && pill(ui, None, "Back", Fill::Plain, 36.0).clicked() {
                                wish = Some(Wish::Leave);
                            }
                        }
                        Some(login) => {
                            ui.add_space(14.0);
                            if let Some(code) = progress(ui, &login.step) {
                                wish = Some(Wish::Copy(code));
                            }
                            ui.add_space(12.0);
                            if pill_sized(ui, Some(Icon::Refresh), "New code", Fill::Primary, 44.0, 230.0).clicked() {
                                wish = Some(Wish::SignIn);
                            }
                            if pill(ui, None, "Cancel", Fill::Plain, 36.0).clicked() {
                                wish = Some(Wish::Leave);
                            }
                        }
                    }
                    if !known && !self.saved_accounts.is_empty() {
                        ui.add_space(18.0);
                        remark(ui, "Or continue as");
                        ui.spacing_mut().item_spacing.y = 4.0;
                        for account in &self.saved_accounts {
                            if account_row(ui, account).clicked() {
                                wish = Some(Wish::Switch(account.player.id));
                            }
                        }
                    }
                });
                ui.add_space(14.0);
                remark(ui, "Goes straight to roblox.com. Your session is kept encrypted on this PC.");
            });
        });
        let now = block.response.rect.height();
        if (now - tall).abs() > 0.5 {
            ui.data_mut(|d| d.insert_temp(id, now));
            ui.ctx().request_discard("the sign-in card has another height");
        }

        let covered = self.shell.search_open || self.manual_game_open || egui::Popup::is_any_open(ui.ctx());
        if !covered && (known || self.sign_in.is_some()) && ui.input(|i| i.key_pressed(Key::Escape)) {
            wish = Some(Wish::Leave);
        }
        match wish {
            Some(Wish::SignIn | Wish::Switch(_)) if DEMO => self.status = "The demo has no accounts to sign in to.".to_owned(),
            Some(Wish::SignIn) => acts.push(Action::SignIn),
            Some(Wish::Switch(id)) => acts.push(Action::SwitchAccount(id)),
            Some(Wish::Copy(code)) => {
                ui.ctx().copy_text(code);
                self.status = "Code copied".to_owned();
            }
            Some(Wish::Leave) => {
                self.stop_sign_in();
                if known {
                    let back = if self.back == Page::Login { Page::Home } else { self.back.clone() };
                    acts.push(Action::Go(back));
                }
            }
            None => {}
        }
    }
}

fn heading(ui: &mut Ui, known: bool) {
    const TILE: f32 = 92.0;
    let (tile, _) = ui.allocate_exact_size(Vec2::splat(TILE), Sense::hover());
    ui.painter().add(glass::tile_shape(ui.ctx(), tile, (TILE * 0.5) as u8, BLUE, 1.0));
    let face = SizedTexture::from_handle(&glass::skin(ui.ctx()).face);
    egui::Image::from_texture(face).corner_radius(38).paint_at(ui, Rect::from_center_size(tile.center(), Vec2::splat(76.0)));
    ui.painter().circle_stroke(tile.center(), TILE * 0.5 - 1.25, Stroke::new(2.5, Color32::from_rgb(88, 176, 255)));

    ui.add_space(8.0);
    ui.label(RichText::new("DXMproject").font(bold(27.0)));
    let what = if known { "Add another Roblox account" } else { "Sign in with your Roblox account" };
    ui.label(RichText::new(what).color(pal(ui).muted));
}

impl LoginCode {
    pub fn status(&self) -> String {
        match &self.typed {
            Typed::NotYet => "Waiting for the code to be typed".to_owned(),
            Typed::By(name) => format!("Code entered by @{name}. Confirm it on that device."),
            Typed::BySomebody => "Code entered. Confirm it on that device.".to_owned(),
        }
    }
}

/// Where the sign-in stands. Returns the code when it was clicked.
fn progress(ui: &mut Ui, step: &SignInStep) -> Option<String> {
    let p = pal(ui);
    match step {
        SignInStep::Failed(why) => {
            ui.label(RichText::new(why).color(RED));
            None
        }
        SignInStep::Asking => {
            loader(ui, 34.0);
            ui.label(RichText::new("Asking Roblox for a code...").color(p.muted));
            None
        }
        SignInStep::Code(code) => {
            if let Some(picture) = &code.picture {
                let (paper, _) = ui.allocate_exact_size(Vec2::splat(196.0), Sense::hover());
                ui.painter().rect_filled(paper, 24, Color32::WHITE);
                // A few pixels for each square of the code. Smoothed, no camera could read it.
                egui::Image::from_bytes(picture.uri.clone(), picture.png.clone())
                    .texture_options(TextureOptions::NEAREST)
                    .paint_at(ui, Rect::from_center_size(paper.center(), Vec2::splat(168.0)));
                ui.add_space(6.0);
            }
            let clicked = code_tiles(ui, &code.text).clicked();
            ui.add_space(2.0);
            ui.label(muted(ui, "In the Roblox app, open Settings and then Quick sign in.\nOr go to roblox.com/crosslogin.", 12.5));
            let ink = if matches!(code.typed, Typed::NotYet) { p.text } else { GREEN };
            ui.label(RichText::new(code.status()).font(bold(13.0)).color(ink));
            clicked.then(|| code.text.clone())
        }
    }
}

/// The code, one tile for each character, and all of them together one button.
fn code_tiles(ui: &mut Ui, code: &str) -> Response {
    const GAP: f32 = 6.0;
    let p = pal(ui);
    let n = code.chars().count() as f32;
    let tile = vec2(38.0_f32.min((ui.available_width() + GAP) / n - GAP).floor(), 48.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(n * (tile.x + GAP) - GAP, tile.y), Sense::click());
    let resp = named(resp, Role::Button, "Copy code");
    for (i, c) in code.chars().enumerate() {
        let tile = Rect::from_min_size(rect.min + vec2(i as f32 * (tile.x + GAP), 0.0), tile);
        let fill = if lit(&resp) { p.inside.button_hover } else { p.inside.button };
        edged(ui, tile, 13, fill, p.card.line);
        ui.painter().text(tile.center(), Align2::CENTER_CENTER, c, bold(22.0), p.text);
    }
    resp.on_hover_text("Click to copy")
}

fn account_row(ui: &mut Ui, account: &SavedAccount) -> Response {
    let p = pal(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click());
    let player = &account.player;
    let name = player.names.best();
    let resp = named(resp, Role::Button, &format!("Continue as {name}"));
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let hot = lit(&resp);
    ui.painter().rect_filled(rect, 15, if hot { p.inside.button_hover } else { p.inside.tile });
    let face = Rect::from_center_size(pos2(rect.left() + 27.0, rect.center().y), Vec2::splat(34.0));
    ui.painter().circle_filled(face.center(), 17.0, p.inside.button);
    if player.face.is_empty() {
        paint_icon(ui, Icon::Player, face.center(), 19.0, p.muted);
    }
    paint_remote(ui, Some(&player.face), face, 17);
    let at = pos2(face.right() + 11.0, rect.top() + 8.0);
    let room = rect.right() - 40.0 - at.x;
    line(ui, at, name, bold(14.0), p.text, room);
    line(ui, at + vec2(0.0, 18.0), &format!("@{}", player.names.user), FontId::proportional(12.0), p.muted, room);
    paint_icon(ui, Icon::Forward, pos2(rect.right() - 22.0, rect.center().y), 18.0, if hot { p.text } else { p.muted });
    resp
}

#[cfg(test)]
mod tests {
    use super::bench::{find, texts, Bench};
    use super::*;
    use crate::types::{Names, Player};

    #[test]
    fn every_step_shows_what_there_is() {
        let shown = |step: &SignInStep| {
            let out = Bench::new(430.0, 600.0).frame(vec![], |ui| assert_eq!(progress(ui, step), None));
            texts(&out)
        };
        assert_eq!(shown(&SignInStep::Asking), ["Asking Roblox for a code..."]);
        assert_eq!(shown(&SignInStep::Failed("This code has run out.".to_owned())), ["This code has run out."]);
        let code = |typed| SignInStep::Code(LoginCode { text: "ABC".to_owned(), picture: None, typed });
        let said = |typed| {
            let all = shown(&code(typed));
            assert_eq!(all[..3], ["A", "B", "C"]);
            all.last().unwrap().clone()
        };
        assert_eq!(said(Typed::NotYet), "Waiting for the code to be typed");
        assert_eq!(said(Typed::By("mika".to_owned())), "Code entered by @mika. Confirm it on that device.");
        assert_eq!(said(Typed::BySomebody), "Code entered. Confirm it on that device.");
    }

    #[test]
    fn the_card_sits_a_little_high_and_never_off_the_top() {
        assert_eq!(top_of(330.0, 730.0), 180.0);
        assert_eq!((top_of(740.0, 730.0), top_of(900.0, 730.0)), (8.0, 8.0));
    }

    #[test]
    fn every_character_has_a_tile_and_all_are_one_button() {
        for (code, width) in [("ABC123", 374.0), ("ABCDEFGHJKLM", 374.0), ("A", 374.0)] {
            let (mut b, mut clicks) = (Bench::new(width, 400.0), 0);
            let out = b.frame(vec![], |ui| {
                code_tiles(ui, code);
                assert!(ui.min_rect().right() <= width, "{code}");
            });
            assert_eq!(texts(&out).concat(), code);
            let last = find(&out, &code[code.len() - 1..]).center();
            b.click(last, |ui| clicks += usize::from(code_tiles(ui, code).clicked()));
            assert_eq!(clicks, 1);
        }
    }

    #[test]
    fn a_saved_account_without_a_display_name_shows_its_name() {
        let mut account = SavedAccount {
            player: Player {
                id: 7,
                names: Names::new("builderman", "Somebody with a rather long display name that has no end"),
                ..Player::default()
            },
            cookie: String::new(),
            used: 0,
        };
        let mut b = Bench::new(374.0, 200.0);
        let out = b.frame(vec![], |ui| drop(account_row(ui, &account)));
        assert!(find(&out, &account.player.names.shown).right() <= 336.0);
        account.player.names.shown.clear();
        let out = b.frame(vec![], |ui| drop(account_row(ui, &account)));
        assert_eq!(texts(&out), ["builderman", "@builderman"]);
    }
}
