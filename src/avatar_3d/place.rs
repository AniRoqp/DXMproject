// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Where things are in the room the avatar stands in, and how Roblox puts an accessory there.
//!
//! Distances are in studs. The avatar looks towards -z, its right is +x.

use crate::wardrobe::Fit;

pub type Vec3 = [f32; 3];
/// Row by row.
pub type Turn = [Vec3; 3];

pub const STRAIGHT: Turn = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

pub fn each(a: Vec3, b: Vec3, f: impl Fn(f32, f32) -> f32) -> Vec3 {
    std::array::from_fn(|k| f(a[k], b[k]))
}

pub fn plus(a: Vec3, b: Vec3) -> Vec3 {
    each(a, b, |a, b| a + b)
}

pub fn minus(a: Vec3, b: Vec3) -> Vec3 {
    each(a, b, |a, b| a - b)
}

pub fn times(a: Vec3, b: Vec3) -> Vec3 {
    each(a, b, |a, b| a * b)
}

pub fn turned(turn: &Turn, v: Vec3) -> Vec3 {
    turn.map(|row| super::dot(row, v))
}

/// First `b`, then `a`.
pub fn both(a: &Turn, b: &Turn) -> Turn {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

/// The way back of a turn.
pub fn back(turn: &Turn) -> Turn {
    std::array::from_fn(|i| std::array::from_fn(|j| turn[j][i]))
}

/// Degrees around the three axes, in the order Roblox goes by: around z, then x, then y.
pub fn by_degrees(degrees: Vec3) -> Turn {
    let [(sx, cx), (sy, cy), (sz, cz)] = degrees.map(|d| d.to_radians().sin_cos());
    let x = [[1.0, 0.0, 0.0], [0.0, cx, -sx], [0.0, sx, cx]];
    let y = [[cy, 0.0, sy], [0.0, 1.0, 0.0], [-sy, 0.0, cy]];
    let z = [[cz, -sz, 0.0], [sz, cz, 0.0], [0.0, 0.0, 1.0]];
    both(&y, &both(&x, &z))
}

/// Two directions at right angles to `way` and to each other. A turn around `way` goes from the
/// first to the second.
pub fn beside(way: Vec3) -> (Vec3, Vec3) {
    // Anything that doesn't point the same way will do to begin with.
    let other = if way[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    let u = super::unit(super::cross(other, way)).unwrap_or([1.0, 0.0, 0.0]);
    (u, super::cross(way, u))
}

/// How something stands: turned, and then moved.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place {
    pub turn: Turn,
    pub at: Vec3,
}

impl Default for Place {
    fn default() -> Self {
        Self { turn: STRAIGHT, at: [0.0; 3] }
    }
}

impl Place {
    pub fn at(at: Vec3) -> Self {
        Self { at, ..Self::default() }
    }

    pub fn of(&self, v: Vec3) -> Vec3 {
        plus(turned(&self.turn, v), self.at)
    }
}

/// Where a body has room for accessories of one kind, like the top of the head.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spot {
    pub place: Place,
    /// How much larger than usual the body is there. What is worn grows with it.
    pub grown: Vec3,
}

/// How an accessory is held: by which point of its own, and by which spot of the body.
///
/// Measured in Studio, with every kind of change at once and on bodies of several sizes: this puts
/// a handle where the engine puts it, to the fifth decimal.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Mount {
    pub spot: Spot,
    /// The point of the accessory that goes on the spot, seen from its middle.
    pub hold: Place,
}

impl Mount {
    /// Turns the accessory, as it was made, to how it stands in the room.
    fn turn(&self, fit: Fit) -> Turn {
        both(&self.spot.place.turn, &both(&by_degrees(fit.rotation), &back(&self.hold.turn)))
    }

    /// Where its middle is. Turning goes around this point, so it doesn't depend on the rotation.
    pub fn middle(&self, fit: Fit) -> Vec3 {
        let hold = times(times(self.hold.at, self.spot.grown), fit.scale);
        let from_spot = turned(&back(&self.hold.turn), hold);
        self.spot.place.of(minus(times(fit.position, self.spot.grown), from_spot))
    }

    /// The three ways it can be moved, each as long as one stud of its position.
    pub fn ways_to_move(&self) -> [Vec3; 3] {
        let ways = back(&self.spot.place.turn);
        std::array::from_fn(|k| ways[k].map(|n| n * self.spot.grown[k]))
    }

    /// What it turns around: first its own z, then x with the rest turned along, then y.
    pub fn ways_to_turn(&self, fit: Fit) -> [Vec3; 3] {
        let [x, y, _] = fit.rotation;
        let way = |before: Vec3, axis: usize| back(&both(&self.spot.place.turn, &by_degrees(before)))[axis];
        [way([0.0, y, 0.0], 0), way([0.0; 3], 1), way([x, y, 0.0], 2)]
    }

    /// Its own width, height and depth.
    pub fn ways_to_grow(&self, fit: Fit) -> [Vec3; 3] {
        back(&self.turn(fit))
    }

    /// From the accessory as it was made to the room.
    pub fn from_made(&self, fit: Fit) -> Shift {
        let grow = times(self.spot.grown, fit.scale);
        let turn = self.turn(fit);
        Shift { from: [0.0; 3], to: self.middle(fit), turn: turn.map(|row| times(row, grow)), normals: turn.map(|row| each(row, grow, |n, g| n / g)) }
    }

    /// From where it is with one fit to where it is with another.
    pub fn from_worn(&self, before: Fit, after: Fit) -> Shift {
        let (old, new) = (back(&self.turn(before)), self.turn(after));
        let grow = each(after.scale, before.scale, |a, b| a / b);
        Shift {
            from: self.middle(before),
            to: self.middle(after),
            turn: both(&new.map(|row| times(row, grow)), &old),
            normals: both(&new.map(|row| each(row, grow, |n, g| n / g)), &old),
        }
    }
}

/// Moves every point of a shape the same way.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shift {
    from: Vec3,
    to: Vec3,
    /// Also resizes.
    turn: Turn,
    /// For directions. Of a shape that is resized unevenly they turn differently.
    normals: Turn,
}

impl Shift {
    pub fn point(&self, v: Vec3) -> Vec3 {
        plus(self.to, turned(&self.turn, minus(v, self.from)))
    }

    pub fn direction(&self, v: Vec3) -> Vec3 {
        super::unit(turned(&self.normals, v)).unwrap_or(v)
    }
}

/// The straight way from one shape to another with the same points in the same order: a turn with a
/// resize, and a move. Nothing for a flat shape, or when they are not the same after all.
pub fn way_between(from: &[Vec3], to: &[Vec3]) -> Option<(Turn, Vec3)> {
    if from.len() != to.len() || from.len() < 4 {
        return None;
    }
    // Around the middle, as the avatar stands a hundred studs up and that would eat the precision.
    let middle = |points: &[Vec3]| -> [f64; 3] {
        let sum = points.iter().fold([0.0; 3], |sum: [f64; 3], p| std::array::from_fn(|k| sum[k] + f64::from(p[k])));
        sum.map(|n| n / points.len() as f64)
    };
    let (a, b) = (middle(from), middle(to));
    // Least squares: (to · fromᵀ) · (from · fromᵀ)⁻¹.
    let (mut own, mut mixed) = ([[0.0; 3]; 3], [[0.0; 3]; 3]);
    for (p, q) in from.iter().zip(to) {
        let p: [f64; 3] = std::array::from_fn(|k| f64::from(p[k]) - a[k]);
        let q: [f64; 3] = std::array::from_fn(|k| f64::from(q[k]) - b[k]);
        for i in 0..3 {
            for j in 0..3 {
                own[i][j] += p[i] * p[j];
                mixed[i][j] += q[i] * p[j];
            }
        }
    }
    let inverse = inverted(own)?;
    let turn: [[f64; 3]; 3] = std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| mixed[i][k] * inverse[k][j]).sum()));
    let at: [f64; 3] = std::array::from_fn(|i| b[i] - (0..3).map(|k| turn[i][k] * a[k]).sum::<f64>());
    let (turn, at) = (turn.map(|row| row.map(|n| n as f32)), at.map(|n| n as f32));
    let close = |(p, q): (&Vec3, &Vec3)| {
        let there = plus(turned(&turn, *p), at);
        there.iter().zip(q).all(|(a, b)| (a - b).abs() < 0.02)
    };
    from.iter().zip(to).all(close).then_some((turn, at))
}

fn inverted(m: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let minor = |i: usize, j: usize| {
        let ([a, b], [c, d]) = ([(i + 1) % 3, (i + 2) % 3], [(j + 1) % 3, (j + 2) % 3]);
        m[a][c] * m[b][d] - m[a][d] * m[b][c]
    };
    let size = (0..3).map(|j| m[0][j] * minor(0, j)).sum::<f64>();
    let usual = (m[0][0] + m[1][1] + m[2][2]) / 3.0;
    // Compared to a shape that is as long as it is wide and deep.
    (size > usual.powi(3) * 1e-7).then(|| std::array::from_fn(|i| std::array::from_fn(|j| minor(j, i) / size)))
}

/// Takes a turn that also resizes apart. Nothing when it mirrors or slants as well.
pub fn turn_and_size(both_in_one: &Turn) -> Option<(Turn, Vec3)> {
    let columns = back(both_in_one);
    let size = columns.map(|c| super::dot(c, c).sqrt());
    if size.iter().any(|s| *s < 1e-4) {
        return None;
    }
    let turn = both_in_one.map(|row| each(row, size, |n, s| n / s));
    let whole = both(&turn, &back(&turn));
    let square = whole.iter().flatten().zip(STRAIGHT.iter().flatten()).all(|(a, b)| (a - b).abs() < 0.03);
    let mirrored = super::dot(super::cross(turn[0], turn[1]), turn[2]) < 0.0;
    (square && !mirrored).then_some((turn, size))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn near(a: Vec3, b: Vec3, most: f32) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < most)
    }

    /// What Studio said about a handle: where it is, seen from its part of the body, and how turned.
    struct Measured {
        hold: Place,
        spot: Vec3,
        grown: Vec3,
        fit: Fit,
        at: Vec3,
        turn: Turn,
    }

    const ALL: Vec3 = [0.1, 0.2, -0.15];
    const SIZE: Vec3 = [1.2, 0.9, 1.1];

    /// The first is a hat, then the same on a large head, then a sign on the chest whose maker
    /// turned it around, then wings that hang on sideways.
    fn measured() -> [Measured; 4] {
        let hat = Place::at([0.0, -0.15, 0.149_728]);
        let hat_turn = [[0.95512, 0.00524, 0.29620], [0.15038, 0.85287, -0.5], [-0.25524, 0.52210, 0.81380]];
        let head = [1.15898 / 1.1962, 1.18201 / 1.20294, 1.16064 / 1.19791];
        let chest = [0.971_605, 1.061_269, 1.004];
        let thin = times(chest, [0.8, 1.05, 0.9]);
        [
            Measured {
                hold: hat,
                spot: [0.0, 0.58956, 0.0],
                grown: head,
                fit: Fit { position: ALL, rotation: [30.0, 20.0, 10.0], scale: SIZE },
                at: [0.09689, 0.91874, -0.30491],
                turn: hat_turn,
            },
            Measured {
                hold: hat,
                spot: [0.0, 0.76643, 0.0],
                grown: head.map(|n| n * 1.3),
                fit: Fit { position: ALL, rotation: [30.0, 20.0, 10.0], scale: SIZE },
                at: [0.12596, 1.19436, -0.39638],
                turn: hat_turn,
            },
            Measured {
                hold: Place { turn: [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]], at: [0.04, -0.27, 0.505_56] },
                spot: [0.0, -0.21224, -0.50200],
                grown: chest,
                fit: Fit { position: ALL, rotation: [15.0, 20.0, 10.0], scale: SIZE },
                at: [0.14380, 0.25791, -0.09426],
                turn: [[-0.94080, -0.07600, -0.33037], [-0.16773, 0.95126, 0.25882], [0.29459, 0.29891, -0.90767]],
            },
            Measured {
                // Here the numbers of the file are not known, only those of the body at its usual size.
                hold: Place { turn: [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]], at: [1.09997 / chest[0], -0.02235 / chest[1], 0.03479 / chest[2]] },
                spot: [0.0, -0.22285, 0.45180],
                grown: thin,
                fit: Fit { position: ALL, rotation: [15.0, 20.0, 10.0], scale: SIZE },
                at: [0.04329, 0.02113, 1.37223],
                turn: [[-0.33037, -0.07600, 0.94080], [0.25882, 0.95126, 0.16773], [-0.90767, 0.29891, -0.29459]],
            },
        ]
    }

    #[test]
    fn a_handle_is_where_studio_says() {
        for (i, m) in measured().into_iter().enumerate() {
            let mount = Mount { spot: Spot { place: Place::at(m.spot), grown: m.grown }, hold: m.hold };
            assert!(near(mount.middle(m.fit), m.at, 5e-5), "{i}: {:?}", mount.middle(m.fit));
            let turn = mount.turn(m.fit);
            assert!((0..3).all(|k| near(turn[k], m.turn[k], 5e-5)), "{i}: {turn:?}");
            // The corner of a box of one stud lies where turn and size put it.
            let corner = mount.from_made(m.fit).point([0.5; 3]);
            let grown = times(m.grown, m.fit.scale).map(|n| n * 0.5);
            assert!(near(corner, plus(m.at, turned(&m.turn, grown)), 1e-4), "{i}");
        }
    }

    #[test]
    fn going_from_fit_to_fit_ends_at_the_same_point() {
        for m in measured() {
            let spot = Spot { place: Place { turn: by_degrees([10.0, 40.0, -5.0]), at: [3.0, 104.0, -2.0] }, grown: m.grown };
            let mount = Mount { spot, hold: m.hold };
            let other = Fit { position: [-0.25, 0.0, 0.1], rotation: [-30.0, 5.0, 12.0], scale: [0.8, 1.2, 1.0] };
            for (v, n) in [([0.4, -0.2, 0.9], [0.0, 0.0, 1.0]), ([-1.0, 1.0, 0.3], [0.6, 0.0, -0.8])] {
                let (made_before, made_after) = (mount.from_made(m.fit), mount.from_made(other));
                let way = mount.from_worn(m.fit, other);
                assert!(near(way.point(made_before.point(v)), made_after.point(v), 1e-4));
                assert!(near(way.direction(made_before.direction(n)), made_after.direction(n), 1e-4));
            }
        }
    }

    #[test]
    fn the_way_between_two_shapes_is_found_again() {
        let shape: Vec<Vec3> = (0..40).map(|i| [(i % 7) as f32 * 0.1, (i % 5) as f32 * 0.3, (i % 11) as f32 * -0.05]).collect();
        let (turn, size) = (by_degrees([20.0, -35.0, 8.0]), [0.97, 1.02, 1.3]);
        let mixed = turn.map(|row| times(row, size));
        let there: Vec<Vec3> = shape.iter().map(|p| plus(turned(&mixed, *p), [0.5, 105.0, -2.0])).collect();
        let (found, at) = way_between(&shape, &there).unwrap();
        assert!(near(at, [0.5, 105.0, -2.0], 1e-3), "{at:?}");
        let (found_turn, found_size) = turn_and_size(&found).unwrap();
        assert!(near(found_size, size, 1e-3) && (0..3).all(|k| near(found_turn[k], turn[k], 1e-3)), "{found_size:?}");

        let mut other = there.clone();
        other[3][1] += 0.5;
        assert_eq!(way_between(&shape, &other), None, "one point is somewhere else");
        assert_eq!(way_between(&shape[1..], &there), None);
        let flat: Vec<Vec3> = shape.iter().map(|p| [p[0], p[1], 0.0]).collect();
        assert_eq!(way_between(&flat, &flat), None, "it could be turned around without anybody noticing");
        assert_eq!(turn_and_size(&[[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]), None, "a mirror");
    }
}
