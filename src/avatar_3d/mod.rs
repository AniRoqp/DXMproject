// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The avatar you can turn on the Avatar page: getting it from Roblox, reading its files, a figure
//! of boxes for when there is no account, and the card that shows it.
//!
//! `avatar_gpu` does the drawing. What it takes are the parts of a figure, which are made here the
//! way the graphics card reads them.

mod fetch;
mod figure;
mod gear;
mod gizmo;
mod mesh;
mod model;
mod place;
mod read;
mod view;
mod worn;

use eframe::egui::TextureId;
use image::RgbaImage;

use crate::avatar_gpu::{AvatarGpu, View};
use crate::types::{AvatarLook, Wearable};
use crate::wardrobe::{is_accessory, Fit};
use gear::{due_kits, known_kits, kit_changes, Kit};
use place::{plus, Vec3};
use worn::Rack;

pub use fetch::{load_avatar_3d_data, load_flat_look, load_look};
pub use figure::demo_figure;
pub use gear::{fetch_kits, forget_lost_kits, next_try};
pub use gizmo::{Fitting, Hold, Tool, AXES};
pub use view::Camera;

/// A corner of a triangle. The graphics card reads it as it is.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Corner {
    pos: [f32; 3],
    /// All zero until [`triangle`] has filled it in.
    normal: [f32; 3],
    /// Counted from the top left of the picture.
    uv: [f32; 2],
    /// Red, green, blue, and 255 for what can't be seen through.
    paint: [u8; 4],
}

/// `bytes` would hand out gaps otherwise.
const _: () = assert!(size_of::<Corner>() == 9 * 4);

/// Puts the corners in the order that makes the side their normals point to the front. Clothes are
/// often a single sheet, and the order is how the graphics card tells inside from outside. Corners
/// without a normal get the triangle's own. Nothing when it has no size.
fn triangle(mut corners: [Corner; 3]) -> Option<[Corner; 3]> {
    let edge = |to: usize| std::array::from_fn(|k| corners[to].pos[k] - corners[0].pos[k]);
    let mut facing = unit(cross(edge(1), edge(2)))?;
    if corners.iter().map(|c| dot(c.normal, facing)).sum::<f32>() < 0.0 {
        corners.swap(1, 2);
        facing = facing.map(|n| -n);
    }
    for c in &mut corners {
        c.normal = unit(c.normal).unwrap_or(facing);
    }
    Some(corners)
}

/// Everything that has the same picture on it, or none.
pub struct Part {
    /// Three for every triangle.
    corners: Vec<Corner>,
    pub picture: Option<RgbaImage>,
}

impl Part {
    /// A picture holds the colours already. All that still counts of the paint is how see-through
    /// it is. Without a picture that was meant to be there, the paint is what there is to see.
    fn new(mut corners: Vec<Corner>, picture: Option<RgbaImage>) -> Self {
        if picture.is_some() {
            corners.iter_mut().for_each(|c| c.paint[..3].fill(255));
        }
        Self { corners, picture }
    }

    pub fn count(&self) -> u32 {
        self.corners.len() as u32
    }

    pub fn corners(&self) -> &[Corner] {
        &self.corners
    }
}

/// Corners as the graphics card reads them.
pub fn bytes(corners: &[Corner]) -> &[u8] {
    // Nothing but numbers without gaps, so every byte of it has a value.
    unsafe { std::slice::from_raw_parts(corners.as_ptr().cast(), size_of_val(corners)) }
}

/// How a shape gets to where the camera looks: its middle to 0, and its ends to -1 and 1.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Frame {
    center: [f32; 3],
    scale: f32,
}

impl Frame {
    /// Leaves room below the feet, and more above the head for hats and hair.
    fn of_body(size: Vec3, middle: Vec3) -> Self {
        const ABOVE: f32 = 0.17;
        const BELOW: f32 = 0.05;
        let height = size[1].max(1.0);
        let center = plus(middle, [0.0, height * (ABOVE - BELOW) * 0.5, 0.0]);
        Self { center, scale: 2.0 / (height * (1.0 + ABOVE + BELOW)) }
    }

    fn place(self, corners: &mut [Corner]) {
        for c in corners {
            c.pos = std::array::from_fn(|k| (c.pos[k] - self.center[k]) * self.scale);
        }
    }
}

pub struct Figure {
    parts: Vec<Part>,
    /// How many there are, also after they were handed out.
    count: usize,
    frame: Frame,
    /// What can be changed here.
    rack: Rack,
    /// The yaw at which it first faces the user.
    first_yaw: f32,
}

impl Figure {
    /// Takes parts that are still in studs.
    fn new(mut parts: Vec<Part>, frame: Frame, first_yaw: f32, rack: Rack) -> Self {
        parts.iter_mut().for_each(|part| frame.place(&mut part.corners));
        Self { count: parts.len(), parts, frame, rack, first_yaw }
    }

    /// Puts another drawing of the same avatar into this one. What both show is there only once.
    fn add(&mut self, other: Self) {
        let mut now = Vec::new();
        for part in other.parts {
            let known = self.parts.iter().position(|known| known.corners == part.corners);
            now.push(known.unwrap_or_else(|| {
                self.parts.push(part);
                self.parts.len() - 1
            }));
        }
        self.count = self.parts.len();
        self.rack.add(other.rack, |part| now.get(part).copied());
    }

    /// The graphics card needs them only once, and they can be tens of megabytes. So whoever asks
    /// gets to keep them, and there are none the second time.
    pub fn take_parts(&mut self) -> Vec<Part> {
        std::mem::take(&mut self.parts)
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// The same direction with length 1, if it is a direction at all.
fn unit(a: [f32; 3]) -> Option<[f32; 3]> {
    let length = dot(a, a).sqrt();
    (length > 0.0 && length.is_finite()).then(|| a.map(|n| n / length))
}

pub enum Loaded {
    New {
        /// Whose avatar it is. Nothing for the figure of boxes, which could be anyone.
        user_id: Option<u64>,
        figure: Figure,
        /// Where Roblox keeps this drawing. Tells a new drawing from the one on screen.
        url: Option<String>,
    },
    /// Roblox's drawing is still the one on screen.
    Same,
}

/// The card with the avatar on it: who stands there, and where the camera is. Lasts between frames.
#[derive(Default)]
pub struct Stage {
    actor: Option<Actor>,
    camera: Camera,
    /// The user chose 2D.
    flat: bool,
    /// Nothing when the graphics driver refused it. The card then only has the flat picture.
    pub gpu: Option<AvatarGpu>,
    pub loading: bool,
    /// Something changed while loading, so it has to load once more.
    pub outdated: bool,
    /// Why the last load came to nothing.
    pub problem: Option<String>,
    /// What `wear` was told last, and what was known about accessories then.
    told: Option<(Vec<Wearable>, u64)>,
    /// What `wear` still needs the files of.
    missing: Vec<u64>,
}

struct Actor {
    figure: Figure,
    /// The account it was loaded for.
    user: u64,
    /// As in [`Loaded::New`].
    url: Option<String>,
}

impl Stage {
    pub fn with(gpu: Option<AvatarGpu>) -> Self {
        Self { gpu, ..Self::default() }
    }

    /// Nobody is on it yet.
    pub fn is_empty(&self) -> bool {
        self.actor.is_none()
    }

    /// Where the drawing on screen is from.
    pub fn url(&self) -> Option<&str> {
        self.actor.as_ref()?.url.as_deref()
    }

    /// Forgets the avatar.
    pub fn clear(&mut self) {
        *self = Self::with(self.gpu.take());
    }

    /// Puts a finished load on screen. `user` is the account in use now: an avatar that turns out to
    /// be someone else's came too late and is dropped.
    pub fn take_in(&mut self, user: u64, loaded: Loaded) {
        if let Loaded::New { user_id, figure, url } = loaded {
            if user_id.is_some_and(|other| other != user) {
                return;
            }
            // After a change of clothes the avatar stays the way the user turned it.
            if self.actor.as_ref().is_none_or(|before| before.user != user) {
                self.camera = Camera { zoom: self.camera.zoom, ..Camera::facing(figure.first_yaw) };
            }
            self.actor = Some(Actor { figure, user, url });
            self.told = None;
        }
        self.problem = None;
    }

    fn reset_camera(&mut self) {
        self.camera = Camera::facing(self.actor.as_ref().map_or(0.0, |actor| actor.figure.first_yaw));
    }

    /// Shows `look` as far as that is possible without Roblox: stiff accessories are moved, put on
    /// and taken off at once. Returns those whose files are needed for that and can be asked for now.
    /// Costs nothing when nothing has changed.
    pub fn wear(&mut self, look: &AvatarLook) -> Vec<u64> {
        let changes = kit_changes();
        if self.told.as_ref().is_some_and(|(worn, then)| *then == changes && *worn == look.worn) {
            return due_kits(&self.missing);
        }
        let (Some(gpu), Some(Actor { figure, url: Some(_), .. })) = (&mut self.gpu, &mut self.actor) else { return Vec::new() };
        self.told = Some((look.worn.clone(), changes));
        load(figure, gpu);
        let kits = known_kits();
        let (rack, frame) = (&mut figure.rack, figure.frame);
        if !rack.knows_what_was_drawn() {
            rack.was_drawn_with(look);
        }
        rack.recognise(&kits);

        let stiff = || look.worn.iter().filter(|a| is_accessory(a.kind.id));
        self.missing = stiff().map(|a| a.id).filter(|id| !kits.contains_key(id)).collect();
        let under_way = due_kits(&self.missing);
        if !under_way.is_empty() && rack.is_all_new(look) {
            // Nobody has to stand there bald until the first of it has come.
            return under_way;
        }
        for item in stiff() {
            if rack.find(item.id).is_some() {
                continue;
            }
            if let Some(Kit::Gear(gear)) = kits.get(&item.id).map(AsRef::as_ref)
                && !gear.bare
                && rack.put_on(item.id, gear, figure.count).is_some()
            {
                // Its corners follow below.
                gpu.add(&Part::new(gear.corners.clone(), gear.picture.clone()));
                figure.count += 1;
            }
        }
        for i in 0..rack.worn.len() {
            let wanted = stiff().find(|a| a.id == rack.worn[i].id).map(Fit::of);
            if rack.worn[i].shown == wanted {
                continue;
            }
            let worn = &rack.worn[i];
            for piece in &worn.pieces {
                if let Some(fit) = wanted {
                    let mut corners = worn.fitted(piece, fit);
                    frame.place(&mut corners);
                    gpu.reshape(piece.part, &corners);
                }
                gpu.show(piece.part, wanted.is_some());
            }
            rack.worn[i].shown = wanted;
        }
        under_way
    }

    /// Has the next `wear` look at everything again.
    pub fn look_again(&mut self) {
        self.told = None;
    }

    /// Whether `look` has something that only Roblox can draw, and hasn't.
    pub fn lacks(&self, look: &AvatarLook) -> bool {
        self.actor.as_ref().is_none_or(|actor| actor.figure.rack.lacks(look))
    }

    /// Where the middle of an accessory is, and the three ways a tool goes, as the shader counts.
    fn axes(&self, id: u64, tool: Tool) -> Option<(Vec3, [Vec3; 3])> {
        let figure = &self.actor.as_ref()?.figure;
        let worn = figure.rack.find(id)?;
        let (middle, ways) = worn.axes(worn.shown?, tool);
        let Frame { center, scale } = figure.frame;
        Some((std::array::from_fn(|k| (middle[k] - center[k]) * scale), ways.map(|way| way.map(|n| n * scale))))
    }

    /// The avatar as the camera sees it, `size` pixels large.
    fn picture(&mut self, size: [u32; 2]) -> Option<TextureId> {
        let gpu = self.gpu.as_mut()?;
        load(&mut self.actor.as_mut()?.figure, gpu);
        let Camera { yaw, pitch, zoom } = self.camera;
        gpu.picture(View { yaw, pitch, zoom, size })
    }
}

/// Hands a figure over to the graphics card, unless it has it already.
fn load(figure: &mut Figure, gpu: &mut AvatarGpu) {
    let parts = figure.take_parts();
    if !parts.is_empty() {
        gpu.load(&parts);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STILL: Frame = Frame { center: [0.0; 3], scale: 1.0 };

    fn loaded(user_id: Option<u64>, first_yaw: f32) -> Loaded {
        Loaded::New {
            user_id,
            figure: Figure::new(vec![Part::new(Vec::new(), None)], STILL, first_yaw, Rack::default()),
            url: Some(format!("https://t0.rbxcdn.com/{first_yaw}")),
        }
    }

    fn user(stage: &Stage) -> Option<u64> {
        stage.actor.as_ref().map(|actor| actor.user)
    }

    /// Whether the graphics card still has to be told about what is on screen.
    fn is_new(stage: &mut Stage) -> bool {
        !stage.actor.as_mut().unwrap().figure.take_parts().is_empty()
    }

    #[test]
    fn a_change_of_clothes_keeps_the_angle_and_another_user_does_not() {
        let mut stage = Stage { problem: Some("Gone.".to_owned()), loading: true, ..Default::default() };
        stage.camera.zoom = 1.5;
        stage.take_in(7, loaded(Some(7), 0.4));
        assert_eq!(stage.camera, Camera { yaw: 0.4, pitch: 0.05, zoom: 1.5 });
        assert_eq!((user(&stage), stage.url()), (Some(7), Some("https://t0.rbxcdn.com/0.4")));
        assert!(stage.problem.is_none() && stage.loading && !stage.flat);
        assert!(is_new(&mut stage) && !is_new(&mut stage), "once is enough");

        (stage.camera.yaw, stage.camera.pitch) = (2.0, -0.3);
        stage.take_in(7, loaded(Some(7), 0.9));
        assert_eq!(stage.camera, Camera { yaw: 2.0, pitch: -0.3, zoom: 1.5 });
        assert!(is_new(&mut stage));

        stage.take_in(8, loaded(None, 0.9));
        assert_eq!(stage.camera, Camera { yaw: 0.9, pitch: 0.05, zoom: 1.5 });
        assert_eq!(user(&stage), Some(8));
        stage.camera.yaw = 3.0;
        stage.reset_camera();
        assert_eq!(stage.camera, Camera { yaw: 0.9, pitch: 0.05, zoom: 1.0 });
    }

    #[test]
    fn a_picture_takes_the_place_of_the_paint_but_not_of_the_glass() {
        let corner = Corner { pos: [1.0; 3], normal: [0.0; 3], uv: [0.0; 2], paint: [9, 8, 7, 100] };
        let paint = |picture| Part::new(vec![corner], picture).corners[0].paint;
        assert_eq!((paint(None), paint(Some(RgbaImage::new(1, 1)))), ([9, 8, 7, 100], [255, 255, 255, 100]));
        let part = Part::new(vec![corner; 3], None);
        let bytes = bytes(part.corners());
        assert_eq!((part.count(), bytes.len()), (3, 108));
        assert_eq!((&bytes[..4], &bytes[104..]), (&1.0_f32.to_ne_bytes()[..], &[9, 8, 7, 100][..]));
    }

    #[test]
    fn someone_elses_avatar_is_not_shown() {
        let mut stage = Stage::default();
        stage.take_in(7, loaded(Some(8), 0.4));
        assert!(stage.is_empty() && user(&stage).is_none() && stage.url().is_none());
    }

    #[test]
    fn the_same_drawing_changes_nothing_but_the_error() {
        let mut stage = Stage::default();
        stage.take_in(7, loaded(Some(7), 0.4));
        assert!(is_new(&mut stage));
        (stage.camera.yaw, stage.problem) = (1.0, Some("Gone.".to_owned()));
        stage.take_in(7, Loaded::Same);
        assert!(stage.problem.is_none() && !is_new(&mut stage) && stage.url().is_some());
        assert_eq!(stage.camera.yaw, 1.0);
    }

    #[test]
    fn clear_goes_back_to_the_start() {
        let mut stage = Stage { flat: true, loading: true, outdated: true, ..Default::default() };
        stage.take_in(7, loaded(Some(7), 0.4));
        stage.clear();
        assert!(!stage.flat && !stage.loading && !stage.outdated && stage.is_empty());
        assert!(stage.url().is_none() && user(&stage).is_none());
        assert_eq!(stage.camera, Camera { yaw: 0.0, pitch: 0.05, zoom: 1.0 });
    }

    #[test]
    #[cfg(windows)]
    fn what_is_moved_or_taken_off_is_so_in_the_picture() {
        let mut gpu = AvatarGpu::new(&crate::avatar_gpu::tests::software()).expect("pipelines");
        let Loaded::New { mut figure, .. } = demo_figure(&AvatarLook::wearing(Vec::new())) else { panic!("no figure") };
        let parts = figure.take_parts();
        gpu.load(&parts);
        let mut seen = |change: &dyn Fn(&mut AvatarGpu)| {
            change(&mut gpu);
            gpu.picture(View { yaw: 0.4, pitch: 0.1, zoom: 1.0, size: [320, 480] });
            gpu.pixels()
        };
        // A small copy of the whole stands in for an accessory.
        let small = |up: f32| -> Vec<Corner> {
            let place = |[x, y, z]: [f32; 3]| [x * 0.2 + 0.3, y * 0.2 + up, z * 0.2 - 0.6];
            parts[0].corners().iter().map(|c| Corner { pos: place(c.pos), ..*c }).collect()
        };
        let new = parts.len();
        let bare = seen(&|_| ());
        let worn = seen(&|gpu| gpu.add(&Part::new(small(0.0), None)));
        let moved = seen(&|gpu| gpu.reshape(new, &small(0.3)));
        assert!(bare != worn && worn != moved && moved != bare);
        assert!(seen(&|gpu| gpu.show(new, false)) == bare);
        let put_back = |gpu: &mut AvatarGpu| {
            gpu.reshape(new, &small(0.0));
            gpu.show(new, true);
        };
        assert!(seen(&put_back) == worn);
    }
}
