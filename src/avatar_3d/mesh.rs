// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Reads Roblox's mesh files, from the first version in plain text to the newest in chunks.
//! Meshes come in several degrees of detail. Only the finest one is taken, as Roblox does when it
//! draws an avatar, and its corners stay in the order of the file.

use super::place::Vec3;
use super::Corner;

/// More corners than any accessory may have. Broken files promise anything.
const MOST: usize = 3_000_000;
const WHITE: [u8; 4] = [255; 4];

/// Three corners for every triangle. Nothing for what can't be read: some of the newest files are
/// packed in a way of Google's.
pub fn read_mesh(file: &[u8]) -> Option<Vec<Corner>> {
    let end = file.iter().take(32).position(|b| *b == b'\n')?;
    let version = std::str::from_utf8(&file[..end]).ok()?.trim().strip_prefix("version ")?;
    let body = &file[end + 1..];
    match version.split('.').next()? {
        // The very first meshes were twice as large.
        "1" => read_text(std::str::from_utf8(body).ok()?, if version == "1.00" { 0.5 } else { 1.0 }),
        "2" => {
            let (head, point, points, faces) = (number(body, 0, 2)?, number(body, 2, 1)?, number(body, 4, 4)?, number(body, 8, 4)?);
            corners(body.get(head..)?, point, points, 0, faces, None)
        }
        "3" => {
            let (head, point) = (number(body, 0, 2)?, number(body, 2, 1)?);
            let (levels, points, faces) = (number(body, 6, 2)?, number(body, 8, 4)?, number(body, 12, 4)?);
            corners(body.get(head..)?, point, points, 0, faces, Some(levels))
        }
        "4" | "5" => {
            let (head, points, faces) = (number(body, 0, 2)?, number(body, 4, 4)?, number(body, 8, 4)?);
            let (levels, bones) = (number(body, 12, 2)?, number(body, 14, 2)?);
            let skin = if bones > 0 { points.checked_mul(8)? } else { 0 };
            corners(body.get(head..)?, 40, points, skin, faces, Some(levels))
        }
        "6" | "7" => read_chunks(body),
        _ => None,
    }
}

/// A whole number of `size` bytes.
fn number(bytes: &[u8], at: usize, size: usize) -> Option<usize> {
    let bytes = bytes.get(at..at.checked_add(size)?)?;
    Some(bytes.iter().rev().fold(0, |n, b| n << 8 | usize::from(*b)))
}

fn float(bytes: &[u8]) -> f32 {
    f32::from_le_bytes(std::array::from_fn(|i| bytes[i]))
}

/// The points, then what the bones do to them, then the triangles, then where each degree of detail
/// begins among those.
fn corners(body: &[u8], point: usize, points: usize, skin: usize, faces: usize, levels: Option<usize>) -> Option<Vec<Corner>> {
    let faces_at = points.checked_mul(point)?.checked_add(skin)?;
    let levels_at = faces_at.checked_add(faces.checked_mul(12)?)?;
    if point < 32 || faces > MOST / 3 {
        return None;
    }
    let (spots, triangles) = (body.get(..points * point)?, body.get(faces_at..levels_at)?);
    let finest = levels.filter(|n| *n >= 2).and_then(|_| {
        let (from, to) = (number(body, levels_at, 4)?, number(body, levels_at + 4, 4)?);
        (from < to && to <= faces).then_some(from * 12..to * 12)
    });
    let triangles = &triangles[finest.unwrap_or(0..faces * 12)];
    let corner = |index: &[u8]| {
        let at = number(index, 0, 4)?;
        let p = spots.get(at.checked_mul(point)?..)?.get(..point)?;
        let n = |i: usize| float(&p[i * 4..]);
        // Older ones have no colour, and a black without any is none either.
        let paint = p.get(36..40).filter(|c| c[3] > 0).map_or(WHITE, |c| [c[0], c[1], c[2], 255]);
        Some(Corner { pos: [n(0), n(1), n(2)], normal: [n(3), n(4), n(5)], uv: [n(6), n(7)], paint })
    };
    triangles.chunks_exact(4).map(corner).collect::<Option<Vec<_>>>().filter(|c| !c.is_empty() && sound(c))
}

fn sound(corners: &[Corner]) -> bool {
    corners.iter().all(|c| c.pos.iter().chain(&c.uv).all(|n| n.is_finite()))
}

/// Nine numbers for every corner, in brackets of three.
fn read_text(text: &str, size: f32) -> Option<Vec<Corner>> {
    let (_, numbers) = text.split_once(['\n', '['])?;
    let mut numbers = numbers.split(|c: char| matches!(c, '[' | ']' | ',') || c.is_whitespace()).filter(|n| !n.is_empty());
    let mut out = Vec::new();
    while let Some(first) = numbers.next() {
        let mut all = [0.0_f32; 9];
        all[0] = first.parse().ok()?;
        for n in &mut all[1..] {
            *n = numbers.next()?.parse().ok()?;
        }
        let [x, y, z, a, b, c, u, v, _] = all;
        // These count from the bottom of the picture.
        out.push(Corner { pos: [x * size, y * size, z * size], normal: [a, b, c], uv: [u, 1.0 - v], paint: WHITE });
        if out.len() > MOST {
            return None;
        }
    }
    (!out.is_empty() && out.len() % 3 == 0 && sound(&out)).then_some(out)
}

fn read_chunks(mut body: &[u8]) -> Option<Vec<Corner>> {
    let (mut core, mut finest) = (None, None);
    while let (Some(name), Some(version), Some(size)) = (body.get(..8), number(body, 8, 4), number(body, 12, 4)) {
        let content = body.get(16..size.checked_add(16)?)?;
        match (name, version) {
            (b"COREMESH", 1) => core = Some(content),
            (b"LODS\0\0\0\0", _) => finest = Some((number(content, 7, 4)?, number(content, 11, 4)?)),
            _ => {}
        }
        body = &body[size + 16..];
    }
    let core = core?;
    let points = number(core, 0, 4)?;
    let faces_at = points.checked_mul(40)?.checked_add(4)?;
    let faces = number(core, faces_at, 4)?;
    // As in the older files: the points, and the triangles right behind them.
    let whole = [core.get(4..faces_at)?, core.get(faces_at + 4..)?].concat();
    let mut all = corners(&whole, 40, points, 0, faces, None)?;
    if let Some((from, to)) = finest.filter(|(from, to)| from < to && to * 3 <= all.len()) {
        all = all[from * 3..to * 3].to_vec();
    }
    Some(all)
}

/// How long, high and deep a shape is, and where its middle is.
pub fn room(points: impl Iterator<Item = Vec3>) -> Option<(Vec3, Vec3)> {
    let (mut low, mut high) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for p in points {
        for k in 0..3 {
            (low[k], high[k]) = (low[k].min(p[k]), high[k].max(p[k]));
        }
    }
    (low[0] <= high[0]).then(|| (std::array::from_fn(|k| high[k] - low[k]), std::array::from_fn(|k| (low[k] + high[k]) / 2.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const POINTS: [[f32; 8]; 4] = [
        [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.25],
        [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.25],
        [0.0, 2.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0],
        [0.0, 0.0, 3.0, 0.0, 1.0, 0.0, 0.5, 0.5],
    ];
    const FACES: [[u32; 3]; 2] = [[0, 1, 2], [0, 3, 1]];

    fn points(size: usize) -> Vec<u8> {
        let one = |p: &[f32; 8]| {
            let mut bytes: Vec<u8> = p.iter().flat_map(|n| n.to_le_bytes()).collect();
            bytes.extend([0, 0, 0, 0, 9, 8, 7, 255]);
            bytes.truncate(size);
            bytes
        };
        POINTS.iter().flat_map(one).collect()
    }

    fn faces(list: &[[u32; 3]]) -> Vec<u8> {
        list.iter().flatten().flat_map(|n| n.to_le_bytes()).collect()
    }

    fn places(corners: &[Corner]) -> Vec<Vec3> {
        corners.iter().map(|c| c.pos).collect()
    }

    fn of(list: &[[u32; 3]]) -> Vec<Vec3> {
        list.iter().flatten().map(|i| { let [x, y, z, ..] = POINTS[*i as usize]; [x, y, z] }).collect()
    }

    #[test]
    fn every_version_is_read() {
        let small = |n: u16| n.to_le_bytes();
        let large = |n: u32| n.to_le_bytes();
        let two = [&b"version 2.00\n"[..], &small(12), &[36, 12], &large(4), &large(2), &points(36), &faces(&FACES)].concat();
        // The second triangle belongs to a coarser degree.
        let levels = [large(0), large(1), large(2)].concat();
        let three = [&b"version 3.00\n"[..], &small(16), &[40, 12], &small(4), &small(3), &large(4), &large(2), &points(40), &faces(&FACES), &levels].concat();
        let four = [&b"version 4.01\n"[..], &small(24), &small(0), &large(4), &large(2), &small(3), &small(1), &large(0), &small(0), &small(0), &points(40), &[0; 32], &faces(&FACES), &levels].concat();
        let core = [&large(4)[..], &points(40), &large(2), &faces(&FACES)].concat();
        let chunk = |name: &[u8; 8], content: &[u8]| [&name[..], &large(1), &large(content.len() as u32), content].concat();
        let degrees = [&small(0)[..], &[0], &large(3), &levels].concat();
        let seven = [&b"version 7.00\n"[..], &chunk(b"COREMESH", &core), &chunk(b"LODS\0\0\0\0", &degrees)].concat();

        let old = read_mesh(&two).unwrap();
        assert_eq!(places(&old), of(&FACES));
        assert_eq!((old[1].uv, old[3].normal, old[0].paint), ([1.0, 0.25], [0.0, 0.0, 1.0], WHITE));
        for (name, file) in [("3", &three), ("4", &four), ("7", &seven)] {
            let read = read_mesh(file).unwrap_or_else(|| panic!("version {name}"));
            assert_eq!((places(&read), read[0].paint), (of(&FACES[..1]), [9, 8, 7, 255]), "version {name}");
        }
        for file in [&two, &three, &four, &seven] {
            for end in [5, 13, 20, 40, file.len() - 13] {
                let _ = read_mesh(&file[..end]);
            }
            assert!(read_mesh(&file[..40]).is_none());
        }
    }

    #[test]
    fn the_oldest_ones_are_text() {
        let corner = |x: f32, v: f32| format!("[{x},2,-4][0,0,1][0.5,{v},0]");
        let body = format!("1\r\n{}{}{}", corner(0.0, 0.0), corner(2.0, 0.25), corner(4e0, 1.0));
        let old = read_mesh(format!("version 1.00\r\n{body}").as_bytes()).unwrap();
        assert_eq!((old[1].pos, old[1].uv, old[2].uv), ([1.0, 1.0, -2.0], [0.5, 0.75], [0.5, 0.0]));
        assert_eq!(read_mesh(format!("version 1.01\r\n{body}").as_bytes()).unwrap()[1].pos, [2.0, 2.0, -4.0]);
        assert!(read_mesh(b"version 1.00\n1\n[0,0,0][0,0,1][0,0]").is_none());
        assert!(read_mesh(b"<html>\n").is_none() && read_mesh(b"version 9.00\nabc").is_none() && read_mesh(b"").is_none());
    }

    #[test]
    fn a_shape_has_a_size_and_a_middle() {
        assert_eq!(room(of(&FACES).into_iter()), Some(([1.0, 2.0, 3.0], [0.5, 1.0, 1.5])));
        assert_eq!(room(std::iter::empty()), None);
    }
}
