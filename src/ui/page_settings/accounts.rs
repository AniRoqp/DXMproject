// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The accounts saved on this PC.

use eframe::egui::{vec2, Align, Label, Layout, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2};

use super::{card, heading, in_demo};
use crate::app::DxmApp;
use crate::auth::SavedAccount;
use crate::theme::{bold, pal, GREEN, RED};
use crate::types::{Action, Player};
use crate::ui::widgets::{hint, muted, paint_remote, verified_mark};

pub(super) fn show(app: &mut DxmApp, ui: &mut Ui, acts: &mut Vec<Action>) {
    let mut wanted = Vec::new();
    let mut refresh = false;
    card(ui, |ui| {
        heading(ui, "Accounts", |ui| {
            if ui.button("+ Add account").clicked() {
                wanted.push(Action::SignIn);
            }
            if ui.button("Sign out").clicked() {
                wanted.push(Action::SignOut);
            }
            refresh = ui.button("Refresh").on_hover_text("Reads your profile and friends again").clicked();
        });
        ui.add_space(4.0);
        if app.saved_accounts.is_empty() {
            ui.label(muted(ui, "No account is saved on this PC yet.", 12.5));
        }
        ui.spacing_mut().item_spacing.y = 5.0;
        let me = app.me.as_ref().map(|me| me.player.id);
        for account in &app.saved_accounts {
            entry(ui, account, in_use(account, me, app.cookie.as_deref()), &mut wanted);
        }
    });
    if (refresh || !wanted.is_empty()) && !in_demo(app) {
        acts.append(&mut wanted);
        if refresh {
            app.status = "Reading your profile and friends again...".to_owned();
            app.sync_auth_session(true);
        }
    }
}

/// The profile takes a moment to load. Until then the session tells whose it is.
fn in_use(account: &SavedAccount, me: Option<u64>, session: Option<&str>) -> bool {
    me.map_or(session == Some(&account.cookie), |id| id == account.player.id)
}

fn entry(ui: &mut Ui, account: &SavedAccount, here: bool, wanted: &mut Vec<Action>) {
    let (p, Player { id, names, verified, face: picture, .. }) = (pal(ui), &account.player);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::hover());
    let fill = if here { p.inside.chosen.gamma_multiply(0.35) } else { p.inside.tile };
    ui.painter().rect(rect, 14, fill, Stroke::new(1.0, p.card.line), StrokeKind::Inside);

    let inside = UiBuilder::new().max_rect(rect.shrink2(vec2(10.0, 7.0))).layout(Layout::right_to_left(Align::Center));
    let mut ui = ui.new_child(inside);
    let remove = ui.button(RichText::new("Remove").size(11.5).color(RED));
    if remove.on_hover_text(format!("Forgets @{} on this PC", names.user)).clicked() {
        wanted.push(Action::RemoveAccount(*id));
    }
    if !here && ui.button("Switch").on_hover_text(format!("Use DXMproject as @{}", names.user)).clicked() {
        wanted.push(Action::SwitchAccount(*id));
    }
    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        let (face, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
        ui.painter().circle_filled(face.center(), 14.0, p.inside.waiting);
        paint_remote(ui, Some(picture), face, 14);
        ui.painter().circle_stroke(face.center(), 13.5, Stroke::new(1.0, p.card.line));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 2.0);
            ui.spacing_mut().interact_size.y = 18.0;
            ui.horizontal(|ui| {
                // A long name leaves room for what comes after it.
                let after = if *verified { 26.0 } else { 0.0 } + if here { 64.0 } else { 0.0 };
                ui.scope(|ui| {
                    ui.set_max_width((ui.available_width() - after).max(20.0));
                    ui.add(Label::new(RichText::new(names.best()).font(bold(13.0))).truncate());
                });
                if *verified {
                    verified_mark(ui, "Account", 14.0);
                }
                if here {
                    ui.label(RichText::new("• Active").size(11.5).color(GREEN));
                }
            });
            hint(ui, format!("@{}", names.user));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_profile_decides_who_is_signed_in_and_before_that_the_session() {
        let account = |id, cookie: &str| SavedAccount {
            player: Player { id, ..Player::default() },
            cookie: cookie.to_owned(),
            used: 0,
        };
        let a = account(7, "a");
        assert!(in_use(&a, Some(7), Some("renewed")));
        assert!(!in_use(&a, Some(8), Some("a")));
        assert!(in_use(&a, None, Some("a")));
        assert!(!in_use(&a, None, Some("b")) && !in_use(&a, None, None));
    }
}
