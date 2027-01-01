// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The list of everything that was announced since the start, and two cards on how things stand.
//! The cards that slide in over the other pages are in [`toast`].

mod toast;

use std::sync::OnceLock;
use std::time::Instant;

use eframe::egui::{self, vec2, Color32, Label, Margin, Rect, RichText, Sense, Shape, Ui, Vec2};

use crate::app::{DxmApp, DEMO, ROBLOX_DOWNLOAD};
use crate::auth::save_settings;
use crate::roblox_process::recent_roblox_processes;
use crate::theme::{bold, card_frame, pal, paint_glass_sheen, BLUE, GREEN, ORANGE, RED};
use crate::types::{Action, Notice, NoticeButton, NoticeKind, NoticeLine, NoticeSource, Page, Piece, SocialTab};
use crate::ui::glass;
use crate::ui::icons::Icon;
use crate::ui::people::{column, cut, face, nothing, pill_width, tinted, Relation};
use crate::ui::shell::arrive;
use crate::ui::widgets::{at_end, headed, muted, pill, Fill};

const WIDTH: f32 = 780.0;
const BUTTON: f32 = 22.0;

/// Seconds on a clock that also runs while the window is hidden, which egui's does not.
/// `NoticeLine::came` is read from it.
pub fn clock() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

fn age(secs: f64) -> String {
    let secs = secs.max(0.0) as u64;
    match secs {
        0..5 => "just now".into(),
        5..60 => format!("{secs}s ago"),
        60..3600 => format!("{}m ago", secs / 60),
        _ => format!("{}h ago", secs / 3600),
    }
}

/// What there is to see of a kind.
struct Look {
    /// `None`: the accent of the style in use.
    color: Option<Color32>,
    /// `None`: an exclamation mark.
    sign: Option<Icon>,
    /// How long the pop-up stays, in seconds.
    stays: f64,
}

impl Look {
    fn of(kind: NoticeKind) -> Self {
        let (color, sign, stays) = match kind {
            NoticeKind::FriendRequest => (Some(GREEN), Some(Icon::Plus), 8.5),
            NoticeKind::Update => (None, Some(Icon::Download), 10.0),
            NoticeKind::Good => (Some(GREEN), Some(Icon::Check), 5.0),
            // It asks for attention, and nothing is lost. So it isn't red.
            NoticeKind::Trouble => (Some(ORANGE), None, 7.5),
        };
        Self { color, sign, stays }
    }

    fn color(&self, ui: &Ui) -> Color32 {
        self.color.unwrap_or_else(|| pal(ui).accent.fill)
    }
}

fn origin(source: NoticeSource) -> (&'static str, Color32) {
    match source {
        NoticeSource::Roblox => ("Roblox API", BLUE),
        NoticeSource::App => ("DXMproject", GREEN),
        NoticeSource::Process => ("Process", ORANGE),
    }
}

impl DxmApp {
    /// The buttons that still make sense, and whether each is the main one. A request may have been
    /// answered elsewhere since it was announced.
    pub fn open_buttons<'a>(&self, notice: &'a Notice) -> Vec<(&'a NoticeButton, bool)> {
        let answered =
            |action: &Action| matches!(action, Action::AcceptFriendRequest(who, _) if self.relation_to(*who) != Relation::AskedUs);
        notice.buttons.iter().enumerate().filter(|(_, b)| !answered(&b.action)).map(|(i, b)| (b, i == 0)).collect()
    }

    /// Returns what the pressed button does.
    fn notice_buttons(&self, ui: &mut Ui, buttons: &[(&NoticeButton, bool)], color: Color32) -> Option<Action> {
        let mut pressed = None;
        for (NoticeButton { label, action }, main) in buttons {
            let busy = matches!(action, Action::AcceptFriendRequest(who, _) if self.social_responding.contains(who));
            let button = ui.add_enabled_ui(!busy, |ui| match main {
                true => tinted(ui, None, label, color, vec2(0.0, BUTTON)),
                false => pill(ui, None, label, Fill::Glass, BUTTON),
            });
            if button.inner.clicked() {
                pressed = Some(action.clone());
            }
        }
        pressed
    }

    pub fn page_notifications(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let first = acts.len();
        self.notices.iter_mut().for_each(|n| n.read = true);
        column(ui, WIDTH, |ui| {
            ui.add_space(10.0);
            arrive(ui, 0, |ui| self.alerts_top(ui));
            ui.add_space(10.0);
            arrive(ui, 1, |ui| self.status_cards(ui, acts));
            ui.add_space(10.0);
            arrive(ui, 2, |ui| {
                if self.notices.is_empty() {
                    card_frame(ui, 16).wide(ui, |ui| {
                        nothing(ui, "Nothing has happened yet", "Friend requests, updates and news about Roblox on this PC show up here.");
                    });
                }
                ui.spacing_mut().item_spacing.y = 6.0;
                let now = clock();
                for line in self.notices.iter().rev() {
                    acts.extend(ui.push_id(line.notice.id, |ui| self.entry(ui, line, now)).inner);
                }
            });
            ui.add_space(20.0);
        });
        self.demo_stays_offline(acts, first);
    }

    fn alerts_top(&mut self, ui: &mut Ui) {
        const H: f32 = 32.0;
        card_frame(ui, 15).wide(ui, |ui| {
            headed(ui, "Notifications", 20.0, |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if !self.notices.is_empty() && pill(ui, None, "Clear", Fill::Glass, H).clicked() {
                    self.notices.clear();
                }
                if pill(ui, None, "Check Now", Fill::Glass, H)
                    .on_hover_text("Look for updates of Roblox and DXMproject, and for friend requests")
                    .clicked()
                {
                    self.check_everything();
                }
                let silent = self.settings.silent;
                let button = if silent {
                    tinted(ui, None, "Silent: On", ORANGE, vec2(0.0, H))
                } else {
                    pill(ui, None, "Silent: Off", Fill::Glass, H)
                };
                if button.on_hover_text("Silent keeps the pop-ups away. This list goes on as before.").clicked() {
                    self.settings.silent = !silent;
                    save_settings(&self.settings);
                }
            });
        });
    }

    fn check_everything(&mut self) {
        self.check_updates(true);
        self.check_app_updates(true);
        if !DEMO && !self.social_loading.contains(&SocialTab::Requests) {
            self.load_social_tab(SocialTab::Requests, Piece::First);
        }
    }

    /// Two cards side by side, both as high as the higher one.
    fn status_cards(&self, ui: &mut Ui, acts: &mut Vec<Action>) {
        const GAP: f32 = 10.0;
        let p = pal(ui);
        let size = vec2((ui.available_width() - GAP) * 0.5, 0.0);
        let top = ui.cursor().min;
        let spots = [top, top + vec2(size.x + GAP, 0.0)].map(|at| Rect::from_min_size(at, size));
        let backs = [(); 2].map(|()| ui.painter().add(Shape::Noop));
        let mut height = 0.0_f32;
        for (i, spot) in spots.iter().enumerate() {
            let builder = egui::UiBuilder::new().id_salt(("status", i)).max_rect(*spot);
            let mut card = ui.new_child(builder.layout(egui::Layout::top_down(egui::Align::Min)));
            egui::Frame::new().inner_margin(Margin::same(14)).show(&mut card, |ui| {
                ui.set_width(ui.available_width());
                match i {
                    0 => self.roblox_status(ui, acts),
                    _ => self.app_status(ui, acts),
                }
            });
            height = height.max(card.min_rect().height());
        }
        for (spot, back) in spots.into_iter().zip(backs) {
            let card = Rect::from_min_size(spot.min, vec2(size.x, height));
            ui.painter().set(back, glass::card_shape(ui.ctx(), &p, card, p.radius));
            paint_glass_sheen(ui.painter(), card, p.radius, p);
        }
        ui.allocate_exact_size(vec2(size.x * 2.0 + GAP, height), Sense::hover());
    }

    fn roblox_status(&self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let waiting = self.social_lists.get(&SocialTab::Requests).map_or(0, |list| list.items.len());
        status_head(ui, "Roblox API", BLUE, |ui| match waiting {
            0 => _ = quiet(ui, "0 pending"),
            n => {
                let label = format!("{n} Request{}", if n == 1 { "" } else { "s" });
                if pill(ui, None, &label, Fill::Glass, BUTTON).clicked() {
                    acts.push(Action::OpenRequests);
                }
            }
        });
        let newer = self.roblox_update_available.as_ref().map(|build| build.version.as_str());
        // Before Roblox has answered, the account is only the one from the last run.
        let account = self.me.as_ref().filter(|_| DEMO || self.last_auth_sync.is_some());
        quiet(ui, roblox_line(newer, account.map(|m| m.player.names.user.as_str()), self.me_err.is_some()));
        if let Some(version) = newer {
            let label = format!("Download v{version}");
            if tinted(ui, None, &label, pal(ui).accent.fill, vec2(0.0, 28.0)).clicked() {
                acts.push(Action::OpenUrl(ROBLOX_DOWNLOAD.into()));
            }
        }
    }

    fn app_status(&self, ui: &mut Ui, acts: &mut Vec<Action>) {
        // The demo doesn't look at what runs on this PC.
        let running: Vec<u32> = if DEMO { Vec::new() } else { recent_roblox_processes().iter().map(|r| r.pid).collect() };
        status_head(ui, concat!("DXMproject v", env!("CARGO_PKG_VERSION")), GREEN, |ui| {
            if running.is_empty() {
                quiet(ui, format!("Auto-kill: {}", if self.settings.close_roblox { "On" } else { "Off" }));
            } else if tinted(ui, None, "Kill Roblox", RED, vec2(0.0, BUTTON)).clicked() {
                acts.push(Action::KillRobloxProcesses);
            }
        });
        quiet(ui, running_line(&running));
        if let Some(release) = &self.update.newer {
            let label = format!("Update to v{}", release.version);
            if tinted(ui, None, &label, pal(ui).accent.fill, vec2(0.0, 28.0)).clicked() {
                acts.push(Action::Go(Page::Settings));
            }
        }
    }

    fn entry(&self, ui: &mut Ui, NoticeLine { notice: n, came, .. }: &NoticeLine, now: f64) -> Option<Action> {
        const FACE: f32 = 32.0;
        let p = pal(ui);
        let buttons = self.open_buttons(n);
        let mut pressed = None;
        card_frame(ui, 12).wide(ui, |ui| {
            ui.spacing_mut().interact_size.y = 0.0;
            ui.horizontal(|ui| {
                match &n.picture {
                    Some(url) => {
                        let (spot, _) = ui.allocate_exact_size(Vec2::splat(FACE), Sense::hover());
                        face(ui, spot.center(), FACE, url, &n.title);
                    }
                    None => {
                        let (bar, _) = ui.allocate_exact_size(vec2(4.0, 22.0), Sense::hover());
                        ui.painter().rect_filled(bar, 2, Look::of(n.kind).color(ui));
                    }
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 7.0;
                        let (source, color) = origin(n.source);
                        ui.label(RichText::new(source).font(bold(11.5)).color(color));
                        ui.label(muted(ui, "•", 11.5));
                        // "59m ago" and its gap.
                        let room = ui.available_width() - 62.0;
                        cut(ui, room, Label::new(RichText::new(&n.title).font(bold(13.0))));
                        at_end(ui, |ui| {
                            ui.label(muted(ui, age(now - came), 11.5));
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let beside: f32 = buttons.iter().map(|(b, _)| pill_width(ui, false, b.label, BUTTON) + 6.0).sum();
                        let room = (ui.available_width() - beside).max(80.0);
                        ui.vertical(|ui| {
                            ui.set_width(room);
                            quiet(ui, &n.body);
                        });
                        pressed = self.notice_buttons(ui, &buttons, p.accent.fill);
                    });
                });
            });
        });
        pressed
    }
}

fn quiet(ui: &mut Ui, text: impl Into<String>) -> egui::Response {
    ui.label(muted(ui, text, 12.0))
}

/// First line of a status card: its name, and what can be done on the right.
fn status_head(ui: &mut Ui, title: &str, color: Color32, right: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(bold(13.0)).color(color));
        at_end(ui, right);
    });
}

/// Says only what is known. That no newer Roblox was found is not worth a word: the check may not
/// have run yet, or may have failed.
fn roblox_line(newer: Option<&str>, account: Option<&str>, failed: bool) -> String {
    match (newer, account) {
        (Some(version), _) => format!("Roblox {version} is ready to be installed."),
        _ if failed => "No connection to Roblox right now.".into(),
        (_, Some(name)) => format!("Connected as @{name}."),
        _ => "Connecting to Roblox...".into(),
    }
}

fn running_line(pids: &[u32]) -> String {
    let list = pids.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
    match pids.len() {
        0 => "Roblox is not running on this PC.".into(),
        1 => format!("Roblox is running, process {list}."),
        n => format!("{n} copies of Roblox are running, processes {list}."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{text_on, Palette};

    #[test]
    fn ages() {
        for (secs, want) in [
            (-3.0, "just now"),
            (0.0, "just now"),
            (4.9, "just now"),
            (5.0, "5s ago"),
            (59.9, "59s ago"),
            (60.0, "1m ago"),
            (3599.0, "59m ago"),
            (3600.0, "1h ago"),
            (90000.0, "25h ago"),
        ] {
            assert_eq!(age(secs), want);
        }
        assert!(clock() <= clock());
    }

    #[test]
    fn colours_and_the_text_on_them() {
        let ink = Color32::from_rgb(0x10, 0x13, 0x1A);
        for (kind, color, text) in [
            (NoticeKind::FriendRequest, Some(GREEN), ink),
            (NoticeKind::Good, Some(GREEN), ink),
            (NoticeKind::Trouble, Some(ORANGE), ink),
            (NoticeKind::Update, None, Color32::WHITE),
        ] {
            let got = Look::of(kind).color;
            assert_eq!((got, text_on(got.unwrap_or(Palette::of(true).accent.fill))), (color, text), "{kind:?}");
        }
    }

    #[test]
    fn the_roblox_card_claims_no_more_than_it_knows() {
        for (newer, account, failed, want) in [
            (Some("0.700"), Some("lea"), true, "Roblox 0.700 is ready to be installed."),
            (None, Some("lea"), true, "No connection to Roblox right now."),
            (None, Some("lea"), false, "Connected as @lea."),
            (None, None, false, "Connecting to Roblox..."),
        ] {
            assert_eq!(roblox_line(newer, account, failed), want);
        }
    }

    #[test]
    fn running_copies_are_listed() {
        assert_eq!(running_line(&[]), "Roblox is not running on this PC.");
        assert_eq!(running_line(&[12]), "Roblox is running, process 12.");
        assert_eq!(running_line(&[12, 340]), "2 copies of Roblox are running, processes 12, 340.");
    }
}
