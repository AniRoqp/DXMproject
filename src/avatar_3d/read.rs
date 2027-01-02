// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Reads the files of an avatar: Roblox's short description of it, the shape (OBJ) and the
//! materials (MTL).

use std::collections::{BTreeMap, HashMap};

use serde_json::Value;

use super::mesh::room;
use super::place::Vec3;
use super::{triangle, unit, Corner, Frame};
use crate::types::Rgb;

/// The grey of everything that has no colour of its own.
const PLAIN: Rgb = [220, 220, 225];

/// What the files say, still without the pictures themselves. Everything is in studs.
pub struct Sketch {
    /// Corners that go together, and the name of the picture on them.
    pub parts: Vec<(Option<String>, Vec<Corner>)>,
    pub handles: Vec<Handle>,
    /// How large each part of the body is, and where its middle is.
    pub limbs: Vec<(Vec3, Vec3)>,
    pub frame: Frame,
    pub first_yaw: f32,
}

/// An accessory in Roblox's drawing. The files don't say which one.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Handle {
    /// Every corner in the order of the accessory's own file, which is how it is recognised.
    pub points: Vec<Vec3>,
    /// Which of the sketch's parts it consists of.
    pub parts: Vec<usize>,
}

/// Nothing when there is no surface to show.
pub fn read_files(sheet: &Value, shape: &[u8], materials: &[u8]) -> Option<Sketch> {
    let named = sheet["textures"].as_array().into_iter().flatten();
    let mut pictures: Vec<String> = named.filter_map(|n| n.as_str().map(str::to_owned)).collect();
    let (shape, materials) = (String::from_utf8_lossy(shape), String::from_utf8_lossy(materials));
    let Shape { surfaces, mut handles, limbs, frame } = read_shape(&shape, &read_materials(&materials, &mut pictures))?;
    let mut parts = Vec::new();
    for ((handle, picture), corners) in surfaces {
        if let Some(handle) = handle {
            handles[handle].parts.push(parts.len());
        }
        parts.push((picture.map(|i| pictures[i].clone()), corners));
    }
    Some(Sketch { parts, handles, limbs, frame, first_yaw: first_yaw(sheet, frame.center) })
}

/// The lines that say something: their first word, and the rest.
fn lines(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines().filter_map(|l| l.trim().split_once(' ')).map(|(word, rest)| (word, rest.trim()))
}

/// The first `N` numbers of a line, if all of them really are numbers.
fn numbers<const N: usize>(rest: &str) -> Option<[f32; N]> {
    let mut words = rest.split_whitespace();
    let mut out = [0.0; N];
    for n in &mut out {
        *n = words.next()?.parse().ok().filter(|n: &f32| n.is_finite())?;
    }
    Some(out)
}

/// Colours are 0 to 1 in the files, and rounded down.
fn rgb(parts: &[f32]) -> Rgb {
    std::array::from_fn(|i| (parts[i].clamp(0.0, 1.0) * 255.0) as u8)
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Material {
    color: Rgb,
    /// 0 can't be seen, 255 can't be seen through.
    solid: u8,
    picture: Option<usize>,
}

impl Default for Material {
    fn default() -> Self {
        Self { color: PLAIN, solid: 255, picture: None }
    }
}

/// Pictures that `pictures` doesn't have yet are added to it.
fn read_materials<'a>(text: &'a str, pictures: &mut Vec<String>) -> HashMap<&'a str, Material> {
    // Later lines win, so a picture only gets its number when its material is complete.
    let mut all: Vec<(&str, Material, Option<&str>)> = Vec::new();
    for (word, rest) in lines(text) {
        if word == "newmtl" {
            all.push((rest, Material::default(), None));
            continue;
        }
        let Some((_, material, picture)) = all.last_mut() else { continue };
        // Options may stand in front of the name.
        let name = rest.split_whitespace().last().map(|n| n.trim_matches('"')).filter(|n| !n.is_empty());
        match word {
            "Kd" => {
                let parts: Vec<f32> = rest.split_whitespace().map(|n| n.parse().unwrap_or(0.8)).collect();
                if parts.len() >= 3 {
                    material.color = rgb(&parts);
                }
            }
            "d" | "Tr" => {
                if let Some([n]) = numbers(rest) {
                    let solid = if word == "d" { n } else { 1.0 - n };
                    material.solid = (solid.clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
            "map_Kd" => *picture = name.or(*picture),
            "map_Ka" => *picture = picture.or(name),
            _ => {}
        }
    }
    let mut out = HashMap::new();
    for (name, mut material, picture) in all {
        material.picture = picture.map(|p| {
            pictures.iter().position(|known| known == p).unwrap_or_else(|| {
                pictures.push(p.to_owned());
                pictures.len() - 1
            })
        });
        out.entry(name).or_insert(material);
    }
    out
}

/// What a line of its kind said, or nothing if it made no sense. It still counts as a line, or all
/// numbers after it would mean something else.
type List<T> = Vec<Option<T>>;

#[derive(Default)]
struct Points {
    /// With a colour of its own, if it has one.
    places: List<([f32; 3], Option<Rgb>)>,
    spots: List<[f32; 2]>,
    normals: List<[f32; 3]>,
}

/// Numbers count from 1, negative ones from the newest entry back.
fn entry<T: Copy>(list: &List<T>, number: Option<&str>) -> Option<T> {
    let n: i64 = number?.parse().ok()?;
    let i = if n < 0 { list.len() as i64 + n } else { n - 1 };
    *list.get(usize::try_from(i).ok()?)?
}

impl Points {
    /// One corner of a face: `point`, `point/spot`, `point//normal` or `point/spot/normal`.
    fn corner(&self, text: &str, material: Material) -> Option<Corner> {
        let mut parts = text.split('/');
        let (pos, own) = entry(&self.places, parts.next())?;
        let [right, up] = entry(&self.spots, parts.next()).unwrap_or_default();
        let normal = entry(&self.normals, parts.next()).unwrap_or_default();
        let [r, g, b] = own.unwrap_or(material.color);
        // The file counts from the bottom of the picture.
        Some(Corner { pos, normal, uv: [right, 1.0 - up], paint: [r, g, b, material.solid] })
    }
}

/// Three corners for every triangle, sorted by the accessory they belong to and the picture on
/// them. The body comes first, and of that what has no picture.
type Surfaces = BTreeMap<(Option<usize>, Option<usize>), Vec<Corner>>;

struct Shape {
    surfaces: Surfaces,
    handles: Vec<Handle>,
    limbs: Vec<(Vec3, Vec3)>,
    frame: Frame,
}

/// What the faces belong to that come next.
#[derive(Clone, Copy)]
enum Group {
    Handle(usize),
    Limb(usize),
    Other,
}

fn read_shape(text: &str, materials: &HashMap<&str, Material>) -> Option<Shape> {
    let mut points = Points::default();
    let mut material = Material::default();
    let mut surfaces = Surfaces::new();
    let (mut handles, mut limbs, mut group) = (Vec::<Handle>::new(), Vec::<Vec<Vec3>>::new(), Group::Other);
    for (word, rest) in lines(text) {
        match word {
            "v" => points.places.push(numbers(rest).map(|pos| {
                // White is what points get that have none.
                (pos, numbers::<6>(rest).map(|n| rgb(&n[3..])).filter(|own| *own != [255; 3]))
            })),
            "vt" => points.spots.push(numbers(rest)),
            "vn" => points.normals.push(numbers(rest).and_then(unit)),
            "usemtl" => material = materials.get(rest).copied().unwrap_or_default(),
            "g" => {
                group = if rest.starts_with("Handle") {
                    handles.push(Handle::default());
                    Group::Handle(handles.len() - 1)
                } else if rest.starts_with("Player") {
                    limbs.push(Vec::new());
                    Group::Limb(limbs.len() - 1)
                } else {
                    Group::Other
                };
            }
            "f" => {
                // One point that makes no sense, and the whole face is left out.
                let corners: Option<Vec<_>> = rest.split_whitespace().map(|c| points.corner(c, material)).collect();
                let Some(corners) = corners else { continue };
                match group {
                    Group::Handle(i) => handles[i].points.extend(corners.iter().map(|c| c.pos)),
                    Group::Limb(i) => limbs[i].extend(corners.iter().map(|c| c.pos)),
                    Group::Other => {}
                }
                // Roblox puts invisible shells around layered clothes. They would hide the body.
                let [first, others @ ..] = &corners[..] else { continue };
                if material.solid == 0 {
                    continue;
                }
                let triangles: Vec<_> = others.windows(2).filter_map(|pair| triangle([*first, pair[0], pair[1]])).collect();
                if !triangles.is_empty() {
                    let handle = if let Group::Handle(i) = group { Some(i) } else { None };
                    surfaces.entry((handle, material.picture)).or_default().extend(triangles.as_flattened());
                }
            }
            _ => {}
        }
    }
    if surfaces.is_empty() {
        return None;
    }
    // By the body alone, or the avatar would shrink and jump whenever it puts on something large.
    let frame = match room(limbs.iter().flatten().copied()) {
        Some((size, middle)) => Frame::of_body(size, middle),
        None => {
            let (size, center) = room(points.places.iter().flatten().map(|(pos, _)| *pos))?;
            Frame { center, scale: 2.0 / size[1].max(1.0) }
        }
    };
    let limbs = limbs.into_iter().filter_map(|limb| room(limb.into_iter())).collect();
    Some(Shape { surfaces, handles, limbs, frame })
}

/// The yaw that shows the avatar from where Roblox would photograph it. Seen from above, the avatar
/// looks towards -z and the camera stands there.
fn first_yaw(sheet: &Value, center: [f32; 3]) -> f32 {
    let flat = |v: &Value| Some([v["x"].as_f64()?, v["z"].as_f64()?]);
    let (camera, room) = (&sheet["camera"], &sheet["aabb"]);
    let middle = match (flat(&room["min"]), flat(&room["max"])) {
        (Some(a), Some(b)) => [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
        _ => [f64::from(center[0]), f64::from(center[2])],
    };
    let from_middle = flat(&camera["position"]).map(|p| [p[0] - middle[0], p[1] - middle[1]]);
    let ways = [from_middle, flat(&camera["direction"])];
    let far_enough = ways.into_iter().flatten().find(|[x, z]| x * x + z * z > 0.0001);
    far_enough.map_or(0.0, |[x, z]| x.atan2(-z) as f32)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::{cross, dot};
    use super::*;

    const TRIANGLE: &str = "v 10 100 0\nv 10 105 0\nv 12 100 0\nvn 0 0 -1\n";
    const CORNER: &str = "v 0 0 0\nv 1 0 0\nv 0 1 0\n";

    fn read(shape: &str, materials: &str, named: &[&str]) -> Option<Sketch> {
        read_files(&json!({ "textures": named }), shape.as_bytes(), materials.as_bytes())
    }

    /// A shape without any materials, before it is moved to where the camera looks.
    struct Plain {
        triangles: Vec<[Corner; 3]>,
        frame: Frame,
    }

    fn plain(shape: &str) -> Plain {
        let Shape { mut surfaces, frame, .. } = read_shape(shape, &HashMap::new()).unwrap();
        let corners = surfaces.remove(&(None, None)).unwrap();
        assert!(surfaces.is_empty());
        Plain { triangles: corners.as_chunks().0.to_vec(), frame }
    }

    fn places(t: &[Corner; 3]) -> [[f32; 3]; 3] {
        t.map(|c| c.pos)
    }

    #[test]
    fn one_triangle_whichever_way_it_was_written() {
        for face in ["f 1//1 2//1 3//1", "f 1//1 3//1 2//1", "f -3//1 -2//1 -1//1"] {
            let m = plain(&format!("{TRIANGLE}{face}"));
            let [t] = &m.triangles[..] else { panic!("{face}") };
            assert_eq!(places(t), [[10.0, 100.0, 0.0], [10.0, 105.0, 0.0], [12.0, 100.0, 0.0]]);
            assert!(t.iter().all(|c| c.normal == [0.0, 0.0, -1.0] && c.paint == [220, 220, 225, 255]));
            assert_eq!(m.frame, Frame { center: [11.0, 102.5, 0.0], scale: 0.4 });
        }
    }

    #[test]
    fn framing_puts_every_avatar_in_the_same_space() {
        let m = plain("v 0 0 0\nv 0.5 0 0\nv 0 0.5 0\nf 1 2 3");
        assert_eq!(m.frame, Frame { center: [0.25, 0.25, 0.0], scale: 2.0 });
        // All points count, also those of no face. Width plays no part in the size.
        let m = plain(&format!("{CORNER}v -30 -2 4\nv 10 8 -2\nf 1 2 3"));
        assert_eq!(m.frame, Frame { center: [-10.0, 3.0, 1.0], scale: 0.2 });
        // The highest point ends up at 1 and the lowest at -1.
        let mut sketch = read("v 0 -2 0\nv 1 8 0\nv 1 3 0\nf 1 2 3", "", &[]).unwrap();
        let [(None, corners)] = &mut sketch.parts[..] else { panic!() };
        sketch.frame.place(corners);
        assert_eq!(corners.iter().map(|c| c.pos[1]).collect::<Vec<_>>(), [-1.0, 1.0, 0.0]);
    }

    #[test]
    fn corners_and_directions_agree() {
        // A roof: the directions lean away from the face, but still say which side is out.
        let m = plain("v 0 0 0\nv 1 0 0\nv 1 0 1\nv 0 0 1\nvn 0.5 1 0\nvn -0.5 1 0\nf 1//1 2//2 3//2 4//1");
        assert_eq!(m.triangles.len(), 2);
        for t in &m.triangles {
            let edge = |to: usize| std::array::from_fn(|k| t[to].pos[k] - t[0].pos[k]);
            let out = cross(edge(1), edge(2));
            assert!(out[1] > 0.0 && t.iter().all(|c| dot(c.normal, out) > 0.0), "{t:?}");
        }
        // No directions: the order stays, and the face gives its own. One of zero length is none.
        for face in ["f 1 2 3", "f 1//1 2//1 3//1", "f 1//9 2//x 3//0"] {
            let m = plain(&format!("{CORNER}vn 0 0 0\n{face}"));
            assert_eq!(places(&m.triangles[0]), [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
            assert!(m.triangles[0].iter().all(|c| c.normal == [0.0, 0.0, 1.0]));
        }
    }

    #[test]
    fn large_faces_become_a_fan() {
        let m = plain("v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 3 4");
        let [a, b] = &m.triangles[..] else { panic!() };
        assert_eq!(places(a), [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]]);
        assert_eq!(places(b), [[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]]);
    }

    #[test]
    fn places_on_the_picture() {
        let m = plain(&format!("{CORNER}vt 0.25 1.5 0\nvt x 1\nf 1/1 2/2 3/7"));
        assert_eq!(m.triangles[0].map(|c| c.uv), [[0.25, -0.5], [0.0, 1.0], [0.0, 1.0]]);
    }

    #[test]
    fn points_may_have_a_colour() {
        let m = plain("v 0 0 0 1 0.5 0\nv 1 0 0 1\nv 0 1 0 1 x 0\nv 1 1 0 1 1 1\nf 1 2 3\nf 4 2 3");
        let grey = [220, 220, 225, 255];
        assert_eq!(m.triangles[0].map(|c| c.paint), [[255, 127, 0, 255], grey, grey]);
        assert_eq!(m.triangles[1].map(|c| c.paint), [grey; 3], "white is no colour");
    }

    #[test]
    fn faces_with_senseless_points_are_left_out() {
        for face in ["f 1 2 0", "f 1 2 4", "f 1 2 -4", "f 1 2 x", "f 1 2 3 9", "f 1 2", "f /1 2 3", "f 1 1 1"] {
            assert_eq!(plain(&format!("{CORNER}f 1 2 3\n{face}")).triangles.len(), 1, "{face}");
        }
        // A broken point keeps its number, and has no say in the size.
        for bad in ["v 5 x 5", "v nan 0 0", "v 0 inf 0", "v 0 1e99 0", "v 900 900"] {
            let m = plain(&format!("{bad}\n{CORNER}f 2 3 4\nf 1 2 3"));
            assert_eq!(m.triangles.len(), 1, "{bad}");
            assert_eq!(m.frame, Frame { center: [0.5, 0.5, 0.0], scale: 2.0 }, "{bad}");
        }
    }

    #[test]
    fn nothing_to_show_is_no_model() {
        assert!(read("", "", &[]).is_none());
        assert!(read(CORNER, "", &[]).is_none());
        assert!(read("f 1 2 3", "", &[]).is_none());
        assert!(read(&format!("{CORNER}usemtl Shell\nf 1 2 3"), "newmtl Shell\nd 0", &[]).is_none());
    }

    #[test]
    fn a_dressed_model() {
        let materials = r#"
            newmtl Skin
            Kd 0.5 0.25 1
            newmtl Shirt
            Kd 1 1 1
            map_Kd -s 1 1 1 "pic2"
            map_Ka pic9
            newmtl Visor
            map_Ka pic3
            Tr 0.25
            newmtl Shell
            d 0
        "#;
        let shape = ["Skin", "Shirt", "Shell", "Visor", "Unknown"].map(|m| format!("usemtl {m}\nf 1 2 3\n")).concat();
        let sketch = read(&format!("{CORNER}{shape}"), materials, &["pic1", "pic2"]).unwrap();
        // One corner of every triangle.
        let seen: Vec<(Option<&str>, Vec<[u8; 4]>)> = sketch
            .parts
            .iter()
            .map(|(name, corners)| (name.as_deref(), corners.iter().step_by(3).map(|c| c.paint).collect()))
            .collect();
        let expected = [
            (None, vec![[127, 63, 255, 255], [220, 220, 225, 255]]),
            (Some("pic2"), vec![[255; 4]]),
            (Some("pic3"), vec![[220, 220, 225, 191]]),
        ];
        assert_eq!(seen, expected);
    }

    #[test]
    fn material_values() {
        let one = |line: &str| read_materials(&format!("newmtl A\n{line}"), &mut Vec::new())["A"];
        let colors = [("0.2", 51), ("0.25", 63), ("0.4", 102), ("0.5", 127), ("0.8", 204), ("1.5", 255), ("-1", 0), ("x", 204)];
        for (given, byte) in colors {
            assert_eq!(one(&format!("Kd {given} 0 1")).color, [byte, 0, 255], "{given}");
        }
        let solid = [("d 0.5", 128), ("d 0.75", 191), ("d 0.002", 1), ("d 0.001", 0), ("d 7", 255), ("Tr 1", 0), ("d x", 255)];
        for (line, byte) in solid {
            assert_eq!(one(line).solid, byte, "{line}");
        }
        assert_eq!(one("Kd 0.5 0.5"), Material::default());
        assert_eq!(one("Ks 1 1 1\nillum 2\n# d 0\nKd0 0 0"), Material::default());
    }

    #[test]
    fn material_names_and_pictures() {
        let mut pictures = vec!["a".to_owned(), "a".to_owned()];
        let text = "Kd 0 0 0\nnewmtl Left Arm\r\nmap_Ka x\r\nmap_Kd b\nmap_Kd c\nnewmtl Two\nmap_Kd a\nnewmtl Two\nmap_Kd b";
        let read = read_materials(text, &mut pictures);
        assert_eq!(pictures, ["a", "a", "c", "b"]);
        assert_eq!((read["Left Arm"].picture, read["Two"].picture), (Some(2), Some(0)));
        assert_eq!(read["Left Arm"].color, PLAIN);
    }

    #[test]
    fn bytes_that_are_no_text_do_no_harm() {
        let shape = [b"# \xff\xfe\n".as_slice(), CORNER.as_bytes(), b"f 1 2 3"].concat();
        let sketch = read_files(&json!({ "textures": [1, "a", null] }), &shape, &[0xff, 0]).unwrap();
        assert!(matches!(&sketch.parts[..], [(None, corners)] if corners.len() == 3));
    }

    #[test]
    fn the_first_yaw_faces_roblox_own_camera() {
        use std::f32::consts::PI;
        let point = |x: f64, z: f64| json!({ "x": x, "y": 104.0, "z": z });
        let table = [
            ((0.0, -5.0), 0.0),
            ((0.0, 5.0), PI),
            ((5.0, 0.0), PI / 2.0),
            ((-5.0, 0.0), -PI / 2.0),
            ((-2.0, -4.0), -0.46365),
            ((3.0, -3.0), PI / 4.0),
            ((0.0, 0.0), 0.0),
        ];
        for ((x, z), yaw) in table {
            let found = first_yaw(&json!({ "camera": { "position": point(x + 7.0, z + 1.0) } }), [7.0, 9.0, 1.0]);
            // Half a turn to the left and one to the right are the same.
            assert!((found.cos() - yaw.cos()).abs() < 1e-4 && (found.sin() - yaw.sin()).abs() < 1e-4, "{x} {z}: {found}");
            // Turned the way the shader turns points, the camera ends up straight in front.
            let (x, z) = (x as f32, z as f32);
            if (x, z) != (0.0, 0.0) {
                assert!((x * found.cos() + z * found.sin()).abs() < 1e-4);
                assert!(z * found.cos() - x * found.sin() < 0.0);
            }
        }
        let room = json!({ "min": point(-1.0, -1.0), "max": point(1.0, 1.0) });
        let sheet = |camera: Value| json!({ "camera": camera, "aabb": room });
        let near = |camera: Value, yaw: f32| (first_yaw(&sheet(camera), [50.0; 3]) - yaw).abs() < 1e-4;
        assert!(near(json!({ "position": point(-2.0, -4.0), "direction": point(9.0, 0.0) }), -0.46365));
        assert!(near(json!({ "position": point(0.0, 0.0), "direction": point(3.0, -3.0) }), PI / 4.0));
        assert!(near(json!({ "direction": point(-5.0, 0.0) }), -PI / 2.0));
        assert!(near(json!({}), 0.0));
        assert_eq!(first_yaw(&Value::Null, [1.0; 3]), 0.0);
    }
}
