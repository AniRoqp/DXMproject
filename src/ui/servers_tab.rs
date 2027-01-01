//! The Servers tab of a game: how far every Roblox data centre is, and every open server with the
//! data centre it runs in.

use eframe::egui::{self, pos2, vec2, Color32, FontId, Rect, RichText, Sense, Vec2};

use crate::app::DxmApp;
use crate::auth::save_settings;
use crate::servers::{Ping, ServerConfig, SortBy, Whereabouts, SITES};
use crate::theme::{bold, card_frame, pal, GREEN, ORANGE, RED};
use crate::types::{Action, Game, ServerItem};
use crate::ui::icons::{paint_icon, Icon};
use crate::ui::widgets::*;

const ROW_H: f32 = 66.0;

/// Where a ping starts to be felt, and where it starts to hurt.
pub fn ping_color(ms: f32) -> Color32 {
    match ms {
        ms if ms < 80.0 => GREEN,
        ms if ms < 160.0 => ORANGE,
        _ => RED,
    }
}

fn ping_details(p: &Ping) -> String {
    let lost = if p.lost == 0 { "none lost".to_owned() } else { format!("{} of {} lost", p.lost, p.tries) };
    format!("best {:.0}, worst {:.0} ms, {lost}", p.best, p.worst)
}

impl DxmApp {
    pub(super) fn servers_tab(&mut self, ui: &mut egui::Ui, g: &Game, acts: &mut Vec<Action>) {
        self.region_card(ui, g, acts);
        ui.add_space(16.0);
        self.server_controls(ui, g, acts);
        ui.add_space(10.0);

        if let Some(e) = &self.game_servers_err {
            ui.colored_label(RED, format!("Could not load servers: {e}"));
            return;
        }
        let Some(ex) = self.game_extra.as_ref().filter(|ex| ex.universe_id == g.universe_id) else { return };
        let all = ex.servers.clone();
        let more = ex.servers_cursor.is_some();
        let config = &self.settings.servers;
        let mut list: Vec<&ServerItem> = all
            .iter()
            .filter(|s| !config.hide_full || s.playing < s.max_players)
            .filter(|s| s.fps.is_none_or(|f| f >= f64::from(config.min_fps)))
            .collect();
        self.atlas.sort(&mut list, config.sort);
        let best = self.atlas.best(list.iter().copied(), config).map(|s| s.id.clone());

        if list.is_empty() && !self.game_servers_loading {
            let text = if all.is_empty() { "Nobody is playing on a public server right now." } else { "Every loaded server is hidden by your filters." };
            notice(ui, Icon::Server, "No servers", text);
        }
        for s in &list {
            self.server_row(ui, g, s, best.as_ref() == Some(&s.id), acts);
        }
        ui.add_space(8.0);
        ui.vertical_centered(|ui| {
            if self.game_servers_loading {
                loader(ui, 28.0);
            } else if more && pill(ui, None, "Load more", Fill::Glass, 40.0).clicked() {
                acts.push(Action::LoadMoreServers(g.universe_id, g.place_id));
            }
        });
    }

    fn region_card(&mut self, ui: &mut egui::Ui, g: &Game, acts: &mut Vec<Action>) {
        let near = self.atlas.nearest();
        card_frame(ui, 18).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("Your distance to Roblox").font(bold(17.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.atlas.measuring {
                        loader(ui, 22.0);
                    } else if icon_button(ui, Icon::Refresh, 34.0, "Measure again").clicked() {
                        acts.push(Action::MeasurePings);
                    }
                    let label = if self.show_all_regions { "Show fewer" } else { "Show all" };
                    if near.len() > 4 && pill(ui, None, label, Fill::Plain, 34.0).clicked() {
                        self.show_all_regions = !self.show_all_regions;
                    }
                });
            });
            ui.add_space(8.0);
            if near.is_empty() {
                let text = if self.atlas.measuring { "Measuring the way to every data centre..." } else { "No data centre answered. Check your connection, then measure again." };
                hint(ui, text.to_owned());
            }
            let show = if self.show_all_regions { near.len() } else { near.len().min(4) };
            let cols = ((ui.available_width() / 230.0) as usize).clamp(1, 4);
            let gap = 10.0;
            let w = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
            ui.spacing_mut().item_spacing = Vec2::splat(gap);
            for row in near[..show].chunks(cols) {
                ui.horizontal(|ui| {
                    for (site, ping) in row {
                        region_tile(ui, *site, ping, w);
                    }
                });
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if self.joining_nearest.is_some() {
                    loader(ui, 26.0);
                    ui.label("Looking for the nearest open server...");
                    if pill(ui, None, "Stop", Fill::Glass, 40.0).clicked() {
                        acts.push(Action::StopSearching);
                    }
                } else if pill(ui, Some(Icon::Bolt), "Join nearest server", Fill::Primary, 42.0).clicked() {
                    acts.push(Action::JoinNearest(g.place_id));
                }
            });
            hint(
                ui,
                "Measured from this PC by connecting to Roblox's own machines in each city. In the game it is usually \
                 a little higher, because the server needs time to answer too."
                    .to_owned(),
            );
        });
    }

    fn server_controls(&mut self, ui: &mut egui::Ui, g: &Game, acts: &mut Vec<Action>) {
        let p = pal(ui);
        let before = self.settings.servers.clone();
        ui.horizontal_wrapped(|ui| {
            let c = &mut self.settings.servers;
            sort_choice(ui, c);
            if chip(ui, "Hide full", c.hide_full).clicked() {
                c.hide_full = !c.hide_full;
            }
            if !self.atlas.asking.is_empty() {
                loader(ui, 22.0);
                ui.label(RichText::new(format!("Finding {} servers", self.atlas.asking.len())).color(p.muted));
            } else if pill(ui, Some(Icon::Globe), "Find where they are", Fill::Glass, 34.0).clicked() {
                acts.push(Action::LocateServers(g.place_id));
            }
            if icon_button(ui, Icon::Refresh, 34.0, "Load the list again").clicked() {
                acts.push(Action::RefreshServers(g.universe_id, g.place_id));
            }
        });
        if let Some(note) = &self.atlas.note {
            hint(ui, note.clone());
        }
        if self.settings.servers != before {
            save_settings(&self.settings);
            if self.settings.servers.hide_full != before.hide_full {
                acts.push(Action::RefreshServers(g.universe_id, g.place_id));
            }
        }
    }

    fn server_row(&self, ui: &mut egui::Ui, g: &Game, s: &ServerItem, best: bool, acts: &mut Vec<Action>) {
        let p = pal(ui);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
        ui.add_space(6.0);
        // A hundred rows are loaded at once; those scrolled away cost nothing.
        if !ui.is_rect_visible(rect) {
            return;
        }
        ui.painter().rect_filled(rect, 18, if best { p.selected_bg } else { p.surface_bg });
        let ping = self.atlas.site(&s.id).and_then(|i| self.atlas.ping_to(i));
        let (place, known) = match self.atlas.places.get(&s.id) {
            Some(Whereabouts::Site(i)) => (SITES[*i].label(), true),
            Some(Whereabouts::Elsewhere(id)) => (format!("Data centre {id}"), true),
            Some(Whereabouts::Full) => ("Full".to_owned(), false),
            Some(Whereabouts::Closed) => ("Closed".to_owned(), false),
            None if self.atlas.asking.contains(&s.id) => ("Finding...".to_owned(), false),
            None => ("Place not checked".to_owned(), false),
        };

        // Distance on the left, in the colour of how good it is.
        let (text, color) = ping.map_or(("--".to_owned(), p.muted), |x| (format!("{:.0}", x.typical), ping_color(x.typical)));
        let left = rect.left() + 18.0;
        line(ui, pos2(left, rect.top() + 13.0), &text, bold(22.0), color, 60.0);
        line(ui, pos2(left, rect.top() + 40.0), "ms to you", FontId::proportional(11.5), p.muted, 70.0);

        let wide = rect.width() > 720.0;
        let x = left + 84.0;
        let place_w = if wide { rect.width() * 0.26 } else { rect.width() - 300.0 };
        let name_w = line(ui, pos2(x, rect.top() + 14.0), &place, bold(14.5), if known { p.text } else { p.muted }, place_w);
        if best {
            paint_icon(ui, Icon::Bolt, pos2(x + name_w + 14.0, rect.top() + 23.0), 15.0, GREEN);
        }
        let short = s.id.split('-').next().unwrap_or(&s.id);
        let under = if best { format!("Best for you  ·  {short}") } else { format!("Server {short}") };
        line(ui, pos2(x, rect.top() + 37.0), &under, FontId::proportional(12.0), p.muted, place_w);

        if wide {
            let at = x + place_w + 24.0;
            let bar = Rect::from_min_size(pos2(at, rect.top() + 42.0), vec2(120.0, 5.0));
            let part = s.playing as f32 / s.max_players.max(1) as f32;
            line(ui, pos2(at, rect.top() + 17.0), &format!("{} of {} players", s.playing, s.max_players), FontId::proportional(13.0), p.text, 130.0);
            ui.painter().rect_filled(bar, 3, p.placeholder);
            ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * part.min(1.0), 5.0)), 3, if part >= 1.0 { ORANGE } else { p.text });
            let stat = |i: f32, value: String, name: &str| {
                let at = at + 150.0 + i * 88.0;
                line(ui, pos2(at, rect.top() + 15.0), &value, bold(13.5), p.text, 84.0);
                line(ui, pos2(at, rect.top() + 37.0), name, FontId::proportional(11.5), p.muted, 84.0);
            };
            stat(0.0, s.fps.map_or("--".to_owned(), |f| format!("{f:.0}")), "server FPS");
            stat(1.0, s.ping.map_or("--".to_owned(), |x| format!("{x} ms")), "server ping");
        }

        let mut side = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("server", &s.id))
                .max_rect(rect.shrink2(vec2(14.0, 0.0)))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        side.spacing_mut().item_spacing.x = 8.0;
        let full = s.playing >= s.max_players;
        let fill = if best { Fill::Primary } else { Fill::Glass };
        if side.add_enabled_ui(!full, |ui| pill(ui, Some(Icon::Play), "Join", fill, 38.0)).inner.clicked() {
            acts.push(Action::JoinServer(g.place_id, s.id.clone()));
        }
        side.add_space(2.0);
        if wide && icon_button(&mut side, Icon::Pass, 34.0, "Copy the server's ID").clicked() {
            side.ctx().copy_text(s.id.clone());
        }
        if let Some(x) = ping {
            let tip = Rect::from_min_size(rect.min, vec2(84.0, ROW_H));
            ui.interact(tip, ui.scope_id().with(("ping", &s.id)), Sense::hover()).on_hover_text(ping_details(&x));
        }
    }

    pub(super) fn settings_servers_card(&mut self, ui: &mut egui::Ui) {
        let before = self.settings.servers.clone();
        let c = &mut self.settings.servers;
        card_frame(ui, 18).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Servers and ping").font(bold(17.0)));
            ui.add_space(8.0);
            toggle(ui, &mut c.play_nearest, "Play always joins the nearest server");
            toggle(ui, &mut c.auto_locate, "Find where servers are as soon as the list opens");
            toggle(ui, &mut c.hide_full, "Hide full servers");
            toggle(ui, &mut c.prefer_quiet, "Prefer servers with fewer players");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Order of the list");
                sort_choice(ui, c);
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Servers to check at most");
                ui.add(egui::Slider::new(&mut c.scan, 5..=100).step_by(5.0));
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Skip servers running below");
                ui.add(egui::Slider::new(&mut c.min_fps, 0..=60).suffix(" FPS"));
            });
            hint(
                ui,
                "No program can make a server answer faster. What helps is joining one that is close, and that is what \
                 these do. Checking more servers finds better ones but takes longer, since Roblox limits how fast it answers."
                    .to_owned(),
            );
        });
        if self.settings.servers != before {
            save_settings(&self.settings);
        }
    }
}

fn region_tile(ui: &mut egui::Ui, site: usize, ping: &Ping, w: f32) {
    let p = pal(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(w, 62.0), Sense::hover());
    ui.painter().rect_filled(rect, 16, p.surface_bg);
    let x = rect.left() + 14.0;
    let ms = format!("{:.0} ms", ping.typical);
    line(ui, pos2(x, rect.top() + 11.0), &ms, bold(16.0), ping_color(ping.typical), w - 28.0);
    line(ui, pos2(x, rect.top() + 35.0), &SITES[site].label(), FontId::proportional(12.5), p.muted, w - 28.0);
    // How much the tries differed: a long bar means the connection jumps around.
    let spread = ((ping.worst - ping.best) / 100.0).clamp(0.02, 1.0);
    let bar = Rect::from_min_size(pos2(rect.right() - 58.0, rect.top() + 19.0), vec2(44.0, 4.0));
    ui.painter().rect_filled(bar, 2, p.placeholder);
    ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(44.0 * spread, 4.0)), 2, ping_color(ping.typical));
    r.on_hover_text(ping_details(ping));
}

fn sort_choice(ui: &mut egui::Ui, c: &mut ServerConfig) {
    let now = SortBy::ALL.iter().find(|s| s.0 == c.sort).map_or("", |s| s.1);
    egui::ComboBox::from_id_salt("server-sort").selected_text(now).width(170.0).show_ui(ui, |ui| {
        for (by, name) in SortBy::ALL {
            ui.selectable_value(&mut c.sort, by, name);
        }
    });
}
