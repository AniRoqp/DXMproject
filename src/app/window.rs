// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What happens in every frame, the window with its tray icon, and the limits for memory.
//!
//! eframe calls `logic` for every wake-up, also in the tray and while the window is minimised.
//! `ui` only draws. egui's clock stands still while nothing is drawn, so `logic` uses its own.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, pos2, vec2, Rect, Ui, UiBuilder, ViewportCommand};

use super::dialogs::is_picture;
use super::DxmApp;
use crate::studio::{self, Target};
use crate::telemetry;
use crate::theme::pal;
use crate::tray::Pick;
use crate::types::*;
use crate::ui::frame::{window_edges, window_frame};
use crate::ui::glass::wall_fade;
use crate::ui::shell::{BAR_H, PAGE_W, WIDE_PAGE_W};

/// Space at the sides, above and below a page.
const SIDE: f32 = 20.0;
const ABOVE: f32 = 8.0;
const BELOW: f32 = 36.0;
/// Over this height a page dissolves under the bar.
const FADE: f32 = 14.0;
/// No timer wakes the window sooner than this, whatever it says.
const SHORTEST_NAP: Duration = Duration::from_secs(1);

/// Whether the close button only hides the window. Without a tray icon nobody could get it back.
fn hides_on_close(settings: &TraySettings, has_tray: bool, quitting: bool) -> bool {
    settings.on && settings.close_hides && has_tray && !quitting
}

/// How long to leave memory alone after it was over the limit this many times in a row. What is
/// taken away comes back with the next use, so doing it all the time would only cause stutter.
fn trim_pause(times_over: u32) -> Duration {
    const SECS: [u64; 5] = [12, 12, 60, 300, 600];
    Duration::from_secs(SECS[(times_over as usize).min(SECS.len() - 1)])
}

/// The share of pictures in the memory limit, in MB.
fn picture_budget(ram_limit_mb: Option<u32>) -> usize {
    ram_limit_mb.map_or(96, |mb| (mb / 4).clamp(24, 160) as usize)
}

impl eframe::App for DxmApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.work(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if self.window_visible {
            self.draw(ui);
        } else if self.frames_to_tray > 0 {
            // A window has to be painted once or twice before Windows lets go of it.
            self.draw(ui);
            self.frames_to_tray -= 1;
            if self.frames_to_tray == 0 {
                if self.settings.tray.on {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Visible(false));
                } else {
                    self.restore_from_tray();
                }
            }
            ui.ctx().request_repaint();
        }
    }

    fn on_exit(&mut self) {
        self.finish();
    }
}

impl DxmApp {
    /// Everything that isn't drawing. Ends by asking for a wake-up when the next thing is due.
    fn work(&mut self, ctx: &egui::Context) {
        while let Some(msg) = self.workers.next() {
            self.take_in(msg);
        }
        let (minimized, focused, closing) = ctx.input(|i| {
            let window = i.viewport();
            (window.minimized == Some(true), window.focused != Some(false), window.close_requested())
        });
        if closing && hides_on_close(&self.settings.tray, self.tray.is_some(), self.quitting) {
            // In this very frame, or the program is gone.
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            let told = std::mem::replace(&mut self.tray_minimize_balloon_shown, true);
            self.hide_to_tray(ctx, !told);
        }

        self.save_avatar(false);
        self.save_layout(false);
        self.save_home_if_due();
        self.watch_memory();

        let now = Instant::now();
        let pictures = if self.window_visible && !minimized { self.retry_thumbs(now) } else { None };
        let next = [
            pictures,
            self.sync_in_time(now, minimized, focused && !minimized),
            self.check_app_updates_in_time(now),
            self.expire_launch(now),
        ];
        if let Some(next) = next.into_iter().flatten().min() {
            ctx.request_repaint_after(next.saturating_duration_since(now).max(SHORTEST_NAP));
        }
    }

    // Drawing

    fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let before = self.page_key();
        self.take_dropped_files(&ctx);
        self.close_link_window_with_escape(&ctx);
        self.leave_shop_view_with_escape(&ctx);
        self.paint_app_background(&ctx);
        if !self.settings.native_frame {
            window_frame(ui);
        }
        if !self.boot_screen(ui) {
            let (mut acts, search) = self.draw_pages(ui);
            self.link_window(&ctx);
            self.draw_toasts(&ctx, &mut acts);
            self.carry_out(acts, search);
            if self.page_key() != before {
                self.sync_discord_presence();
            }
        }
        if !self.settings.native_frame {
            window_edges(&ctx);
        }
    }

    /// Returns what the user wants, and whether a search was started.
    fn draw_pages(&mut self, ui: &mut Ui) -> (Vec<Action>, bool) {
        let ctx = ui.ctx().clone();
        let (mut acts, mut search) = (Vec::new(), false);
        if self.is_signed_in() {
            egui::Panel::top("bar")
                .resizable(false)
                .show_separator_line(false)
                .exact_size(BAR_H)
                .frame(egui::Frame::NONE)
                .show(ui, |ui| self.top_bar(ui, &mut acts));
            search = self.search_overlay(&ctx, &mut acts);
        }
        self.track_page(ui);
        let view = ui.available_rect_before_wrap();
        // Whatever is open in the shop has a place of its own, and going back leads to where one was.
        let (place, width) = if self.page == Page::Shop { (self.shop.view_key(), WIDE_PAGE_W) } else { (0, PAGE_W) };
        egui::ScrollArea::vertical().id_salt((self.page_key(), place)).auto_shrink(false).show(ui, |ui| {
            ui.add_space(ABOVE);
            let full = ui.available_rect_before_wrap();
            let side = ((full.width() - width) * 0.5).max(SIDE);
            let column = Rect::from_min_max(pos2(full.left() + side, full.top()), pos2(full.right() - side, full.bottom()));
            ui.scope_builder(UiBuilder::new().max_rect(column), |ui| {
                ui.set_width(column.width());
                self.draw_page(ui, &mut acts);
            });
            ui.add_space(BELOW);
        });
        if self.is_signed_in() && pal(ui).is_glass() {
            let edge = Rect::from_min_size(view.min, vec2(view.width(), FADE));
            ui.painter().add(wall_fade(&ctx, ctx.input(|i| i.content_rect()), edge));
        }

        self.status_pill(&ctx);
        if let Some(text) = self.say_again.take() {
            // For one frame the pill had nothing to say, so now it takes the same words for new.
            self.status = text;
            ctx.request_repaint();
        }
        (acts, search)
    }

    fn draw_page(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        match self.page.clone() {
            Page::Login => self.page_login(ui, acts),
            Page::Home => self.page_home(ui, acts),
            Page::Charts => self.page_charts(ui, acts),
            Page::Search => self.page_search(ui, acts),
            Page::Game(game) => self.page_game(ui, &game, acts),
            Page::AddFriend => self.page_add_friend(ui, acts),
            Page::Friend(user) => self.page_friend(ui, &user, acts),
            Page::Profile => self.page_my_profile(ui, acts),
            Page::Avatar => self.page_avatar(ui, acts),
            Page::Shop => self.page_shop(ui, acts),
            Page::Studio => self.page_studio(ui, acts),
            Page::Robux => self.page_robux(ui, acts),
            Page::Notifications => self.page_notifications(ui, acts),
            Page::Settings => self.page_settings(ui, acts),
        }
    }

    fn take_dropped_files(&mut self, ctx: &egui::Context) {
        if !matches!(self.page, Page::Settings | Page::Studio) {
            return;
        }
        let files: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|file| file.path().to_owned()).collect());
        self.take_files(&files);
    }

    fn take_files(&mut self, files: &[PathBuf]) {
        match self.page {
            Page::Settings => {
                if let Some(picture) = files.iter().find(|file| is_picture(file)) {
                    self.use_wallpaper(picture.to_string_lossy().into_owned());
                }
            }
            Page::Studio if !files.is_empty() => match files.iter().find(|file| studio::is_place_file(file)) {
                Some(place) => self.do_action(Action::OpenInStudio(Target::File(place.clone()))),
                None => self.say("Studio can open place files here: .rbxl and .rbxlx."),
            },
            _ => {}
        }
    }

    /// Somebody can see the window and has it in front.
    pub(super) fn is_looked_at(&self) -> bool {
        self.window_visible && self.was_focused
    }

    // The window and the tray

    /// Does nothing without a tray icon, because nobody could get the window back.
    pub fn hide_to_tray(&mut self, ctx: &egui::Context, balloon: bool) {
        let Some(tray) = self.tray.as_ref().filter(|_| self.settings.tray.on) else { return };
        if balloon {
            tray.show_balloon(
                "DXMproject is still running",
                "Click the icon to open it again. Right-click it to quit.",
            );
        }
        self.window_visible = false;
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        self.sync_tray_state();
        // It may stay there for hours.
        self.free_memory();
    }

    fn restore_from_tray(&mut self) {
        self.window_visible = true;
        self.frames_to_tray = 0;
        for command in [ViewportCommand::Visible(true), ViewportCommand::Minimized(false), ViewportCommand::Focus] {
            self.ctx.send_viewport_cmd(command);
        }
        self.sync_tray_state();
        self.ctx.request_repaint();
    }

    pub fn quit_app(&mut self) {
        self.quitting = true;
        if let Some(tray) = &self.tray {
            tray.shutdown();
        }
        self.ctx.send_viewport_cmd(ViewportCommand::Close);
        self.ctx.request_repaint();
    }

    pub(super) fn tray_wants(&mut self, pick: Pick) {
        match pick {
            Pick::Show => self.restore_from_tray(),
            Pick::Hide => self.hide_to_tray(&self.ctx.clone(), false),
            Pick::Settings => {
                self.restore_from_tray();
                self.do_action(Action::Go(Page::Settings));
            }
            Pick::Discord => {
                self.settings.discord.on = !self.settings.discord.on;
                self.save_settings();
                self.sync_discord_presence();
            }
            Pick::Updates => {
                self.restore_from_tray();
                self.check_app_updates(true);
            }
            Pick::Studio => self.do_action(Action::OpenInStudio(Target::Start)),
            Pick::Quit => self.quit_app(),
        }
    }

    // Memory

    /// Applies the limits from the settings. `trim`: the user also wants memory back right now.
    pub fn apply_runtime_resource_limits(&mut self, trim: bool) {
        let ram = self.settings.limits.ram_mb;
        telemetry::apply_resource_limits(ram, self.settings.limits.cpu_percent);
        if let Some(images) = &self.images {
            images.set_budget_mb(picture_budget(ram));
        }
        self.trim_clips();
        self.ram_checked = (Instant::now(), 0);
        if trim {
            self.forget_thumbs();
            self.free_memory();
            self.say(match telemetry::current_process_ram_mb() {
                Some(mb) => format!("Memory freed. DXMproject uses {mb:.0} MB now."),
                None => "Memory freed.".to_owned(),
            });
        }
    }

    /// Lets go of everything that isn't on screen.
    fn free_memory(&mut self) {
        if let Some(images) = &self.images {
            images.clear_unused();
        }
        self.drop_clips();
        telemetry::trim_process_memory();
    }

    /// Looks now and then whether the program stays below its limit. Doesn't wake the window for it.
    fn watch_memory(&mut self) {
        let Some(limit) = self.settings.limits.ram_mb else { return };
        let (last, times_over) = self.ram_checked;
        if last.elapsed() < trim_pause(times_over) {
            return;
        }
        let over = telemetry::current_process_ram_mb().is_some_and(|mb| mb > limit as f32);
        self.ram_checked = (Instant::now(), if over { times_over + 1 } else { 0 });
        if over {
            self.previews.keep(1);
            telemetry::trim_process_memory();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::widgets::bench::Bench;

    #[test]
    fn closing_hides_the_window_only_if_there_is_a_way_back() {
        let all = [false, true];
        for (tray, minimize, has_tray, quitting) in
            all.into_iter().flat_map(|a| all.map(|b| (a, b))).flat_map(|(a, b)| {
                all.into_iter().flat_map(move |c| all.map(move |d| (a, b, c, d)))
            })
        {
            let settings = TraySettings { on: tray, close_hides: minimize };
            let hides = hides_on_close(&settings, has_tray, quitting);
            assert_eq!(hides, tray && minimize && has_tray && !quitting);
        }
    }

    #[test]
    fn without_a_tray_the_window_stays() {
        let mut app = DxmApp::for_tests();
        app.settings.tray.on = true;
        app.hide_to_tray(&app.ctx.clone(), true);
        assert!(app.window_visible);
    }

    #[test]
    fn memory_is_left_alone_when_trimming_does_not_help() {
        assert_eq!([0, 1, 2, 3, 4, 50].map(|times| trim_pause(times).as_secs()), [12, 12, 60, 300, 600, 600]);
    }

    #[test]
    fn pictures_get_a_quarter_of_the_limit() {
        let limits = [None, Some(64), Some(128), Some(192), Some(512), Some(1024)];
        assert_eq!(limits.map(picture_budget), [96, 24, 32, 48, 128, 160]);
    }

    #[test]
    fn dropped_files_go_to_the_open_page() {
        // Studio only gets files that exist.
        let place = std::env::temp_dir().join(format!("dxmproject test {}.rbxl", std::process::id()));
        std::fs::write(&place, "").unwrap();
        let files = [PathBuf::from("C:/a.txt"), PathBuf::from("C:/b.PNG"), place.clone()];
        let mut app = DxmApp::for_tests();
        app.take_files(&files);
        assert!(app.settings.style.back.picture.is_empty(), "only on the settings page");
        app.page = Page::Settings;
        app.take_files(&files);
        assert_eq!(app.settings.style.back.picture, "C:/b.PNG");
        app.page = Page::Studio;
        app.take_files(&files[..2]);
        assert!(app.status.contains(".rbxl"));
        app.take_files(&files);
        assert_eq!(app.workshop.opening.is_some(), !crate::app::DEMO);
        let _ = std::fs::remove_file(place);
    }

    /// The promise of the program: an idle window doesn't draw.
    #[test]
    fn nothing_is_drawn_while_nothing_happens() {
        let mut bench = Bench::new(1200.0, 800.0);
        let mut app = DxmApp::for_tests();
        app.ctx = bench.ctx.clone();
        app.sync_everything();
        let me = app.me.clone().unwrap();
        app.take_in(Msg::Account(Ok((me, Vec::new()))));
        let recent = BothSides { roblox: Some(Vec::new()), here: None };
        app.take_in(Msg::Lists(SavedLists { recent, ..SavedLists::default() }));
        app.take_in(Msg::Charts(Ok(vec![Sort { title: "Top".into(), games: vec![crate::app::game(5)], ..Sort::default() }])));
        app.take_in(Msg::People { tab: SocialTab::Requests, piece: Piece::First, people: Ok(Batch::default()) });
        app.take_in(Msg::AppChecked { asked: false, newer: Ok(None) });
        let frame = |bench: &mut Bench, app: &mut DxmApp| {
            bench.frame(vec![], |ui| {
                app.work(ui.ctx());
                app.draw(ui);
            });
        };
        frame(&mut bench, &mut app);
        assert!(bench.wait < Duration::from_secs(1), "the loading screen moves");
        for page in [Page::Home, Page::Charts, Page::AddFriend, Page::Notifications, Page::Settings] {
            app.page = page;
            for _ in 0..60 {
                frame(&mut bench, &mut app);
            }
            assert!(bench.wait >= Duration::from_secs(4), "{:?} wakes after {:?}", app.page, bench.wait);
        }
    }

    /// Every page with nothing loaded yet, so that none of them breaks on an empty start.
    #[test]
    fn every_page_can_be_drawn_empty() {
        let pages = [
            Page::Home, Page::Charts, Page::Search, Page::Game(Game::default()), Page::AddFriend,
            Page::Friend(Player::default()), Page::Profile, Page::Avatar, Page::Shop, Page::Studio, Page::Robux,
            Page::Notifications, Page::Settings, Page::Login,
        ];
        let mut bench = Bench::new(1000.0, 700.0);
        let mut app = DxmApp::for_tests();
        for page in pages {
            app.page = page;
            let out = bench.frame(vec![], |ui| _ = app.draw_pages(ui));
            assert!(!out.shapes.is_empty());
        }
    }
}
