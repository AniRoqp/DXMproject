use std::collections::HashMap;
use std::time::Duration;

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke,
    StrokeKind, Vec2,
};

use crate::theme::{accent_color, bold, card_frame, compact, lerp_color, pal, BLUE, GREEN, ORANGE};
use crate::types::{Action, CardPreview, Game};
use crate::ui::glass::{self, Card};
use crate::ui::icons::{icon as icon_widget, paint_icon, Icon};

const GAP: f32 = 16.0;
/// Title and stats under a game picture.
const CAPTION_H: f32 = 52.0;

pub fn avatar_glass_frame(ui: &egui::Ui, pad: i8) -> Card {
    card_frame(ui, pad)
}

/// Asks for the next frame of a small looping animation. Ten to fifteen a second looks smooth for
/// a spinner and costs a fraction of redrawing the window at the screen's refresh rate.
pub fn tick(ctx: &egui::Context) {
    ctx.request_repaint_after(Duration::from_millis(70));
}

/// The loading ring from the bio page, as a small inline spinner.
pub fn loader(ui: &mut egui::Ui, size: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if ui.is_rect_visible(rect) {
        let t = ui.input(|i| i.time) as f32;
        let r = size * 0.5 - 1.5;
        ui.painter().circle_stroke(rect.center(), r, Stroke::new(2.0, Color32::from_white_alpha(30)));
        arc(ui.painter(), rect.center(), r, t / 1.1, 0.28, Stroke::new(2.2, accent_color(ui)));
        tick(ui.ctx());
    }
    resp
}

/// Part of a circle. `from` and `len` are in turns, clockwise from the top.
pub fn arc(painter: &egui::Painter, center: egui::Pos2, r: f32, from: f32, len: f32, stroke: Stroke) {
    if len <= 0.0 {
        return;
    }
    let steps = ((len * r * 0.9) as usize).clamp(6, 96);
    let at = |turn: f32| {
        let a = turn * std::f32::consts::TAU;
        center + vec2(a.sin(), -a.cos()) * r
    };
    let pts: Vec<_> = (0..=steps).map(|i| at(from + len * i as f32 / steps as f32)).collect();
    painter.circle_filled(pts[0], stroke.width * 0.5, stroke.color);
    painter.circle_filled(pts[steps], stroke.width * 0.5, stroke.color);
    painter.add(egui::Shape::line(pts, stroke));
}

/// Paints a remote picture, or a quiet placeholder while it loads.
pub fn paint_remote(ui: &egui::Ui, url: Option<&String>, rect: Rect, radius: u8) {
    if let Some(u) = url.filter(|u| !u.is_empty()) {
        egui::Image::new(u.as_str()).corner_radius(radius).paint_at(ui, rect);
    }
}

pub fn thumb_styled_with_video(
    ui: &mut egui::Ui,
    url: Option<&String>,
    video_tex: Option<&egui::TextureHandle>,
    is_video_loading: bool,
    size: Vec2,
    radius: u8,
    bordered: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        paint_thumb(ui, rect, url, video_tex, is_video_loading, radius);
        if bordered {
            rim(ui, rect, radius, pal(ui).border);
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn paint_thumb(
    ui: &egui::Ui,
    rect: Rect,
    url: Option<&String>,
    video_tex: Option<&egui::TextureHandle>,
    is_video_loading: bool,
    radius: u8,
) {
    ui.painter().rect_filled(rect, radius, pal(ui).placeholder);
    if let Some(tex) = video_tex {
        egui::Image::new(tex).corner_radius(radius).paint_at(ui, rect);
    } else {
        paint_remote(ui, url, rect, radius);
    }
    if is_video_loading && video_tex.is_none() {
        let c = rect.right_bottom() - vec2(18.0, 18.0);
        ui.painter().circle_filled(c, 11.0, Color32::from_black_alpha(150));
        let t = ui.input(|i| i.time) as f32;
        arc(ui.painter(), c, 6.0, t / 1.1, 0.28, Stroke::new(2.0, Color32::WHITE));
        tick(ui.ctx());
    }
}

fn rim(ui: &egui::Ui, rect: Rect, radius: u8, color: Color32) {
    ui.painter().rect_stroke(rect, CornerRadius::same(radius), Stroke::new(1.0, color), StrokeKind::Inside);
}

pub fn thumb_styled(
    ui: &mut egui::Ui,
    url: Option<&String>,
    size: Vec2,
    radius: u8,
    bordered: bool,
) -> egui::Response {
    thumb_styled_with_video(ui, url, None, false, size, radius, bordered)
}

pub fn thumb(ui: &mut egui::Ui, url: Option<&String>, size: Vec2, radius: u8) -> egui::Response {
    thumb_styled(ui, url, size, radius, false)
}

pub fn small_text(ui: &mut egui::Ui, text: String) {
    ui.add(egui::Label::new(RichText::new(text).size(12.0).color(pal(ui).muted)).truncate());
}

/// Muted help text that wraps.
pub fn hint(ui: &mut egui::Ui, text: String) {
    ui.add(egui::Label::new(RichText::new(text).size(12.5).color(pal(ui).muted)).wrap());
}

/// Label on the left, the bio page's switch on the right; the whole row is clickable.
pub fn toggle(ui: &mut egui::Ui, on: &mut bool, label: &str) -> egui::Response {
    let p = pal(ui);
    let size = vec2(46.0, 27.0);
    let width = ui.available_width();
    let galley = ui.painter().layout(label.to_owned(), FontId::proportional(14.0), p.text, width - size.x - 24.0);
    let (row, mut resp) = ui.allocate_exact_size(vec2(width, galley.size().y.max(size.y) + 8.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, ui.is_enabled(), *on, label));
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.16);
    if ui.is_rect_visible(row) {
        ui.painter().galley(pos2(row.left(), row.center().y - galley.size().y * 0.5), galley, p.text);
        let track = Rect::from_center_size(row.right_center() - vec2(size.x * 0.5 + 2.0, 0.0), size);
        let strength = if resp.hovered() { 90 } else { 62 };
        let off = if ui.visuals().dark_mode { Color32::from_white_alpha(strength) } else { Color32::from_black_alpha(strength) };
        ui.painter().rect_filled(track, 14, lerp_color(off, Color32::from_rgb(48, 209, 88), t));
        let x = egui::lerp(track.left() + 13.5..=track.right() - 13.5, t);
        ui.painter().circle_filled(pos2(x, track.center().y + 1.0), 11.5, Color32::from_black_alpha(50));
        ui.painter().circle_filled(pos2(x, track.center().y), 11.5, Color32::WHITE);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One line of text at a fixed place, cut with an ellipsis. Returns its width.
pub fn line(ui: &egui::Ui, at: egui::Pos2, text: &str, font: FontId, color: Color32, max_w: f32) -> f32 {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w.max(1.0));
    let galley = ui.painter().layout_job(job);
    let w = galley.size().x;
    ui.painter().galley(at, galley, color);
    w
}

pub fn verified_badge_tip(ui: &mut egui::Ui, size: f32, tip: &str) -> egui::Response {
    icon_widget(ui, Icon::Verified, size * 1.2, BLUE).on_hover_text(tip)
}

pub fn draw_robux_icon(ui: &egui::Ui, center: egui::Pos2, size: f32, color: Color32) {
    paint_icon(ui, Icon::Robux, center, size * 1.2, color);
}

/// Page heading, like the bio's.
pub fn page_title(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).font(bold(28.0)).color(pal(ui).text));
}

pub enum Fill {
    Glass,
    Primary,
    Plain,
}

/// Pill button from the bio page, with an optional icon in front.
pub fn pill(ui: &mut egui::Ui, icon: Option<Icon>, label: &str, fill: Fill, height: f32) -> egui::Response {
    pill_sized(ui, icon, label, fill, height, 0.0)
}

pub fn pill_sized(
    ui: &mut egui::Ui,
    icon: Option<Icon>,
    label: &str,
    fill: Fill,
    height: f32,
    min_w: f32,
) -> egui::Response {
    let p = pal(ui);
    let color = match fill {
        Fill::Primary => Color32::WHITE,
        Fill::Glass => p.text,
        Fill::Plain => p.muted,
    };
    let font = bold((height * 0.38).clamp(12.0, 16.0));
    let icon_size = if label.is_empty() { height * 0.54 } else { font.size + 5.0 };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    let gap = if icon.is_some() && !label.is_empty() { 6.0 } else { 0.0 };
    let inner = galley.size().x + gap + if icon.is_some() { icon_size } else { 0.0 };
    let pad = if label.is_empty() { (height - icon_size) * 0.5 } else { height * 0.42 };
    let (rect, resp) = ui.allocate_exact_size(vec2((inner + pad * 2.0).max(min_w), height), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    if ui.is_rect_visible(rect) {
        let hot = resp.hovered() || resp.has_focus();
        let r = (height * 0.5) as u8;
        let face = if resp.is_pointer_button_down_on() { rect.shrink(1.0) } else { rect };
        match fill {
            Fill::Primary => {
                ui.painter().add(glass::primary_shape(ui.ctx(), face, r, hot));
            }
            Fill::Glass => {
                ui.painter().rect_filled(face, r, if hot { p.widget_hovered } else { p.widget_inactive });
                rim(ui, face, r, Color32::from_white_alpha(18));
            }
            Fill::Plain if hot => {
                ui.painter().rect_filled(face, r, p.hover_bg);
            }
            Fill::Plain => {}
        }
        let mut x = rect.center().x - inner * 0.5;
        if let Some(i) = icon {
            paint_icon(ui, i, pos2(x + icon_size * 0.5, rect.center().y), icon_size, color);
            x += icon_size + gap;
        }
        ui.painter().galley(pos2(x, rect.center().y - galley.size().y * 0.5), galley, color);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Filter chip; the chosen one is filled.
pub fn chip(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    let p = pal(ui);
    let color = if selected { p.text } else { p.muted };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), bold(13.0), color);
    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 28.0, 34.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, selected, label));
    let fill = if selected {
        p.selected_bg
    } else if resp.hovered() || resp.has_focus() {
        p.widget_hovered
    } else {
        p.surface_bg
    };
    ui.painter().rect_filled(rect, 17, fill);
    if selected {
        rim(ui, rect, 17, Color32::from_white_alpha(46));
    }
    ui.painter().galley(rect.center() - galley.size() * 0.5, galley, color);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Round icon-only button.
pub fn icon_button(ui: &mut egui::Ui, icon: Icon, size: f32, tip: &str) -> egui::Response {
    let r = pill(ui, Some(icon), "", Fill::Glass, size);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    r.on_hover_text(tip)
}

/// A rounded one-line text field.
pub fn text_box(ui: &mut egui::Ui, text: &mut String, hint: &str, width: f32) -> egui::Response {
    let p = pal(ui);
    egui::Frame::new()
        .fill(p.extreme_bg)
        .stroke(Stroke::new(1.0, p.text_border))
        .corner_radius(17)
        .inner_margin(egui::Margin::symmetric(12, 0))
        .show(ui, |ui| {
            let field = egui::TextEdit::singleline(text)
                .frame(egui::Frame::NONE)
                .align(egui::Align2::LEFT_CENTER)
                .hint_text(hint)
                .desired_width(width - 26.0);
            ui.add_sized([width - 26.0, 32.0], field)
        })
        .inner
}

/// Segmented control: one dark track, a light thumb on the chosen part.
pub fn segmented(ui: &mut egui::Ui, labels: &[&str], selected: usize) -> Option<usize> {
    let p = pal(ui);
    let font = bold(13.0);
    let mut picked = None;
    let galleys: Vec<_> = labels
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let c = if i == selected { p.text } else { p.muted };
            ui.painter().layout_no_wrap((*l).to_owned(), font.clone(), c)
        })
        .collect();
    let width = galleys.iter().map(|g| g.size().x + 30.0).sum::<f32>() + 6.0;
    let (track, _) = ui.allocate_exact_size(vec2(width, 38.0), Sense::hover());
    let shade = if ui.visuals().dark_mode { 82 } else { 18 };
    ui.painter().rect_filled(track, 19, Color32::from_black_alpha(shade));
    let mut x = track.left() + 3.0;
    for (i, g) in galleys.into_iter().enumerate() {
        let rect = Rect::from_min_size(pos2(x, track.top() + 3.0), vec2(g.size().x + 30.0, 32.0));
        x = rect.right();
        let resp = ui
            .interact(rect, ui.scope_id().with(("seg", labels[i])), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, i == selected, labels[i]));
        if i == selected {
            ui.painter().rect_filled(rect, 16, p.selected_bg);
        } else if resp.hovered() {
            ui.painter().rect_filled(rect, 16, p.hover_bg);
        }
        let c = if i == selected { p.text } else { p.muted };
        ui.painter().galley(rect.center() - g.size() * 0.5, g, c);
        if resp.clicked() {
            picked = Some(i);
        }
    }
    picked.filter(|i| *i != selected)
}

pub fn section(ui: &mut egui::Ui, text: &str) {
    ui.add_space(26.0);
    ui.label(RichText::new(text).font(bold(18.0)));
    ui.add_space(10.0);
}

pub fn section_link(ui: &mut egui::Ui, text: &str) -> bool {
    let p = pal(ui);
    ui.add_space(26.0);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), bold(18.0), p.text);
    let (rect, resp) = ui.allocate_exact_size(galley.size() + vec2(24.0, 0.0), Sense::click());
    ui.painter().galley(rect.min, galley, p.text);
    let tint = if resp.hovered() { p.text } else { p.muted };
    paint_icon(ui, Icon::Forward, rect.right_center() - vec2(9.0, -1.0), 18.0, tint);
    ui.add_space(10.0);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

pub fn sync_refresh_control(ui: &mut egui::Ui, syncing: bool, tip: &str, acts: &mut Vec<Action>) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if syncing {
            ui.add_space(9.0);
            loader(ui, 18.0);
        } else if icon_button(ui, Icon::Refresh, 36.0, tip).clicked() {
            acts.push(Action::RefreshGames);
        }
    });
}

/// "92%  ·  48.2K playing" with their icons.
fn paint_stats(ui: &egui::Ui, at: egui::Pos2, g: &Game, max_w: f32) {
    let p = pal(ui);
    let font = FontId::proportional(12.5);
    let mid = at.y + 8.0;
    paint_icon(ui, Icon::Like, pos2(at.x + 7.0, mid), 15.0, p.muted);
    let w = line(ui, pos2(at.x + 18.0, at.y), &g.rating(), font.clone(), p.muted, 60.0);
    let x = at.x + 18.0 + w + 12.0;
    if g.playing > 0 && x < at.x + max_w - 30.0 {
        ui.painter().circle_filled(pos2(x + 3.0, mid), 3.0, GREEN);
        line(ui, pos2(x + 11.0, at.y), &compact(g.playing), font, p.muted, at.x + max_w - x - 11.0);
    }
}

/// Picture, name and stats of a game. Painted by hand into one clickable rect, so a card that is
/// scrolled out of view costs nothing and a visible one is a handful of shapes.
fn game_card(
    ui: &mut egui::Ui,
    g: &Game,
    thumb_url: Option<&String>,
    preview: Option<&CardPreview<'_>>,
    thumb: Vec2,
    acts: &mut Vec<Action>,
) {
    let (rect, resp) = ui.allocate_exact_size(thumb + vec2(0.0, CAPTION_H), Sense::click());
    if !ui.is_rect_visible(rect) {
        return;
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &g.name));
    let p = pal(ui);
    let hot = resp.hovered() || resp.has_focus();
    let lift = ui.ctx().animate_bool_with_time(resp.id.with("lift"), hot, 0.12);
    let pic = Rect::from_min_size(rect.min - vec2(0.0, lift * 3.0), thumb);
    let (video, loading) = match preview.filter(|v| v.universe_id == g.universe_id) {
        Some(v) => (v.texture, v.is_loading),
        None => (None, false),
    };
    const R: u8 = 18;
    paint_thumb(ui, pic, thumb_url, video, loading, R);
    if thumb_url.is_none() && video.is_none() {
        paint_icon(ui, Icon::Photo, pic.center(), 30.0, p.muted.gamma_multiply(0.35));
    }
    let edge = lerp_color(p.games_border, Color32::from_white_alpha(120), lift);
    rim(ui, pic, R, edge);
    let y = rect.top() + thumb.y + 9.0;
    let name_w = rect.width() - if g.creator_verified { 20.0 } else { 2.0 };
    let w = line(ui, pos2(rect.left() + 2.0, y), &g.name, bold(14.0), p.text, name_w - 2.0);
    if g.creator_verified {
        paint_icon(ui, Icon::Verified, pos2(rect.left() + w + 12.0, y + 9.0), 15.0, BLUE);
    }
    paint_stats(ui, pos2(rect.left() + 2.0, y + 21.0), g, rect.width() - 4.0);

    if resp.hovered() {
        acts.push(Action::HoverGame(g.universe_id));
    }
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        acts.push(Action::Open(g.clone()));
    }
}

/// Width that fills the row with whole cards.
fn fit_width(avail: f32, target: f32) -> (usize, f32) {
    let cols = ((avail + GAP) / (target + GAP)).round().max(1.0);
    (cols as usize, ((avail - GAP * (cols - 1.0)) / cols).floor())
}

/// Draws only the rows on screen, whatever the number of games.
pub fn wide_grid(
    ui: &mut egui::Ui,
    games: &[Game],
    wide: &HashMap<u64, String>,
    preview: Option<CardPreview<'_>>,
    acts: &mut Vec<Action>,
) {
    let (cols, w) = fit_width(ui.available_width(), 236.0);
    let size = vec2(w, (w * 9.0 / 16.0).floor());
    let row_h = size.y + CAPTION_H;
    for row in games.chunks(cols) {
        let top = ui.cursor().top();
        let clip = ui.clip_rect();
        if top > clip.bottom() || top + row_h < clip.top() {
            ui.allocate_space(vec2(ui.available_width(), row_h));
        } else {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for g in row {
                    game_card(ui, g, wide.get(&g.universe_id), preview.as_ref(), size, acts);
                }
            });
        }
        ui.add_space(8.0);
    }
}

fn shelf(ui: &mut egui::Ui, id: &str, count: usize, item: Vec2, mut draw: impl FnMut(&mut egui::Ui, usize)) {
    let step = item.x + GAP;
    let top = ui.cursor().top();
    let clip = ui.clip_rect();
    if top > clip.bottom() || top + item.y < clip.top() {
        ui.allocate_space(vec2(ui.available_width(), item.y));
        return;
    }
    let jump_id = ui.scope_id().with((id, "jump"));
    let jump = ui.data_mut(|d| d.remove_temp::<f32>(jump_id)).unwrap_or(0.0);
    let out = egui::ScrollArea::horizontal()
        .id_salt(id)
        .auto_shrink([false, true])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show_viewport(ui, |ui, view| {
            if jump != 0.0 {
                ui.scroll_with_delta(vec2(-jump, 0.0));
            }
            ui.set_width(count as f32 * step - GAP);
            ui.set_height(item.y);
            let first = (view.left() / step).floor().max(0.0) as usize;
            let last = ((view.right() / step).ceil() as usize).min(count);
            let origin = ui.min_rect().min;
            for i in first..last {
                let at = Rect::from_min_size(origin + vec2(i as f32 * step, 0.0), item);
                let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(at).id_salt(i));
                draw(&mut cell, i);
            }
            view.left()
        });

    // A wheel mouse can't scroll sideways, so offer arrows while the pointer is over the shelf.
    let view = out.inner_rect;
    let max = out.content_size.x - view.width();
    if max < 1.0 || !ui.rect_contains_pointer(view) {
        return;
    }
    let page = ((view.width() / step).floor() * step).max(step);
    let y = view.top() + (item.y - CAPTION_H).max(60.0) * 0.5;
    for (icon, x, by, show) in [
        (Icon::Back, view.left() + 24.0, -page, out.inner > 1.0),
        (Icon::Forward, view.right() - 24.0, page, out.inner < max - 1.0),
    ] {
        if !show {
            continue;
        }
        let rect = Rect::from_center_size(pos2(x, y), Vec2::splat(40.0));
        let resp = ui.interact(rect, jump_id.with(by > 0.0), Sense::click());
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, if by > 0.0 { "Next" } else { "Previous" })
        });
        let fill = Color32::from_rgba_unmultiplied(16, 21, 32, if resp.hovered() { 245 } else { 205 });
        ui.painter().circle_filled(rect.center(), 20.0, fill);
        rim(ui, rect, 20, Color32::from_white_alpha(60));
        paint_icon(ui, icon, rect.center(), 22.0, Color32::WHITE);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            ui.data_mut(|d| d.insert_temp(jump_id, by));
            ui.ctx().request_repaint();
        }
    }
}

pub fn wide_row(
    ui: &mut egui::Ui,
    id: &str,
    games: &[Game],
    wide: &HashMap<u64, String>,
    preview: Option<CardPreview<'_>>,
    acts: &mut Vec<Action>,
) {
    let (_, w) = fit_width(ui.available_width(), 236.0);
    let size = vec2(w, (w * 9.0 / 16.0).floor());
    shelf(ui, id, games.len(), size + vec2(0.0, CAPTION_H), |ui, i| {
        let g = &games[i];
        game_card(ui, g, wide.get(&g.universe_id), preview.as_ref(), size, acts);
    });
}

pub fn icon_row(
    ui: &mut egui::Ui,
    id: &str,
    games: &[Game],
    icons: &HashMap<u64, String>,
    preview: Option<CardPreview<'_>>,
    acts: &mut Vec<Action>,
) {
    let size = Vec2::splat(132.0);
    shelf(ui, id, games.len(), size + vec2(0.0, CAPTION_H), |ui, i| {
        let g = &games[i];
        game_card(ui, g, icons.get(&g.universe_id), preview.as_ref(), size, acts);
    });
}

/// Grey stand-ins with the size of the cards that will replace them, so nothing jumps.
pub fn skeleton_grid(ui: &mut egui::Ui, rows: usize) {
    let p = pal(ui);
    let (cols, w) = fit_width(ui.available_width(), 236.0);
    let h = (w * 9.0 / 16.0).floor();
    for _ in 0..rows {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for _ in 0..cols {
                let (rect, _) = ui.allocate_exact_size(vec2(w, h + CAPTION_H), Sense::hover());
                let bar = |y: f32, part: f32, height: f32| {
                    Rect::from_min_size(rect.min + vec2(2.0, h + y), vec2(w * part, height))
                };
                ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(w, h)), 18, p.placeholder);
                ui.painter().rect_filled(bar(12.0, 0.7, 11.0), 5, p.placeholder);
                ui.painter().rect_filled(bar(32.0, 0.4, 9.0), 4, p.placeholder);
            }
        });
        ui.add_space(8.0);
    }
}

pub const BUBBLE: Vec2 = Vec2::new(84.0, 112.0);

/// Round avatar with a status dot, a name, and what they are doing.
pub fn bubble(
    ui: &mut egui::Ui,
    url: Option<&String>,
    label: &str,
    sub: &str,
    presence: u8,
    plus: bool,
) -> egui::Response {
    let p = pal(ui);
    let (rect, resp) = ui.allocate_exact_size(BUBBLE, Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    if ui.is_rect_visible(rect) {
        let hot = resp.hovered() || resp.has_focus();
        let face = Rect::from_min_size(pos2(rect.center().x - 34.0, rect.top() + 1.0), Vec2::splat(68.0));
        ui.painter().circle_filled(face.center(), 34.0, if hot { p.widget_hovered } else { p.widget_inactive });
        if plus {
            paint_icon(ui, Icon::Plus, face.center(), 28.0, p.text);
        } else if url.is_some_and(|u| !u.is_empty()) {
            paint_remote(ui, url, face, 34);
        } else {
            paint_icon(ui, Icon::User, face.center(), 34.0, p.muted);
        }
        rim(ui, face, 34, if hot { Color32::from_white_alpha(120) } else { p.friends_border });
        if presence > 0 {
            let c = face.right_bottom() - vec2(9.0, 9.0);
            ui.painter().circle_filled(c, 9.5, p.window_bg);
            ui.painter().circle_filled(c, 6.5, presence_color(presence));
        }
        centered_line(ui, rect.center().x, face.bottom() + 6.0, label, bold(12.5), p.text, rect.width());
        if !sub.is_empty() {
            let c = if presence > 0 { presence_color(presence) } else { p.muted };
            centered_line(ui, rect.center().x, face.bottom() + 23.0, sub, FontId::proportional(11.0), c, rect.width());
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn bubble_shelf(ui: &mut egui::Ui, id: &str, count: usize, draw: impl FnMut(&mut egui::Ui, usize)) {
    shelf(ui, id, count, BUBBLE, draw);
}

pub fn presence_color(presence: u8) -> Color32 {
    match presence {
        2 => GREEN,
        3 => ORANGE,
        _ => BLUE,
    }
}

fn centered_line(ui: &egui::Ui, x: f32, y: f32, text: &str, font: FontId, color: Color32, max_w: f32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(pos2(x - galley.size().x * 0.5, y), galley, color);
}

/// Icon, one line and an optional hint for empty and failed states.
pub fn notice(ui: &mut egui::Ui, icon: Icon, title: &str, hint: &str) {
    let p = pal(ui);
    ui.vertical_centered(|ui| {
        ui.add_space(18.0);
        icon_widget(ui, icon, 34.0, p.muted);
        ui.add_space(6.0);
        ui.label(RichText::new(title).font(bold(15.0)).color(p.text));
        if !hint.is_empty() {
            ui.label(RichText::new(hint).size(13.0).color(p.muted));
        }
        ui.add_space(18.0);
    });
}

pub fn count_badge(ui: &egui::Ui, at: egui::Pos2, n: usize, color: Color32) {
    if n == 0 {
        return;
    }
    let text = if n > 9 { "9+".to_owned() } else { n.to_string() };
    ui.painter().circle_filled(at, 8.0, color);
    ui.painter().text(at, Align2::CENTER_CENTER, text, bold(9.5), Color32::from_rgb(20, 14, 4));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_fills_the_row_with_whole_cards() {
        for avail in [320.0, 700.0, 1080.0, 1160.0] {
            let (cols, w) = fit_width(avail, 236.0);
            let used = cols as f32 * w + (cols as f32 - 1.0) * GAP;
            assert!(used <= avail && avail - used < cols as f32, "{avail}: {cols} x {w}");
            assert!((150.0..=340.0).contains(&w), "{avail}: {w}");
        }
    }
}
