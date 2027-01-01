// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! A figure of boxes that stands in for the avatar when there is no account Roblox could draw.
//! It shows that body colours, layers and accessories react, and nothing finer than that.

use super::{triangle, Corner, Figure, Frame, Loaded, Part};
use crate::types::{AvatarLook, Rgb};
use crate::wardrobe::{is_accessory, layers, Fit};

/// Opposite corners of a box in studs: the lower one and the higher one. Feet at 0, face to -z.
type Corners = [[f32; 3]; 2];

/// In the order of `BodyColors`. Left and right are the figure's own.
const BODY: [Corners; 6] = [
    [[-0.6, 4.0, -0.6], [0.6, 5.2, 0.6]],
    [[-1.0, 2.0, -0.5], [1.0, 4.0, 0.5]],
    [[1.0, 2.0, -0.5], [2.0, 4.0, 0.5]],
    [[-2.0, 2.0, -0.5], [-1.0, 4.0, 0.5]],
    [[0.0, 0.0, -0.5], [1.0, 2.0, 0.5]],
    [[-1.0, 0.0, -0.5], [0.0, 2.0, 0.5]],
];

/// Two eyes and a mouth, or front and back would look the same.
const FACE: [Corners; 3] = [
    [[-0.30, 4.70, -0.62], [-0.18, 4.90, -0.60]],
    [[0.18, 4.70, -0.62], [0.30, 4.90, -0.60]],
    [[-0.25, 4.35, -0.62], [0.25, 4.42, -0.60]],
];
const INK: Rgb = [25, 25, 30];

const CLOTH: [Rgb; 5] = [[226, 92, 92], [92, 160, 226], [240, 196, 84], [110, 200, 130], [178, 120, 220]];

/// Not worked out from the boxes: this leaves room for hats.
const ROOM: Frame = Frame { center: [0.0, 2.8, 0.0], scale: 0.3 };

pub fn demo_figure(look: &AvatarLook) -> Loaded {
    let body = BODY.into_iter().zip(look.colors.0);
    let face = FACE.into_iter().map(|part| (part, INK));
    // Outer layers are thicker and start higher, so that the inner ones look out below them.
    let clothes = layers(look).into_iter().enumerate().map(|(i, id)| {
        let (n, color) = (i as f32, CLOTH[(id % CLOTH.len() as u64) as usize]);
        let out = 0.05 + 0.07 * n;
        ([[-1.0 - out, 2.2 + 0.25 * n - out, -0.5 - out], [1.0 + out, 3.9 + out, 0.5 + out]], color)
    });
    let plates = look.worn.iter().filter(|a| is_accessory(a.kind.id)).enumerate().flat_map(|(i, item)| {
        let (low, fit) = (5.2 + 0.24 * i as f32, Fit::of(item));
        let plate = sides([[-0.7, low, -0.7], [0.7, low + 0.2, 0.7]], CLOTH[i % CLOTH.len()]);
        plate.map(move |corner| fitted(corner, [0.0, low + 0.1, 0.0], fit))
    });
    let boxes = body.chain(face).chain(clothes);
    let mut corners: Vec<Corner> = boxes.flat_map(|(corners, color)| sides(corners, color)).chain(plates).collect();
    ROOM.place(&mut corners);
    let figure = Figure { parts: vec![Part::new(corners, None)], first_yaw: 0.35 };
    Loaded::New { user_id: None, figure, url: None }
}

/// Resizes and turns around `middle`, then moves, which is what Roblox does.
fn fitted(c: Corner, middle: [f32; 3], fit: Fit) -> Corner {
    let turned = |v: [f32; 3]| {
        let [x, y, z] = fit.rotation.map(|degrees| degrees.to_radians().sin_cos());
        let v = [v[0] * z.1 - v[1] * z.0, v[0] * z.0 + v[1] * z.1, v[2]];
        let v = [v[0] * y.1 + v[2] * y.0, v[1], v[2] * y.1 - v[0] * y.0];
        [v[0], v[1] * x.1 - v[2] * x.0, v[1] * x.0 + v[2] * x.1]
    };
    let arm = turned(std::array::from_fn(|k| (c.pos[k] - middle[k]) * fit.scale[k]));
    let pos = std::array::from_fn(|k| middle[k] + arm[k] + fit.position[k]);
    // The sides of a box keep their direction when it is resized.
    Corner { pos, normal: turned(c.normal), ..c }
}

/// The twelve triangles of a box.
fn sides(ends: Corners, [r, g, b]: Rgb) -> impl Iterator<Item = Corner> {
    (0..6).flat_map(move |side| {
        let (axis, end) = (side / 2, side % 2);
        let mut normal = [0.0; 3];
        normal[axis] = [-1.0, 1.0][end];
        let corner = |u: usize, v: usize| {
            let mut pos = ends[end];
            pos[(axis + 1) % 3] = ends[u][(axis + 1) % 3];
            pos[(axis + 2) % 3] = ends[v][(axis + 2) % 3];
            Corner { pos, normal, uv: [0.0; 2], paint: [r, g, b, 255] }
        };
        let (a, b, c, d) = (corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1));
        // `triangle` sees to it that they face outwards.
        [[a, b, c], [a, c, d]].into_iter().filter_map(triangle).flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::super::{cross, dot};
    use super::*;
    use crate::types::{BodyColors, ItemKind, Rig, Wearable};

    const COLORS: [Rgb; 6] = [[1, 0, 0], [2, 0, 0], [3, 0, 0], [4, 0, 0], [5, 0, 0], [6, 0, 0]];

    fn worn(id: u64, kind: u64) -> Wearable {
        Wearable { id, kind: ItemKind { id: kind, ..Default::default() }, ..Default::default() }
    }

    /// All triangles, back where the boxes were set up.
    fn figure(rig: Rig, worn: Vec<Wearable>) -> Vec<[Corner; 3]> {
        let look = AvatarLook { rig, colors: BodyColors(COLORS), ..AvatarLook::wearing(worn) };
        let Loaded::New { user_id: None, figure, url: None } = demo_figure(&look) else { panic!() };
        let [part] = &figure.parts[..] else { panic!() };
        assert!(part.picture.is_none() && figure.first_yaw == 0.35);
        let back = |c: Corner| Corner { pos: std::array::from_fn(|k| c.pos[k] / 0.3 + [0.0, 2.8, 0.0][k]), ..c };
        let (triangles, []) = part.corners.as_chunks::<3>() else { panic!() };
        triangles.iter().map(|t| t.map(back)).collect()
    }

    /// The boxes again: lower corner, higher corner, colour.
    fn boxes(triangles: &[[Corner; 3]]) -> Vec<([f32; 3], [f32; 3], Rgb)> {
        let read = |part: &[[Corner; 3]]| {
            let all = || part.iter().flatten().map(|c| c.pos);
            let low = std::array::from_fn(|k| all().map(|p| p[k]).fold(f32::INFINITY, f32::min));
            let high = std::array::from_fn(|k| all().map(|p| p[k]).fold(f32::NEG_INFINITY, f32::max));
            let [r, g, b, 255] = part[0][0].paint else { panic!() };
            assert!(part.iter().flatten().all(|c| c.paint == [r, g, b, 255]));
            (low, high, [r, g, b])
        };
        triangles.chunks(12).map(read).collect()
    }

    fn near(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4)
    }

    /// Two layers, listed from the outside in, and two accessories.
    fn dressed() -> Vec<[Corner; 3]> {
        figure(Rig::R15, vec![worn(11, 67), worn(12, 64), worn(1, 8), worn(2, 41)])
    }

    #[test]
    fn both_body_types_wear_their_colours() {
        for rig in [Rig::R6, Rig::R15] {
            let triangles = figure(rig, Vec::new());
            assert_eq!(triangles.len(), 108);
            let parts = boxes(&triangles);
            for (i, (low, high, color)) in parts.iter().take(6).enumerate() {
                assert!(*color == COLORS[i] && near(*low, BODY[i][0]) && near(*high, BODY[i][1]), "{rig:?} {i}");
            }
            assert!(parts[6..].iter().all(|p| p.2 == INK && p.0[2] < -0.6));
        }
    }

    #[test]
    fn accessories_move_the_way_roblox_moves_them() {
        let hat = |fit: Fit| {
            let mut hat = worn(1, 8);
            fit.put_on(&mut hat);
            let (low, high, _) = boxes(&figure(Rig::R15, vec![hat]))[9];
            (low, high)
        };
        let usual = Fit::default();
        assert!(near(hat(usual).0, [-0.7, 5.2, -0.7]) && near(hat(usual).1, [0.7, 5.4, 0.7]));
        let moved = hat(Fit { position: [0.25, -0.1, 0.2], ..usual });
        assert!(near(moved.0, [-0.45, 5.1, -0.5]) && near(moved.1, [0.95, 5.3, 0.9]), "{moved:?}");
        let large = hat(Fit { scale: [1.2, 1.0, 0.8], ..usual });
        assert!(near(large.0, [-0.84, 5.2, -0.56]) && near(large.1, [0.84, 5.4, 0.56]), "{large:?}");

        // Studio says: 15 around X tips the top backwards, and around Z to the left.
        let up = Corner { pos: [0.0, 1.0, 0.0], normal: [0.0, 1.0, 0.0], uv: [0.0; 2], paint: [0; 4] };
        let top = |rotation| fitted(up, [0.0; 3], Fit { rotation, ..usual }).pos;
        assert!(top([15.0, 0.0, 0.0])[2] > 0.2 && top([0.0, 0.0, 15.0])[0] < -0.2);
        let front = Corner { pos: [0.0, 0.0, -1.0], ..up };
        assert!(fitted(front, [0.0; 3], Fit { rotation: [0.0, 15.0, 0.0], ..usual }).pos[0] < -0.2);
    }

    #[test]
    fn every_side_faces_away_from_the_middle_of_its_part() {
        let triangles = dressed();
        for (part, (low, high, _)) in triangles.chunks(12).zip(boxes(&triangles)) {
            let mut ways = Vec::new();
            for t in part {
                let edge = |to: usize| std::array::from_fn(|k| t[to].pos[k] - t[0].pos[k]);
                let own_middle = |k: usize| t.iter().map(|c| c.pos[k]).sum::<f32>() / 3.0;
                let out = std::array::from_fn(|k| own_middle(k) - (low[k] + high[k]) / 2.0);
                let normal = t[0].normal;
                assert!(dot(cross(edge(1), edge(2)), normal) > 0.0, "{t:?}");
                assert!(dot(normal, out) > 0.0, "{t:?}");
                assert!(t.iter().all(|c| c.normal == normal));
                ways.push(normal.map(|n| n as i8));
            }
            ways.sort_unstable();
            ways.dedup();
            assert_eq!(ways.len(), 6);
        }
    }

    #[test]
    fn clothes_and_accessories() {
        let triangles = dressed();
        assert_eq!(triangles.len(), 108 + 4 * 12);
        let parts = boxes(&triangles);
        let [inner, outer, first, second] = parts[9..] else { panic!() };
        assert!(near(inner.0, [-1.05, 2.15, -0.55]) && near(inner.1, [1.05, 3.95, 0.55]), "{inner:?}");
        assert!(near(outer.0, [-1.12, 2.33, -0.62]) && near(outer.1, [1.12, 4.02, 0.62]), "{outer:?}");
        assert_eq!((inner.2, outer.2), ([240, 196, 84], [92, 160, 226]));
        assert!(near(first.0, [-0.7, 5.2, -0.7]) && near(first.1, [0.7, 5.4, 0.7]));
        assert!(near(second.0, [-0.7, 5.44, -0.7]) && near(second.1, [0.7, 5.64, 0.7]));
        assert_eq!((first.2, second.2), (CLOTH[0], CLOTH[1]));
    }
}
