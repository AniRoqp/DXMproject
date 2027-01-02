// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What can be moved, put on and taken off on the avatar without asking Roblox: its stiff
//! accessories. They are found in Roblox's drawing by comparing it with the accessory's own file,
//! which also tells how they are held. From then on a slider only needs a little arithmetic.

use super::gear::{Gear, Kit, Kits};
use super::gizmo::Tool;
use super::mesh::room;
use super::place::{back, both, by_degrees, minus, plus, times, turn_and_size, turned, way_between, Mount, Place, Shift, Spot, Vec3};
use super::read::Handle;
use super::{triangle, Corner};
use crate::types::{AvatarLook, Build, Wearable};
use crate::wardrobe::{is_accessory, is_layer, Fit};

/// One part of it, as the graphics card knows it, and its corners in studs as they were made.
pub struct Piece {
    pub part: usize,
    pub corners: Vec<Corner>,
}

/// A stiff accessory that is, or was, on the figure.
pub struct Worn {
    pub id: u64,
    pub pieces: Vec<Piece>,
    mount: Mount,
    /// The name of the spot on the body, when it is known.
    spot: Option<String>,
    /// How it was fitted when Roblox drew it. Nothing for what was put on here, from its own file.
    drawn: Option<Fit>,
    /// Nothing while it is taken off.
    pub shown: Option<Fit>,
    /// Whether it is exactly where Roblox would put it, or only about there.
    sure: bool,
}

impl Worn {
    /// Puts something on that Roblox hasn't drawn. `part` is where its corners will be.
    fn anew(id: u64, gear: &Gear, (spot, sure): (Spot, bool), part: usize) -> Self {
        let pieces = vec![Piece { part, corners: gear.corners.clone() }];
        Self { id, pieces, mount: Mount { spot, hold: gear.hold }, spot: Some(gear.spot.clone()), drawn: None, shown: None, sure }
    }

    fn way(&self, fit: Fit) -> Shift {
        match self.drawn {
            Some(drawn) => self.mount.from_worn(drawn, fit),
            None => self.mount.from_made(fit),
        }
    }

    /// The corners of a piece with another fit, still in studs.
    pub fn fitted(&self, piece: &Piece, fit: Fit) -> Vec<Corner> {
        if self.drawn == Some(fit) {
            return piece.corners.clone();
        }
        let way = self.way(fit);
        let moved = piece.corners.iter().map(|c| Corner { pos: way.point(c.pos), normal: way.direction(c.normal), ..*c });
        let moved: Vec<Corner> = moved.collect();
        if self.drawn.is_some() {
            return moved;
        }
        // The maker's own file doesn't say which side is out the way the graphics card wants it.
        let (triangles, _) = moved.as_chunks::<3>();
        triangles.iter().flat_map(|t| triangle(*t).unwrap_or(*t)).collect()
    }

    /// Where its middle is, in studs, and the three ways a tool goes.
    pub fn axes(&self, fit: Fit, tool: Tool) -> (Vec3, [Vec3; 3]) {
        let ways = match tool {
            Tool::Move => self.mount.ways_to_move(),
            Tool::Turn => self.mount.ways_to_turn(fit),
            Tool::Size => self.mount.ways_to_grow(fit),
        };
        (self.mount.middle(fit), ways)
    }
}

/// An accessory of the drawing that nobody has recognised yet.
pub struct Unknown {
    handle: Handle,
    pieces: Vec<Piece>,
}

/// Everything on the figure that isn't the body.
#[derive(Default)]
pub struct Rack {
    pub worn: Vec<Worn>,
    unknown: Vec<Unknown>,
    /// What the avatar looked like when Roblox drew it. Nothing when nobody knows.
    drawn: Option<AvatarLook>,
    limbs: Vec<(Vec3, Vec3)>,
}

impl Rack {
    /// `corners` are those of every part of the drawing.
    pub fn new(handles: Vec<Handle>, limbs: Vec<(Vec3, Vec3)>, corners: &[&[Corner]], look: Option<&AvatarLook>) -> Self {
        let unknown = handles.into_iter().filter(|h| !h.parts.is_empty()).map(|handle| {
            let pieces = handle.parts.iter().map(|part| Piece { part: *part, corners: corners[*part].to_vec() });
            Unknown { pieces: pieces.collect(), handle }
        });
        Self { worn: Vec::new(), unknown: unknown.collect(), drawn: look.cloned(), limbs }
    }

    /// Takes over what is on another drawing of the same avatar. `part` says where a part of it is
    /// now.
    pub fn add(&mut self, other: Self, part: impl Fn(usize) -> Option<usize>) {
        for mut unknown in other.unknown {
            if self.unknown.iter().all(|known| known.handle.points != unknown.handle.points) {
                unknown.pieces.retain_mut(|piece| part(piece.part).map(|now| piece.part = now).is_some());
                self.unknown.push(unknown);
            }
        }
    }

    /// Everything that was drawn is what `look` says.
    pub fn was_drawn_with(&mut self, look: &AvatarLook) {
        self.drawn = Some(look.clone());
    }

    pub fn knows_what_was_drawn(&self) -> bool {
        self.drawn.is_some()
    }

    pub fn find(&self, id: u64) -> Option<&Worn> {
        self.worn.iter().find(|worn| worn.id == id)
    }

    /// Whether nothing of what can be seen now is part of `look`.
    pub fn is_all_new(&self, look: &AvatarLook) -> bool {
        let mut shown = self.worn.iter().filter(|worn| worn.shown.is_some()).peekable();
        shown.peek().is_some() && shown.all(|worn| !look.worn.iter().any(|a| a.id == worn.id))
    }

    fn was_drawn(&self, id: u64) -> bool {
        self.drawn.as_ref().is_some_and(|look| look.worn.iter().any(|a| a.id == id))
    }

    /// Whether `look` has something on, or off, that isn't shown exactly as Roblox would draw it.
    pub fn lacks(&self, look: &AvatarLook) -> bool {
        let Some(drawn) = &self.drawn else { return true };
        // In the order they are worn, which decides what shows. Their pictures and names don't.
        let cloth = |look: &AvatarLook| -> Vec<_> {
            let mut all: Vec<_> = look.worn.iter().filter(|a| !is_accessory(a.kind.id)).map(|a| (a.id, a.meta.clone())).collect();
            all.sort_by_key(|(id, _)| *id);
            all
        };
        if (drawn.rig, drawn.build, drawn.colors) != (look.rig, look.build, look.colors) || cloth(drawn) != cloth(look) {
            return true;
        }
        let is_right = |a: &Wearable| match self.find(a.id) {
            Some(worn) => worn.sure && worn.shown == Some(Fit::of(a)),
            None => drawn.worn.iter().any(|then| then.id == a.id && Fit::of(then) == Fit::of(a)),
        };
        let still_there = |a: &Wearable| self.find(a.id).is_none() && !look.worn.iter().any(|b| b.id == a.id);
        !look.worn.iter().filter(|a| is_accessory(a.kind.id)).all(is_right)
            || drawn.worn.iter().filter(|a| is_accessory(a.kind.id)).any(still_there)
    }

    /// Finds out which accessory is which, as far as their files are there.
    pub fn recognise(&mut self, kits: &Kits) {
        let Some(AvatarLook { worn: drawn, build, .. }) = self.drawn.clone() else { return };
        let stiff = |a: &&Wearable| is_accessory(a.kind.id);
        for item in drawn.iter().filter(stiff) {
            let Some(Kit::Gear(gear)) = kits.get(&item.id).map(AsRef::as_ref) else { continue };
            if self.find(item.id).is_some() {
                continue;
            }
            let (points, fit) = (gear.corners.iter().map(|c| c.pos).collect::<Vec<_>>(), Fit::of(item));
            let found = self.unknown.iter().enumerate().find_map(|(i, u)| Some((i, held(gear, &points, &u.handle.points, fit)?)));
            if let Some((i, mount)) = found {
                let pieces = self.unknown.remove(i).pieces;
                let spot = Some(gear.spot.clone());
                self.worn.push(Worn { id: item.id, pieces, mount, spot, drawn: Some(fit), shown: Some(fit), sure: true });
            }
        }
        // Once there is nothing more to wait for, what is left can only be one thing.
        let waiting = drawn.iter().filter(stiff).any(|a| !kits.contains_key(&a.id));
        let left: Vec<&Wearable> = drawn.iter().filter(stiff).filter(|a| self.find(a.id).is_none()).collect();
        let cloth = drawn.iter().any(|a| is_layer(a.kind.id));
        if let ([item], [_], false, false) = (&left[..], &self.unknown[..], waiting, cloth) {
            let (Unknown { handle, pieces }, fit) = (self.unknown.remove(0), Fit::of(item));
            let Some((_, middle)) = room(handle.points.into_iter()) else { return };
            // Without its file nothing says by which point it is held. Its middle is a good guess.
            let grown = scale_at(item.kind.id, build);
            let place = Place::at(minus(middle, times(fit.position, grown)));
            let mount = Mount { spot: Spot { place, grown }, hold: Place::default() };
            self.worn.push(Worn { id: item.id, pieces, mount, spot: None, drawn: Some(fit), shown: Some(fit), sure: true });
        }
    }

    /// Gets something ready that isn't on the drawing. Nothing when there is no place for it on
    /// this body, or when it is on the drawing and just can't be told from the others.
    pub fn put_on(&mut self, id: u64, gear: &Gear, part: usize) -> Option<&Worn> {
        if gear.corners.is_empty() || self.was_drawn(id) {
            return None;
        }
        let spot = self.spot(&gear.spot)?;
        self.worn.push(Worn::anew(id, gear, spot, part));
        self.worn.last()
    }

    /// Where things of this spot go on this body, and whether that is exact.
    fn spot(&self, name: &str) -> Option<(Spot, bool)> {
        // Somebody else is there already: nothing could be more exact.
        let same = |worn: &&Worn| worn.spot.as_deref() == Some(name) && worn.sure;
        if let Some(worn) = self.worn.iter().find(same) {
            return Some((worn.mount.spot, true));
        }
        let build = self.drawn.as_ref().map_or(Build::NORMAL, |look| look.build);
        let (limb, at) = place_on(&self.limbs, name)?;
        // The avatar may hold its head a little to the side, and a neighbour knows by how much.
        let neighbour = self.worn.iter().find(|worn| {
            let other = worn.spot.as_deref().and_then(|other| place_on(&self.limbs, other));
            other.is_some_and(|(other, _)| other == limb)
        });
        let (size, middle) = self.limbs[limb];
        let grown = neighbour.map_or_else(|| scale_of(name, build), |worn| worn.mount.spot.grown);
        let turn = match neighbour {
            Some(worn) => worn.mount.spot.place.turn,
            None => by_degrees(if in_pose(&self.limbs) { pose_of(name) } else { [0.0; 3] }),
        };
        Some((Spot { place: Place { turn, at: plus(middle, turned(&turn, times(size, at))) }, grown }, false))
    }
}

/// How `gear` is held, if `points` are its corners as Roblox drew them.
fn held(gear: &Gear, own: &[Vec3], points: &[Vec3], fit: Fit) -> Option<Mount> {
    let (both_in_one, at) = way_between(own, points)?;
    let (turn, size) = turn_and_size(&both_in_one)?;
    let grown = std::array::from_fn(|k| size[k] / fit.scale[k]);
    let turn = both(&turn, &both(&gear.hold.turn, &back(&by_degrees(fit.rotation))));
    let mount = Mount { spot: Spot { place: Place { turn, at: [0.0; 3] }, grown }, hold: gear.hold };
    let at = minus(at, mount.middle(fit));
    Some(Mount { spot: Spot { place: Place { turn, at }, grown }, ..mount })
}

fn on_head(spot: &str) -> bool {
    matches!(spot, "HatAttachment" | "HairAttachment" | "FaceFrontAttachment" | "FaceCenterAttachment")
}

/// Roblox resizes what is worn along with the part of the body it is on.
fn scale_of(spot: &str, build: Build) -> Vec3 {
    if on_head(spot) {
        [build.head; 3]
    } else {
        [build.width, build.height, build.depth]
    }
}

/// Roblox draws most avatars standing at ease: the head turned to one side, one arm a little higher
/// than the other. An avatar that stands straight has both at the same height.
fn in_pose(limbs: &[(Vec3, Vec3)]) -> bool {
    let arm = |name| place_on(limbs, name).map(|(limb, _)| limbs[limb].1[1]);
    match (arm("LeftShoulderAttachment"), arm("RightShoulderAttachment")) {
        (Some(left), Some(right)) => (left - right).abs() > 0.01,
        _ => false,
    }
}

/// How the part of the body is turned then, measured on several avatars.
fn pose_of(spot: &str) -> Vec3 {
    if on_head(spot) { [2.12, 30.0, -0.855] } else { [-0.97, 2.64, -1.39] }
}

fn scale_at(kind: u64, build: Build) -> Vec3 {
    scale_of(if matches!(kind, 8 | 41 | 42) { "HatAttachment" } else { "" }, build)
}

/// The part of the body a spot is on, and where on it: from its middle, in parts of its size.
fn place_on(limbs: &[(Vec3, Vec3)], spot: &str) -> Option<(usize, Vec3)> {
    let highest = |keep: &dyn Fn(usize, &Vec3) -> bool| {
        let those = limbs.iter().enumerate().filter(|(i, (_, middle))| keep(*i, middle));
        those.max_by(|a, b| a.1.1[1].total_cmp(&b.1.1[1])).map(|(i, _)| i)
    };
    let head = highest(&|_, _| true)?;
    let center = limbs[head].1[0];
    let trunk = |i: usize| (limbs[i].1[0] - center).abs() < 0.25;
    // In the older kind of body the trunk is one piece.
    let chest = highest(&|i, _| i != head && trunk(i))?;
    let waist = highest(&|i, _| i != head && i != chest && trunk(i));
    let (low, whole) = (waist.unwrap_or(chest), waist.is_none());
    let chest_y = if whole { 0.0 } else { -0.125 };
    let arm = |side: f32| highest(&|i, middle| i != head && (middle[0] - center) * side > limbs[chest].0[0] * 0.4);
    Some(match spot {
        "HatAttachment" | "HairAttachment" => (head, [0.0, 0.5, 0.0]),
        "FaceFrontAttachment" => (head, [0.0, 0.0, -0.5]),
        "FaceCenterAttachment" => (head, [0.0, if whole { 0.0 } else { -0.078 }, 0.0]),
        "NeckAttachment" => (chest, [0.0, 0.5, 0.0]),
        "BodyFrontAttachment" => (chest, [0.0, chest_y, -0.5]),
        "BodyBackAttachment" => (chest, [0.0, chest_y, 0.5]),
        "LeftCollarAttachment" => (chest, [-0.5, 0.5, 0.0]),
        "RightCollarAttachment" => (chest, [0.5, 0.5, 0.0]),
        "WaistFrontAttachment" => (low, [0.0, -0.5, -0.5]),
        "WaistBackAttachment" => (low, [0.0, -0.5, 0.5]),
        "WaistCenterAttachment" => (low, [0.0, -0.5, 0.0]),
        "LeftShoulderAttachment" => (arm(-1.0)?, [0.0, 0.5, 0.0]),
        "RightShoulderAttachment" => (arm(1.0)?, [0.0, 0.5, 0.0]),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::place::tests::near;
    use super::*;
    use crate::types::ItemKind;

    /// Shaped so that no turn of it looks like another.
    fn gear(seed: usize, spot: &str) -> Gear {
        let point = |i: usize| [(i * seed % 7) as f32 * 0.1, (i * seed % 5) as f32 * 0.3 - 0.2, (i % 11) as f32 * -0.05];
        let corner = |i| Corner { pos: point(i), normal: [0.0, 1.0, 0.0], uv: [0.0; 2], paint: [255; 4] };
        let hold = Place { turn: by_degrees([0.0, 90.0, 0.0]), at: [0.1, -0.4, 0.2] };
        Gear { spot: spot.to_owned(), hold, size: None, corners: (0..36).map(corner).collect(), picture: None, bare: false }
    }

    fn worn(id: u64, kind: u64, fit: Fit) -> Wearable {
        let mut item = Wearable { id, kind: ItemKind { id: kind, ..ItemKind::default() }, ..Wearable::default() };
        fit.put_on(&mut item);
        item
    }

    /// Size and middle of each part, as in Roblox's drawings: two arms, a trunk in two, a head.
    fn body() -> Vec<(Vec3, Vec3)> {
        vec![
            ([1.9, 1.6, 1.0], [0.0, 102.8, 0.0]),
            ([1.9, 0.4, 1.0], [0.0, 101.8, 0.0]),
            ([1.0, 2.2, 1.0], [-1.45, 102.5, 0.0]),
            ([1.0, 2.2, 1.0], [1.45, 102.5, 0.0]),
            ([1.2, 1.2, 1.2], [0.0, 104.2, 0.0]),
        ]
    }

    const FIT: Fit = Fit { position: [0.1, 0.0, -0.2], rotation: [0.0, 20.0, 5.0], scale: [1.1, 1.0, 0.9] };

    /// A drawing with these on, each where its mount says.
    fn drawn(on: &[(&Gear, Mount, Wearable)]) -> (Rack, AvatarLook) {
        let corners: Vec<Vec<Corner>> = on
            .iter()
            .map(|(gear, mount, item)| {
                let way = mount.from_made(Fit::of(item));
                gear.corners.iter().map(|c| Corner { pos: way.point(c.pos), ..*c }).collect()
            })
            .collect();
        let handle = |(i, corners): (usize, &Vec<Corner>)| Handle { points: corners.iter().map(|c| c.pos).collect(), parts: vec![i] };
        let handles = corners.iter().enumerate().map(handle).collect();
        let look = AvatarLook::wearing(on.iter().map(|(.., item)| item.clone()).collect());
        (Rack::new(handles, body(), &corners.iter().map(Vec::as_slice).collect::<Vec<_>>(), Some(&look)), look)
    }

    fn kits(all: &[(u64, &Gear)]) -> Kits {
        let copy = |g: &Gear| Gear { spot: g.spot.clone(), corners: g.corners.clone(), picture: None, ..*g };
        all.iter().map(|(id, gear)| (*id, Arc::new(Kit::Gear(copy(gear))))).collect()
    }

    fn mount(gear: &Gear, at: Vec3) -> Mount {
        Mount { spot: Spot { place: Place { turn: by_degrees([2.0, 30.0, -1.0]), at }, grown: [1.05; 3] }, hold: gear.hold }
    }

    #[test]
    fn what_is_drawn_is_recognised_and_goes_where_it_is_told() {
        let (hat, sign) = (gear(3, "HatAttachment"), gear(4, "BodyFrontAttachment"));
        let (on_head, on_chest) = (mount(&hat, [0.0, 104.8, 0.0]), mount(&sign, [0.0, 102.7, -0.5]));
        // The drawing has them in another order than the avatar.
        let (mut rack, look) = drawn(&[(&sign, on_chest, worn(2, 45, Fit::default())), (&hat, on_head, worn(1, 8, FIT))]);
        rack.recognise(&kits(&[(1, &hat)]));
        assert!(rack.find(2).is_none() || rack.find(1).is_some());
        rack.recognise(&kits(&[(1, &hat), (2, &sign)]));
        for (id, mount, fit) in [(1, on_head, FIT), (2, on_chest, Fit::default())] {
            let found = rack.find(id).unwrap();
            assert_eq!((found.shown, found.sure, found.pieces.len()), (Some(fit), true, 1));
            assert!(near(found.mount.middle(fit), mount.middle(fit), 1e-3));
        }
        let other = Fit { position: [0.0, 0.25, 0.0], rotation: [10.0, -20.0, 0.0], scale: [0.8; 3] };
        let (found, way) = (rack.find(1).unwrap(), on_head.from_made(other));
        for (moved, made) in found.fitted(&found.pieces[0], other).iter().zip(&hat.corners) {
            assert!(near(moved.pos, way.point(made.pos), 2e-3), "{moved:?}");
        }
        assert!(!rack.lacks(&look), "it is what was drawn");
    }

    #[test]
    fn something_new_goes_where_its_neighbour_is_held() {
        let (hat, cap) = (gear(3, "HatAttachment"), gear(5, "HatAttachment"));
        let on_head = mount(&hat, [0.0, 104.8, 0.0]);
        let (mut rack, mut look) = drawn(&[(&hat, on_head, worn(1, 8, FIT))]);
        rack.recognise(&kits(&[(1, &hat)]));
        assert!(rack.put_on(1, &hat, 1).is_none(), "it is on already");
        rack.put_on(9, &cap, 1).unwrap();
        rack.worn[1].shown = Some(FIT);
        let (found, way) = (rack.find(9).unwrap(), Mount { spot: on_head.spot, hold: cap.hold }.from_made(FIT));
        assert!(found.sure && near(found.mount.middle(FIT), way.point([0.0; 3]), 2e-3));
        let (all, made) = (found.fitted(&found.pieces[0], FIT), way.point(cap.corners[0].pos));
        assert!(all.len() == 36 && all[..3].iter().any(|c| near(c.pos, made, 2e-3)));

        look.worn.push(worn(9, 8, FIT));
        assert!(!rack.lacks(&look), "both are exact");
        // A mask has nobody on its spot, so that is a good guess, but Roblox knows better.
        rack.put_on(7, &gear(2, "FaceFrontAttachment"), 2).unwrap();
        rack.worn[2].shown = Some(Fit::default());
        look.worn.push(worn(7, 42, Fit::default()));
        assert!(rack.lacks(&look));
        assert!(rack.put_on(8, &gear(2, "ElbowAttachment"), 3).is_none(), "nobody knows where that is");
    }

    #[test]
    fn only_roblox_can_change_the_body_and_cloth() {
        let hat = gear(3, "HatAttachment");
        let (mut rack, look) = drawn(&[(&hat, mount(&hat, [0.0, 104.8, 0.0]), worn(1, 8, FIT))]);
        rack.recognise(&kits(&[(1, &hat)]));
        let with = |change: &dyn Fn(&mut AvatarLook)| {
            let mut look = look.clone();
            change(&mut look);
            look
        };
        assert!(rack.lacks(&with(&|look| look.worn.push(worn(5, 11, Fit::default())))), "a shirt");
        assert!(rack.lacks(&with(&|look| look.colors.0[0] = [1, 2, 3])));
        assert!(rack.lacks(&with(&|look| look.build.height = 0.9)));
        assert!(rack.lacks(&with(&|look| look.worn.push(worn(6, 8, Fit::default())))), "a hat without a file");
        let other = with(&|look| look.worn = vec![worn(6, 8, Fit::default())]);
        assert!(rack.is_all_new(&other) && !rack.is_all_new(&look));
        rack.worn[0].shown = None;
        assert!(!rack.is_all_new(&other), "nothing is left to keep on for now");
        assert!(!rack.lacks(&with(&|look| look.worn.clear())), "a hat that was taken off");
    }

    #[test]
    fn what_has_no_file_is_known_by_being_the_only_one_left() {
        let (hat, sign) = (gear(3, "HatAttachment"), gear(4, "BodyFrontAttachment"));
        let all = [(&hat, mount(&hat, [0.0, 104.8, 0.0]), worn(1, 8, FIT)), (&sign, mount(&sign, [0.0, 102.7, -0.5]), worn(2, 45, Fit::default()))];
        let (mut rack, _) = drawn(&all);
        let mut known = kits(&[(1, &hat)]);
        rack.recognise(&known);
        assert!(rack.find(2).is_none(), "its file may still come");
        known.insert(2, Arc::new(Kit::Lost));
        rack.recognise(&known);
        let sign = rack.find(2).unwrap();
        let up = Fit { position: [0.0, 0.2, 0.0], ..Fit::default() };
        let (before, after) = (sign.pieces[0].corners[0].pos, sign.fitted(&sign.pieces[0], up)[0].pos);
        assert!(near(minus(after, before), [0.0, 0.2, 0.0], 1e-3), "{before:?} to {after:?}");
    }
}
