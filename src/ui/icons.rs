// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! One atlas for every icon, drawn as white masks and tinted when painted.
//! `tools/make_assets.py` builds it; keep `Icon` in the same order as `ICONS` there.

use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Ui, Vec2};

use crate::ui::glass::skin;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(dead_code)]
pub enum Icon {
    Home, Charts, Player, Users, Shirt, Bell, Gear, Search,
    Play, Star, StarLine, Like, Dislike, Check, Close, Back,
    Forward, Down, Out, Refresh, Plus, Trash, Verified, Robux,
    Clock, Server, Pass, Exit, Edit, Cpu, Sliders, Photo,
    Download, Cube, Roblox, Discord, GitHub, Up, Undo, Redo,
    Minus, Grow, Shrink, Eye, EyeOff, Grip, Globe, Bolt,
    Bag,
}

const COLS: usize = 8;
const ROWS: usize = 7;

pub fn paint_icon(ui: &Ui, icon: Icon, center: Pos2, size: f32, tint: Color32) {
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

/// An icon that takes up layout space.
pub fn icon(ui: &mut Ui, icon: Icon, size: f32, tint: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    paint_icon(ui, icon, rect.center(), size, tint);
    resp
}
