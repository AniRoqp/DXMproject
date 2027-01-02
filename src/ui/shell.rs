// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Everything around the pages: loading screen, top bar, search, account menu and status pill.

use std::mem::{discriminant, Discriminant};
use std::time::Duration;

use eframe::egui::{self, pos2, vec2, Color32, FontId, Rect, Sense, Stroke, Ui, Vec2};

use crate::api::format_commas;
use crate::app::DxmApp;
use crate::telemetry::panel;
use crate::theme::{bold, pal, Palette, BLUE, GREEN, ORANGE, RED};
use crate::types::{Action, Background, Page};
use crate::layout::Tab;
use crate::ui::customize::tab_icon;
use crate::ui::frame::{drag_area, FRAME_H};
use crate::ui::glass::{self, skin};
use crate::ui::icons::{paint_icon, Icon};
use crate::ui::widgets::*;

pub const BAR_H: f32 = 70.0;
pub const PAGE_W: f32 = 1180.0;
/// For shelves with the avatar beside them.
pub const WIDE_PAGE_W: f32 = 1640.0;

/// The loading screen never holds the app back longer than this.
const BOOT_MAX: f64 = 4.0;
/// Long enough to be seen, short enough not to be waited for.
const BOOT_MIN: f64 = 0.7;
const BOOT_LEAVE: f64 = 0.3;

#[derive(Default)]
pub struct Shell {
    pub search_open: bool,
    /// The search field was opened and doesn't have the keyboard yet.
    search_waits: bool,
    boot: Boot,
    page: Option<(PageKey, f64)>,
    lens: Option<(usize, f32, f64)>,
    /// The tab under the mouse.
    hovered: Option<Tab>,
    /// The menu under the picture shows how much of the PC the app uses.
    performance: bool,
    status: (String, f64),
}

#[derive(Default)]
enum Boot {
    #[default]
    Waiting,
    Showing {
        since: f64,
        ring: f32,
        lit: [Option<f64>; 4],
    },
    Leaving(f64),
    Done,
}

/// Tells pages apart. Two games are two pages, and so are two charts.
pub type PageKey = (Discriminant<Page>, u64);

fn page_key(page: &Page, chart: usize) -> PageKey {
    let which = match page {
        Page::Game(game) => game.universe,
        Page::Friend(user) => user.id,
        Page::Charts => chart as u64,
        _ => 0,
    };
    (discriminant(page), which)
}

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// Overshoots a little before settling, like the site's `cubic-bezier(.3, 1.35, .5, 1)`.
fn ease_back(t: f32) -> f32 {
    let u = t.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.2 * u * u * u + 1.2 * u * u
}

/// Slides a block up into place, `step` blocks after the first.
pub fn arrive<R>(ui: &mut Ui, step: usize, add: impl FnOnce(&mut Ui) -> R) -> R {
    let since: f64 = ui.data(|d| d.get_temp(egui::Id::NULL.with("page_since"))).unwrap_or(-10.0);
    let t = ((ui.input(|i| i.time) - since) as f32 - step.min(6) as f32 * 0.045) / 0.32;
    if t >= 1.0 {
        // Same nesting as below, so widgets keep their ids when the motion ends.
        return ui.scope(|ui| ui.scope(add).inner).inner;
    }
    ui.ctx().request_repaint();
    let k = ease_out(t);
    ui.scope(|ui| {
        ui.set_opacity(k);
        let shift = egui::emath::TSTransform::from_translation(vec2(0.0, (1.0 - k) * 18.0));
        ui.with_visual_transform(shift, add).inner
    })
    .inner
}

/// From here on the bar has room for the name and the Robux.
const WIDE_BAR: f32 = 940.0;

fn bar_width(window: f32) -> f32 {
    window.min(PAGE_W + 40.0) - 40.0
}

impl DxmApp {
    /// Height of everything above the page.
    pub fn header_h(&self) -> f32 {
        BAR_H + if self.settings.native_frame { 0.0 } else { FRAME_H }
    }

    pub fn page_key(&self) -> PageKey {
        page_key(&self.page, self.chart)
    }

    /// Remembers when the current page was opened, which is what `arrive` counts from.
    pub fn track_page(&mut self, ui: &Ui) {
        let key = self.page_key();
        let now = ui.input(|i| i.time);
        let since = match self.shell.page {
            Some((k, t)) if k == key => t,
            _ => now,
        };
        self.shell.page = Some((key, since));
        ui.data_mut(|d| d.insert_temp(egui::Id::NULL.with("page_since"), since));
    }

    /// A plain colour, on it a picture if there is one: the waves, or the user's own. Their own gets a
    /// veil, so that text stays readable on it.
    pub fn paint_app_background(&self, ctx: &egui::Context) {
        let area = ctx.content_rect();
        if !area.is_positive() {
            return;
        }
        let dark = ctx.global_style().visuals.dark_mode;
        let waves = skin(ctx).wall.clone();
        let (own, veil) = (self.settings.style.back.color, self.settings.style.back.dim.clamp(0.0, 0.85));
        let (colour, picture, veil) = match self.settings.style.back.shows {
            Background::Color => (Color32::from_rgb(own[0], own[1], own[2]), None, 0.0),
            Background::Waves => (Palette::of(dark).page, dark.then_some(&waves), 0.0),
            Background::Picture => (Palette::of(dark).page, self.wallpaper.picture(), veil),
        };
        let under = ctx.layer_painter(egui::LayerId::background());
        under.rect_filled(area, 0.0, colour);
        let Some(picture) = picture else { return };
        under.image(picture.id(), area, glass::cover_uv(picture.size_vec2(), area), Color32::WHITE);
        if veil > 0.0 {
            let tint = if dark { Color32::from_rgb(12, 14, 19) } else { Color32::from_rgb(248, 250, 252) };
            under.rect_filled(area, 0.0, tint.gamma_multiply(veil));
        }
    }

    /// The loading screen from the bio page: a ring that fills as things arrive, and one tile per
    /// thing that lights up. Returns false once the app itself should be drawn.
    pub fn boot_screen(&mut self, ui: &mut Ui) -> bool {
        let now = ui.input(|i| i.time);
        if self.cookie.is_none() {
            self.shell.boot = Boot::Done;
        }
        if matches!(self.shell.boot, Boot::Waiting) {
            self.shell.boot = Boot::Showing { since: now, ring: 0.0, lit: [None; 4] };
        }
        let ready = [
            self.me.is_some() || self.me_err.is_some(),
            !self.friends.is_empty() || self.friends_err.is_some() || self.last_auth_sync.is_some(),
            !self.recent.is_empty() || self.last_saved_sync.is_some(),
            self.sorts.is_some(),
        ];
        let skip = ui.input(|i| i.pointer.any_pressed() || i.key_pressed(egui::Key::Escape));
        let dt = ui.input(|i| i.stable_dt).min(0.05);

        let (p, lit, leaving) = match &mut self.shell.boot {
            Boot::Done | Boot::Waiting => return false,
            Boot::Showing { since, ring, lit } => {
                let age = now - *since;
                for (i, on) in ready.iter().enumerate() {
                    // One after the other even when everything was already cached.
                    if *on && lit[i].is_none() && age >= 0.08 + i as f64 * 0.11 {
                        lit[i] = Some(now);
                    }
                }
                let target = lit.iter().flatten().count() as f32 / 4.0;
                *ring += (target - *ring) * (dt * 9.0).min(1.0);
                let done = lit.iter().all(Option::is_some) && age >= BOOT_MIN;
                let state = (*ring, *lit, None);
                if done || age >= BOOT_MAX || (skip && age > 0.15) {
                    self.shell.boot = Boot::Leaving(now);
                }
                state
            }
            Boot::Leaving(at) => {
                let t = ((now - *at) / BOOT_LEAVE) as f32;
                if t >= 1.0 {
                    self.shell.boot = Boot::Done;
                    self.shell.page = None;
                    return false;
                }
                (1.0, [Some(0.0); 4], Some(t))
            }
        };
        self.preload_home(ui.ctx());
        paint_boot(ui, now as f32, p, lit, leaving);
        ui.ctx().request_repaint_after(Duration::from_millis(if leaving.is_some() { 16 } else { 33 }));
        true
    }

    /// Starts on the first screenful of pictures while the loading screen is still up.
    fn preload_home(&self, ctx: &egui::Context) {
        let ppp = ctx.pixels_per_point();
        let want = |url: Option<&String>, w: f32, h: f32| {
            let Some(url) = url.filter(|u| !u.is_empty()) else { return };
            let hint = egui::SizeHint::Size {
                width: (w * ppp).round() as u32,
                height: (h * ppp).round() as u32,
                maintain_aspect_ratio: true,
            };
            let _ = ctx.try_load_texture(url, egui::TextureOptions::default(), hint);
        };
        for g in self.favs.iter().take(8).chain(self.recent.iter().take(9)) {
            want(self.covers.icon.get(&g.universe), 132.0, 132.0);
        }
        for f in self.friends.iter().take(12) {
            want(Some(&f.face), 68.0, 68.0);
        }
        if let Some(me) = &self.me {
            want(Some(&me.player.face), 68.0, 68.0);
            want(Some(&me.body), 230.0, 230.0);
        }
        if let Some(g) = self.recent.first() {
            want(self.covers.wide.get(&g.universe), 720.0, 236.0);
        }
    }

    /// Whether the bar says how many Robux there are, in a window this wide.
    pub fn bar_shows_robux(&self, window: f32) -> bool {
        bar_width(window) >= WIDE_BAR && !self.has_tab(Tab::Robux)
    }

    fn has_tab(&self, tab: Tab) -> bool {
        self.settings.layout.tabs.iter().any(|t| t.tab == tab && t.shown)
    }

    pub fn top_bar(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let p = pal(ui);
        let full = ui.max_rect();
        if !self.settings.native_frame {
            drag_area(ui, full, "bar");
        }
        let bar = Rect::from_center_size(full.center(), vec2(bar_width(full.width()), 54.0));
        let wide = bar.width() >= WIDE_BAR;

        // Brand
        let brand = Rect::from_min_size(bar.min, vec2(if wide { 170.0 } else { 44.0 }, bar.height()));
        let logo = Rect::from_center_size(pos2(brand.left() + 19.0, brand.center().y), Vec2::splat(36.0));
        egui::Image::new(egui::include_image!("../../assets/logo.png")).paint_at(ui, logo);
        if wide {
            line(ui, pos2(logo.right() + 10.0, brand.center().y - 10.0), &self.settings.layout.name, bold(16.0), p.text, 130.0);
        }
        let brand = ui
            .interact(brand, ui.scope_id().with("brand"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        brand.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "DXMproject"));
        if brand.clicked() {
            acts.push(Action::Go(Page::Home));
        }

        // Right side
        let (bell, robux) = (!self.has_tab(Tab::Alerts), self.bar_shows_robux(full.width()));
        let right = Rect::from_min_max(pos2(bar.right() - 330.0, bar.top()), bar.max);
        let mut side = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(right)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        side.spacing_mut().item_spacing.x = 8.0;
        self.account_button(&mut side, robux, acts);
        if robux {
            self.robux_pill(&mut side, acts);
        }
        if bell {
            let open = self.page == Page::Notifications;
            let button = pill_icon(&mut side, Icon::Bell, "Alerts", open);
            self.unread_badge(&side, button.rect.center() + vec2(11.0, -11.0));
            if button.clicked() {
                acts.push(open_tab(Tab::Alerts));
            }
        }
        if icon_button(&mut side, Icon::Search, 38.0, "Search (Ctrl+K)").clicked() {
            self.shell.search_open = !self.shell.search_open;
        }
        let room = Rect::from_min_max(
            pos2(bar.left() + if wide { 170.0 } else { 44.0 } + 12.0, bar.top()),
            pos2(side.min_rect().left() - 12.0, bar.bottom()),
        );
        self.tabs(ui, bar, room, acts);
    }

    /// The pill in the middle, with a lens that glides to the open page.
    /// It sits in the middle of the window when there is room for that, and drops its words when
    /// there is not.
    fn tabs(&mut self, ui: &mut Ui, bar: Rect, room: Rect, acts: &mut Vec<Action>) {
        let p = pal(ui);
        let tabs: Vec<(Tab, Icon, String)> = self
            .settings
            .layout
            .tabs
            .iter()
            .filter(|t| t.shown)
            .map(|t| (t.tab, tab_icon(t.tab), t.text().to_owned()))
            .collect();
        if tabs.is_empty() {
            return;
        }
        let here = match self.page {
            Page::Home => Some(Tab::Home),
            Page::Charts => Some(Tab::Charts),
            Page::AddFriend | Page::Friend(_) => Some(Tab::Friends),
            Page::Avatar => Some(Tab::Avatar),
            Page::Shop => Some(Tab::Shop),
            Page::Studio => Some(Tab::Studio),
            Page::Robux => Some(Tab::Robux),
            Page::Notifications => Some(Tab::Alerts),
            Page::Settings => Some(Tab::Settings),
            _ => None,
        };
        let current = tabs.iter().position(|t| Some(t.0) == here);
        let n = tabs.len() as f32;
        let words = |t: &(Tab, Icon, String)| ui.painter().layout_no_wrap(t.2.clone(), bold(13.5), p.text).size().x;
        // Each tab is as wide as its word and icon. The space around them gives way first; the words
        // go only when that is not enough.
        let mut widths: Vec<f32> = tabs.iter().map(words).collect();
        let spare = (room.width() - 10.0 - widths.iter().sum::<f32>()) / n;
        let wide = spare >= 36.0;
        if wide {
            widths.iter_mut().for_each(|w| *w += spare.min(48.0));
        } else {
            widths.fill(((room.width() - 10.0) / n).clamp(30.0, 54.0));
        }
        let w = widths.iter().sum::<f32>() + 10.0;
        let center = bar.center().x.min(room.right() - w * 0.5).max(room.left() + w * 0.5);
        let pill = Rect::from_center_size(pos2(center, bar.center().y), vec2(w, 54.0));
        ui.painter().add(glass::bar_shape(ui.ctx(), &p, pill, 27));
        let tab = |i: f32| {
            let (x, w) = tab_span(&widths, i);
            Rect::from_min_size(pill.min + vec2(5.0 + x, 5.0), vec2(w, 44.0))
        };

        if let Some(cur) = current {
            let now = ui.input(|i| i.time);
            let (to, from, since) = self.shell.lens.unwrap_or((cur, cur as f32, -10.0));
            let at = |t: f32| from + (to as f32 - from) * ease_back(t);
            let mut t = (now - since) as f32 / 0.36;
            let mut x = at(t);
            if to != cur {
                self.shell.lens = Some((cur, x, now));
                t = 0.0;
            } else {
                self.shell.lens = Some((to, from, since));
            }
            if t < 1.0 {
                ui.ctx().request_repaint();
            } else {
                x = cur as f32;
            }
            ui.painter().rect_filled(tab(x), 22, p.inside.chosen);
            ui.painter().rect_stroke(
                tab(x),
                22,
                Stroke::new(1.0, Color32::from_white_alpha(28)),
                egui::StrokeKind::Inside,
            );
        } else {
            self.shell.lens = None;
        }

        let mut hovered = None;
        for (i, (which, icon, label)) in tabs.into_iter().enumerate() {
            let rect = tab(i as f32);
            let resp = ui
                .interact(rect, ui.scope_id().with(("tab", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            resp.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Tab, true, current == Some(i), &label)
            });
            let color = if current == Some(i) {
                Color32::from_rgb(124, 192, 255)
            } else if resp.hovered() || resp.has_focus() {
                p.text
            } else {
                p.text.gamma_multiply(0.78)
            };
            let color = if !p.is_glass() && current == Some(i) { BLUE } else { color };
            let icon_at = if wide {
                let font = bold(13.5);
                let g = ui.painter().layout_no_wrap(label.clone(), font, color);
                let w = 20.0 + 6.0 + g.size().x;
                let x = rect.center().x - w * 0.5;
                ui.painter().galley(pos2(x + 26.0, rect.center().y - g.size().y * 0.5), g, color);
                pos2(x + 10.0, rect.center().y)
            } else {
                rect.center()
            };
            paint_icon(ui, icon, icon_at, if wide { 20.0 } else { 23.0 }, color);
            if which == Tab::Alerts {
                self.unread_badge(ui, icon_at + vec2(9.0, -9.0));
            }
            let resp = if wide { resp } else { resp.on_hover_text(label) };
            if resp.hovered() {
                hovered = Some(which);
            }
            if resp.clicked() {
                acts.push(open_tab(which));
            }
        }
        if let Some(Action::Go(page)) = hovered.filter(|_| hovered != self.shell.hovered).map(open_tab) {
            acts.push(Action::Prepare(page));
        }
        self.shell.hovered = hovered;
    }

    fn unread_badge(&self, ui: &Ui, at: egui::Pos2) {
        let unread = self.notices.iter().filter(|n| !n.read).count();
        count_badge(ui, at, unread, if self.settings.silent { pal(ui).muted } else { ORANGE });
    }

    fn robux_pill(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let Some(me) = &self.me else { return };
        let (text, tip) = match me.robux {
            Some(v) => (format_commas(v), format!("{} Robux, click for prices", format_commas(v))),
            None => ("--".to_owned(), "Robux balance unavailable, right-click to refresh".to_owned()),
        };
        let resp = pill(ui, Some(Icon::Robux), &text, Fill::Glass, 38.0).on_hover_text(tip);
        if resp.clicked() {
            acts.push(Action::Go(Page::Robux));
        }
        let mut refresh = false;
        resp.context_menu(|ui| {
            if ui.button("Open transactions").clicked() {
                acts.push(Action::OpenUrl(crate::robux::TRANSACTIONS.into()));
                ui.close();
            }
            if ui.button("Refresh balance").clicked() {
                refresh = true;
                ui.close();
            }
        });
        if refresh {
            self.sync_auth_session(true);
        }
    }

    /// The user's picture, with the menu that has everything there is no room for in the bar.
    /// `robux`: the balance stands next to it and leads to that page already.
    fn account_button(&mut self, ui: &mut Ui, robux: bool, acts: &mut Vec<Action>) {
        let p = pal(ui);
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Account"));
        ui.painter().circle_filled(rect.center(), 20.0, p.inside.button);
        match self.me.as_ref().map(|m| &m.player.face).filter(|h| !h.is_empty()) {
            Some(url) => paint_remote(ui, Some(url), rect, 20),
            None => paint_icon(ui, Icon::Player, rect.center(), 22.0, p.muted),
        }
        let edge = Color32::from_white_alpha(if resp.hovered() { 130 } else { 50 });
        ui.painter().circle_stroke(rect.center(), 19.5, Stroke::new(1.0, edge));

        let mut toggle_theme = false;
        let open = egui::Popup::from_toggle_button_response(&resp)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .gap(8.0)
            .show(|ui| {
                if self.shell.performance {
                    if menu_row(ui, Icon::Back, "Performance and limits", p.text) {
                        self.shell.performance = false;
                    }
                    panel(ui, &mut self.settings.limits, acts);
                    return;
                }
                ui.set_width(236.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                let active = self.me.as_ref().map(|m| m.player.id);
                for account in self.saved_accounts.iter().map(|saved| &saved.player) {
                    let cur = Some(account.id) == active;
                    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &account.names.user));
                    if cur || r.hovered() {
                        ui.painter().rect_filled(rect, 13, if cur { p.inside.button } else { p.inside.hover });
                    }
                    let face = Rect::from_center_size(pos2(rect.left() + 24.0, rect.center().y), Vec2::splat(32.0));
                    ui.painter().circle_filled(face.center(), 16.0, p.inside.button);
                    paint_remote(ui, Some(&account.face), face, 16);
                    let at = pos2(face.right() + 10.0, rect.top() + 6.0);
                    line(ui, at, account.names.best(), bold(13.5), p.text, 140.0);
                    let handle = format!("@{}", account.names.user);
                    line(ui, at + vec2(0.0, 18.0), &handle, FontId::proportional(11.5), p.muted, 140.0);
                    if cur {
                        paint_icon(ui, Icon::Check, pos2(rect.right() - 16.0, rect.center().y), 18.0, GREEN);
                    } else if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        acts.push(Action::SwitchAccount(account.id));
                        ui.close();
                    }
                }
                let row = |ui: &mut Ui, icon, label: &str, color| {
                    let clicked = menu_row(ui, icon, label, color);
                    if clicked {
                        ui.close();
                    }
                    clicked
                };
                if row(ui, Icon::Plus, "Add account", p.text) {
                    acts.push(Action::SignIn);
                }
                menu_line(ui);
                if row(ui, Icon::Player, "My profile", p.text) {
                    acts.push(Action::Go(Page::Profile));
                }
                // The bell is always there, and the balance nearly always.
                let here = |tab| tab != Tab::Alerts && !(robux && tab == Tab::Robux);
                for item in self.settings.layout.tabs.iter().filter(|t| !t.shown && here(t.tab)) {
                    if row(ui, tab_icon(item.tab), item.text(), p.text) {
                        acts.push(open_tab(item.tab));
                    }
                }
                menu_line(ui);
                if menu_row(ui, Icon::Cpu, "Performance and limits", p.text) {
                    self.shell.performance = true;
                }
                if row(ui, Icon::Edit, "Customise", p.text) {
                    acts.push(Action::Customize);
                }
                let theme = if crate::theme::effective_dark_mode(&self.settings.style) { "Light mode" } else { "Dark mode" };
                toggle_theme = row(ui, Icon::Photo, theme, p.text);
                menu_line(ui);
                if row(ui, Icon::Exit, "Sign out", RED) {
                    acts.push(Action::SignOut);
                }
            });
        // Opened the next time, it begins with the menu again.
        self.shell.performance &= open.is_some();
        if toggle_theme {
            let dark = !crate::theme::effective_dark_mode(&self.settings.style);
            crate::theme::switch_mode(&mut self.settings.style, dark);
            crate::auth::save_settings(&self.settings);
            crate::theme::apply_theme(ui.ctx(), &self.settings.style);
        }
    }

    /// Search field that drops from the top bar. Returns true when a search was submitted.
    pub fn search_overlay(&mut self, ctx: &egui::Context, acts: &mut Vec<Action>) -> bool {
        let shortcut = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::K);
        let mut just_opened = false;
        if ctx.input_mut(|i| i.consume_shortcut(&shortcut)) {
            self.shell.search_open = !self.shell.search_open;
        }
        let id = egui::Id::NULL.with("search_overlay");
        let was_open = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        if self.shell.search_open && !was_open {
            just_opened = true;
        }
        ctx.data_mut(|d| d.insert_temp(id, self.shell.search_open));
        if !self.shell.search_open {
            return false;
        }
        let mut submit = false;
        let screen = ctx.input(|i| i.content_rect());
        let width = (screen.width() - 48.0).min(620.0);
        let area = egui::Area::new(id)
            .order(egui::Order::Foreground)
            .fixed_pos(pos2(screen.center().x - width * 0.5, self.header_h() + 2.0))
            .show(ctx, |ui| {
                let p = pal(ui);
                let (rect, _) = ui.allocate_exact_size(vec2(width, 56.0), Sense::hover());
                ui.painter().add(
                    egui::Shadow { offset: [0, 14], blur: 36, spread: 0, color: Color32::from_black_alpha(140) }
                        .as_shape(rect, 28)
                );
                ui.painter().rect_filled(rect, 28, p.popup);
                ui.painter().add(glass::bar_shape(ui.ctx(), &p, rect, 28));
                paint_icon(ui, Icon::Search, pos2(rect.left() + 28.0, rect.center().y), 21.0, p.muted);
                let mut row = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(Rect::from_min_max(rect.min + vec2(48.0, 0.0), rect.max - vec2(9.0, 0.0)))
                        .layout(egui::Layout::right_to_left(egui::Align::Center)),
                );
                if pill(&mut row, Some(Icon::Out), "Game link", Fill::Glass, 38.0)
                    .on_hover_text("Open, play or pin a game from its link or Place ID")
                    .clicked()
                {
                    acts.push(Action::OpenManualGame);
                    self.shell.search_open = false;
                }
                let edit = row.add_sized(
                    vec2(row.available_width() - 8.0, 32.0),
                    egui::TextEdit::singleline(&mut self.search)
                        .frame(egui::Frame::NONE)
                        .font(FontId::proportional(15.5))
                        .align(egui::Align2::LEFT_CENTER)
                        .hint_text("Search games, Place ID or link"),
                );
                // Asking once is not enough: egui forgets it if the click that opened the field was so
                // short that it began in this frame.
                let typing = ui.memory(|m| m.has_focus(edit.id));
                self.shell.search_waits = (self.shell.search_waits || just_opened) && !typing;
                if self.shell.search_waits {
                    edit.request_focus();
                }
                if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submit = true;
                }
            });
        let away = !just_opened && area.response.clicked_elsewhere();
        if submit || away || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.shell.search_open = false;
        }
        submit
    }

    /// The last message, for a few seconds, in a small pill at the bottom.
    pub fn status_pill(&mut self, ctx: &egui::Context) {
        const SHOWN: f64 = 6.0;
        let now = ctx.input(|i| i.time);
        if self.shell.status.0 != self.status {
            self.shell.status = (self.status.clone(), now);
        }
        let left = SHOWN - (now - self.shell.status.1);
        if self.status.is_empty() || left <= 0.0 {
            return;
        }
        ctx.request_repaint_after(Duration::from_secs_f64(left));
        let screen = ctx.input(|i| i.content_rect());
        egui::Area::new(egui::Id::NULL.with("status_pill"))
            .order(egui::Order::Foreground)
            .interactable(false)
            .anchor(egui::Align2::CENTER_BOTTOM, vec2(0.0, -20.0))
            .show(ctx, |ui| {
                let p = pal(ui);
                let max = (screen.width() - 80.0).min(620.0);
                let mut job = egui::text::LayoutJob::simple(self.status.clone(), bold(13.0), p.text, max);
                job.wrap.max_rows = 2;
                let galley = ui.painter().layout_job(job);
                let (rect, _) = ui.allocate_exact_size(galley.size() + vec2(36.0, 22.0), Sense::hover());
                ui.painter().rect_filled(rect, 20, p.popup);
                ui.painter().add(glass::bar_shape(ui.ctx(), &p, rect, 20));
                ui.painter().galley(rect.center() - galley.size() * 0.5, galley, p.text);
            });
    }
}

/// Left edge and width of tab `i`, or of the lens on its way between two tabs. It may be a little
/// past either end.
fn tab_span(widths: &[f32], i: f32) -> (f32, f32) {
    let Some(last) = widths.len().checked_sub(1) else { return (0.0, 0.0) };
    let left = |k: usize| widths[..k].iter().sum::<f32>();
    let a = (i.floor().max(0.0) as usize).min(last.saturating_sub(1));
    let b = (a + 1).min(last);
    let t = i - a as f32;
    (left(a) + (left(b) - left(a)) * t, widths[a] + (widths[b] - widths[a]) * t)
}

fn open_tab(tab: Tab) -> Action {
    Action::Go(match tab {
        Tab::Friends => return Action::OpenAddFriend,
        Tab::Home => Page::Home,
        Tab::Charts => Page::Charts,
        Tab::Avatar => Page::Avatar,
        Tab::Shop => Page::Shop,
        Tab::Studio => Page::Studio,
        Tab::Robux => Page::Robux,
        Tab::Alerts => Page::Notifications,
        Tab::Settings => Page::Settings,
    })
}

/// A round button at the top right. `on`: its page is open.
fn pill_icon(ui: &mut Ui, icon: Icon, tip: &str, on: bool) -> egui::Response {
    if !on {
        return icon_button(ui, icon, 38.0, tip);
    }
    pill(ui, Some(icon), "", Fill::Primary, 38.0).on_hover_text(tip)
}

fn menu_line(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
    let x = rect.shrink2(vec2(10.0, 0.0)).x_range();
    ui.painter().hline(x, rect.center().y, Stroke::new(1.0, pal(ui).muted.gamma_multiply(0.25)));
}

fn menu_row(ui: &mut Ui, icon: Icon, label: &str, color: Color32) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    if r.hovered() || r.has_focus() {
        ui.painter().rect_filled(rect, 12, pal(ui).inside.hover);
    }
    paint_icon(ui, icon, pos2(rect.left() + 20.0, rect.center().y), 18.0, color);
    line(ui, pos2(rect.left() + 38.0, rect.center().y - 9.0), label, FontId::proportional(13.5), color, 180.0);
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn paint_boot(ui: &Ui, now: f32, progress: f32, lit: [Option<f64>; 4], leaving: Option<f32>) {
    let screen = ui.ctx().input(|i| i.content_rect());
    let out = leaving.map_or(0.0, |t| t * t);
    let (alpha, zoom) = (1.0 - out, 1.0 + 0.08 * out);
    let tint = |c: Color32| c.gamma_multiply(alpha);
    let skin = skin(ui.ctx());
    let painter = ui.painter();

    // One turn of the float takes 3.2 s, up to 7 px high.
    let float = (1.0 - (now * std::f32::consts::TAU / 3.2).cos()) * 3.5;
    let c = screen.center() - vec2(0.0, 37.0 * zoom);
    let orb = c - vec2(0.0, float);
    let r = 78.0 * zoom;

    let glow = Rect::from_center_size(orb + vec2(0.0, 26.0), Vec2::splat(r * 1.5));
    painter.add(
        egui::epaint::RectShape::filled(glow, (r * 0.75) as u8, tint(Color32::from_rgb(0, 60, 160).gamma_multiply(0.7)))
            .with_blur_width(60.0),
    );
    painter.add(glass::tile_shape(ui.ctx(), Rect::from_center_size(orb, Vec2::splat(r * 2.0)), r as u8, BLUE, alpha));
    egui::Image::new(&skin.face)
        .corner_radius((57.0 * zoom) as u8)
        .tint(tint(Color32::WHITE))
        .paint_at(ui, Rect::from_center_size(orb, Vec2::splat(114.0 * zoom)));

    let ring = r - 3.0;
    painter.circle_stroke(orb, ring, Stroke::new(5.0, tint(Color32::from_white_alpha(30))));
    let blue = tint(Color32::from_rgb(88, 176, 255));
    arc(painter, orb, ring, 0.0, progress.clamp(0.0, 1.0), Stroke::new(5.0, blue));
    // A highlight running round the ring, brightest at its head.
    let head = now / 1.5 % 1.0;
    let at = |turn: f32| {
        let a = turn * std::f32::consts::TAU;
        orb + vec2(a.sin(), -a.cos()) * ring
    };
    let fade = move |_: Rect, pos: egui::Pos2| {
        let d = pos - orb;
        let turn = d.x.atan2(-d.y) / std::f32::consts::TAU;
        let k = (1.0 - (head - turn).rem_euclid(1.0) / 0.2).clamp(0.0, 1.0);
        Color32::from_rgb(170, 220, 255).gamma_multiply(0.7 * k * k * alpha)
    };
    painter.add(egui::epaint::PathShape {
        points: (0..=24).map(|i| at(head - 0.2 * (1.0 - i as f32 / 24.0))).collect(),
        closed: false,
        fill: Color32::TRANSPARENT,
        stroke: egui::epaint::PathStroke::new_uv(5.0, fade),
    });

    let tiles = [
        (Icon::Player, Color32::from_rgb(31, 139, 255)),
        (Icon::Users, Color32::from_rgb(34, 197, 90)),
        (Icon::Star, Color32::from_rgb(242, 183, 5)),
        (Icon::Charts, Color32::from_rgb(255, 45, 85)),
    ];
    for (i, (icon, glow)) in tiles.into_iter().enumerate() {
        let on = lit[i].map_or(0.0, |t| ((now - t as f32) / 0.4).clamp(0.0, 1.0));
        let size = 48.0 * zoom * (0.9 + 0.1 * ease_back(on));
        let at = c + vec2((i as f32 - 1.5) * 62.0 * zoom, r + 50.0 * zoom);
        let k = alpha * (0.32 + 0.68 * on);
        let glow = crate::theme::lerp_color(Color32::from_gray(90), glow, on);
        painter.add(glass::tile_shape(ui.ctx(), Rect::from_center_size(at, Vec2::splat(size)), 15, glow, k));
        let ink = crate::theme::lerp_color(Color32::from_gray(200), lighten(glow), on);
        paint_icon(ui, icon, at, 29.0 * size / 48.0, ink.gamma_multiply(k));
    }
}

fn lighten(c: Color32) -> Color32 {
    crate::theme::lerp_color(c, Color32::WHITE, 0.45)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lens_lands_exactly_on_tabs_of_any_width() {
        let w = [80.0, 100.0, 60.0];
        assert_eq!([0.0, 1.0, 2.0].map(|i| tab_span(&w, i)), [(0.0, 80.0), (80.0, 100.0), (180.0, 60.0)]);
        assert_eq!(tab_span(&w, 0.5), (40.0, 90.0));
        assert!(tab_span(&w, 2.1).0 > 180.0 && tab_span(&w, -0.1).0 < 0.0);
        assert_eq!((tab_span(&[50.0], 0.0), tab_span(&[], 0.0)), ((0.0, 50.0), (0.0, 0.0)));
    }

    #[test]
    fn easings_start_at_zero_and_settle_on_one() {
        for f in [ease_out, ease_back] {
            assert!(f(0.0).abs() < 1e-5 && (f(1.0) - 1.0).abs() < 1e-5);
            assert_eq!(f(4.0), f(1.0));
        }
        assert!(ease_back(0.7) > 1.0);
    }
}
