// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Reads the files in which Roblox keeps its models: the older ones are XML, the others are packed
//! column by column. Only what is asked about accessories and bodies is taken out of them.

use std::collections::HashMap;

use super::place::{Place, Turn, Vec3};

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(String),
    Number(f32),
    Vec3(Vec3),
    Place(Place),
}

/// One thing in a model, with the one it is in.
#[derive(Debug, Default)]
pub struct Node {
    pub class: String,
    pub parent: Option<usize>,
    pub values: HashMap<String, Value>,
}

impl Node {
    pub fn text(&self, name: &str) -> Option<&str> {
        match self.values.get(name)? {
            Value::Text(text) if !text.is_empty() => Some(text),
            _ => None,
        }
    }

    pub fn number(&self, name: &str) -> Option<f32> {
        match self.values.get(name)? {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }

    pub fn vec3(&self, name: &str) -> Option<Vec3> {
        match self.values.get(name)? {
            Value::Vec3(v) => Some(*v),
            _ => None,
        }
    }

    pub fn place(&self, name: &str) -> Option<Place> {
        match self.values.get(name)? {
            Value::Place(place) => Some(*place),
            _ => None,
        }
    }
}

/// Nothing when it is no model, or a broken one.
pub fn read_model(file: &[u8]) -> Option<Vec<Node>> {
    if file.starts_with(b"<roblox!") { read_packed(file) } else { read_xml(std::str::from_utf8(file).ok()?) }
}

/// The number of a file in Roblox's store, from any of the ways it is written in a model.
pub fn file_number(address: &str) -> Option<u64> {
    let after = ["rbxassetid://", "id="].into_iter().find_map(|mark| address.split_once(mark))?.1;
    let end = after.find(|c: char| !c.is_ascii_digit()).unwrap_or(after.len());
    after[..end].parse().ok().filter(|n| *n > 0)
}

// XML

fn read_xml(text: &str) -> Option<Vec<Node>> {
    if !text.trim_start().starts_with("<roblox") {
        return None;
    }
    let mut nodes: Vec<Node> = Vec::new();
    let mut inside: Vec<usize> = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        rest = &rest[start + 1..];
        let Some(end) = rest.find('>') else { break };
        let (tag, after) = (&rest[..end], &rest[end + 1..]);
        rest = after;
        if tag == "/Item" {
            inside.pop();
        } else if tag.starts_with("Item ") {
            nodes.push(Node { class: attribute(tag, "class")?.to_owned(), parent: inside.last().copied(), ..Node::default() });
            inside.push(nodes.len() - 1);
        } else if let (Some(name), Some(node)) = (attribute(tag, "name"), inside.last().map(|i| &mut nodes[*i]))
            && !tag.ends_with('/')
        {
            let kind = tag.split_whitespace().next().unwrap_or_default();
            let Some(end) = after.find(&format!("</{kind}>")) else { continue };
            if let Some(value) = xml_value(kind, &after[..end]) {
                node.values.insert(name.to_owned(), value);
            }
            rest = &after[end..];
        }
    }
    (!nodes.is_empty()).then_some(nodes)
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let after = tag.split_once(&format!("{name}=\""))?.1;
    after.split_once('"').map(|(value, _)| value)
}

fn xml_value(kind: &str, inner: &str) -> Option<Value> {
    let part = |name: &str| -> Option<f32> {
        let after = inner.split_once(&format!("<{name}>"))?.1;
        after.split('<').next()?.trim().parse().ok()
    };
    let three = |names: [&str; 3]| -> Option<Vec3> { Some([part(names[0])?, part(names[1])?, part(names[2])?]) };
    Some(match kind {
        "Vector3" => Value::Vec3(three(["X", "Y", "Z"])?),
        "CoordinateFrame" => {
            let turn = [three(["R00", "R01", "R02"])?, three(["R10", "R11", "R12"])?, three(["R20", "R21", "R22"])?];
            Value::Place(Place { turn, at: three(["X", "Y", "Z"])? })
        }
        "Content" | "ContentId" | "string" | "ProtectedString" => {
            let text = match inner.split_once("<url>") {
                Some((_, address)) => address.split("</url>").next()?,
                None if inner.contains('<') && !inner.contains("<![CDATA[") => "",
                None => inner,
            };
            Value::Text(text.trim().replace("&amp;", "&"))
        }
        "float" | "double" | "int" | "token" | "Color3uint8" => Value::Number(inner.trim().parse().ok()?),
        _ => return None,
    })
}

// Packed

/// Reads from the front, and nothing once there is too little left.
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }

    fn count(&mut self) -> Option<usize> {
        self.u32().map(|n| n as usize)
    }

    fn text(&mut self) -> Option<String> {
        let count = self.count()?;
        Some(String::from_utf8_lossy(self.take(count)?).into_owned())
    }

    /// Numbers of four bytes: first the highest byte of every number, then the next one of each.
    fn woven(&mut self, count: usize) -> Option<Vec<u32>> {
        let bytes = self.take(count.checked_mul(4)?)?;
        Some((0..count).map(|i| u32::from_be_bytes(std::array::from_fn(|k| bytes[k * count + i]))).collect())
    }

    /// The sign is at the other end than usual.
    fn floats(&mut self, count: usize) -> Option<Vec<f32>> {
        Some(self.woven(count)?.into_iter().map(|n| f32::from_bits(n.rotate_right(1))).collect())
    }

    fn whole(&mut self, count: usize) -> Option<Vec<i32>> {
        Some(self.woven(count)?.into_iter().map(|n| (n >> 1) as i32 ^ -((n & 1) as i32)).collect())
    }

    /// Each one only says how much it differs from the one before.
    fn names(&mut self, count: usize) -> Option<Vec<i32>> {
        let steps = self.whole(count)?;
        Some(steps.into_iter().scan(0_i32, |at, step| { *at = at.wrapping_add(step); Some(*at) }).collect())
    }

    fn vec3s(&mut self, count: usize) -> Option<Vec<Vec3>> {
        let (x, y, z) = (self.floats(count)?, self.floats(count)?, self.floats(count)?);
        Some((0..count).map(|i| [x[i], y[i], z[i]]).collect())
    }
}

/// More than any avatar item has. Broken files promise anything.
const MOST: usize = 200_000;
const LARGEST: usize = 64 << 20;

fn read_packed(file: &[u8]) -> Option<Vec<Node>> {
    let mut bytes = Bytes(file);
    bytes.take(32)?;
    let mut nodes: Vec<Node> = Vec::new();
    // Which of the nodes belong to a class, and the node of a name.
    let mut classes: HashMap<u32, Vec<usize>> = HashMap::new();
    let mut named: HashMap<i32, usize> = HashMap::new();
    while let Some(kind) = bytes.array::<4>() {
        let (packed, full) = (bytes.count()?, bytes.count()?);
        bytes.take(4)?;
        let unpacked;
        let chunk = if packed == 0 {
            bytes.take(full)?
        } else {
            unpacked = unpack(bytes.take(packed)?, full)?;
            &unpacked
        };
        let mut chunk = Bytes(chunk);
        match &kind {
            b"INST" => {
                let (class, name) = (chunk.u32()?, chunk.text()?);
                chunk.take(1)?;
                let count = chunk.count().filter(|n| nodes.len() + n < MOST)?;
                let members = chunk.names(count)?.into_iter().map(|own| {
                    nodes.push(Node { class: name.clone(), ..Node::default() });
                    named.insert(own, nodes.len() - 1);
                    nodes.len() - 1
                });
                classes.insert(class, members.collect());
            }
            b"PROP" => {
                let (class, name) = (chunk.u32()?, chunk.text()?);
                let Some(members) = classes.get(&class) else { continue };
                // One that can't be read is left out. Nobody may have asked for it.
                let values = packed_values(&mut chunk, members.len()).unwrap_or_default();
                for (node, value) in members.iter().zip(values) {
                    nodes[*node].values.insert(name.clone(), value);
                }
            }
            b"PRNT" => {
                chunk.take(1)?;
                let count = chunk.count()?;
                let (own, parents) = (chunk.names(count)?, chunk.names(count)?);
                for (own, parent) in own.iter().zip(&parents) {
                    if let Some(node) = named.get(own) {
                        nodes[*node].parent = named.get(parent).copied();
                    }
                }
            }
            b"END\0" => break,
            _ => {}
        }
    }
    (!nodes.is_empty()).then_some(nodes)
}

fn packed_values(chunk: &mut Bytes, count: usize) -> Option<Vec<Value>> {
    Some(match chunk.array::<1>()?[0] {
        0x01 => (0..count).map(|_| chunk.text().map(Value::Text)).collect::<Option<_>>()?,
        0x03 => chunk.whole(count)?.into_iter().map(|n| Value::Number(n as f32)).collect(),
        0x04 => chunk.floats(count)?.into_iter().map(Value::Number).collect(),
        0x0e => chunk.vec3s(count)?.into_iter().map(Value::Vec3).collect(),
        0x10 => {
            let turns = (0..count).map(|_| packed_turn(chunk)).collect::<Option<Vec<_>>>()?;
            let places = turns.into_iter().zip(chunk.vec3s(count)?);
            places.map(|(turn, at)| Value::Place(Place { turn, at })).collect()
        }
        0x12 => chunk.woven(count)?.into_iter().map(|n| Value::Number(n as f32)).collect(),
        0x1a => {
            let (r, g, b) = (chunk.take(count)?, chunk.take(count)?, chunk.take(count)?);
            (0..count).map(|i| Value::Number(u32::from_be_bytes([255, r[i], g[i], b[i]]) as f32)).collect()
        }
        // An address, or something in the same file, or nothing. Only the addresses are listed.
        0x22 => {
            let sources = chunk.whole(count)?;
            let addresses = chunk.count().filter(|n| *n <= count)?;
            let mut addresses = (0..addresses).map(|_| chunk.text()).collect::<Option<Vec<_>>>()?.into_iter();
            let text = |source| if source == 1 { addresses.next() } else { None };
            sources.into_iter().map(text).map(|text| Value::Text(text.unwrap_or_default())).collect()
        }
        _ => return None,
    })
}

/// Most turns are one of the 24 in which everything stays square, and those have a number.
fn packed_turn(chunk: &mut Bytes) -> Option<Turn> {
    let side = |n: u8| -> Option<Vec3> {
        let mut way = [0.0; 3];
        *way.get_mut(usize::from(n % 3))? = if n < 3 { 1.0 } else { -1.0 };
        (n < 6).then_some(way)
    };
    match chunk.array::<1>()?[0] {
        0 => {
            let numbers: Vec<f32> = (0..9).map(|_| chunk.array().map(f32::from_le_bytes)).collect::<Option<_>>()?;
            Some(std::array::from_fn(|i| std::array::from_fn(|j| numbers[i * 3 + j])))
        }
        n => {
            let (x, y) = (side((n - 1) / 6)?, side((n - 1) % 6)?);
            Some(super::place::back(&[x, y, super::cross(x, y)]))
        }
    }
}

/// LZ4, without any frame around it.
fn unpack(packed: &[u8], full: usize) -> Option<Vec<u8>> {
    if full > LARGEST {
        return None;
    }
    let mut out = Vec::with_capacity(full);
    let mut bytes = Bytes(packed);
    fn length(bytes: &mut Bytes, mut count: usize) -> Option<usize> {
        if count == 15 {
            loop {
                let [more] = bytes.array()?;
                count += usize::from(more);
                if more != 255 {
                    break;
                }
            }
        }
        Some(count)
    }
    while let Some([token]) = bytes.array() {
        let plain = length(&mut bytes, usize::from(token >> 4))?;
        out.extend_from_slice(bytes.take(plain)?);
        let Some(back) = bytes.array().map(|b| usize::from(u16::from_le_bytes(b))) else { break };
        let again = length(&mut bytes, usize::from(token & 15))? + 4;
        let from = out.len().checked_sub(back).filter(|_| back > 0 && out.len() + again <= full)?;
        // What is repeated may reach into itself.
        (from..from + again).for_each(|i| out.push(out[i]));
    }
    (out.len() == full).then_some(out)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    const XML: &str = r#"<roblox version="4"><External>null</External>
        <Item class="Accessory" referent="A"><Properties><string name="Name">Cap</string></Properties>
          <Item class="Part" referent="B">
            <Properties><Vector3 name="size"><X>1</X><Y>0.8</Y><Z>1</Z></Vector3><float name="Transparency">0.5</float></Properties>
            <Item class="SpecialMesh" referent="C"><Properties>
              <Content name="MeshId"><url>http://www.roblox.com/asset/?id=1073659&amp;v=2</url></Content>
              <Content name="TextureId"><null></null></Content></Properties></Item>
            <Item class="Attachment" referent="D"><Properties>
              <CoordinateFrame name="CFrame"><X>8.6e-009</X><Y>-0.15</Y><Z>0.5</Z>
                <R00>-1</R00><R01>0</R01><R02>0</R02><R10>0</R10><R11>1</R11><R12>0</R12><R20>0</R20><R21>0</R21><R22>-1</R22>
              </CoordinateFrame><string name="Name">HatAttachment</string></Properties></Item>
          </Item>
        </Item></roblox>"#;

    /// Packs numbers the way `woven` unpacks them.
    fn woven(numbers: &[u32]) -> Vec<u8> {
        (0..4).flat_map(|k| numbers.iter().map(move |n| n.to_be_bytes()[k])).collect()
    }

    fn floats(numbers: &[f32]) -> Vec<u8> {
        woven(&numbers.iter().map(|n| n.to_bits().rotate_left(1)).collect::<Vec<_>>())
    }

    fn whole(numbers: &[i32]) -> Vec<u8> {
        woven(&numbers.iter().map(|n| ((n << 1) ^ (n >> 31)) as u32).collect::<Vec<_>>())
    }

    fn text(text: &str) -> Vec<u8> {
        [&(text.len() as u32).to_le_bytes(), text.as_bytes()].concat()
    }

    fn chunk(kind: &[u8; 4], content: &[u8]) -> Vec<u8> {
        [&kind[..], &[0; 4], &(content.len() as u32).to_le_bytes(), &[0; 4], content].concat()
    }

    /// A model of two parts with a handle each, the second one turned by a quarter.
    pub fn packed() -> Vec<u8> {
        let class = |n: u32, name: &str, own: &[i32]| {
            chunk(b"INST", &[&n.to_le_bytes()[..], &text(name), &[0], &(own.len() as u32).to_le_bytes(), &whole(own)].concat())
        };
        let value = |n: u32, name: &str, kind: u8, content: &[u8]| {
            chunk(b"PROP", &[&n.to_le_bytes()[..], &text(name), &[kind], content].concat())
        };
        let turned: Vec<u8> = [0.0_f32, 0.0, 1.0, 0.0, 1.0, 0.0, -1.0, 0.0, 0.0].iter().flat_map(|n| n.to_le_bytes()).collect();
        let places = [&[0x02][..], &[0], &turned, &floats(&[0.5, 1.0]), &floats(&[-0.25, 2.0]), &floats(&[0.0, 3.0])].concat();
        let sizes = [floats(&[1.0, 4.0]), floats(&[2.0, 5.0]), floats(&[3.0, 6.0])].concat();
        let content = [&whole(&[1, 0])[..], &1_u32.to_le_bytes(), &text("rbxassetid://77"), &[0; 8]].concat();
        // The names of the parts are 4 and 5, those of the handles 9 and 7.
        let parents = [&[0][..], &4_u32.to_le_bytes(), &whole(&[4, 1, 4, -2]), &whole(&[-1, 0, 5, 1])].concat();
        [
            b"<roblox!\x89\xff\r\n\x1a\n\0\0".to_vec(),
            vec![0; 16],
            class(0, "MeshPart", &[4, 1]),
            class(3, "Attachment", &[9, -2]),
            value(0, "size", 0x0e, &sizes),
            value(0, "MeshContent", 0x22, &content),
            value(0, "Unknown", 0x7f, &[1, 2, 3]),
            value(3, "Name", 0x01, &[text("Hat"), text("Neck")].concat()),
            value(3, "CFrame", 0x10, &places),
            chunk(b"PRNT", &parents),
            chunk(b"END\0", b"</roblox>"),
        ]
        .concat()
    }

    #[test]
    fn xml_is_read() {
        let nodes = read_model(XML.as_bytes()).unwrap();
        let classes: Vec<_> = nodes.iter().map(|n| (n.class.as_str(), n.parent)).collect();
        assert_eq!(classes, [("Accessory", None), ("Part", Some(0)), ("SpecialMesh", Some(1)), ("Attachment", Some(1))]);
        assert_eq!((nodes[1].vec3("size"), nodes[1].number("Transparency")), (Some([1.0, 0.8, 1.0]), Some(0.5)));
        assert_eq!(nodes[2].text("MeshId").and_then(file_number), Some(1_073_659));
        assert_eq!((nodes[2].text("TextureId"), nodes[3].text("Name")), (None, Some("HatAttachment")));
        let hold = nodes[3].place("CFrame").unwrap();
        assert_eq!((hold.at, hold.turn[0], hold.turn[2]), ([8.6e-9, -0.15, 0.5], [-1.0, 0.0, 0.0], [0.0, 0.0, -1.0]));
    }

    #[test]
    fn packed_models_are_read() {
        let nodes = read_model(&packed()).unwrap();
        let classes: Vec<_> = nodes.iter().map(|n| (n.class.as_str(), n.parent)).collect();
        assert_eq!(classes, [("MeshPart", None), ("MeshPart", None), ("Attachment", Some(0)), ("Attachment", Some(1))]);
        assert_eq!((nodes[0].vec3("size"), nodes[1].vec3("size")), (Some([1.0, 2.0, 3.0]), Some([4.0, 5.0, 6.0])));
        assert_eq!((nodes[0].text("MeshContent"), nodes[1].text("MeshContent")), (Some("rbxassetid://77"), None));
        let (first, second) = (nodes[2].place("CFrame").unwrap(), nodes[3].place("CFrame").unwrap());
        assert_eq!(first, Place::at([0.5, -0.25, 0.0]));
        assert_eq!((second.at, second.turn[0], second.turn[2]), ([1.0, 2.0, 3.0], [0.0, 0.0, 1.0], [-1.0, 0.0, 0.0]));
        assert_eq!(nodes[3].text("Name"), Some("Neck"));
    }

    #[test]
    fn broken_files_are_refused() {
        let whole = packed();
        for end in [0, 7, 31, 40, 60, 100, whole.len() / 2] {
            // Whatever comes out, nothing breaks.
            let _ = read_model(&whole[..end]);
        }
        assert!(read_model(b"{\"errors\":[]}").is_none() && read_model(b"").is_none());
        assert!(unpack(&[0xf0, 255, 255], 9).is_none() && unpack(&[0x10, 7, 9, 0], 5).is_none());
    }

    #[test]
    fn square_turns_have_a_number() {
        let turn = |n: u8| packed_turn(&mut Bytes(&[n])).unwrap();
        for (number, degrees) in [(0x02, [0.0; 3]), (0x03, [90.0, 0.0, 0.0]), (0x0a, [0.0, 0.0, 90.0]), (0x14, [0.0, 180.0, 0.0]), (0x20, [0.0, 90.0, 0.0])] {
            let wanted = super::super::place::by_degrees(degrees);
            let same = turn(number).iter().flatten().zip(wanted.iter().flatten()).all(|(a, b)| (a - b).abs() < 1e-6);
            assert!(same, "{number:#x}: {:?}", turn(number));
        }
        assert!(packed_turn(&mut Bytes(&[200])).is_none());
    }

    #[test]
    fn repeated_bytes_are_unpacked() {
        // "abcd", then eight bytes from four back, then "x".
        assert_eq!(unpack(&[0x44, b'a', b'b', b'c', b'd', 4, 0, 0x10, b'x'], 13).unwrap(), b"abcdabcdabcdx");
    }

    #[test]
    fn files_have_numbers() {
        for (address, number) in [
            ("rbxassetid://11844713", Some(11_844_713)),
            ("http://www.roblox.com/asset/?id=1073659", Some(1_073_659)),
            ("https://assetdelivery.roblox.com/v1/asset/?id=7430071039", Some(7_430_071_039)),
            ("rbxasset://fonts/head.mesh", None),
            ("", None),
        ] {
            assert_eq!(file_number(address), number, "{address}");
        }
    }
}
