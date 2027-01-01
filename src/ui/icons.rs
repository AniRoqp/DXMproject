//! One atlas for every icon, drawn as white masks and tinted when painted.
//! `tools/make_assets.py` builds it; keep `Icon` in the same order as `ICONS` there.

use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Vec2};

use crate::ui::glass::skin;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(dead_code)]
pub enum Icon {
    Home, Charts, User, Users, Shirt, Bell, Gear, Search,
    Play, Star, StarLine, Like, Dislike, Check, Close, Back,
    Forward, Down, Out, Refresh, Plus, Trash, Verified, Robux,
    Clock, Server, Pass, Exit, Edit, Cpu, Sliders, Photo,
    Download, Cube, Roblox, Discord, GitHub, Up, Undo, Redo,
    Minus, Grow, Shrink, Eye, EyeOff, Grip, Globe, Bolt,
}

const COLS: usize = 8;
const ROWS: usize = 6;

pub fn paint_icon(ui: &egui::Ui, icon: Icon, center: Pos2, size: f32, tint: Color32) {
    let i = icon as usize;
    let cell = vec2(1.0 / COLS as f32, 1.0 / ROWS as f32);
    let min = pos2((i % COLS) as f32 * cell.x, (i / COLS) as f32 * cell.y);
    ui.painter().image(
        skin(ui.ctx()).icons.id(),
        Rect::from_center_size(center, Vec2::splat(size)),
        Rect::from_min_size(min, cell),
        tint,
    );
}

/// The same icon as an `egui::Image`, for buttons that take one.
pub fn icon_image(ui: &egui::Ui, icon: Icon, size: f32) -> egui::Image<'static> {
    let atlas = &skin(ui.ctx()).icons;
    let i = icon as usize;
    let cell = vec2(1.0 / COLS as f32, 1.0 / ROWS as f32);
    let min = pos2((i % COLS) as f32 * cell.x, (i / COLS) as f32 * cell.y);
    egui::Image::new((atlas.id(), Vec2::splat(64.0)))
        .uv(Rect::from_min_size(min, cell))
        .fit_to_exact_size(Vec2::splat(size))
}

/// An icon that takes up layout space.
pub fn icon(ui: &mut egui::Ui, icon: Icon, size: f32, tint: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    paint_icon(ui, icon, rect.center(), size, tint);
    resp
}
