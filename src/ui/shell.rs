//! Everything around the pages: loading screen, top bar, search, account menu and status pill.

use std::time::Duration;

use eframe::egui::{self, pos2, vec2, Color32, FontId, Rect, Sense, Stroke, Vec2};

use crate::api::format_commas;
use crate::app::DxmApp;
use crate::theme::{bold, pal, BLUE, GREEN, ORANGE, RED};
use crate::types::{Action, BgMode, Page};
use crate::layout::Tab;
use crate::ui::customize::tab_icon;
use crate::ui::frame::{drag_area, FRAME_H};
use crate::ui::glass::{self, skin};
use crate::ui::icons::{paint_icon, Icon};
use crate::ui::widgets::*;

pub const BAR_H: f32 = 70.0;
pub const PAGE_W: f32 = 1180.0;

/// The loading screen never holds the app back longer than this.
const BOOT_MAX: f64 = 4.0;
/// Long enough to be seen, short enough not to be waited for.
const BOOT_MIN: f64 = 0.7;
const BOOT_LEAVE: f64 = 0.3;

#[derive(Default)]
pub struct Shell {
    pub search_open: bool,
    boot: Boot,
    page: Option<(PageKey, f64)>,
    lens: Option<(usize, f32, f64)>,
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

pub type PageKey = (u8, u64);

fn page_key(page: &Page, chart: usize) -> PageKey {
    match page {
        Page::Home => (0, 0),
        Page::Charts => (1, chart as u64),
        Page::Search => (2, 0),
        Page::Game(g) => (3, g.universe_id),
        Page::Friend(u) => (4, u.id),
        Page::AddFriend => (5, 0),
        Page::Profile => (6, 0),
        Page::Avatar => (7, 0),
        Page::Notifications => (8, 0),
        Page::Settings => (9, 0),
        Page::Login => (10, 0),
        Page::Robux => (11, 0),
    }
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
pub fn arrive<R>(ui: &mut egui::Ui, step: usize, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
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

impl DxmApp {
    /// Height of everything above the page.
    pub fn header_h(&self) -> f32 {
        BAR_H + if self.settings.native_frame { 0.0 } else { FRAME_H }
    }

    pub fn page_key(&self) -> PageKey {
        page_key(&self.page, self.chart)
    }

    /// Remembers when the current page was opened, which is what `arrive` counts from.
    pub fn track_page(&mut self, ui: &egui::Ui) {
        let key = self.page_key();
        let now = ui.input(|i| i.time);
        let since = match self.shell.page {
            Some((k, t)) if k == key => t,
            _ => now,
        };
        self.shell.page = Some((key, since));
        ui.data_mut(|d| d.insert_temp(egui::Id::NULL.with("page_since"), since));
    }

    /// Waves, a solid colour, or the user's own picture.
    pub fn paint_app_background(&self, ctx: &egui::Context) {
        let screen = ctx.input(|i| i.content_rect());
        if !screen.is_positive() {
            return;
        }
        let p = pal_ctx(ctx);
        let painter = ctx.layer_painter(egui::LayerId::background());
        match self.settings.bg_mode {
            BgMode::SolidColor => {
                let [r, g, b] = self.settings.bg_color;
                painter.rect_filled(screen, 0.0, Color32::from_rgb(r, g, b));
            }
            BgMode::ThemeDefault if self.settings.dark => {
                let wall = &skin(ctx).wall;
                painter.image(wall.id(), screen, glass::cover_uv(wall.size_vec2(), screen), Color32::WHITE);
            }
            BgMode::ThemeDefault => {
                painter.rect_filled(screen, 0.0, p.bg);
            }
            BgMode::Wallpaper => {
                painter.rect_filled(screen, 0.0, crate::theme::Palette::of(self.settings.dark).bg);
                if let Some((_, tex)) = &self.wallpaper_tex {
                    painter.image(tex.id(), screen, glass::cover_uv(tex.size_vec2(), screen), Color32::WHITE);
                    let shade = if self.settings.dark {
                        Color32::from_rgb(12, 14, 19)
                    } else {
                        Color32::from_rgb(248, 250, 252)
                    };
                    painter.rect_filled(screen, 0.0, shade.gamma_multiply(self.settings.bg_overlay.clamp(0.0, 0.85)));
                }
            }
        }
    }

    /// The loading screen from the bio page: a ring that fills as things arrive, and one tile per
    /// thing that lights up. Returns false once the app itself should be drawn.
    pub fn boot_screen(&mut self, ui: &mut egui::Ui) -> bool {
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
            want(self.icon.get(&g.universe_id), 132.0, 132.0);
        }
        for f in self.friends.iter().take(12) {
            want(Some(&f.headshot), 68.0, 68.0);
        }
        if let Some(me) = &self.me {
            want(Some(&me.user.headshot), 68.0, 68.0);
            want(Some(&me.avatar), 230.0, 230.0);
        }
        if let Some(g) = self.recent.first() {
            want(self.wide.get(&g.universe_id), 720.0, 236.0);
        }
    }

    pub fn top_bar(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) -> crate::telemetry::TelemetryActions {
        let p = pal(ui);
        let full = ui.max_rect();
        if !self.settings.native_frame {
            drag_area(ui, full, "bar");
        }
        let bar = Rect::from_center_size(full.center(), vec2(full.width().min(PAGE_W + 40.0) - 40.0, 54.0));
        let wide = bar.width() >= 1040.0;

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
        let mut perf = crate::telemetry::TelemetryActions::default();
        let right = Rect::from_min_max(pos2(bar.right() - 330.0, bar.top()), bar.max);
        let mut side = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(right)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        side.spacing_mut().item_spacing.x = 8.0;
        self.account_button(&mut side, acts);
        if wide {
            self.robux_pill(&mut side, acts);
        }
        perf_actions(&mut perf, crate::telemetry::perf_button(&mut side, &mut self.settings));
        if icon_button(&mut side, Icon::Search, 38.0, "Search (Ctrl+K)").clicked() {
            self.shell.search_open = !self.shell.search_open;
        }
        let room = Rect::from_min_max(
            pos2(bar.left() + if wide { 170.0 } else { 44.0 } + 12.0, bar.top()),
            pos2(side.min_rect().left() - 12.0, bar.bottom()),
        );
        self.tabs(ui, bar, room, acts);
        perf
    }

    /// The pill in the middle, with a lens that glides to the open page.
    /// It sits in the middle of the window when there is room for that, and drops its words when
    /// there is not.
    fn tabs(&mut self, ui: &mut egui::Ui, bar: Rect, room: Rect, acts: &mut Vec<Action>) {
        let p = pal(ui);
        let unread = self.notification_history.iter().filter(|n| !n.read).count();
        let tabs: Vec<(Tab, Icon, String)> = self
            .settings
            .layout
            .tabs
            .iter()
            .filter(|t| t.shown)
            .map(|t| (t.tab, tab_icon(t.tab), t.text().to_owned()))
            .collect();
        let here = match self.page {
            Page::Home => Some(Tab::Home),
            Page::Charts => Some(Tab::Charts),
            Page::AddFriend | Page::Friend(_) => Some(Tab::Friends),
            Page::Avatar => Some(Tab::Avatar),
            Page::Robux => Some(Tab::Robux),
            Page::Notifications => Some(Tab::Alerts),
            Page::Settings => Some(Tab::Settings),
            _ => None,
        };
        let current = tabs.iter().position(|t| Some(t.0) == here);
        let n = tabs.len() as f32;
        let words = |t: &(Tab, Icon, String)| ui.painter().layout_no_wrap(t.2.clone(), bold(13.5), p.text).size().x;
        let full_w = tabs.iter().map(words).fold(40.0, f32::max) + 38.0;
        let wide = full_w * n + 10.0 <= room.width();
        let tab_w = if wide { full_w } else { ((room.width() - 10.0) / n).clamp(30.0, 54.0) };
        let w = tab_w * n + 10.0;
        let center = bar.center().x.min(room.right() - w * 0.5).max(room.left() + w * 0.5);
        let pill = Rect::from_center_size(pos2(center, bar.center().y), vec2(w, 54.0));
        ui.painter().add(glass::bar_shape(ui.ctx(), &p, pill, 27));
        let tab = |i: f32| {
            Rect::from_min_size(pill.min + vec2(5.0 + i * tab_w, 5.0), vec2(tab_w, 44.0))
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
            ui.painter().rect_filled(tab(x), 22, p.selected_bg);
            ui.painter().rect_stroke(
                tab(x),
                22,
                Stroke::new(1.0, Color32::from_white_alpha(28)),
                egui::StrokeKind::Inside,
            );
        } else {
            self.shell.lens = None;
        }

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
            let color = if !p.liquid && current == Some(i) { BLUE } else { color };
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
                let c = if self.settings.notifications_silent { p.muted } else { ORANGE };
                count_badge(ui, icon_at + vec2(9.0, -9.0), unread, c);
            }
            let resp = if wide { resp } else { resp.on_hover_text(label) };
            if resp.clicked() {
                acts.push(match which {
                    Tab::Home => Action::Go(Page::Home),
                    Tab::Charts => Action::Go(Page::Charts),
                    Tab::Friends => Action::OpenAddFriend,
                    Tab::Avatar => Action::Go(Page::Avatar),
                    Tab::Robux => Action::Go(Page::Robux),
                    Tab::Alerts => Action::Go(Page::Notifications),
                    Tab::Settings => Action::Go(Page::Settings),
                });
            }
        }
    }

    fn robux_pill(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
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

    fn account_button(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let p = pal(ui);
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Account"));
        ui.painter().circle_filled(rect.center(), 20.0, p.widget_inactive);
        match self.me.as_ref().map(|m| &m.user.headshot).filter(|h| !h.is_empty()) {
            Some(url) => paint_remote(ui, Some(url), rect, 20),
            None => paint_icon(ui, Icon::User, rect.center(), 22.0, p.muted),
        }
        let edge = Color32::from_white_alpha(if resp.hovered() { 130 } else { 50 });
        ui.painter().circle_stroke(rect.center(), 19.5, Stroke::new(1.0, edge));

        let mut toggle_theme = false;
        egui::Popup::from_toggle_button_response(&resp)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .gap(8.0)
            .show(|ui| {
                ui.set_width(236.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                let active = self.me.as_ref().map(|m| m.user.id);
                for acc in &self.saved_accounts {
                    let cur = Some(acc.id) == active;
                    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &acc.name));
                    if cur || r.hovered() {
                        ui.painter().rect_filled(rect, 13, if cur { p.widget_inactive } else { p.hover_bg });
                    }
                    let face = Rect::from_center_size(pos2(rect.left() + 24.0, rect.center().y), Vec2::splat(32.0));
                    ui.painter().circle_filled(face.center(), 16.0, p.widget_inactive);
                    paint_remote(ui, Some(&acc.headshot), face, 16);
                    let at = pos2(face.right() + 10.0, rect.top() + 6.0);
                    line(ui, at, &acc.display, bold(13.5), p.text, 140.0);
                    let handle = format!("@{}", acc.name);
                    line(ui, at + vec2(0.0, 18.0), &handle, FontId::proportional(11.5), p.muted, 140.0);
                    if cur {
                        paint_icon(ui, Icon::Check, pos2(rect.right() - 16.0, rect.center().y), 18.0, GREEN);
                    } else if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        acts.push(Action::SwitchAccount(acc.id));
                        ui.close();
                    }
                }
                let theme = if self.settings.dark { "Light mode" } else { "Dark mode" };
                let items = [
                    (Icon::Plus, "Add account", p.text),
                    (Icon::User, "My profile", p.text),
                    (Icon::Edit, "Customise", p.text),
                    (Icon::Photo, theme, p.text),
                    (Icon::Exit, "Sign out", RED),
                ];
                for (i, (icon, label, color)) in items.into_iter().enumerate() {
                    if menu_row(ui, icon, label, color) {
                        match i {
                            0 => acts.push(Action::AddAccount),
                            1 => acts.push(Action::Go(Page::Profile)),
                            2 => acts.push(Action::Customize),
                            3 => toggle_theme = true,
                            _ => acts.push(Action::SignOut),
                        }
                        ui.close();
                    }
                }
            });
        if toggle_theme {
            self.settings.dark = !self.settings.dark;
            crate::auth::save_settings(&self.settings);
            crate::theme::apply_theme(ui.ctx(), &self.settings);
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
                ui.painter().rect_filled(rect, 28, p.window_bg);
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
                if just_opened {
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
                ui.painter().rect_filled(rect, 20, p.window_bg);
                ui.painter().add(glass::bar_shape(ui.ctx(), &p, rect, 20));
                ui.painter().galley(rect.center() - galley.size() * 0.5, galley, p.text);
            });
    }
}

fn perf_actions(into: &mut crate::telemetry::TelemetryActions, got: crate::telemetry::TelemetryActions) {
    into.settings_changed |= got.settings_changed;
    into.trim_ram_requested |= got.trim_ram_requested;
}

fn pal_ctx(ctx: &egui::Context) -> crate::theme::Palette {
    crate::theme::Palette::of(ctx.global_style().visuals.dark_mode)
}

fn menu_row(ui: &mut egui::Ui, icon: Icon, label: &str, color: Color32) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    if r.hovered() || r.has_focus() {
        ui.painter().rect_filled(rect, 12, pal(ui).hover_bg);
    }
    paint_icon(ui, icon, pos2(rect.left() + 20.0, rect.center().y), 18.0, color);
    line(ui, pos2(rect.left() + 38.0, rect.center().y - 9.0), label, FontId::proportional(13.5), color, 180.0);
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn paint_boot(ui: &egui::Ui, now: f32, progress: f32, lit: [Option<f64>; 4], leaving: Option<f32>) {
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
        (Icon::User, Color32::from_rgb(31, 139, 255)),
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
    fn easings_start_at_zero_and_settle_on_one() {
        for f in [ease_out, ease_back] {
            assert!(f(0.0).abs() < 1e-5 && (f(1.0) - 1.0).abs() < 1e-5);
            assert_eq!(f(4.0), f(1.0));
        }
        assert!(ease_back(0.7) > 1.0);
    }
}
