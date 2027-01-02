// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Accessories as their makers uploaded them: the shape, the picture on it, and the point by which
//! it is held to the body. With that one can be put on, moved and taken off here, without waiting
//! for Roblox to draw the avatar again.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use image::RgbaImage;

use super::fetch::{self, NoFile};
use super::mesh::{read_mesh, room};
use super::model::{file_number, read_model, Node};
use super::place::{each, times, Place, Vec3};
use super::Corner;
use crate::api::{both, par_map};
use crate::types::Rgb;

/// A hat, hair, wings: anything that is one stiff piece.
pub struct Gear {
    /// Roblox's name for the spot on the body where it goes, like `HatAttachment`.
    pub spot: String,
    /// The point of the accessory that goes there, seen from its middle.
    pub hold: Place,
    /// As large as its maker made it. Not for the older ones, which don't say.
    pub size: Option<Vec3>,
    /// Seen from its middle. Empty when the shape couldn't be had: then it can still be told apart
    /// by its size.
    pub corners: Vec<Corner>,
    pub picture: Option<RgbaImage>,
    /// It should have a picture, but that couldn't be had.
    pub bare: bool,
}

/// What a file of the avatar shop turned out to be.
pub enum Kit {
    Gear(Gear),
    /// Cloth that wraps around the body, or something else only Roblox can draw.
    Other,
    /// Roblox doesn't hand it out, or it couldn't be had after several tries.
    Lost,
}

/// What is known, by the number of the item.
pub type Kits = HashMap<u64, Arc<Kit>>;

/// Pictures take a few megabytes each, and only what is put on here needs them. Of the oldest ones
/// the shape stays, by which they are recognised.
const MOST_PICTURES: usize = 96 << 20;

#[derive(Default)]
struct Shelf {
    kits: Kits,
    /// Oldest first.
    order: Vec<u64>,
    /// Goes up with every change.
    changes: u64,
    /// What was lost on the way: how often, and when for the last time.
    late: HashMap<u64, (u32, Instant)>,
}

/// After so many tries it counts as lost for good.
const TRIES: u32 = 4;

/// The time until the next one.
fn pause(tries: u32) -> Duration {
    Duration::from_secs(2) * (1 << tries)
}

static SHELF: LazyLock<Mutex<Shelf>> = LazyLock::new(Mutex::default);

fn shelf() -> MutexGuard<'static, Shelf> {
    SHELF.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Everything that has been fetched so far.
pub fn known_kits() -> Kits {
    shelf().kits.clone()
}

/// A number that changes whenever `known_kits` does.
pub fn kit_changes() -> u64 {
    shelf().changes
}

/// Those that can be asked for now. What was lost on the way has to wait for a moment.
pub fn due_kits(ids: &[u64]) -> Vec<u64> {
    if ids.is_empty() {
        return Vec::new();
    }
    let (shelf, now) = (shelf(), Instant::now());
    let waits = |id: &u64| shelf.late.get(id).is_some_and(|(tries, at)| now.saturating_duration_since(*at) < pause(*tries));
    ids.iter().copied().filter(|id| !waits(id)).collect()
}

/// How long until something that was lost can be asked for again. Nothing when nothing was.
pub fn next_try() -> Option<Duration> {
    let now = Instant::now();
    shelf().late.values().map(|(tries, at)| pause(*tries).saturating_sub(now.saturating_duration_since(*at))).min()
}

/// Fetches what isn't there yet. `one_more` is called after each of them, so that the first can be
/// seen before the last is there.
pub fn fetch_kits(ids: &[u64], cookie: Option<&str>, one_more: impl Fn() + Sync) {
    let known = known_kits();
    let missing: Vec<u64> = ids.iter().copied().filter(|id| !known.contains_key(id)).collect();
    par_map(&missing, 6, |id| {
        take_in(*id, make_kit(*id, |file| fetch::asset(file, cookie)));
        one_more();
    });
}

fn take_in(id: u64, kit: Option<Kit>) {
    if let Some(kit) = kit {
        keep(id, kit);
        return;
    }
    let tries = shelf().late.get(&id).map_or(0, |late| late.0) + 1;
    if tries >= TRIES {
        keep(id, Kit::Lost);
    } else {
        shelf().late.insert(id, (tries, Instant::now()));
    }
}

/// What was refused or lost on the way gets another chance.
pub fn forget_lost_kits() {
    let shelf = &mut *shelf();
    shelf.kits.retain(|_, kit| !matches!(**kit, Kit::Lost));
    shelf.order.retain(|id| shelf.kits.contains_key(id));
    shelf.late.clear();
    shelf.changes += 1;
}

fn keep(id: u64, kit: Kit) {
    let shelf = &mut *shelf();
    shelf.changes += 1;
    shelf.late.remove(&id);
    shelf.order.retain(|known| *known != id);
    shelf.order.push(id);
    shelf.kits.insert(id, Arc::new(kit));
    let weight = |kit: &Kit| if let Kit::Gear(Gear { picture: Some(p), .. }) = kit { p.as_raw().len() } else { 0 };
    let mut all: usize = shelf.kits.values().map(|kit| weight(kit)).sum();
    for id in &shelf.order[..shelf.order.len() - 1] {
        if all <= MOST_PICTURES {
            break;
        }
        let Some(kit) = shelf.kits.get_mut(id) else { continue };
        if let Kit::Gear(gear) = &**kit
            && gear.picture.is_some()
        {
            all -= weight(kit);
            *kit = Arc::new(Kit::Gear(Gear { picture: None, bare: true, corners: gear.corners.clone(), spot: gear.spot.clone(), ..*gear }));
        }
    }
}

/// How a shape is drawn, before its files are there.
struct Shape {
    mesh: u64,
    /// Of every stud of the mesh. Nothing: as large as `size` says.
    stretch: Option<Vec3>,
    moved: Vec3,
    picture: Option<u64>,
    tint: Rgb,
    /// The picture lies on the colour, instead of leaving holes.
    covers: bool,
}

/// `load` gets a file by its number. Nothing when one was lost on the way.
fn make_kit(id: u64, load: impl Fn(u64) -> Result<Vec<u8>, NoFile> + Sync) -> Option<Kit> {
    let load = |id: u64| match load(id) {
        Ok(file) => Some(Some(file)),
        Err(NoFile::Refused) => Some(None),
        Err(NoFile::Lost) => None,
    };
    let Some(file) = load(id)? else { return Some(Kit::Lost) };
    let Some((mut gear, shape)) = read_model(&file).and_then(|nodes| read_gear(&nodes)) else { return Some(Kit::Other) };
    let Some(shape) = shape else { return Some(Kit::Gear(gear)) };
    let mesh = || Some(load(shape.mesh)?.and_then(|file| read_mesh(&file)));
    let picture = || shape.picture.map_or(Some(None), |id| Some(load(id)?.and_then(|file| fetch::decode(&file))));
    let (corners, picture) = both(mesh, picture);
    let (corners, picture) = (corners?, picture?);
    // The picture may be lost. What is worn already has it in Roblox's drawing, and only what is
    // put on here would be a white lump without it.
    gear.bare = picture.is_none() && shape.picture.is_some();
    if let Some(corners) = corners {
        dress(&mut gear, &shape, corners, picture);
    }
    Some(Kit::Gear(gear))
}

fn dress(gear: &mut Gear, shape: &Shape, mut corners: Vec<Corner>, mut picture: Option<RgbaImage>) {
    let own = room(corners.iter().map(|c| c.pos)).map_or([1.0; 3], |r| r.0);
    let stretch = shape.stretch.unwrap_or_else(|| each(gear.size.unwrap_or(own), own, |to, own| if own > 1e-5 { to / own } else { 1.0 }));
    let tint = shape.tint.map(u32::from);
    for c in &mut corners {
        c.pos = super::place::plus(times(c.pos, stretch), shape.moved);
        c.normal = each(c.normal, stretch, |n, s| n / s);
        // Where a picture covers the colour, the colour is only seen through its holes.
        if !shape.covers {
            c.paint = std::array::from_fn(|k| if k < 3 { (u32::from(c.paint[k]) * tint[k] / 255) as u8 } else { c.paint[k] });
        }
    }
    if shape.covers && let Some(picture) = &mut picture {
        for pixel in picture.pixels_mut() {
            let solid = u32::from(pixel.0[3]);
            pixel.0 = std::array::from_fn(|k| if k < 3 { ((u32::from(pixel.0[k]) * solid + tint[k] * (255 - solid)) / 255) as u8 } else { 255 });
        }
    }
    gear.corners = corners;
    gear.picture = picture;
}

fn inside<'a>(nodes: &'a [Node], parent: usize, class: &'a str) -> impl Iterator<Item = &'a Node> {
    nodes.iter().filter(move |n| n.parent == Some(parent) && n.class == class)
}

fn first_number(node: &Node, names: [&str; 2]) -> Option<u64> {
    names.into_iter().find_map(|name| file_number(node.text(name)?))
}

/// Nothing when it isn't one stiff piece that says where it goes.
fn read_gear(nodes: &[Node]) -> Option<(Gear, Option<Shape>)> {
    let accessory = nodes.iter().position(|n| matches!(n.class.as_str(), "Accessory" | "Hat"))?;
    let handle = nodes.iter().position(|n| n.parent == Some(accessory) && matches!(n.class.as_str(), "MeshPart" | "Part"))?;
    if inside(nodes, handle, "WrapLayer").next().is_some() {
        return None;
    }
    let held = inside(nodes, handle, "Attachment").find(|a| a.text("Name").is_some_and(|name| !name.ends_with("RigAttachment")))?;
    let part = &nodes[handle];
    let shown = |clear: Option<f32>| clear.is_none_or(|t| t < 1.0);
    let mut gear = Gear {
        spot: held.text("Name")?.to_owned(),
        hold: held.place("CFrame").unwrap_or_default(),
        size: None,
        corners: Vec::new(),
        picture: None,
        bare: false,
    };
    let color = part.number("Color3uint8").map_or([163, 162, 165], |n| {
        let [_, r, g, b] = (n as u32).to_be_bytes();
        [r, g, b]
    });
    let shape = if part.class == "MeshPart" {
        gear.size = part.vec3("size").or_else(|| part.vec3("Size"));
        let coat = inside(nodes, handle, "SurfaceAppearance").next();
        let on_coat = coat.and_then(|c| first_number(c, ["ColorMap", "ColorMapContent"]));
        first_number(part, ["MeshId", "MeshContent"]).map(|mesh| Shape {
            mesh,
            stretch: None,
            moved: [0.0; 3],
            picture: on_coat.or_else(|| first_number(part, ["TextureID", "TextureContent"])),
            // Without a picture the colour of the part is what there is to see.
            tint: if on_coat.is_none() && first_number(part, ["TextureID", "TextureContent"]).is_some() { [255; 3] } else { color },
            covers: on_coat.is_some() && coat.and_then(|c| c.number("AlphaMode")).unwrap_or(0.0) == 0.0,
        })
    } else {
        let mesh = nodes.iter().find(|n| n.parent == Some(handle) && matches!(n.class.as_str(), "SpecialMesh" | "FileMesh"))?;
        let tint = mesh.vec3("VertexColor").map_or([255; 3], |c| c.map(|n| (n.clamp(0.0, 1.0) * 255.0) as u8));
        first_number(mesh, ["MeshId", "MeshContent"]).map(|file| Shape {
            mesh: file,
            stretch: Some(mesh.vec3("Scale").unwrap_or([1.0; 3])),
            moved: mesh.vec3("Offset").unwrap_or_default(),
            picture: first_number(mesh, ["TextureId", "TextureContent"]),
            tint,
            covers: false,
        })
    };
    Some((gear, shape.filter(|_| shown(part.number("Transparency")))))
}

#[cfg(test)]
mod tests {
    use super::super::model::Value;
    use super::*;

    fn node(class: &str, parent: Option<usize>, values: &[(&str, Value)]) -> Node {
        Node { class: class.to_owned(), parent, values: values.iter().map(|(name, v)| ((*name).to_owned(), v.clone())).collect() }
    }

    fn text(text: &str) -> Value {
        Value::Text(text.to_owned())
    }

    fn held(parent: usize, name: &str) -> Node {
        node("Attachment", Some(parent), &[("Name", text(name)), ("CFrame", Value::Place(Place::at([0.0, -0.5, 0.0])))])
    }

    #[test]
    fn an_old_hat_is_a_part_with_a_mesh() {
        let mesh = [("MeshId", text("rbxassetid://5")), ("TextureId", text("x?id=6")), ("Scale", Value::Vec3([2.0, 1.0, 1.0])), ("Offset", Value::Vec3([0.0, 0.1, 0.0]))];
        let nodes = [node("Accessory", None, &[]), node("Part", Some(0), &[]), node("SpecialMesh", Some(1), &mesh), held(1, "HatAttachment")];
        let (mut gear, shape) = read_gear(&nodes).unwrap();
        let shape = shape.unwrap();
        assert_eq!((gear.spot.as_str(), gear.hold.at, gear.size), ("HatAttachment", [0.0, -0.5, 0.0], None));
        assert_eq!((shape.mesh, shape.picture, shape.tint, shape.covers), (5, Some(6), [255; 3], false));
        let corner = Corner { pos: [1.0; 3], normal: [1.0, 0.0, 0.0], uv: [0.0; 2], paint: [200; 4] };
        dress(&mut gear, &shape, vec![corner], None);
        assert_eq!((gear.corners[0].pos, gear.corners[0].paint), ([2.0, 1.1, 1.0], [200; 4]));
    }

    #[test]
    fn a_new_one_is_as_large_as_it_says() {
        let part = [("size", Value::Vec3([2.0, 4.0, 1.0])), ("MeshId", text("rbxassetid://5")), ("Color3uint8", Value::Number(u32::from_be_bytes([255, 200, 100, 0]) as f32))];
        let coat = [("ColorMap", text("rbxassetid://8"))];
        let nodes = [node("Accessory", None, &[]), node("MeshPart", Some(0), &part), held(1, "BodyBackAttachment"), node("SurfaceAppearance", Some(1), &coat)];
        let (mut gear, shape) = read_gear(&nodes).unwrap();
        let shape = shape.unwrap();
        assert_eq!((shape.picture, shape.covers, gear.size), (Some(8), true, Some([2.0, 4.0, 1.0])));
        let corner = |n: f32| Corner { pos: [n; 3], normal: [0.0, 1.0, 0.0], uv: [0.0; 2], paint: [255; 4] };
        let picture = RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 255, 51]));
        dress(&mut gear, &shape, vec![corner(-0.5), corner(0.5)], Some(picture));
        assert_eq!((gear.corners[0].pos, gear.corners[1].pos), ([-1.0, -2.0, -0.5], [1.0, 2.0, 0.5]));
        let [r, g, b, a] = gear.picture.unwrap().get_pixel(0, 0).0;
        assert!((r, a) == (160, 255) && (79..=81).contains(&g) && b == 51, "{r} {g} {b} {a}");
    }

    #[test]
    fn what_is_lost_on_the_way_is_asked_for_again_but_not_for_ever() {
        // Numbers no other test uses, as the shelf is there only once.
        let (lost, refused) = (9_000_001, 9_000_002);
        take_in(refused, make_kit(refused, |_| Err(NoFile::Refused)));
        assert!(matches!(*known_kits()[&refused], Kit::Lost));
        for _ in 1..TRIES {
            assert!(!known_kits().contains_key(&lost));
            take_in(lost, make_kit(lost, |_| Err(NoFile::Lost)));
            assert!(due_kits(&[lost, 5]) == [5] && next_try().is_some());
        }
        take_in(lost, None);
        assert!(matches!(*known_kits()[&lost], Kit::Lost) && due_kits(&[lost]) == [lost]);
        forget_lost_kits();
        assert!(!known_kits().contains_key(&lost));
    }

    #[test]
    fn cloth_is_something_else() {
        let cloth = [node("Accessory", None, &[]), node("MeshPart", Some(0), &[]), held(1, "BodyFrontAttachment"), node("WrapLayer", Some(1), &[])];
        assert!(read_gear(&cloth).is_none());
        let nowhere = [node("Hat", None, &[]), node("Part", Some(0), &[]), node("SpecialMesh", Some(1), &[])];
        assert!(read_gear(&nowhere).is_none(), "it doesn't say where it goes");
    }
}
