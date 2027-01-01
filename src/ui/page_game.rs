use eframe::egui::{self, Color32, CornerRadius, RichText, Sense};
use crate::api::format_commas;
use crate::app::DxmApp;
use crate::theme::{accent_color, compact, pal, BLUE, GREEN, RED};
use crate::types::{Action, Game, GameTab};
use crate::ui::icons::{icon_image, Icon};
use crate::ui::widgets::*;

impl DxmApp {
    pub fn page_game(&mut self, ui: &mut egui::Ui, g: &Game, acts: &mut Vec<Action>) {
        let p = pal(ui);
        let page_w = ui.available_width().clamp(520.0, 1080.0);
        let pad_x = ((ui.available_width() - page_w) * 0.5).max(0.0);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.add_space(pad_x);
            ui.vertical(|ui| {
                ui.set_width(page_w);
                ui.set_max_width(page_w);

                ui.horizontal(|ui| {
                    if pill(ui, Some(Icon::Back), "Back", Fill::Glass, 36.0).clicked() {
                        acts.push(Action::Go(self.back.clone()));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if pill(ui, Some(Icon::Out), "roblox.com", Fill::Plain, 36.0).clicked() {
                            acts.push(Action::OpenUrl(format!(
                                "https://www.roblox.com/games/{}",
                                g.place_id
                            )));
                        }
                    });
                });
                ui.add_space(12.0);

                let ex = self
                    .game_extra
                    .as_ref()
                    .filter(|e| e.universe_id == g.universe_id);
                let media_urls: Vec<String> = ex
                    .map(|e| e.media.clone())
                    .filter(|m| !m.is_empty())
                    .unwrap_or_else(|| self.wide.get(&g.universe_id).cloned().into_iter().collect());
                let media_len = media_urls.len();
                let active_idx = if media_len > 0 {
                    self.game_media_idx % media_len
                } else {
                    0
                };
                let hero_img = media_urls.get(active_idx);

                // Compact Roblox-proportioned Hero Row (max 980px total)
                let media_w = (page_w * 0.59).clamp(320.0, 640.0);
                let media_h = media_w * 9.0 / 16.0;
                let info_w = (page_w - media_w - 16.0 - ui.spacing().item_spacing.x).max(250.0);

                ui.horizontal_top(|ui| {
                    // Left media gallery
                    ui.vertical(|ui| {
                        ui.set_width(media_w);
                        let preview = self.current_card_preview();
                        let (video_tex, is_loading) = match preview.filter(|p| p.universe_id == g.universe_id) {
                            Some(p) => (p.texture, p.is_loading),
                            None => (None, false),
                        };
                        let img_resp = thumb_styled_with_video(
                            ui,
                            hero_img,
                            video_tex,
                            is_loading,
                            egui::vec2(media_w, media_h),
                            22,
                            false,
                        );
                        if img_resp.hovered() {
                            acts.push(Action::HoverGame(g.universe_id));
                        }
                        if media_len > 1 {
                            let y_mid = img_resp.rect.center().y - 16.0;
                            let left_rect = egui::Rect::from_min_size(
                                egui::pos2(img_resp.rect.left() + 10.0, y_mid),
                                egui::vec2(32.0, 32.0),
                            );
                            let right_rect = egui::Rect::from_min_size(
                                egui::pos2(img_resp.rect.right() - 42.0, y_mid),
                                egui::vec2(32.0, 32.0),
                            );
                            for (r, is_left, step) in [
                                (left_rect, true, -1),
                                (right_rect, false, 1),
                            ] {
                                let icon = if is_left { Icon::Back } else { Icon::Forward };
                                let resp = ui
                                    .put(
                                        r,
                                        egui::Button::image(icon_image(ui, icon, 22.0).tint(Color32::WHITE))
                                            .fill(Color32::from_rgba_unmultiplied(15, 18, 24, 190))
                                            .corner_radius(16),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                                if resp.clicked() {
                                    acts.push(Action::GameMediaStep(step));
                                }
                            }

                            // Page dots over the bottom edge of the picture.
                            let step = 14.0;
                            let y = img_resp.rect.bottom() - 16.0;
                            let mut x = img_resp.rect.center().x - (media_len as f32 * step + 10.0) * 0.5;
                            for i in 0..media_len {
                                let is_cur = i == active_idx;
                                let w = if is_cur { 18.0 } else { 8.0 };
                                let dot = egui::Rect::from_center_size(egui::pos2(x + w * 0.5, y), egui::vec2(w, 8.0));
                                x += w + step - 8.0;
                                let shade = if is_cur { Color32::WHITE } else { Color32::from_white_alpha(120) };
                                ui.painter().rect_filled(dot, CornerRadius::same(4), shade);
                                let hit = ui.interact(dot.expand(3.0), img_resp.id.with(("dot", i)), Sense::click());
                                if hit.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    acts.push(Action::GameMediaSelect(i));
                                }
                            }
                        }
                    });

                    ui.add_space(16.0);

                    // Right game info & Play / Favorite / Vote box (compact, never oversized)
                    avatar_glass_frame(ui, 18).show(ui, |ui| {
                        let card_inner = info_w - 36.0;
                        ui.set_width(card_inner);
                        ui.set_max_width(card_inner);
                        ui.set_min_height((media_h - 36.0).max(200.0));
                        ui.vertical(|ui| {
                            ui.set_width(card_inner);
                            ui.add(
                                egui::Label::new(RichText::new(&g.name).font(crate::theme::bold(24.0))).wrap(),
                            );
                            ui.add_space(3.0);
                            if !g.creator.is_empty() {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("By {}", g.creator))
                                            .size(13.0)
                                            .color(p.muted),
                                    );
                                    if ex.is_some_and(|e| e.verified_creator) || g.creator_verified {
                                        verified_badge_tip(ui, 14.0, "Verified Creator");
                                    }
                                });
                            }
                            if let Some(m) =
                                ex.map(|e| e.maturity_short.as_str()).filter(|s| !s.is_empty())
                            {
                                ui.add_space(2.0);
                                ui.label(RichText::new(m).size(12.0).color(p.muted));
                            }

                            ui.add_space(16.0);
                            if pill_sized(ui, Some(Icon::Play), "Play", Fill::Primary, 48.0, card_inner).clicked() {
                                acts.push(Action::Play(g.clone()));
                            }
                            if let Some((_, ps_pid, ps_code)) = self
                                .active_private_server
                                .as_ref()
                                .filter(|(uid, _, _)| *uid == g.universe_id)
                            {
                                ui.add_space(6.0);
                                let ps_btn = egui::Button::new(
                                    RichText::new("Join Private Server Link")
                                        .font(crate::theme::bold(13.0))
                                        .color(p.text),
                                )
                                .fill(p.surface_bg)
                                .stroke(egui::Stroke::new(1.0, accent_color(ui)))
                                .corner_radius(14)
                                .min_size(egui::vec2(card_inner, 32.0));
                                if ui.add(ps_btn).clicked() {
                                    acts.push(Action::JoinPrivateServer(*ps_pid, ps_code.clone()));
                                }
                            }
                            ui.add_space(10.0);

                            // Action & Vote strip (Favorite + Upvote/Downvote + Ratio Bar)
                            let fav = ex
                                .and_then(|e| e.is_favorited_api)
                                .unwrap_or_else(|| self.fav_ids.contains(&g.place_id));
                            let user_vote = ex.and_then(|e| e.user_vote);
                            let can_vote = ex.is_some_and(|e| e.can_vote);
                            let up_votes = g.up;
                            let down_votes = g.down;

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let third_w = ((card_inner - 12.0) / 3.0).max(58.0);
                                let fav_btn = egui::Button::image_and_text(
                                    crate::ui::icons::icon_image(ui, crate::ui::icons::Icon::Star, 17.6)
                                    .tint(if fav { RED } else { p.muted }),
                                    RichText::new(if fav { "Favorited" } else { "Favorite" })
                                        .size(12.0)
                                        .color(if fav { RED } else { p.text }),
                                )
                                .fill(p.surface_bg)
                                .stroke(egui::Stroke::new(
                                    1.0,
                                    if fav { RED } else { p.border },
                                ))
                                .corner_radius(14)
                                .min_size(egui::vec2(third_w, 32.0));
                                if ui.add(fav_btn).clicked() {
                                    acts.push(Action::ToggleFav(g.clone()));
                                }

                                // Upvote button
                                let up_sel = user_vote == Some(true);
                                let up_btn = egui::Button::image_and_text(
                                    crate::ui::icons::icon_image(ui, crate::ui::icons::Icon::Like, 17.6)
                                    .tint(if up_sel { Color32::WHITE } else { p.muted }),
                                    RichText::new(compact(up_votes))
                                        .size(12.0)
                                        .color(if up_sel { Color32::WHITE } else { p.text }),
                                )
                                .fill(if up_sel { GREEN } else { p.surface_bg })
                                .stroke(egui::Stroke::new(
                                    1.0,
                                    if up_sel { GREEN } else { p.border },
                                ))
                                .corner_radius(14)
                                .min_size(egui::vec2(third_w, 32.0));
                                let up_resp = ui.add(up_btn).on_hover_text(if can_vote {
                                    "Upvote on Roblox"
                                } else {
                                    "Play or sign in to vote"
                                });
                                if up_resp.clicked() {
                                    let next = if up_sel { None } else { Some(true) };
                                    acts.push(Action::VoteGame(g.universe_id, next));
                                }

                                // Downvote button
                                let down_sel = user_vote == Some(false);
                                let down_btn = egui::Button::image_and_text(
                                    crate::ui::icons::icon_image(ui, crate::ui::icons::Icon::Dislike, 17.6)
                                    .tint(if down_sel { Color32::WHITE } else { p.muted }),
                                    RichText::new(compact(down_votes))
                                        .size(12.0)
                                        .color(if down_sel { Color32::WHITE } else { p.text }),
                                )
                                .fill(if down_sel { RED } else { p.surface_bg })
                                .stroke(egui::Stroke::new(
                                    1.0,
                                    if down_sel { RED } else { p.border },
                                ))
                                .corner_radius(14)
                                .min_size(egui::vec2(third_w, 32.0));
                                let down_resp = ui.add(down_btn).on_hover_text(if can_vote {
                                    "Downvote on Roblox"
                                } else {
                                    "Play or sign in to vote"
                                });
                                if down_resp.clicked() {
                                    let next = if down_sel { None } else { Some(false) };
                                    acts.push(Action::VoteGame(g.universe_id, next));
                                }
                            });

                            let total_votes = up_votes + down_votes;
                            if total_votes > 0 {
                                ui.add_space(6.0);
                                let ratio = up_votes as f32 / total_votes as f32;
                                let (bar_rect, _) = ui.allocate_exact_size(
                                    egui::vec2(card_inner, 4.0),
                                    Sense::hover(),
                                );
                                ui.painter().rect_filled(
                                    bar_rect,
                                    CornerRadius::same(2),
                                    p.border,
                                );
                                let up_rect = egui::Rect::from_min_max(
                                    bar_rect.min,
                                    egui::pos2(
                                        bar_rect.left() + bar_rect.width() * ratio,
                                        bar_rect.max.y,
                                    ),
                                );
                                ui.painter().rect_filled(up_rect, CornerRadius::same(2), GREEN);
                            }
                        });
                    });
                });

                ui.add_space(18.0);

                const TABS: [GameTab; 3] = [GameTab::About, GameTab::Store, GameTab::Servers];
                let open = TABS.iter().position(|t| *t == self.game_tab).unwrap_or(0);
                if let Some(i) = segmented(ui, &TABS.map(|t| t.label()), open) {
                    acts.push(Action::SelectGameTab(TABS[i]));
                }
        ui.add_space(12.0);

        match self.game_tab {
            GameTab::About => {
                avatar_glass_frame(ui, 18).show(ui, |ui| {
                    ui.set_width(ui.available_width().max(260.0));
                    ui.label(RichText::new("Description").font(crate::theme::bold(17.0)));
                    ui.add_space(8.0);
                    if g.description.trim().is_empty() {
                        ui.label(
                            RichText::new("No description provided.").color(p.muted),
                        );
                    } else {
                        ui.add(egui::Label::new(RichText::new(&g.description).size(13.5)).wrap());
                    }

                    if let Some(ex) = ex {
                        if !ex.maturity_short.is_empty() {
                            ui.add_space(14.0);
                            egui::Frame::new()
                                .fill(p.surface_bg)
                                .stroke(egui::Stroke::new(1.0, p.border))
                                .corner_radius(14)
                                .inner_margin(egui::Margin::symmetric(14, 10))
                                .show(ui, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            RichText::new(&ex.maturity_short)
                                                .font(crate::theme::bold(13.0)),
                                        );
                                        if !ex.maturity_detail.is_empty() {
                                            ui.label(
                                                RichText::new(&ex.maturity_detail)
                                                    .size(13.0)
                                                    .color(p.muted),
                                            );
                                        }
                                    });
                                });
                        }
                    }

                    ui.add_space(16.0);
                    ui.separator();
                    ui.add_space(14.0);

                    // Full 10-field live Roblox stats row
                    let voice_str = match ex.and_then(|e| e.voice_chat) {
                        Some(true) => "Supported".to_string(),
                        Some(false) => "Not Supported".to_string(),
                        None => "--".to_string(),
                    };
                    let cam_str = match ex.and_then(|e| e.camera) {
                        Some(true) => "Supported".to_string(),
                        Some(false) => "Not Supported".to_string(),
                        None => "--".to_string(),
                    };
                    let stats = [
                        ("Active", compact(g.playing)),
                        (
                            "Favorites",
                            ex.map(|e| format_commas(e.favorites))
                                .unwrap_or_else(|| "--".to_string()),
                        ),
                        (
                            "Visits",
                            ex.map(|e| format!("{}+", compact(e.visits)))
                                .unwrap_or_else(|| "--".to_string()),
                        ),
                        ("Voice Chat", voice_str),
                        ("Camera", cam_str),
                        (
                            "Created",
                            ex.map(|e| e.created.clone())
                                .unwrap_or_else(|| "--".to_string()),
                        ),
                        (
                            "Updated",
                            ex.map(|e| e.updated.clone())
                                .unwrap_or_else(|| "--".to_string()),
                        ),
                        (
                            "Server Size",
                            ex.map(|e| e.max_players.to_string())
                                .unwrap_or_else(|| "--".to_string()),
                        ),
                        (
                            "Genre",
                            ex.map(|e| e.genre.clone())
                                .unwrap_or_else(|| "--".to_string()),
                        ),
                        (
                            "Subgenre",
                            ex.map(|e| {
                                if e.subgenre.is_empty() {
                                    "--".to_string()
                                } else {
                                    e.subgenre.clone()
                                }
                            })
                            .unwrap_or_else(|| "--".to_string()),
                        ),
                    ];
                    let avail = ui.available_width().max(260.0);
                    let cols = ((avail / 108.0).floor() as usize).clamp(2, 10);
                    let cell_w = ((avail - (cols as f32 - 1.0) * 10.0) / cols as f32).floor();
                    for chunk in stats.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            for (k, v) in chunk {
                                ui.allocate_ui_with_layout(
                                    egui::vec2(cell_w, 46.0),
                                    egui::Layout::top_down(egui::Align::Center),
                                    |ui| {
                                        ui.label(RichText::new(*k).size(11.5).color(p.muted));
                                        ui.add_space(2.0);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(v.as_str()).font(crate::theme::bold(13.5)),
                                            )
                                            .truncate(),
                                        );
                                    },
                                );
                            }
                        });
                        ui.add_space(8.0);
                    }
                });
            }
            GameTab::Store => {
                avatar_glass_frame(ui, 18).show(ui, |ui| {
                    ui.set_width(ui.available_width().max(260.0));
                    ui.label(RichText::new("Passes").font(crate::theme::bold(17.0)));
                    ui.add_space(10.0);
                    if self.game_passes_loading {
                        ui.horizontal(|ui| {
                            crate::ui::widgets::loader(ui, 16.0);
                            ui.label("Loading passes from Roblox...");
                        });
                    } else if let Some(err) = &self.game_passes_err {
                        ui.colored_label(RED, format!("Could not load passes: {err}"));
                    } else if let Some(ex) = ex {
                        if ex.passes.is_empty() {
                            ui.label(
                                RichText::new("This experience has no game passes.")
                                    .color(p.muted),
                            );
                        } else {
                            let avail = (ui.available_width() - 10.0).max(220.0);
                            let gap = 12.0;
                            let cols = (((avail + gap) / 168.0).floor() as usize).max(2);
                            let card_w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32)
                                .floor()
                                .clamp(130.0, 190.0);
                            let inner_w = card_w - 20.0;
                            for row in ex.passes.chunks(cols) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = gap;
                                    for pass in row {
                                        egui::Frame::new()
                                            .fill(p.surface_bg)
                                            .stroke(egui::Stroke::new(
                                                1.0,
                                                if pass.is_owned { GREEN } else { p.border },
                                            ))
                                            .corner_radius(14)
                                            .inner_margin(8)
                                            .show(ui, |ui| {
                                                ui.set_width(inner_w);
                                                ui.vertical_centered(|ui| {
                                                    let u = (!pass.thumb.is_empty())
                                                        .then_some(&pass.thumb);
                                                    thumb(
                                                        ui,
                                                        u,
                                                        egui::vec2(inner_w, inner_w),
                                                        8,
                                                    )
                                                    .on_hover_text(&pass.description);
                                                    ui.add_space(6.0);
                                                    ui.add_sized(
                                                        [inner_w, 18.0],
                                                        egui::Label::new(
                                                            RichText::new(&pass.name)
                                                                .font(crate::theme::bold(13.0)),
                                                        )
                                                        .truncate(),
                                                    )
                                                    .on_hover_text(&pass.description);
                                                    ui.add_space(2.0);
                                                    let price_txt = if pass.is_owned {
                                                        "Owned ✓".to_string()
                                                    } else if !pass.is_for_sale {
                                                        "Off Sale".to_string()
                                                    } else if let Some(pr) = pass.price {
                                                        format!("R$ {}", format_commas(pr))
                                                    } else {
                                                        "Off Sale".to_string()
                                                    };
                                                    ui.label(
                                                        RichText::new(price_txt).size(12.5).color(
                                                            if pass.is_owned { GREEN } else { p.muted },
                                                        ),
                                                    );
                                                    ui.add_space(5.0);
                                                    let btn = egui::Button::new(
                                                        RichText::new(if pass.is_owned {
                                                            "View Pass ↗"
                                                        } else {
                                                            "Buy Pass ↗"
                                                        })
                                                        .font(crate::theme::bold(12.0))
                                                        .color(Color32::WHITE),
                                                    )
                                                    .fill(if pass.is_owned { p.border } else { BLUE })
                                                    .corner_radius(14)
                                                    .min_size(egui::vec2(inner_w, 26.0));
                                                    if ui.add(btn).clicked() {
                                                        acts.push(Action::OpenUrl(format!(
                                                            "https://www.roblox.com/game-pass/{}",
                                                            pass.id
                                                        )));
                                                    }
                                                });
                                            });
                                    }
                                });
                                ui.add_space(gap);
                            }
                        }
                    } else {
                        ui.horizontal(|ui| {
                            crate::ui::widgets::loader(ui, 16.0);
                            ui.label("Loading store...");
                        });
                    }
                });
            }
            GameTab::Servers => self.servers_tab(ui, g, acts),
        }
            });
        });
        ui.add_space(20.0);
    }

}
