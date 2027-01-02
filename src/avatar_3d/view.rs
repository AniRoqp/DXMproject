// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The card on the Avatar page: the avatar with the mouse on it, or its flat picture, and the few
//! buttons over it. Asks for no repaints of its own; at rest it costs nothing.

use eframe::egui::load::TexturePoll;
use eframe::egui::{
    self, pos2, vec2, Align, Button, Color32, CursorIcon, Frame, Image, Layout, Rect, Response, RichText, Sense,
    Shape, Stroke, Ui, UiBuilder, Vec2,
};

use super::gizmo::{handles, Hold};
use super::Stage;
use crate::theme::{bold, pal, BLUE};
use crate::ui::glass::card_shape;
use crate::ui::widgets::{loader, pill, Fill};
use crate::wardrobe::Fit;

/// Radians for each point the mouse moves.
const TURN: f32 = 0.015;
/// Further than this the avatar would lie on its back or its face.
const MOST_PITCH: f32 = 0.75;
/// For each point the wheel scrolls. One notch is about 40 of them.
const ZOOM: f32 = 0.0015;

/// Where the avatar is seen from. Angles are in radians.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Camera {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self::facing(0.0)
    }
}

impl Camera {
    pub(super) fn facing(yaw: f32) -> Self {
        Self { yaw, pitch: 0.05, zoom: 1.0 }
    }

    /// The side facing the user follows the mouse.
    fn turn(&mut self, by: Vec2) {
        self.yaw += by.x * TURN;
        self.pitch = (self.pitch - by.y * TURN).clamp(-MOST_PITCH, MOST_PITCH);
    }

    fn zoom_by(&mut self, scrolled: f32) {
        if scrolled.abs() > 0.1 {
            self.zoom = (self.zoom * (1.0 + scrolled * ZOOM)).clamp(0.65, 2.2);
        }
    }
}

/// Colours of the small controls. They lie on the avatar itself, so they bring their own plate.
struct Ink {
    plate: Color32,
    edge: Color32,
    quiet: Color32,
    strong: Color32,
}

impl Ink {
    const DARK: Self = Self {
        plate: Color32::from_rgba_unmultiplied_const(18, 22, 30, 220),
        edge: Color32::from_rgb(50, 58, 76),
        quiet: Color32::from_rgb(160, 170, 190),
        strong: Color32::from_rgb(210, 220, 240),
    };
    const LIGHT: Self = Self {
        plate: Color32::from_rgba_unmultiplied_const(255, 255, 255, 220),
        edge: Color32::from_rgb(205, 212, 224),
        quiet: Color32::from_rgb(80, 90, 110),
        strong: Color32::from_rgb(60, 70, 90),
    };
}

impl Stage {
    /// Draws the card, exactly `size` large. `flat` is the address of Roblox's own picture of the
    /// avatar, and `hold` the accessory that gets handles.
    ///
    /// Without the graphics card there is only the flat picture, and nothing to click.
    pub fn draw(&mut self, ui: &mut Ui, size: Vec2, flat: Option<&str>, hold: Option<Hold>) -> Told {
        // Not focusable: Tab is for the buttons.
        let (rect, card) = ui.allocate_exact_size(size, Sense::CLICK | Sense::DRAG);
        let solid = self.gpu.is_some() && !self.is_empty();
        // Before drawing, or the avatar would lag one frame behind the hand.
        if solid {
            steer(&card, self);
        }
        if !ui.is_rect_visible(rect) {
            return Told::default();
        }
        let ui = &mut ui.new_child(UiBuilder::new().max_rect(rect));
        ui.shrink_clip_rect(rect);

        let (p, dark) = (pal(ui), ui.visuals().dark_mode);
        ui.painter().add(card_shape(ui.ctx(), &p, rect, p.radius));
        let flat = flat.filter(|url| !url.is_empty());
        if solid || flat.is_some() {
            let floor = rect.center_bottom() - vec2(0.0, 32.0);
            let shadow = Color32::from_black_alpha(if dark { 80 } else { 35 });
            ui.painter().add(Shape::ellipse_filled(floor, vec2(rect.width() * 0.38, 14.0), shadow));
        }
        let mut told = Told::default();
        if solid && !self.flat {
            let pixels = rect.size() * ui.pixels_per_point();
            if let Some(picture) = self.picture([pixels.x.round() as u32, pixels.y.round() as u32]) {
                let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                ui.painter().image(picture, rect, whole, Color32::WHITE);
            }
            if let Some(hold) = hold
                && let Some((middle, ways)) = self.axes(hold.id, hold.fitting.tool)
            {
                told.fit = handles(ui, rect, &self.camera, hold, middle, ways);
            }
        } else if let Some(url) = flat {
            let place = Rect::from_center_size(rect.center() - vec2(0.0, 6.0), rect.size() - vec2(16.0, 24.0));
            flat_picture(ui, url, place);
        }
        told.again = self.gpu.is_some() && controls(ui, rect, self, if dark { &Ink::DARK } else { &Ink::LIGHT });
        told
    }
}

/// What the user did on the card.
#[derive(Default)]
pub struct Told {
    /// "Retry 3D" was clicked.
    pub again: bool,
    /// The accessory was moved, turned or resized to this.
    pub fit: Option<Fit>,
}

/// Lets the mouse turn and zoom the avatar.
fn steer(card: &Response, stage: &mut Stage) {
    if card.is_pointer_button_down_on() {
        card.ctx.set_cursor_icon(CursorIcon::Grabbing);
    } else if card.hovered() {
        card.ctx.set_cursor_icon(CursorIcon::Grab);
    }
    if card.dragged() {
        stage.camera.turn(card.drag_delta());
        stage.flat = false;
    }
    if card.double_clicked() {
        stage.reset_camera();
    }
    // The flat picture can't be zoomed, so over that the wheel still belongs to the page. Over the
    // avatar it is used up here, buttons included, and the page stays where it is.
    if !stage.flat && card.container_contains_pointer() {
        let scrolled = card.ctx.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta));
        stage.camera.zoom_by(scrolled.y);
    }
}

/// The picture Roblox took, in its own proportions, as large as fits.
fn flat_picture(ui: &Ui, url: &str, area: Rect) {
    let image = Image::from_uri(url).corner_radius(10).show_loading_spinner(false);
    match image.load_for_size(ui.ctx(), area.size()) {
        Ok(TexturePoll::Ready { texture }) => {
            let rect = Rect::from_center_size(area.center(), image.calc_size(area.size(), Some(texture.size)));
            egui::paint_texture_at(ui.painter(), rect, image.image_options(), &texture);
        }
        // Nothing while it loads, a small warning sign when it failed.
        _ => image.paint_at(ui, area),
    }
}

fn controls(ui: &mut Ui, rect: Rect, stage: &mut Stage, ink: &Ink) -> bool {
    let corner = UiBuilder::new().max_rect(rect.shrink(12.0)).layout(Layout::top_down(Align::Min));
    let left = &mut ui.new_child(corner);
    left.spacing_mut().item_spacing = vec2(2.0, 6.0);
    let edge = Stroke::new(1.0, ink.edge);
    Frame::new().fill(ink.plate).stroke(edge).corner_radius(16).inner_margin(3).show(left, |ui| {
        ui.horizontal(|ui| {
            for (label, flat) in [("2D", true), ("3D", false)] {
                let chosen = stage.flat == flat;
                let (fill, text) = if chosen { (BLUE, Color32::WHITE) } else { (Color32::TRANSPARENT, ink.quiet) };
                let look = Button::new(RichText::new(label).font(bold(11.5)).color(text)).fill(fill);
                if ui.add(look.stroke(Stroke::NONE).corner_radius(12).min_size(vec2(32.0, 24.0))).clicked() {
                    stage.flat = flat;
                }
            }
        });
    });
    let look = Button::new(RichText::new("Reset").font(bold(11.5)).color(ink.strong)).fill(ink.plate);
    let reset = left.add(look.stroke(edge).corner_radius(14).min_size(vec2(28.0, 28.0)));
    if reset.on_hover_text("Turn the avatar back to the front").clicked() {
        stage.reset_camera();
    }

    let at = |from_right: f32, size: Vec2| Rect::from_min_size(rect.right_top() + vec2(-from_right, 12.0), size);
    let row = |rect: Rect| UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center));
    if stage.loading {
        let plate = at(84.0, vec2(72.0, 26.0));
        ui.painter().rect_filled(plate, 12, ink.plate);
        let ui = &mut ui.new_child(row(plate.shrink(4.0)));
        loader(ui, 16.0);
        ui.label(RichText::new("3D").font(bold(11.0)).color(ink.strong));
        return false;
    }
    match &stage.problem {
        Some(err) if stage.is_empty() => {
            let ui = &mut ui.new_child(row(at(96.0, vec2(96.0, 28.0))));
            pill(ui, None, "Retry 3D", Fill::Glass, 28.0).on_hover_text(err).clicked()
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use eframe::egui::load::{SizeHint, SizedTexture, TextureLoadResult, TextureLoader};
    use eframe::egui::{
        Context, Event, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, RawInput, ScrollArea,
        TextureOptions, TouchPhase, ViewportId,
    };

    use super::*;

    #[test]
    fn the_camera_keeps_to_its_limits() {
        let mut c = Camera::default();
        assert_eq!(c, Camera { yaw: 0.0, pitch: 0.05, zoom: 1.0 });
        c.turn(vec2(100.0, 10.0));
        assert!((c.yaw - 1.5).abs() < 1e-5 && (c.pitch + 0.1).abs() < 1e-5);
        c.turn(vec2(1000.0, 1000.0));
        assert!((c.yaw - 16.5).abs() < 1e-4 && c.pitch == -0.75);
        c.turn(vec2(0.0, -1000.0));
        assert_eq!(c.pitch, 0.75);

        c.zoom_by(40.0);
        assert!((c.zoom - 1.06).abs() < 1e-5);
        c.zoom_by(0.1);
        assert!((c.zoom - 1.06).abs() < 1e-5);
        c.zoom_by(-100_000.0);
        assert_eq!(c.zoom, 0.65);
        c.zoom_by(100_000.0);
        assert_eq!(c.zoom, 2.2);
    }

    /// A page with the card (200 x 200, top left) on it, more of it than fits the window.
    struct Page {
        ctx: Context,
        stage: Stage,
        scrolled: f32,
        time: f64,
    }

    impl Page {
        fn new() -> Self {
            let mut page = Self { ctx: Context::default(), stage: Stage::default(), scrolled: 0.0, time: 0.0 };
            page.play(1, Vec::new());
            page
        }

        /// One frame with `events` and then quiet ones. Returns how long egui wants to sleep.
        fn play(&mut self, frames: usize, mut events: Vec<Event>) -> Duration {
            let mut sleep = Duration::ZERO;
            for _ in 0..frames {
                self.time += 1.0 / 60.0;
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
                    time: Some(self.time),
                    events: std::mem::take(&mut events),
                    ..Default::default()
                };
                let out = self.ctx.run_ui(input, |ui| {
                    let area = ScrollArea::vertical().show(ui, |ui| {
                        let (_, card) = ui.allocate_exact_size(vec2(200.0, 200.0), Sense::CLICK | Sense::DRAG);
                        steer(&card, &mut self.stage);
                        ui.allocate_space(vec2(300.0, 2000.0));
                    });
                    self.scrolled = area.state.clamped_offset().y;
                });
                sleep = out.viewport_output[&ViewportId::ROOT].repaint_delay;
                out.drop_without_applying_deltas();
            }
            sleep
        }

        fn wheel(&mut self, at: Pos2, lines: f32) {
            let wheel = Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta: vec2(0.0, lines),
                phase: TouchPhase::Move,
                source: MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            };
            self.play(1, vec![Event::PointerMoved(at)]);
            self.play(60, vec![wheel]);
        }

        fn button(&mut self, at: Pos2, pressed: bool) {
            let (button, modifiers) = (PointerButton::Primary, Modifiers::NONE);
            self.play(1, vec![Event::PointerButton { pos: at, button, pressed, modifiers }]);
        }
    }

    const ON_CARD: Pos2 = pos2(100.0, 100.0);
    const BESIDE: Pos2 = pos2(300.0, 100.0);

    #[test]
    fn the_wheel_zooms_the_avatar_and_leaves_the_page_alone() {
        let mut page = Page::new();
        page.wheel(ON_CARD, 1.0);
        assert!((page.stage.camera.zoom - 1.06).abs() < 0.005, "{}", page.stage.camera.zoom);
        for _ in 0..30 {
            page.wheel(ON_CARD, -3.0);
        }
        // Also when it can't get any smaller.
        assert_eq!((page.stage.camera.zoom, page.scrolled), (0.65, 0.0));
        page.wheel(BESIDE, -1.0);
        assert!(page.scrolled > 20.0);
        assert_eq!(page.stage.camera.zoom, 0.65);
    }

    #[test]
    fn over_the_flat_picture_the_wheel_moves_the_page() {
        let mut page = Page::new();
        page.stage.flat = true;
        page.wheel(ON_CARD, -1.0);
        assert!(page.scrolled > 20.0);
        assert_eq!(page.stage.camera.zoom, 1.0);
    }

    #[test]
    fn dragging_turns_it_and_letting_go_stops_it() {
        let mut page = Page::new();
        page.stage.flat = true;
        page.play(2, vec![Event::PointerMoved(ON_CARD)]);
        page.button(ON_CARD, true);
        page.play(1, vec![Event::PointerMoved(ON_CARD + vec2(20.0, 0.0))]);
        let before = page.stage.camera;
        // The hand may leave the card.
        page.play(1, vec![Event::PointerMoved(ON_CARD + vec2(140.0, -20.0))]);
        let c = page.stage.camera;
        assert!((c.yaw - before.yaw - 1.8).abs() < 1e-4 && (c.pitch - before.pitch - 0.3).abs() < 1e-4, "{c:?}");
        assert!(!page.stage.flat);
        page.button(ON_CARD + vec2(140.0, -20.0), false);
        let sleep = page.play(60, vec![Event::PointerMoved(BESIDE)]);
        assert_eq!((page.stage.camera, page.scrolled), (c, 0.0));
        assert_eq!(sleep, Duration::MAX, "nothing moves, so nothing may repaint");
    }

    #[test]
    fn a_double_click_puts_the_camera_back() {
        let mut page = Page::new();
        page.stage.camera = Camera { yaw: 2.0, pitch: 0.5, zoom: 2.0 };
        page.play(2, vec![Event::PointerMoved(ON_CARD)]);
        for pressed in [true, false, true, false] {
            page.button(ON_CARD, pressed);
        }
        assert_eq!(page.stage.camera, Camera::default());
    }

    /// Has one picture of 720 x 720, like those of Roblox.
    struct Square(SizedTexture);

    impl TextureLoader for Square {
        fn id(&self) -> &str {
            "square"
        }
        fn load(&self, _: &Context, _: &str, _: TextureOptions, _: SizeHint) -> TextureLoadResult {
            Ok(TexturePoll::Ready { texture: self.0 })
        }
        fn forget(&self, _: &str) {}
        fn forget_all(&self) {}
        fn byte_size(&self) -> usize {
            0
        }
    }

    #[test]
    fn the_flat_picture_keeps_its_proportions() {
        let ctx = Context::default();
        let id = egui::TextureId::User(1);
        ctx.add_texture_loader(Arc::new(Square(SizedTexture::new(id, vec2(720.0, 720.0)))));
        let area = Rect::from_min_size(pos2(8.0, 6.0), vec2(384.0, 544.0));
        let out = ctx.run_ui(RawInput::default(), |ui| flat_picture(ui, "https://t0.rbxcdn.com/a", area));
        let drawn: Vec<Rect> = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Rect(r) if r.fill_texture_id() == id => Some(r.rect),
                _ => None,
            })
            .collect();
        out.drop_without_applying_deltas();
        let [rect] = drawn[..] else { panic!("{drawn:?}") };
        assert!((rect.size() - vec2(384.0, 384.0)).length() < 0.01 && (rect.center() - area.center()).length() < 0.01);
    }
}
