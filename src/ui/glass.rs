// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The look of aniroqp.pages.dev in egui: a wave wallpaper with sheets of lit glass on top.
//!
//! The sheets are small gradient textures stretched over rounded rectangles, so a card costs the
//! same to draw as a flat one and nothing has to be blurred.

use std::sync::Arc;

use eframe::egui::{
    self, pos2, vec2, Color32, ColorImage, CornerRadius, Mesh, Rect, Shape, Stroke, StrokeKind,
    TextureHandle, TextureId, TextureOptions, Ui,
};
use eframe::epaint::RectShape;

use crate::theme::{pal, Edged, Palette};

pub struct Skin {
    pub icons: TextureHandle,
    pub wall: TextureHandle,
    pub face: TextureHandle,
    card: TextureHandle,
    bar: TextureHandle,
    primary: TextureHandle,
    tile: TextureHandle,
    scrim: TextureHandle,
}

/// Pixels only, so they can be decoded on another thread while the window is being created.
pub struct SkinPixels {
    icons: ColorImage,
    wall: ColorImage,
    face: ColorImage,
}

impl SkinPixels {
    pub fn decode() -> Self {
        let load = |bytes: &[u8]| {
            let img = image::load_from_memory(bytes).expect("embedded image").into_rgba8();
            let size = [img.width() as usize, img.height() as usize];
            ColorImage::from_rgba_unmultiplied(size, img.as_raw())
        };
        Self {
            icons: load(include_bytes!("../../assets/icons.png")),
            wall: load(include_bytes!("../../assets/wall.webp")),
            face: load(include_bytes!("../../assets/avatar.jpg")),
        }
    }
}

/// Light along the top, then deep enough for small white text, also while the pointer is on it.
const PRIMARY: [(f32, [f32; 4]); 3] =
    [(0.0, [47.0, 151.0, 255.0, 1.0]), (0.3, [9.0, 116.0, 228.0, 1.0]), (1.0, [8.0, 114.0, 231.0, 1.0])];

fn skin_id() -> egui::Id {
    egui::Id::NULL.with("dxm_skin")
}

pub fn install(ctx: &egui::Context, px: SkinPixels) {
    let white = |a: f32| [255.0, 255.0, 255.0, a];
    let put = |name: &str, img: ColorImage| ctx.load_texture(name, img, TextureOptions::LINEAR);
    let skin = Skin {
        icons: put("icons", px.icons),
        wall: put("wall", px.wall),
        face: put("face", px.face),
        card: put(
            "glass_card",
            gradient(160.0, &[(0.0, white(0.114)), (0.45, white(0.043)), (1.0, white(0.07))], [10.0, 15.0, 25.0, 0.45]),
        ),
        bar: put(
            "glass_bar",
            gradient(180.0, &[(0.0, white(0.15)), (1.0, white(0.05))], [16.0, 21.0, 32.0, 0.74]),
        ),
        primary: put(
            "primary",
            gradient(180.0, &PRIMARY, [0.0; 4]),
        ),
        tile: put(
            "glass_tile",
            gradient(165.0, &[(0.0, white(0.2)), (0.46, white(0.03)), (1.0, white(0.07))], [12.0, 17.0, 28.0, 0.82]),
        ),
        scrim: put(
            "scrim",
            gradient(90.0, &[(0.0, [8.0, 12.0, 20.0, 0.97]), (0.42, [8.0, 12.0, 20.0, 0.86]), (1.0, [8.0, 12.0, 20.0, 0.18])], [0.0; 4]),
        ),
    };
    ctx.data_mut(|d| d.insert_temp(skin_id(), Arc::new(skin)));
}

pub fn skin(ctx: &egui::Context) -> Arc<Skin> {
    ctx.data(|d| d.get_temp::<Arc<Skin>>(skin_id())).expect("glass::install runs at startup")
}

/// A CSS `linear-gradient(angle, stops)` laid over a flat colour. Colours are `[r, g, b, alpha]`.
fn gradient(angle_deg: f32, stops: &[(f32, [f32; 4])], under: [f32; 4]) -> ColorImage {
    const N: usize = 64;
    let (dx, dy) = (angle_deg.to_radians().sin(), -angle_deg.to_radians().cos());
    let span = dx.abs() + dy.abs();
    let mut pixels = Vec::with_capacity(N * N);
    for y in 0..N {
        for x in 0..N {
            let (u, v) = ((x as f32 + 0.5) / N as f32 - 0.5, (y as f32 + 0.5) / N as f32 - 0.5);
            let t = (u * dx + v * dy) / span + 0.5;
            let i = stops.iter().position(|(at, _)| *at >= t).unwrap_or(stops.len() - 1).max(1);
            let ((t0, a), (t1, b)) = (stops[i - 1], stops[i]);
            let k = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
            let top: Vec<f32> = (0..4).map(|c| a[c] + (b[c] - a[c]) * k).collect();
            let alpha = top[3] + under[3] * (1.0 - top[3]);
            let ch = |c: usize| (top[c] * top[3] + under[c] * under[3] * (1.0 - top[3])).round() as u8;
            pixels.push(Color32::from_rgba_premultiplied(ch(0), ch(1), ch(2), (alpha * 255.0).round() as u8));
        }
    }
    ColorImage::new([N, N], pixels)
}

const FULL_UV: Rect = Rect { min: egui::Pos2::ZERO, max: pos2(1.0, 1.0) };

fn sheet(rect: Rect, radius: u8, texture: TextureId, tint: Color32) -> Shape {
    RectShape::filled(rect, CornerRadius::same(radius), tint).with_texture(texture, FULL_UV).into()
}

/// The light a glass edge catches: a faint rim, and a bright line along the top.
fn rim(out: &mut Vec<Shape>, rect: Rect, radius: u8, rim: u8, top: u8) {
    out.push(Shape::rect_stroke(
        rect,
        CornerRadius::same(radius),
        Stroke::new(1.0, Color32::from_white_alpha(rim)),
        StrokeKind::Inside,
    ));
    let inset = f32::from(radius).min(rect.width() * 0.5) * 0.72;
    let (x0, x1) = (rect.left() + inset, rect.right() - inset);
    let fade = ((x1 - x0) * 0.3).min(60.0);
    let mut m = Mesh::default();
    for (x, a) in [(x0, 0), (x0 + fade, top), (x1 - fade, top), (x1, 0)] {
        m.colored_vertex(pos2(x, rect.top()), Color32::from_white_alpha(a));
        m.colored_vertex(pos2(x, rect.top() + 1.0), Color32::from_white_alpha(a));
    }
    for i in [0, 2, 4] {
        m.add_triangle(i, i + 1, i + 2);
        m.add_triangle(i + 1, i + 2, i + 3);
    }
    out.push(m.into());
}

/// Stands in for `egui::Frame` wherever a card is drawn: same `.show`, glass behind the content.
pub struct Card {
    pub margin: egui::Margin,
    /// Set when the user picked their own colours for this kind of card.
    pub flat: Option<Edged>,
}

impl Card {
    /// Like `show`, taking all the room there is from side to side.
    pub fn wide<R>(self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
        self.show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
    }

    pub fn show<R>(
        self,
        ui: &mut Ui,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> egui::InnerResponse<R> {
        let p = pal(ui);
        let back = ui.painter().add(Shape::Noop);
        let out = egui::Frame::new().inner_margin(self.margin).show(ui, add);
        let rect = out.response.rect;
        if ui.is_rect_visible(rect) {
            let shape = match self.flat {
                Some(colors) => flat_shape(colors, rect, p.radius),
                None => card_shape(ui.ctx(), &p, rect, p.radius),
            };
            ui.painter().set(back, shape);
            crate::theme::paint_glass_sheen(ui.painter(), rect, p.radius, p);
        }
        out
    }
}

fn flat_shape(colors: Edged, rect: Rect, radius: u8) -> Shape {
    let line = Stroke::new(1.0, colors.line);
    RectShape::new(rect, CornerRadius::same(radius), colors.fill, line, StrokeKind::Inside).into()
}

pub fn card_shape(ctx: &egui::Context, p: &Palette, rect: Rect, radius: u8) -> Shape {
    if !p.is_glass() {
        return flat_shape(p.card, rect, radius);
    }
    let mut out = vec![sheet(rect, radius, skin(ctx).card.id(), Color32::WHITE)];
    rim(&mut out, rect, radius, 18, 62);
    Shape::Vec(out)
}

/// The floating bars: navigation, search, toasts.
pub fn bar_shape(ctx: &egui::Context, p: &Palette, rect: Rect, radius: u8) -> Shape {
    if !p.is_glass() {
        return flat_shape(Edged { fill: p.popup, ..p.card }, rect, radius);
    }
    let mut out = vec![sheet(rect, radius, skin(ctx).bar.id(), Color32::WHITE)];
    rim(&mut out, rect, radius, 26, 92);
    Shape::Vec(out)
}

pub fn primary_shape(ctx: &egui::Context, rect: Rect, radius: u8, hovered: bool) -> Shape {
    let tint = if hovered { Color32::WHITE } else { Color32::from_gray(238) };
    let mut out = vec![sheet(rect, radius, skin(ctx).primary.id(), tint)];
    rim(&mut out, rect, radius, 0, 110);
    Shape::Vec(out)
}

/// A small app-icon tile, lit from below by `glow`.
pub fn tile_shape(ctx: &egui::Context, rect: Rect, radius: u8, glow: Color32, opacity: f32) -> Shape {
    let a = |c: Color32| c.gamma_multiply(opacity);
    let mut out = vec![sheet(rect, radius, skin(ctx).tile.id(), a(Color32::WHITE))];
    out.push(
        RectShape::filled(
            Rect::from_min_max(pos2(rect.left() + 3.0, rect.bottom() - rect.height() * 0.34), rect.max - vec2(3.0, 1.0)),
            CornerRadius::same(radius.saturating_sub(3)),
            a(glow.gamma_multiply(0.34)),
        )
        .with_blur_width(rect.height() * 0.34)
        .into(),
    );
    rim(&mut out, rect, radius, (26.0 * opacity) as u8, (120.0 * opacity) as u8);
    Shape::Vec(out)
}

/// Darkens a cover picture from the left so text on it stays readable.
pub fn scrim_shape(ctx: &egui::Context, rect: Rect, radius: u8) -> Shape {
    sheet(rect, radius, skin(ctx).scrim.id(), Color32::WHITE)
}

/// UV rect that fills `rect` with a picture of `size`, cropping what doesn't fit.
pub fn cover_uv(size: egui::Vec2, rect: Rect) -> Rect {
    if size.x <= 0.0 || size.y <= 0.0 || !rect.is_positive() {
        return FULL_UV;
    }
    let (img, view) = (size.x / size.y, rect.width() / rect.height());
    let span = if img > view { vec2(view / img, 1.0) } else { vec2(1.0, img / view) };
    Rect::from_center_size(pos2(0.5, 0.5), span)
}

/// The part of the wallpaper that lies behind `part`, fading out towards the bottom. Painted over
/// the top of a scrolling page, it makes content dissolve under the navigation bar.
pub fn wall_fade(ctx: &egui::Context, screen: Rect, part: Rect) -> Shape {
    let wall = &skin(ctx).wall;
    let uv = cover_uv(wall.size_vec2(), screen);
    let at = |p: egui::Pos2| {
        pos2(
            egui::remap(p.x, screen.x_range(), uv.x_range()),
            egui::remap(p.y, screen.y_range(), uv.y_range()),
        )
    };
    let mut m = Mesh::with_texture(wall.id());
    for (p, a) in [
        (part.left_top(), 255),
        (part.right_top(), 255),
        (part.left_bottom(), 0),
        (part.right_bottom(), 0),
    ] {
        m.vertices.push(egui::epaint::Vertex { pos: p, uv: at(p), color: Color32::from_white_alpha(a) });
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 2, 3);
    m.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_crops_the_longer_side_and_stays_centred() {
        let uv = cover_uv(vec2(1600.0, 1000.0), Rect::from_min_size(pos2(5.0, 5.0), vec2(100.0, 100.0)));
        assert!((uv.width() - 0.625).abs() < 1e-4 && (uv.height() - 1.0).abs() < 1e-4);
        assert!((uv.center().x - 0.5).abs() < 1e-4);
        assert_eq!(cover_uv(vec2(0.0, 0.0), Rect::ZERO), FULL_UV);
    }

    #[test]
    fn gradient_runs_the_way_css_does() {
        let g = gradient(180.0, &[(0.0, [255.0, 0.0, 0.0, 1.0]), (1.0, [0.0, 0.0, 255.0, 1.0])], [0.0; 4]);
        let (top, bottom) = (g.pixels[10], g.pixels[63 * 64 + 10]);
        assert!(top.r() > 240 && top.b() < 15);
        assert!(bottom.b() > 240 && bottom.r() < 15);
    }

    #[test]
    fn white_text_can_be_read_on_primary_buttons() {
        let g = gradient(180.0, &PRIMARY, [0.0; 4]);
        for row in 64 * 3 / 10..=64 * 7 / 10 {
            let [r, g, b, _] = g.pixels[row * 64].to_array();
            assert!(crate::theme::contrast([255; 3], [r, g, b]) >= 4.5, "row {row}: {r} {g} {b}");
        }
    }

    #[test]
    fn embedded_art_decodes_and_the_atlas_matches_the_enum() {
        let px = SkinPixels::decode();
        assert_eq!(px.icons.size, [512, 448]);
        assert_eq!(px.wall.size, [1600, 1000]);
        assert_eq!(crate::ui::icons::Icon::Bag as usize, 48);
    }
}
