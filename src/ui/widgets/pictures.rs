// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Pictures from the web, and the video that takes the place of one.

use eframe::egui::{
    self, epaint::RectShape, load::{SizedTexture, TexturePoll}, Color32, CornerRadius, Rect,
    Response, Role, Sense, Stroke, Ui, Vec2,
};

use super::{named, turning_arc};
use crate::theme::pal;
use crate::types::Clip;
use crate::ui::glass::cover_uv;

/// Paints the picture behind an address, cropped to fill `rect`. Nothing is painted until it is
/// there, so something quiet belongs underneath.
pub fn paint_remote(ui: &Ui, url: Option<&String>, rect: Rect, radius: u8) {
    let Some(url) = url.filter(|u| !u.is_empty()) else { return };
    if let Ok(TexturePoll::Ready { texture }) = egui::Image::from_uri(url.as_str()).load_for_size(ui.ctx(), rect.size()) {
        cover(ui, texture, rect, radius);
    }
}

fn cover(ui: &Ui, texture: SizedTexture, rect: Rect, radius: u8) {
    let uv = cover_uv(texture.size, rect);
    ui.painter().add(RectShape::filled(rect, CornerRadius::same(radius), Color32::WHITE).with_texture(texture.id, uv));
}

/// The picture of a game, or its video as soon as there is one. A small ring in the corner tells
/// that the video is on its way.
pub(super) fn paint_media(ui: &Ui, url: Option<&String>, clip: Option<Clip<'_>>, rect: Rect, radius: u8) {
    ui.painter().rect_filled(rect, radius, pal(ui).inside.waiting);
    if let Some(Clip::Picture(frame)) = clip {
        return cover(ui, SizedTexture::from_handle(frame), rect, radius);
    }
    paint_remote(ui, url, rect, radius);
    if clip.is_some() {
        let at = rect.right_bottom() - Vec2::splat(18.0);
        ui.painter().circle_filled(at, 11.0, Color32::from_black_alpha(150));
        turning_arc(ui, at, 6.0, Stroke::new(2.0, Color32::WHITE));
    }
}

/// A picture in the layout that can be clicked.
pub fn picture(ui: &mut Ui, url: Option<&String>, clip: Option<Clip<'_>>, size: Vec2, radius: u8) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        paint_media(ui, url, clip, rect, radius);
    }
    named(resp, Role::Button, "Picture")
}
