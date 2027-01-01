use eframe::egui::{self, pos2, vec2, Color32, FontId, Rect, Sense, Vec2};

use crate::api::format_commas;
use crate::app::DxmApp;
use crate::layout::Block;
use crate::theme::{bold, compact, pal, GREEN, RED};
use crate::types::{Action, Game, Page};
use crate::ui::glass;
use crate::ui::icons::{icon, paint_icon, Icon};
use crate::ui::shell::arrive;
use crate::ui::widgets::*;

const HERO_H: f32 = 236.0;

impl DxmApp {
    /// The blocks the user chose, in their order.
    pub fn page_home(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        if self.editor.open {
            self.customize_card(ui, acts);
            ui.add_space(16.0);
        }
        let layout = self.settings.layout.home.clone();
        let mut n = 0;
        for item in layout.iter().filter(|h| h.shown) {
            // Rows of games bring their own space above the heading.
            let gap = match item.block {
                Block::Recent if self.recent.is_empty() => continue,
                Block::Recent | Block::Favorites | Block::Charts => 0.0,
                _ if n == 0 => 0.0,
                _ => 16.0,
            };
            ui.add_space(gap);
            arrive(ui, n, |ui| {
                ui.push_id(item.id, |ui| match &item.block {
                    Block::Hero => self.hero_block(ui, acts),
                    Block::Friends => self.friends_card(ui, acts),
                    Block::Recent => {
                        section(ui, "Jump back in");
                        icon_row(ui, "continue", &self.recent, &self.icon, self.current_card_preview(), acts);
                    }
                    Block::Favorites => self.favorites(ui, acts),
                    Block::Charts => self.charts_block(ui, acts),
                    _ => self.own_block(ui, item, acts),
                });
            });
            n += 1;
        }
        if n == 0 {
            notice(ui, Icon::Home, "An empty page", "Everything is hidden. Customise the page to bring something back.");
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

    fn hero_block(&self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let w = ui.available_width();
        if w >= 840.0 {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                let left = ((w - 16.0) * 0.62).floor();
                self.hero_card(ui, vec2(left, HERO_H), acts);
                self.me_card(ui, vec2(w - 16.0 - left, HERO_H), acts);
            });
        } else {
            self.hero_card(ui, vec2(w, HERO_H), acts);
            ui.add_space(16.0);
            self.me_card(ui, vec2(w, HERO_H), acts);
        }
    }

    fn charts_block(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let mut retry = false;
        match &self.sorts {
            None => {
                ui.add_space(26.0);
                skeleton_grid(ui, 2);
            }
            Some(Err(e)) => {
                notice(ui, Icon::Close, "Could not reach Roblox", e);
                ui.vertical_centered(|ui| {
                    retry = pill(ui, Some(Icon::Refresh), "Try again", Fill::Primary, 40.0).clicked();
                });
            }
            Some(Ok(sorts)) => {
                for (i, s) in sorts.iter().enumerate() {
                    if section_link(ui, &s.title) {
                        acts.push(Action::GoChart(i));
                    }
                    let n = s.games.len().min(24);
                    let preview = self.current_card_preview();
                    wide_row(ui, &format!("sort{i}"), &s.games[..n], &self.wide, preview, acts);
                }
            }
        }
        if retry {
            self.sorts = None;
            self.force_refresh_games();
        }
    }

    /// The last game played, or the top chart entry for a new account.
    fn hero_card(&self, ui: &mut egui::Ui, size: Vec2, acts: &mut Vec<Action>) {
        let p = pal(ui);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        let r = p.corner_radius;
        let top_chart = || self.sorts.as_ref()?.as_ref().ok()?.first()?.games.first();
        let (kicker, game): (&str, Option<&Game>) = match self.recent.first() {
            Some(g) => ("Continue playing", Some(g)),
            None => ("Popular right now", top_chart()),
        };
        let Some(g) = game else {
            ui.painter().add(glass::card_shape(ui.ctx(), &p, rect, r));
            return;
        };
        ui.painter().rect_filled(rect, r, Color32::from_rgb(10, 15, 25));
        if let Some(url) = self.wide.get(&g.universe_id) {
            egui::Image::new(url.as_str())
                .uv(glass::cover_uv(vec2(16.0, 9.0), rect))
                .corner_radius(r)
                .paint_at(ui, rect);
        }
        ui.painter().add(glass::scrim_shape(ui.ctx(), rect, r));
        let edge = Color32::from_white_alpha(if resp.hovered() { 90 } else { 34 });
        ui.painter().rect_stroke(rect, r, egui::Stroke::new(1.0, edge), egui::StrokeKind::Inside);

        let text = Color32::from_rgb(244, 246, 250);
        let soft = Color32::from_rgb(200, 208, 222);
        let x = rect.left() + 28.0;
        let max_w = rect.width() * 0.66;
        line(ui, pos2(x, rect.top() + 26.0), kicker, bold(13.0), Color32::from_rgb(124, 192, 255), max_w);
        let mut title = egui::text::LayoutJob::simple(g.name.clone(), bold(27.0), text, max_w);
        title.wrap.max_rows = 2;
        let title = ui.painter().layout_job(title);
        let mut y = rect.top() + 48.0;
        let title_h = title.size().y;
        ui.painter().galley(pos2(x, y), title, text);
        y += title_h + 6.0;
        if !g.creator.is_empty() {
            line(ui, pos2(x, y), &format!("by {}", g.creator), FontId::proportional(13.5), soft, max_w);
            y += 22.0;
        }
        paint_icon(ui, Icon::Like, pos2(x + 8.0, y + 9.0), 17.0, soft);
        let w = line(ui, pos2(x + 20.0, y), &g.rating(), bold(13.5), soft, 80.0);
        if g.playing > 0 {
            let x = x + 20.0 + w + 16.0;
            ui.painter().circle_filled(pos2(x, y + 9.0), 4.0, GREEN);
            line(ui, pos2(x + 10.0, y), &format!("{} playing", compact(g.playing)), bold(13.5), soft, 160.0);
        }

        let row = Rect::from_min_max(pos2(x, rect.bottom() - 70.0), rect.max - vec2(28.0, 26.0));
        let mut row = ui.new_child(
            egui::UiBuilder::new().max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        row.spacing_mut().item_spacing.x = 10.0;
        if pill_sized(&mut row, Some(Icon::Play), "Play", Fill::Primary, 44.0, 124.0).clicked() {
            acts.push(Action::Play(g.clone()));
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            acts.push(Action::Open(g.clone()));
        }
    }

    /// Mirrors the Roblox card on the bio page: face, handle, counts, and the avatar standing right.
    fn me_card(&self, ui: &mut egui::Ui, size: Vec2, acts: &mut Vec<Action>) {
        let p = pal(ui);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        ui.painter().add(glass::card_shape(ui.ctx(), &p, rect, p.corner_radius));
        let Some(me) = &self.me else {
            let c = rect.min + vec2(62.0, 62.0);
            ui.painter().circle_filled(c, 34.0, p.placeholder);
            for (y, w) in [(48.0, 130.0), (72.0, 90.0)] {
                ui.painter().rect_filled(Rect::from_min_size(rect.min + vec2(112.0, y), vec2(w, 12.0)), 6, p.placeholder);
            }
            return;
        };
        if !me.avatar.is_empty() {
            let h = rect.height() * 0.98;
            let body = Rect::from_min_max(
                pos2(rect.right() - 12.0 - h * 0.86, rect.bottom() - h),
                pos2(rect.right() - 12.0 + h * 0.14, rect.bottom()),
            );
            let mut clipped = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            clipped.shrink_clip_rect(rect.shrink(1.0));
            paint_remote(&clipped, Some(&me.avatar), body, 0);
        }
        let face = Rect::from_min_size(rect.min + vec2(26.0, 26.0), Vec2::splat(68.0));
        ui.painter().circle_filled(face.center(), 34.0, p.widget_inactive);
        if me.user.headshot.is_empty() {
            paint_icon(ui, Icon::User, face.center(), 34.0, p.muted);
        } else {
            paint_remote(ui, Some(&me.user.headshot), face, 34);
        }
        let x = face.right() + 16.0;
        let max_w = rect.right() - x - 60.0;
        let name = if me.user.display.is_empty() { &me.user.name } else { &me.user.display };
        let w = line(ui, pos2(x, face.top() + 10.0), name, bold(19.0), p.text, max_w);
        if me.user.verified {
            paint_icon(ui, Icon::Verified, pos2(x + w + 13.0, face.top() + 23.0), 18.0, crate::theme::BLUE);
        }
        paint_icon(ui, Icon::Roblox, pos2(x + 8.0, face.top() + 46.0), 17.0, p.muted);
        let handle = format!("@{}", me.user.name);
        line(ui, pos2(x + 21.0, face.top() + 37.0), &handle, FontId::proportional(13.0), p.muted, max_w - 21.0);
        let go = if resp.hovered() { p.text } else { p.muted };
        paint_icon(ui, Icon::Out, pos2(rect.right() - 30.0, rect.top() + 32.0), 20.0, go);

        let online = self.friends.iter().filter(|f| f.presence > 0).count();
        let mut x = rect.left() + 28.0;
        let y = rect.bottom() - 76.0;
        let mut stats = vec![(format_commas(me.friends), "friends"), (online.to_string(), "online")];
        if let Some(rb) = me.robux {
            stats.push((compact(rb), "Robux"));
        }
        for (value, label) in stats {
            let a = line(ui, pos2(x, y), &value, bold(23.0), p.text, 110.0);
            let b = line(ui, pos2(x, y + 29.0), label, FontId::proportional(13.0), p.muted, 110.0);
            x += a.max(b) + 24.0;
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Open your profile").clicked() {
            acts.push(Action::Go(Page::Profile));
        }
    }

    fn friends_card(&self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let p = pal(ui);
        crate::theme::card_frame_colored(ui, 20, p.friends_card_bg, p.friends_border).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Friends").font(bold(18.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if pill(ui, Some(Icon::Forward), "See all", Fill::Plain, 30.0).clicked() {
                        acts.push(Action::OpenAddFriend);
                    }
                });
            });
            ui.add_space(8.0);
            bubble_shelf(ui, "friends", self.friends.len() + 1, |ui, i| {
                if i == 0 {
                    let add = bubble(ui, None, "Add friend", "", 0, true);
                    if add.on_hover_text("Find people on Roblox").clicked() {
                        acts.push(Action::OpenAddFriend);
                    }
                    return;
                }
                let f = &self.friends[i - 1];
                let doing = match f.presence {
                    2 if !f.location.is_empty() => f.location.as_str(),
                    2 => "In a game",
                    1 => "Online",
                    3 => "In Studio",
                    _ => "",
                };
                let label = [&f.display, &f.name].into_iter().find(|s| !s.is_empty()).map_or("Player", |s| s);
                let r = bubble(ui, Some(&f.headshot), label, doing, f.presence, false);
                let r = r.on_hover_ui(|ui| {
                    ui.label(format!("@{}", f.name));
                    if f.place_id.is_some() {
                        ui.label(format!("Playing {}", f.location));
                    }
                });
                if r.clicked() {
                    acts.push(Action::OpenFriend(f.clone()));
                }
                r.context_menu(|ui| {
                    if ui.button("View profile").clicked() {
                        acts.push(Action::OpenFriend(f.clone()));
                        ui.close();
                    }
                    if let Some(pid) = f.place_id {
                        if ui.button("Join game").clicked() {
                            acts.push(Action::JoinPlace(pid));
                            ui.close();
                        }
                    }
                });
            });
            if let Some(e) = &self.friends_err {
                ui.colored_label(RED, format!("Could not load friends: {e}"));
            }
        });
    }

    fn favorites(&self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        ui.add_space(26.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 7.0;
            icon(ui, Icon::Star, 20.0, Color32::from_rgb(255, 210, 90));
            ui.label(egui::RichText::new("Favorites").font(bold(18.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if pill(ui, Some(Icon::Plus), "Add by link", Fill::Glass, 32.0)
                    .on_hover_text("Open, play or pin a game from its link or Place ID")
                    .clicked()
                {
                    acts.push(Action::OpenManualGame);
                }
            });
        });
        ui.add_space(10.0);
        if self.favs.is_empty() {
            small_text(ui, "Nothing pinned yet. Add a game by link, or press the star on a game's page.".into());
        } else {
            icon_row(ui, "favorites", &self.favs, &self.icon, self.current_card_preview(), acts);
        }
    }
}
