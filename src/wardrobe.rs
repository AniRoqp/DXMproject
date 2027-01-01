//! What the avatar wears: the rules for putting things together, a draft that answers every click
//! at once, and the one request at a time that brings Roblox in line with it.

use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::api::{asset_type_id_from_name, auth_get_json, patch_csrf, post_csrf};
use crate::types::{AvatarAsset, AvatarScales, AvatarState, BodyColors};

/// Roblox's own limits, from the avatar editor on its site.
pub const MAX_ACCESSORIES: usize = 10;
pub const MAX_LAYERS: usize = 5;
/// Clothing layers are numbered from here, between eyelashes (1) and hair (13).
const FIRST_LAYER: i64 = 5;
/// Clicks closer together than this are sent as one change.
const SETTLE: Duration = Duration::from_millis(450);
const HISTORY: usize = 60;

const EDITOR: Option<&str> = Some("https://www.roblox.com/my/avatar");

pub fn is_accessory(kind: u64) -> bool {
    matches!(kind, 8 | 41..=47)
}

/// Clothes that wrap around the body and around each other.
pub fn is_layer(kind: u64) -> bool {
    matches!(kind, 64..=72)
}

/// Accessories Roblox lets you move, turn and resize.
pub fn is_adjustable(kind: u64) -> bool {
    matches!(kind, 8 | 42..=46)
}

/// Where Roblox puts a layer by default: 5 is closest to the skin.
fn usual_order(kind: u64) -> Option<i64> {
    Some(match kind {
        76 => 0,
        77 => 1,
        70 | 71 => 5,
        66 => 6,
        69 => 7,
        72 => 8,
        64 => 9,
        65 => 10,
        68 => 11,
        67 => 12,
        41 => 13,
        _ => return None,
    })
}

/// Things that leave the head bare before something new goes on it.
fn pushes_off(kind: u64) -> &'static [u64] {
    match kind {
        17 => &[17, 76, 77, 78, 79],
        79 => &[17, 18, 76, 77, 78, 79],
        18 => &[18, 79],
        _ => &[],
    }
}

fn order_of(a: &AvatarAsset) -> i64 {
    let given = a.meta.as_ref().and_then(|m| m["order"].as_i64());
    given.or_else(|| usual_order(a.asset_type_id)).unwrap_or(0)
}

fn set_order(a: &mut AvatarAsset, order: i64) {
    let meta = a.meta.get_or_insert_with(|| json!({}));
    meta["order"] = json!(order);
}

/// Worn layers from the skin outwards.
pub fn layers(look: &AvatarState) -> Vec<u64> {
    let mut worn: Vec<&AvatarAsset> = look.wearing.iter().filter(|a| is_layer(a.asset_type_id)).collect();
    worn.sort_by_key(|a| (order_of(a), usual_order(a.asset_type_id)));
    worn.iter().map(|a| a.id).collect()
}

fn number_layers(look: &mut AvatarState, inside_out: &[u64]) {
    for a in &mut look.wearing {
        if let Some(i) = inside_out.iter().position(|id| *id == a.id) {
            set_order(a, FIRST_LAYER + i as i64);
        }
    }
}

pub fn count(look: &AvatarState, test: fn(u64) -> bool) -> usize {
    look.wearing.iter().filter(|a| test(a.asset_type_id)).count()
}

pub fn wears(look: &AvatarState, id: u64) -> bool {
    look.wearing.iter().any(|a| a.id == id)
}

/// Puts one thing on. With `stack`, accessories and layers go on next to what is already there;
/// without it they take the place of the same kind, like a plain click on Roblox's site.
pub fn wear(look: &mut AvatarState, mut item: AvatarAsset, stack: bool) -> Result<(), String> {
    if wears(look, item.id) {
        return Ok(());
    }
    let kind = item.asset_type_id;
    let stacks = is_accessory(kind) || is_layer(kind) || matches!(kind, 88..=90);
    let gone: Vec<u64> = if stacks && stack {
        Vec::new()
    } else {
        look.wearing.iter().filter(|a| a.asset_type_id == kind).map(|a| a.id).collect()
    };
    let off = pushes_off(kind);
    let stays = |a: &AvatarAsset| !gone.contains(&a.id) && !off.contains(&a.asset_type_id);

    let left = |test: fn(u64) -> bool| look.wearing.iter().filter(|a| stays(a) && test(a.asset_type_id)).count();
    if is_accessory(kind) && left(is_accessory) >= MAX_ACCESSORIES {
        return Err(format!("Roblox allows {MAX_ACCESSORIES} accessories. Take one off first."));
    }
    if is_layer(kind) && left(is_layer) >= MAX_LAYERS {
        return Err(format!("Roblox allows {MAX_LAYERS} layered pieces. Take one off first."));
    }

    let before = layers(look);
    look.wearing.retain(stays);
    if is_layer(kind) {
        let type_of = |id: &u64| look.wearing.iter().find(|a| a.id == *id).map(|a| a.asset_type_id);
        let mut order: Vec<u64> = before.into_iter().filter(|id| type_of(id).is_some()).collect();
        // A jacket goes over a shirt, whatever was put on first.
        let usual = usual_order(kind);
        let at = order.iter().position(|id| type_of(id).and_then(usual_order) > usual).unwrap_or(order.len());
        order.insert(at, item.id);
        look.wearing.push(item);
        number_layers(look, &order);
        return Ok(());
    }
    if let (Some(order), None) = (usual_order(kind), &item.meta) {
        set_order(&mut item, order);
    }
    look.wearing.push(item);
    Ok(())
}

pub fn take_off(look: &mut AvatarState, id: u64) {
    look.wearing.retain(|a| a.id != id);
}

/// Swaps a layer with the next one further out, or further in.
pub fn move_layer(look: &mut AvatarState, id: u64, outwards: bool) {
    let mut order = layers(look);
    let Some(at) = order.iter().position(|l| *l == id) else { return };
    let to = if outwards { at + 1 } else { at.wrapping_sub(1) };
    if to < order.len() {
        order.swap(at, to);
        number_layers(look, &order);
    }
}

/// How an accessory has been moved, turned (degrees) and resized from where its maker put it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Fit {
    pub position: [f32; 3],
    pub rotation: [f32; 3],
    pub scale: [f32; 3],
}

impl Default for Fit {
    fn default() -> Self {
        Self { position: [0.0; 3], rotation: [0.0; 3], scale: [1.0; 3] }
    }
}

const AXES: [&str; 3] = ["X", "Y", "Z"];

impl Fit {
    pub const MOVE: f32 = 0.25;
    pub const SCALE: [f32; 2] = [0.8, 1.2];

    /// Furthest turn per axis. Things on the chest and back may not tip as far.
    pub fn turn(kind: u64) -> [f32; 3] {
        if matches!(kind, 45 | 46) { [15.0, 30.0, 30.0] } else { [30.0; 3] }
    }

    pub fn of(a: &AvatarAsset) -> Self {
        let read = |key: &str, other: f32| {
            let m = a.meta.as_ref().map(|m| &m[key]);
            AXES.map(|axis| m.and_then(|m| m[axis].as_f64()).map_or(other, |v| v as f32))
        };
        Self { position: read("position", 0.0), rotation: read("rotation", 0.0), scale: read("scale", 1.0) }
    }

    pub fn put_on(self, a: &mut AvatarAsset) {
        let turn = Self::turn(a.asset_type_id);
        let vec3 = |v: [f32; 3], low: [f32; 3], high: [f32; 3]| {
            let n: [f64; 3] = std::array::from_fn(|i| {
                f64::from((v[i].clamp(low[i], high[i]) * 100.0).round()) / 100.0
            });
            json!({ "X": n[0], "Y": n[1], "Z": n[2] })
        };
        let meta = a.meta.get_or_insert_with(|| json!({}));
        meta["position"] = vec3(self.position, [-Self::MOVE; 3], [Self::MOVE; 3]);
        meta["rotation"] = vec3(self.rotation, turn.map(|t| -t), turn);
        meta["scale"] = vec3(self.scale, [Self::SCALE[0]; 3], [Self::SCALE[1]; 3]);
        meta["version"] = json!(1);
    }
}

/// The avatar on screen, what Roblox last confirmed, and the way between the two.
#[derive(Default)]
pub struct Wardrobe {
    pub look: Option<AvatarState>,
    saved: Option<AvatarState>,
    undo: Vec<AvatarState>,
    redo: Vec<AvatarState>,
    last: Option<(u64, Instant)>,
    changed: Option<Instant>,
    sending: bool,
    /// Why the last save failed. The draft is kept, so it can be sent again.
    pub problem: Option<String>,
}

impl Wardrobe {
    /// Takes over what Roblox says is worn, unless the player has changed something since.
    pub fn load(&mut self, state: AvatarState) {
        if !self.busy() {
            self.look = Some(state.clone());
        }
        self.saved = Some(state);
    }

    /// Changes the draft. Edits with the same `key` right after each other, such as dragging one
    /// slider, count as one step for undo.
    pub fn edit<E>(&mut self, key: u64, change: impl FnOnce(&mut AvatarState) -> Result<(), E>) -> Result<(), E> {
        let Some(look) = &mut self.look else { return Ok(()) };
        let before = look.clone();
        change(look)?;
        if *look == before {
            return Ok(());
        }
        let now = Instant::now();
        let same = self.last.is_some_and(|(k, at)| k == key && now - at < Duration::from_secs(1));
        self.last = Some((key, now));
        if !same {
            self.undo.push(before);
            if self.undo.len() > HISTORY {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.touched(now);
        Ok(())
    }

    fn touched(&mut self, now: Instant) {
        self.changed = Some(now);
        self.problem = None;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn step_back(&mut self) {
        self.step(false);
    }

    pub fn step_forward(&mut self) {
        self.step(true);
    }

    fn step(&mut self, forward: bool) {
        let (from, to) = if forward { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        let (Some(next), Some(look)) = (from.pop(), &mut self.look) else { return };
        to.push(std::mem::replace(look, next));
        self.last = None;
        self.touched(Instant::now());
    }

    /// Drops everything Roblox hasn't confirmed.
    pub fn give_up(&mut self) {
        if let Some(saved) = &self.saved {
            let wrong = self.look.replace(saved.clone());
            self.redo.extend(wrong);
        }
        self.changed = None;
        self.problem = None;
    }

    pub fn try_again(&mut self) {
        self.touched(Instant::now() - SETTLE);
    }

    /// Something is waiting to be sent, or on its way.
    pub fn busy(&self) -> bool {
        self.sending || self.changed.is_some()
    }

    /// Whether the draft differs from what Roblox has.
    pub fn unsaved(&self) -> bool {
        self.look != self.saved
    }

    /// Hands out the next change once the clicking has settled: what Roblox has, what it should
    /// have. `Err` says how long to wait. Only one change is ever under way.
    pub fn next_save(&mut self, now: Instant) -> Result<Option<(AvatarState, AvatarState)>, Duration> {
        let Some(at) = self.changed.filter(|_| !self.sending) else { return Ok(None) };
        let age = now.saturating_duration_since(at);
        if age < SETTLE {
            return Err(SETTLE - age);
        }
        self.changed = None;
        match (&self.saved, &self.look) {
            (Some(saved), Some(look)) if saved != look => {
                self.sending = true;
                Ok(Some((saved.clone(), look.clone())))
            }
            _ => Ok(None),
        }
    }

    /// Takes the answer for `sent`. Returns whether the avatar is now up to date.
    pub fn saved(&mut self, mut sent: AvatarState, answer: Result<Vec<u64>, String>) -> bool {
        self.sending = false;
        match answer {
            Ok(refused) => {
                if !refused.is_empty() {
                    let names: Vec<String> = sent
                        .wearing
                        .iter()
                        .filter(|a| refused.contains(&a.id))
                        .map(|a| a.name.clone())
                        .collect();
                    sent.wearing.retain(|a| !refused.contains(&a.id));
                    if let Some(look) = &mut self.look {
                        look.wearing.retain(|a| !refused.contains(&a.id));
                    }
                    self.problem = Some(format!("Roblox did not let you wear {}.", names.join(", ")));
                }
                self.saved = Some(sent);
                // Clicked again while it was on its way: `changed` is set and goes next.
                self.changed.is_none()
            }
            Err(e) => {
                if self.changed.is_none() {
                    self.problem = Some(e);
                }
                false
            }
        }
    }
}

const PARTS: [&str; 6] = ["head", "torso", "rightArm", "leftArm", "rightLeg", "leftLeg"];

pub fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

pub fn parse_hex(text: &str) -> Option<[u8; 3]> {
    let t = text.trim().trim_start_matches('#');
    if t.len() != 6 || !t.is_ascii() {
        return None;
    }
    let n = u32::from_str_radix(t, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

/// Reads exact colours from any of Roblox's shapes; the old numbered ones are only approximate.
fn read_colors(v: &Value) -> Option<BodyColors> {
    let (set, suffix) = match (&v["bodyColor3s"], &v["bodyColors"]) {
        (c, _) if c.is_object() => (c, "Color3"),
        (_, c) => (c, "Color"),
    };
    let mut out = [[0; 3]; 6];
    for (part, slot) in PARTS.iter().zip(&mut out) {
        *slot = parse_hex(set[format!("{part}{suffix}")].as_str()?)?;
    }
    Some(BodyColors(out))
}

fn write_colors(c: &BodyColors, suffix: &str) -> Value {
    let plain = |rgb| json!(hex(rgb).trim_start_matches('#'));
    let pairs = PARTS.iter().zip(c.0).map(|(part, rgb)| (format!("{part}{suffix}"), plain(rgb)));
    Value::Object(pairs.collect())
}

fn read_scales(s: &Value) -> Option<AvatarScales> {
    let get = |key: &str, other: f64| s[key].as_f64().unwrap_or(other) as f32;
    s.is_object().then(|| AvatarScales {
        height: get("height", 1.0),
        width: get("width", 1.0),
        head: get("head", 1.0),
        depth: get("depth", 1.0),
        proportion: get("proportion", 0.0),
        body_type: get("bodyType", 0.0),
    })
}

fn write_scales(s: AvatarScales) -> Value {
    let n = |v: f32| f64::from((v * 100.0).round()) / 100.0;
    json!({
        "height": n(s.height), "width": n(s.width), "head": n(s.head), "depth": n(s.depth),
        "proportion": n(s.proportion), "bodyType": n(s.body_type),
    })
}

fn read_assets(v: &Value) -> Vec<AvatarAsset> {
    let one = |a: &Value| {
        let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
        let kind = text(&a["assetType"]["name"]);
        Some(AvatarAsset {
            id: a["id"].as_u64()?,
            name: text(&a["name"]),
            asset_type_id: a["assetType"]["id"].as_u64().unwrap_or_else(|| asset_type_id_from_name(&kind)),
            asset_type_name: kind,
            meta: a.get("meta").filter(|m| m.is_object()).cloned(),
            ..Default::default()
        })
    };
    v["assets"].as_array().into_iter().flatten().filter_map(one).collect()
}

fn write_assets(worn: &[AvatarAsset]) -> Value {
    let one = |a: &AvatarAsset| match &a.meta {
        Some(m) => json!({ "id": a.id, "meta": m }),
        None => json!({ "id": a.id }),
    };
    Value::Array(worn.iter().map(one).collect())
}

/// Roblox's documents number the body types, its servers name them.
fn read_rig(v: &Value) -> Option<&'static str> {
    match (v.as_str(), v.as_u64()) {
        (Some("R6"), _) | (_, Some(1)) => Some("R6"),
        (Some("R15"), _) | (_, Some(2 | 3)) => Some("R15"),
        _ => None,
    }
}

pub fn read_avatar(v: &Value) -> Result<AvatarState, String> {
    Ok(AvatarState {
        avatar_type: read_rig(&v["playerAvatarType"]).unwrap_or("R15").to_owned(),
        scales: read_scales(&v["scales"]).ok_or("Roblox sent no body scales.")?,
        colors: read_colors(v).ok_or("Roblox sent no body colours.")?,
        wearing: read_assets(v),
    })
}

/// A saved outfit or a bought character. Parts it doesn't mention stay as they are.
pub struct OutfitLook {
    whole: bool,
    avatar_type: Option<String>,
    scales: Option<AvatarScales>,
    colors: Option<BodyColors>,
    wearing: Vec<AvatarAsset>,
}

impl OutfitLook {
    pub fn fetch(id: u64, cookie: &str) -> Result<Self, String> {
        let get = |path: &str| auth_get_json(&format!("https://avatar.roblox.com/{path}/{id}/details"), Some(cookie));
        let v = get("v4/outfits").or_else(|_| get("v3/outfits"))?;
        let model = &v["outfitModel"];
        let mut look = Self::read(if model.is_object() { model } else { &v });
        add_pictures(&mut look.wearing);
        Ok(look)
    }

    fn read(v: &Value) -> Self {
        Self {
            // Heads, shoes and the like come as outfits too, and must not undress the avatar.
            whole: matches!(v["outfitType"].as_str(), None | Some("Avatar")),
            avatar_type: read_rig(&v["playerAvatarType"]).map(str::to_owned),
            scales: read_scales(&v["scale"]),
            colors: read_colors(v),
            wearing: read_assets(v),
        }
    }

    pub fn put_on(self, look: &mut AvatarState, stack: bool) -> Result<(), String> {
        if !self.whole {
            return self.wearing.into_iter().try_for_each(|a| wear(look, a, stack));
        }
        if self.wearing.is_empty() && self.colors.is_none() {
            return Err("Roblox sent an empty outfit.".to_owned());
        }
        look.wearing = self.wearing;
        look.avatar_type = self.avatar_type.unwrap_or_else(|| look.avatar_type.clone());
        look.scales = self.scales.unwrap_or(look.scales);
        look.colors = self.colors.unwrap_or(look.colors);
        Ok(())
    }
}

pub fn add_pictures(worn: &mut [AvatarAsset]) {
    let ids: Vec<u64> = worn.iter().map(|a| a.id).collect();
    let mut found = crate::api::fetch_asset_thumbs(&ids);
    for a in worn {
        a.thumb = found.remove(&a.id).unwrap_or_default();
    }
}

pub fn fetch(cookie: &str) -> Result<AvatarState, String> {
    let cookie = Some(cookie).filter(|_| !crate::app::DEMO);
    // The demo borrows the avatar of Roblox's own account.
    let (new, old) = if cookie.is_none() {
        ("v4/avatar/users/1", "v2/avatar/users/1/avatar")
    } else {
        ("v4/avatar", "v2/avatar/avatar")
    };
    const ALL: &str = "selectionTypes=0&selectionTypes=1&selectionTypes=2&selectionTypes=3&selectionTypes=4&selectionTypes=5";
    let latest = auth_get_json(&format!("https://avatar.roblox.com/{new}?{ALL}"), cookie);
    let mut state = match latest.and_then(|v| read_avatar(&v["avatarModel"])) {
        Ok(state) => state,
        Err(_) => read_avatar(&auth_get_json(&format!("https://avatar.roblox.com/{old}"), cookie)?)?,
    };
    add_pictures(&mut state.wearing);
    crate::api::enrich_assets(&mut state.wearing, cookie);
    Ok(state)
}

/// The sections of a look that differ, in the shape Roblox's editor sends them.
fn changes(from: &AvatarState, to: &AvatarState) -> (Vec<&'static str>, Value) {
    let (mut kinds, mut model) = (Vec::new(), json!({}));
    if from.avatar_type != to.avatar_type {
        kinds.push("UpdateAvatarType");
        model["playerAvatarType"] = json!(to.avatar_type);
    }
    if from.scales != to.scales {
        kinds.push("UpdateScales");
        model["scales"] = write_scales(to.scales);
    }
    if from.colors != to.colors {
        kinds.push("UpdateBodyColors");
        model["bodyColors"] = write_colors(&to.colors, "Color");
    }
    let worn = write_assets(&to.wearing);
    if write_assets(&from.wearing) != worn {
        kinds.push("UpdateAssets");
        model["assets"] = worn;
    }
    (kinds, model)
}

fn refused(v: &Value) -> Vec<u64> {
    let full = [&v["validation"]["invalidAssets"], &v["invalidAssets"]];
    let full = full.into_iter().find_map(Value::as_array).into_iter().flatten().filter_map(|a| a["id"].as_u64());
    let plain = v["invalidAssetIds"].as_array().into_iter().flatten().filter_map(Value::as_u64);
    full.chain(plain).collect()
}

/// Makes Roblox match `to` in one request, and returns the items it would not take.
pub fn save(cookie: &str, from: &AvatarState, to: &AvatarState) -> Result<Vec<u64>, String> {
    if crate::app::DEMO {
        std::thread::sleep(Duration::from_millis(700));
        return Ok(Vec::new());
    }
    let (kinds, model) = changes(from, to);
    if kinds.is_empty() {
        return Ok(Vec::new());
    }
    let body = json!({ "updateTypes": kinds, "avatarDefinition": { "updateAvatarModel": model } });
    match patch_csrf("https://avatar.roblox.com/v4/avatar", body, Some(cookie), EDITOR) {
        Ok(resp) => answer(resp),
        Err(e) if matches!(e.as_str(), "HTTP 404" | "HTTP 405" | "NotFound" | "Not Found") => {
            save_in_steps(cookie, from, to)
        }
        Err(e) => Err(e),
    }
}

fn answer(resp: ureq::Response) -> Result<Vec<u64>, String> {
    let v: Value = resp.into_json().map_err(|e| e.to_string())?;
    let bad = refused(&v);
    if v["success"].as_bool() == Some(false) && bad.is_empty() {
        return Err("Roblox did not save the change.".to_owned());
    }
    Ok(bad)
}

/// The older endpoints, one section at a time, for when the combined one is missing.
fn save_in_steps(cookie: &str, from: &AvatarState, to: &AvatarState) -> Result<Vec<u64>, String> {
    let post = |path: &str, body: Value| {
        post_csrf(&format!("https://avatar.roblox.com/{path}"), body, Some(cookie), EDITOR)
    };
    if from.avatar_type != to.avatar_type {
        post("v1/avatar/set-player-avatar-type", json!({ "playerAvatarType": to.avatar_type }))?;
    }
    if from.scales != to.scales {
        post("v1/avatar/set-scales", write_scales(to.scales))?;
    }
    if from.colors != to.colors {
        post("v2/avatar/set-body-colors", write_colors(&to.colors, "Color3"))?;
    }
    if write_assets(&from.wearing) == write_assets(&to.wearing) {
        return Ok(Vec::new());
    }
    answer(post("v2/avatar/set-wearing-assets", json!({ "assets": write_assets(&to.wearing) }))?)
}

/// Asks Roblox to draw the avatar again, for when its pictures got stuck.
pub fn redraw(cookie: &str) -> Result<(), String> {
    let url = "https://avatar.roblox.com/v1/avatar/redraw-thumbnail";
    post_csrf(url, json!({}), Some(cookie), EDITOR).map(|_| ())
}

fn outfit_model(name: Option<&str>, look: &AvatarState) -> Value {
    let mut model = json!({
        "bodyColors": write_colors(&look.colors, "Color"),
        "scale": write_scales(look.scales),
        "playerAvatarType": look.avatar_type,
        "assets": write_assets(&look.wearing),
    });
    if let Some(n) = name {
        model["name"] = json!(n);
    }
    model
}

pub fn create_outfit(cookie: &str, name: &str, look: &AvatarState) -> Result<String, String> {
    let body = json!({ "outfitDefinition": { "updateOutfitModel": outfit_model(Some(name), look) } });
    post_csrf("https://avatar.roblox.com/v4/outfits/create", body, Some(cookie), EDITOR)?;
    Ok(format!("Saved outfit \"{name}\"."))
}

/// Replaces what a saved outfit holds with the current look.
pub fn overwrite_outfit(cookie: &str, id: u64, name: &str, look: &AvatarState) -> Result<String, String> {
    let kinds = ["UpdateAvatarType", "UpdateBodyColors", "UpdateAssets", "UpdateScales"];
    let body = json!({ "updateTypes": kinds, "outfitDefinition": { "updateOutfitModel": outfit_model(None, look) } });
    patch_csrf(&format!("https://avatar.roblox.com/v4/outfits/{id}"), body, Some(cookie), EDITOR)?;
    Ok(format!("Updated outfit \"{name}\"."))
}

pub fn rename_outfit(cookie: &str, id: u64, name: &str) -> Result<String, String> {
    let body = json!({ "updateTypes": ["UpdateName"], "outfitDefinition": { "updateOutfitModel": { "name": name } } });
    patch_csrf(&format!("https://avatar.roblox.com/v4/outfits/{id}"), body, Some(cookie), EDITOR)?;
    Ok(format!("Renamed to \"{name}\"."))
}

pub fn delete_outfit(cookie: &str, id: u64, name: &str) -> Result<String, String> {
    let url = format!("https://avatar.roblox.com/v1/outfits/{id}/delete");
    post_csrf(&url, json!({}), Some(cookie), EDITOR)?;
    Ok(format!("Deleted outfit \"{name}\"."))
}

/// Looks an item up by the number in its catalogue link.
pub fn find_asset(id: u64) -> Result<AvatarAsset, String> {
    let v = auth_get_json(&format!("https://economy.roblox.com/v2/assets/{id}/details"), None)
        .map_err(|e| if e.contains("400") || e.contains("404") { "There is no item with that ID.".to_owned() } else { e })?;
    let kind = v["AssetTypeId"].as_u64().unwrap_or(0);
    let Some(name) = kind_name(kind) else {
        return Err("That item can't be worn.".to_owned());
    };
    let mut found = [AvatarAsset {
        id,
        name: v["Name"].as_str().unwrap_or("Item").to_owned(),
        asset_type_id: kind,
        asset_type_name: name.to_owned(),
        creator_name: v["Creator"]["Name"].as_str().unwrap_or_default().to_owned(),
        ..Default::default()
    }];
    add_pictures(&mut found);
    let [item] = found;
    Ok(item)
}

/// Accepts a bare number or a catalogue link.
pub fn asset_id_in(text: &str) -> Option<u64> {
    let t = text.trim();
    let after = t.split_once("/catalog/").map_or(t, |(_, rest)| rest);
    let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok().filter(|id| *id > 0)
}

const WEARABLE: [(u64, &str); 44] = [
    (2, "TShirt"), (8, "Hat"), (11, "Shirt"), (12, "Pants"), (17, "Head"), (18, "Face"), (19, "Gear"),
    (27, "Torso"), (28, "RightArm"), (29, "LeftArm"), (30, "LeftLeg"), (31, "RightLeg"),
    (41, "HairAccessory"), (42, "FaceAccessory"), (43, "NeckAccessory"), (44, "ShoulderAccessory"),
    (45, "FrontAccessory"), (46, "BackAccessory"), (47, "WaistAccessory"), (48, "ClimbAnimation"),
    (49, "DeathAnimation"), (50, "FallAnimation"), (51, "IdleAnimation"), (52, "JumpAnimation"),
    (53, "RunAnimation"), (54, "SwimAnimation"), (55, "WalkAnimation"), (56, "PoseAnimation"),
    (64, "TShirtAccessory"), (65, "ShirtAccessory"), (66, "PantsAccessory"), (67, "JacketAccessory"),
    (68, "SweaterAccessory"), (69, "ShortsAccessory"), (70, "LeftShoeAccessory"), (71, "RightShoeAccessory"),
    (72, "DressSkirtAccessory"), (76, "EyebrowAccessory"), (77, "EyelashAccessory"), (78, "MoodAnimation"),
    (79, "DynamicHead"), (88, "FaceMakeup"), (89, "LipMakeup"), (90, "EyeMakeup"),
];

pub fn kind_name(kind: u64) -> Option<&'static str> {
    WEARABLE.iter().find(|(k, _)| *k == kind).map(|(_, name)| *name)
}

/// "ShirtAccessory" as a person would say it.
pub fn kind_label(name: &str) -> String {
    let base = match name {
        "TShirtAccessory" => return "Layered T-shirt".to_owned(),
        "ShirtAccessory" => return "Layered shirt".to_owned(),
        "TShirt" => return "T-shirt".to_owned(),
        "DressSkirtAccessory" => return "Dress or skirt".to_owned(),
        "DynamicHead" => return "Head".to_owned(),
        n if n.ends_with("Animation") => n,
        n => n.strip_suffix("Accessory").unwrap_or(n),
    };
    let mut out = String::new();
    for c in base.chars() {
        if c.is_ascii_uppercase() && !out.is_empty() {
            out.push(' ');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: u64, kind: u64) -> AvatarAsset {
        AvatarAsset { id, name: format!("item {id}"), asset_type_id: kind, ..Default::default() }
    }

    fn look(worn: &[(u64, u64)]) -> AvatarState {
        AvatarState {
            avatar_type: "R15".to_owned(),
            scales: read_scales(&json!({})).unwrap(),
            colors: BodyColors([[163, 162, 165]; 6]),
            wearing: worn.iter().map(|(id, kind)| item(*id, *kind)).collect(),
        }
    }

    fn worn(l: &AvatarState) -> Vec<u64> {
        l.wearing.iter().map(|a| a.id).collect()
    }

    #[test]
    fn accessories_stack_up_to_the_limit() {
        let mut l = look(&[(1, 11)]);
        for id in 10..20 {
            wear(&mut l, item(id, if id % 2 == 0 { 8 } else { 41 }), true).unwrap();
        }
        assert_eq!(count(&l, is_accessory), MAX_ACCESSORIES);
        assert!(wear(&mut l, item(99, 42), true).is_err());
        assert_eq!(l.wearing.len(), 11, "a refused item must change nothing");
        take_off(&mut l, 10);
        wear(&mut l, item(99, 42), true).unwrap();
    }

    #[test]
    fn without_stacking_the_same_kind_is_swapped() {
        let mut l = look(&[(1, 8), (2, 42)]);
        wear(&mut l, item(3, 8), false).unwrap();
        assert_eq!(worn(&l), [2, 3]);
    }

    #[test]
    fn classic_clothes_are_always_swapped() {
        let mut l = look(&[(1, 11), (2, 12)]);
        wear(&mut l, item(3, 11), true).unwrap();
        assert_eq!(worn(&l), [2, 3]);
    }

    #[test]
    fn a_new_head_takes_off_what_belonged_to_the_old_one() {
        let mut l = look(&[(1, 79), (2, 76), (3, 77), (4, 41)]);
        wear(&mut l, item(5, 79), true).unwrap();
        assert_eq!(worn(&l), [4, 5]);
    }

    #[test]
    fn layers_go_on_in_dressing_order_and_can_be_moved() {
        let mut l = look(&[]);
        for (id, kind) in [(1, 67), (2, 65), (3, 66), (4, 68)] {
            wear(&mut l, item(id, kind), true).unwrap();
        }
        assert_eq!(layers(&l), [3, 2, 4, 1], "pants, shirt, sweater, jacket");
        let orders: Vec<i64> = [3, 2, 4, 1].iter().map(|id| order_of(l.wearing.iter().find(|a| a.id == *id).unwrap())).collect();
        assert_eq!(orders, [5, 6, 7, 8]);

        move_layer(&mut l, 2, true);
        assert_eq!(layers(&l), [3, 4, 2, 1]);
        move_layer(&mut l, 3, false);
        move_layer(&mut l, 1, true);
        assert_eq!(layers(&l), [3, 4, 2, 1], "the ends stay put");

        // The player's own order survives the next item.
        wear(&mut l, item(5, 70), true).unwrap();
        assert_eq!(layers(&l), [5, 3, 4, 2, 1]);
        assert!(wear(&mut l, item(6, 71), true).is_err());
    }

    #[test]
    fn hair_keeps_its_place_outside_the_clothes() {
        let mut l = look(&[]);
        wear(&mut l, item(1, 41), true).unwrap();
        wear(&mut l, item(2, 67), true).unwrap();
        assert_eq!(l.wearing[0].meta, Some(json!({ "order": 13 })));
        assert_eq!(layers(&l), [2]);
    }

    #[test]
    fn fit_stays_inside_the_limits_and_round_trips() {
        let mut a = item(1, 46);
        Fit { position: [0.1, -9.0, 0.0], rotation: [40.0, -40.0, 5.0], scale: [1.1, 0.1, 1.0] }.put_on(&mut a);
        let got = Fit::of(&a);
        assert_eq!(got, Fit { position: [0.1, -0.25, 0.0], rotation: [15.0, -30.0, 5.0], scale: [1.1, 0.8, 1.0] });
        assert_eq!(Fit::of(&item(2, 8)), Fit::default());
    }

    #[test]
    fn colours_are_read_exactly_from_both_shapes() {
        let c3 = json!({ "bodyColor3s": { "headColor3": "FFCCAA", "torsoColor3": "000000", "rightArmColor3": "#010203",
            "leftArmColor3": "A3A2A5", "rightLegColor3": "A3A2A5", "leftLegColor3": "A3A2A5" } });
        let c = read_colors(&c3).unwrap();
        assert_eq!((c.0[0], c.0[2]), ([255, 204, 170], [1, 2, 3]));
        assert_eq!(read_colors(&json!({ "bodyColors": write_colors(&c, "Color") })), Some(c));
        // Numbered colours are only near misses, so they are not taken for real ones.
        assert_eq!(read_colors(&json!({ "bodyColors": { "headColorId": 194 } })), None);
        assert_eq!(parse_hex("#12ab"), None);
        assert_eq!(parse_hex("สีแดง"), None);
    }

    #[test]
    fn only_what_changed_is_sent() {
        let a = look(&[(1, 8)]);
        let mut b = a.clone();
        b.colors.0[0] = [1, 2, 3];
        b.wearing[0].name = "renamed in the catalogue".to_owned();
        let (kinds, model) = changes(&a, &b);
        assert_eq!(kinds, ["UpdateBodyColors"]);
        assert_eq!(model["bodyColors"]["headColor"], "010203");
        assert!(model.get("assets").is_none());
    }

    #[test]
    fn refused_items_are_found_in_every_answer_shape() {
        assert_eq!(refused(&json!({ "invalidAssets": [{ "id": 5 }] })), [5]);
        assert_eq!(refused(&json!({ "validation": { "invalidAssets": [{ "id": 6 }] } })), [6]);
        assert_eq!(refused(&json!({ "invalidAssetIds": [7], "success": false })), [7]);
        assert!(refused(&json!({ "success": true, "validation": null })).is_empty());
    }

    #[test]
    fn an_outfit_without_colours_keeps_the_skin() {
        let mut l = look(&[(1, 8)]);
        l.colors.0[0] = [9, 9, 9];
        let v = json!({ "outfitType": "Avatar", "assets": [{ "id": 2, "assetType": { "id": 11, "name": "Shirt" } }] });
        OutfitLook::read(&v).put_on(&mut l, true).unwrap();
        assert_eq!((worn(&l), l.colors.0[0]), (vec![2], [9, 9, 9]));

        let head = json!({ "outfitType": "DynamicHead", "assets": [{ "id": 3, "assetType": { "id": 79, "name": "DynamicHead" } }] });
        OutfitLook::read(&head).put_on(&mut l, true).unwrap();
        assert_eq!(worn(&l), [2, 3], "a head alone must not undress the avatar");
    }

    fn put(w: &mut Wardrobe, id: u64) {
        w.edit(id, |l| wear(l, item(id, 8), true)).unwrap();
    }

    #[test]
    fn quick_clicks_become_one_request_and_the_last_look_wins() {
        let mut w = Wardrobe::default();
        w.load(look(&[]));
        put(&mut w, 1);
        put(&mut w, 2);
        assert!(w.next_save(Instant::now()).is_err(), "still settling");
        let later = Instant::now() + SETTLE;
        let (from, sent) = w.next_save(later).unwrap().unwrap();
        assert_eq!((worn(&from), worn(&sent)), (vec![], vec![1, 2]));

        // A click while the first request is under way waits for its answer.
        put(&mut w, 3);
        assert_eq!(w.next_save(later + SETTLE), Ok(None));
        assert!(!w.saved(sent, Ok(vec![])));
        let (from, sent) = w.next_save(later + SETTLE).unwrap().unwrap();
        assert_eq!((worn(&from), worn(&sent)), (vec![1, 2], vec![1, 2, 3]));
        assert!(w.saved(sent, Ok(vec![])));
        assert!(!w.busy());
    }

    #[test]
    fn a_failed_save_keeps_the_draft_until_told_otherwise() {
        let mut w = Wardrobe::default();
        w.load(look(&[]));
        put(&mut w, 1);
        let later = Instant::now() + SETTLE;
        let (_, sent) = w.next_save(later).unwrap().unwrap();
        assert!(!w.saved(sent, Err("offline".to_owned())));
        assert_eq!(w.problem.as_deref(), Some("offline"));
        assert_eq!(worn(w.look.as_ref().unwrap()), [1]);
        w.try_again();
        assert!(w.next_save(Instant::now()).unwrap().is_some());
        w.saved(look(&[(1, 8)]), Err("offline".to_owned()));
        w.give_up();
        assert!(w.look.as_ref().unwrap().wearing.is_empty());
        w.step_forward();
        assert_eq!(worn(w.look.as_ref().unwrap()), [1], "redo brings it back");
    }

    #[test]
    fn refused_items_leave_the_draft() {
        let mut w = Wardrobe::default();
        w.load(look(&[]));
        put(&mut w, 1);
        put(&mut w, 2);
        let (_, sent) = w.next_save(Instant::now() + SETTLE).unwrap().unwrap();
        assert!(w.saved(sent, Ok(vec![2])));
        assert_eq!(worn(w.look.as_ref().unwrap()), [1]);
        assert!(w.problem.as_ref().unwrap().contains("item 2"));
    }

    #[test]
    fn undo_and_redo_walk_the_same_path() {
        let mut w = Wardrobe::default();
        w.load(look(&[]));
        put(&mut w, 1);
        put(&mut w, 2);
        w.step_back();
        assert_eq!(worn(w.look.as_ref().unwrap()), [1]);
        w.step_back();
        w.step_back();
        assert!(w.look.as_ref().unwrap().wearing.is_empty());
        w.step_forward();
        w.step_forward();
        assert_eq!(worn(w.look.as_ref().unwrap()), [1, 2]);
        w.step_back();
        put(&mut w, 3);
        assert!(!w.can_redo());
    }

    #[test]
    fn dragging_a_slider_is_one_step() {
        let mut w = Wardrobe::default();
        w.load(look(&[]));
        for h in [0.9, 0.95, 1.0, 1.05] {
            w.edit(77, |l| { l.scales.height = h; Ok::<_, ()>(()) }).unwrap();
        }
        w.step_back();
        assert_eq!(w.look.as_ref().unwrap().scales.height, 1.0);
        assert!(!w.can_undo());
    }

    #[test]
    fn ids_are_found_in_links() {
        assert_eq!(asset_id_in(" 607702162 "), Some(607702162));
        assert_eq!(asset_id_in("https://www.roblox.com/catalog/607702162/Roblox-Cap"), Some(607702162));
        assert_eq!(asset_id_in("roblox cap"), None);
        assert_eq!(asset_id_in("0"), None);
    }

    #[test]
    fn kinds_read_like_words() {
        assert_eq!(kind_label("LeftShoeAccessory"), "Left shoe");
        assert_eq!(kind_label("WalkAnimation"), "Walk animation");
        assert_eq!(kind_label("Hat"), "Hat");
    }
}
