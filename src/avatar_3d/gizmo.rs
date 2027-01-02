// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The coloured handles on an accessory: arrows that move it, rings that turn it, and bars that
//! resize it. They change the same numbers as the sliders, and both show the same.

use std::f32::consts::TAU;

use eframe::egui::{pos2, Color32, CursorIcon, Id, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};

use super::place::{beside, plus, times, Vec3};
use super::view::Camera;
use crate::wardrobe::Fit;

/// Red, green and blue for the three axes, as in Studio.
pub const AXES: [(&str, Color32); 3] =
    [("X", Color32::from_rgb(255, 92, 92)), ("Y", Color32::from_rgb(72, 205, 110)), ("Z", Color32::from_rgb(84, 156, 255))];

/// What is being changed about an accessory.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Tool {
    #[default]
    Move,
    Turn,
    Size,
}

/// An accessory that is being fitted, and how.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Fitting {
    /// By its number.
    pub item: Option<u64>,
    pub tool: Tool,
    /// Resizing keeps its shape.
    pub even: bool,
}

impl Default for Fitting {
    fn default() -> Self {
        Self { item: None, tool: Tool::Move, even: true }
    }
}

impl Fitting {
    /// Opens it for this one, or closes it again.
    pub fn switch(&mut self, id: u64) {
        self.item = if self.item == Some(id) { None } else { Some(id) };
    }

    /// Sets one of the three numbers of the tool, as far as Roblox allows it.
    pub fn set(&self, fit: &mut Fit, kind: u64, axis: usize, value: f32) {
        let snap = |step: f32| (value * step).round() / step;
        match self.tool {
            Tool::Move => fit.position[axis] = snap(100.0).clamp(-Fit::MOVE, Fit::MOVE),
            Tool::Turn => {
                let most = Fit::turn(kind)[axis];
                fit.rotation[axis] = snap(10.0).clamp(-most, most);
            }
            Tool::Size => {
                let size = snap(100.0).clamp(Fit::SCALE[0], Fit::SCALE[1]);
                // What isn't even any more can't be resized evenly either.
                if self.even && fit.scale == [fit.scale[0]; 3] {
                    fit.scale = [size; 3];
                } else {
                    fit.scale[axis] = size;
                }
            }
        }
    }
}

/// The accessory the handles are for, with the fit it has now.
#[derive(Clone, Copy, Debug)]
pub struct Hold {
    pub id: u64,
    pub kind: u64,
    pub fit: Fit,
    pub fitting: Fitting,
}

/// How long an arrow is, and how far a ring is from the middle, in points.
const REACH: f32 = 62.0;
/// The mouse doesn't have to be closer than this.
const NEAR: f32 = 9.0;
const STEPS: usize = 64;

/// What began when the mouse went down on a handle.
#[derive(Clone, Copy, Debug)]
struct Drag {
    /// The value then.
    from: f32,
    /// How far along the handle the mouse was last, and how far it has come since.
    at: f32,
    moved: f32,
}

/// A handle as it is on screen. The place along it counts in what the tool changes.
struct Grip {
    axis: usize,
    line: Vec<Pos2>,
    /// What the whole line is worth: studs, a full turn in degrees, or parts of its size.
    worth: f32,
}

impl Grip {
    /// How far the mouse is from it, and where along it that is.
    fn nearest(&self, mouse: Pos2) -> (f32, f32) {
        let parts = (self.line.len() - 1) as f32;
        let each = self.line.windows(2).enumerate().map(|(i, ends)| {
            let way = ends[1] - ends[0];
            let along = ((mouse - ends[0]).dot(way) / way.length_sq().max(1e-6)).clamp(0.0, 1.0);
            ((ends[0] + way * along).distance(mouse), (i as f32 + along) / parts * self.worth)
        });
        each.min_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((f32::INFINITY, 0.0))
    }

    /// Where the mouse is along it, also far past its ends.
    fn along(&self, mouse: Pos2, tool: Tool) -> f32 {
        if tool == Tool::Turn {
            return self.nearest(mouse).1;
        }
        let way = self.line[1] - self.line[0];
        (mouse - self.line[0]).dot(way) / way.length_sq().max(1.0) * self.worth
    }
}

/// Draws the handles over the avatar, and returns the new fit when one was dragged. `middle` is that
/// of the accessory and `ways` one unit along each axis, as the shader counts.
pub fn handles(ui: &mut Ui, rect: Rect, camera: &Camera, hold: Hold, middle: Vec3, ways: [Vec3; 3]) -> Option<Fit> {
    let Hold { kind, mut fit, fitting, id } = hold;
    let tool = fitting.tool;
    let center = camera.seen(rect, middle);
    // As long as they should be on screen, whatever the zoom.
    let reach = REACH / camera.points(rect);
    let grips: Vec<Grip> = (0..3).filter_map(|axis| grip(rect, camera, tool, axis, middle, ways[axis], reach)).collect();

    let mouse = ui.ctx().pointer_latest_pos();
    let of = |axis: usize| Id::unique(("grip", id, axis));
    let held = grips.iter().find(|grip| ui.ctx().is_being_dragged(of(grip.axis)));
    let near = |grip: &&Grip| mouse.filter(|at| rect.contains(*at)).is_some_and(|at| grip.nearest(at).0 < NEAR);
    let close = |a: &&Grip, b: &&Grip| {
        let to = |grip: &Grip| mouse.map_or(f32::INFINITY, |at| grip.nearest(at).0);
        to(a).total_cmp(&to(b))
    };
    let chosen = held.or_else(|| grips.iter().filter(near).min_by(close));

    let mut changed = None;
    if let (Some(grip), Some(at)) = (chosen, mouse) {
        // Only where the mouse is, so that the rest of the card still turns the avatar.
        let resp = ui.interact(Rect::from_center_size(at, Vec2::splat(26.0)), of(grip.axis), Sense::drag());
        ui.ctx().set_cursor_icon(if resp.dragged() { CursorIcon::Grabbing } else { CursorIcon::Grab });
        let now = grip.along(at, tool);
        let value = match tool {
            Tool::Move => fit.position[grip.axis],
            Tool::Turn => fit.rotation[grip.axis],
            Tool::Size => fit.scale[grip.axis],
        };
        if resp.drag_started() {
            ui.data_mut(|d| d.insert_temp(resp.id, Drag { from: value, at: now, moved: 0.0 }));
        } else if resp.dragged()
            && let Some(mut drag) = ui.data(|d| d.get_temp::<Drag>(resp.id))
        {
            let mut step = now - drag.at;
            if tool == Tool::Turn {
                // Past the end of the circle it begins anew.
                step -= (step / 360.0).round() * 360.0;
            }
            (drag.at, drag.moved) = (now, drag.moved + step);
            ui.data_mut(|d| d.insert_temp(resp.id, drag));
            let before = fit;
            fitting.set(&mut fit, kind, grip.axis, drag.from + drag.moved);
            changed = (fit != before).then_some(fit);
        }
    }

    let chosen = chosen.map(|grip| grip.axis);
    for grip in &grips {
        draw(ui, grip, tool, center, chosen == Some(grip.axis));
    }
    ui.painter().circle(center, 4.0, Color32::WHITE, Stroke::new(1.0, Color32::from_black_alpha(140)));
    changed
}

/// Nothing for an arrow that points straight at the user: there is no telling how far it is dragged.
fn grip(rect: Rect, camera: &Camera, tool: Tool, axis: usize, middle: Vec3, way: Vec3, reach: f32) -> Option<Grip> {
    let length = super::dot(way, way).sqrt().max(1e-6);
    if tool == Tool::Turn {
        let axis_way = way.map(|n| n / length);
        let (u, v) = beside(axis_way);
        let at = |i: usize| {
            let (sin, cos) = (i as f32 / STEPS as f32 * TAU).sin_cos();
            camera.seen(rect, std::array::from_fn(|k| middle[k] + (u[k] * cos + v[k] * sin) * reach))
        };
        return Some(Grip { axis, line: (0..=STEPS).map(at).collect(), worth: 360.0 });
    }
    let worth = reach / length;
    let tip = camera.seen(rect, plus(middle, times(way, [worth; 3])));
    let from = camera.seen(rect, middle);
    (from.distance(tip) > 14.0).then(|| Grip { axis, line: vec![from, tip], worth })
}

fn draw(ui: &Ui, grip: &Grip, tool: Tool, center: Pos2, lit: bool) {
    let color = if lit { AXES[grip.axis].1.lerp_to_gamma(Color32::WHITE, 0.45) } else { AXES[grip.axis].1 };
    let (width, edge) = (if lit { 4.0 } else { 3.0 }, Color32::from_black_alpha(110));
    let painter = ui.painter();
    if tool == Tool::Turn {
        painter.add(Shape::line(grip.line.clone(), Stroke::new(width + 2.0, edge)));
        painter.add(Shape::line(grip.line.clone(), Stroke::new(width, color)));
        return;
    }
    let tip = grip.line[1];
    let way = (tip - center).normalized();
    for (stroke, color, more) in [(width + 2.0, edge, 1.0), (width, color, 0.0)] {
        painter.line_segment([center, tip], Stroke::new(stroke, color));
        if tool == Tool::Size {
            painter.circle_filled(tip, 7.0 + more, color);
        } else {
            let side = way.rot90() * (7.0 + more);
            let head = vec![tip + way * (13.0 + more), tip + side, tip - side];
            painter.add(Shape::convex_polygon(head, color, Stroke::NONE));
        }
    }
}

impl Camera {
    /// How many points one unit of the shader takes up in the middle of the card.
    fn points(&self, rect: Rect) -> f32 {
        crate::avatar_gpu::reach(rect.height(), self.zoom)
    }

    /// Where on screen a place of the avatar is.
    pub(super) fn seen(&self, rect: Rect, p: Vec3) -> Pos2 {
        let [x, y] = crate::avatar_gpu::seen([self.yaw, self.pitch, self.zoom], rect.height(), p);
        rect.center() + pos2(x, y).to_vec2()
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Event, Modifiers, PointerButton};

    use super::*;
    use crate::ui::widgets::bench::Bench;

    #[test]
    fn numbers_stay_within_what_roblox_allows() {
        let set = |tool, even, fit: Fit, value| {
            let mut fit = fit;
            Fitting { item: None, tool, even }.set(&mut fit, 8, 0, value);
            fit
        };
        let plain = Fit::default();
        assert_eq!(set(Tool::Move, true, plain, 0.123).position, [0.12, 0.0, 0.0]);
        assert_eq!(set(Tool::Move, true, plain, -9.0).position[0], -Fit::MOVE);
        assert_eq!(set(Tool::Turn, true, plain, 900.0).rotation[0], Fit::turn(8)[0]);
        assert_eq!(set(Tool::Size, true, plain, 9.0).scale, [Fit::SCALE[1]; 3]);
        assert_eq!(set(Tool::Size, false, plain, 0.9).scale, [0.9, 1.0, 1.0]);
        let stretched = Fit { scale: [1.0, 1.1, 1.0], ..plain };
        assert_eq!(set(Tool::Size, true, stretched, 0.9).scale, [0.9, 1.1, 1.0]);
    }

    /// Drags along the card with an accessory in its middle, whose axes are those of the avatar.
    fn drag(tool: Tool, from: Vec2, by: Vec2) -> Fit {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(400.0, 600.0));
        let camera = Camera::default();
        let hold = Hold { id: 1, kind: 8, fit: Fit::default(), fitting: Fitting { item: Some(1), tool, even: true } };
        let ways = [[0.35, 0.0, 0.0], [0.0, 0.35, 0.0], [0.0, 0.0, 0.35]];
        let middle = camera.seen(rect, [0.0; 3]);
        let mut bench = Bench::new(400.0, 600.0);
        let mut fit = hold.fit;
        let mut frame = |event: Vec<Event>| {
            bench.frame(event, |ui| {
                if let Some(now) = handles(ui, rect, &camera, Hold { fit, ..hold }, [0.0; 3], ways) {
                    fit = now;
                }
            });
        };
        let press = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        let start = middle + from;
        frame(vec![Event::PointerMoved(start)]);
        frame(vec![Event::PointerMoved(start)]);
        frame(vec![press(start, true)]);
        for step in 1..=10 {
            frame(vec![Event::PointerMoved(start + by * (step as f32 / 10.0))]);
        }
        frame(vec![press(start + by, false)]);
        fit
    }

    #[test]
    fn a_handle_follows_the_mouse_along_its_own_axis_only() {
        // One unit is so many points on this card.
        let points = Camera::default().points(Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(400.0, 600.0)));
        let up = drag(Tool::Move, Vec2::new(0.0, -40.0), Vec2::new(0.0, -0.1 * 0.35 * points));
        assert!((up.position[1] - 0.1).abs() < 0.02 && up.position[0] == 0.0 && up.position[2] == 0.0, "{up:?}");
        let large = drag(Tool::Size, Vec2::new(0.0, -40.0), Vec2::new(0.0, -0.1 * 0.35 * points));
        assert!((large.scale[1] - 1.1).abs() < 0.02 && large.scale == [large.scale[1]; 3], "{large:?}");
        // The ring around the way to the user is a circle on screen. The other two are seen from the
        // side, and meet it above, below and beside the middle, but not in between.
        let turned = drag(Tool::Turn, Vec2::splat(-REACH * 0.5_f32.sqrt()), Vec2::new(10.0, -10.0));
        assert!(turned.rotation[2].abs() > 5.0 && turned.rotation[0] == 0.0 && turned.rotation[1] == 0.0, "{turned:?}");
        let missed = drag(Tool::Move, Vec2::new(-80.0, 90.0), Vec2::new(0.0, -30.0));
        assert_eq!(missed, Fit::default());
    }
}
