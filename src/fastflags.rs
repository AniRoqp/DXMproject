// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! FastFlags: settings Roblox reads from a file in its own version folder when it starts.
//!
//! The settings page offers a few choices and a free list of flags. They are kept in a file of our
//! own and written into Roblox's file from there. That one may also hold flags of other tools or of
//! the user's own hand, so only what belongs to us is ever changed in it.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Number, Value};

use crate::app::DEMO;
use crate::auth::{data_dir, load_settings};
use crate::roblox_process::find_player;
use crate::studio;
use crate::types::{Saved, choices};

/// Flag names and their values, in the order they are shown and written.
type Flags = BTreeMap<String, Value>;

choices! {
    #[derive(Default)]
    pub enum Renderer {
        #[default]
        Auto = "Automatic (Default)" => "auto",
        D3D11 = "Direct3D 11" => "d3d11",
        Vulkan = "Vulkan" => "vulkan",
        OpenGL = "OpenGL" => "opengl",
    }
}

choices! {
    #[derive(Default)]
    pub enum Lighting {
        #[default]
        ByGame = "Game Default" => "default",
        Voxel = "Voxel (Fastest)" => "voxel",
        ShadowMap = "ShadowMap (Balanced)" => "shadow_map",
        Future = "Future (High Quality)" => "future",
    }
}

choices! {
    /// Each of them takes something out of the picture, or out of what Roblox sends home.
    pub enum Switch {
        Shadows = "Disable player & world shadows" => "disable_shadows",
        Textures = "Low texture quality" => "low_quality_textures",
        PostFx = "Disable post-processing (bloom/blur)" => "disable_post_fx",
        Grass = "Disable 3D grass" => "disable_grass",
        Telemetry = "Disable telemetry" => "disable_telemetry",
    }
}

/// What the user chose. The default changes nothing in Roblox.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FastFlagsConfig {
    pub renderer: Renderer,
    pub lighting: Lighting,
    /// Which of [`Switch::ALL`] are on.
    pub switches: [bool; Switch::ALL.len()],
    /// Any other flag. These win over the choices above.
    pub custom_flags: Flags,
}

impl FastFlagsConfig {
    /// As many frames as possible.
    pub fn choose_speed(&mut self) {
        self.choose(Renderer::D3D11, Lighting::Voxel, &Switch::ALL);
    }

    /// The best picture.
    pub fn choose_looks(&mut self) {
        self.choose(Renderer::Auto, Lighting::Future, &[Switch::Telemetry]);
    }

    /// Everything the page has a list or a switch for. The user's own flags stay.
    pub fn choose(&mut self, renderer: Renderer, lighting: Lighting, on: &[Switch]) {
        (self.renderer, self.lighting) = (renderer, lighting);
        self.switches = Switch::ALL.map(|s| on.contains(&s));
    }

    pub fn switch(&mut self, which: Switch) -> &mut bool {
        &mut self.switches[which as usize]
    }

    fn from_json(v: &Value) -> Self {
        Self {
            renderer: Saved::from_saved(&v["renderer"]).unwrap_or_default(),
            lighting: Saved::from_saved(&v["lighting"]).unwrap_or_default(),
            switches: Switch::ALL.map(|s| v[s.saved()].as_bool().unwrap_or_default()),
            custom_flags: flags_in(&v["custom_flags"]),
        }
    }

    fn to_json(&self) -> Value {
        let mut file = json!({
            "renderer": self.renderer.saved(),
            "lighting": self.lighting.saved(),
            "custom_flags": self.custom_flags,
        });
        for (switch, on) in Switch::ALL.iter().zip(self.switches) {
            file[switch.saved()] = on.into();
        }
        file
    }
}

/// The flags of a JSON object, or none when it is something else.
fn flags_in(v: &Value) -> Flags {
    v.as_object().into_iter().flatten().map(|(name, value)| (name.clone(), value.clone())).collect()
}

// ---------------------------------------------------------------- the choices as flags

/// One position of a list, or one switch.
#[derive(Clone, Copy)]
enum Choice {
    Draw(Renderer),
    Light(Lighting),
    Turn(Switch),
}

impl Choice {
    fn is_on(self, cfg: &FastFlagsConfig) -> bool {
        match self {
            Self::Draw(with) => cfg.renderer == with,
            Self::Light(with) => cfg.lighting == with,
            Self::Turn(switch) => cfg.switches[switch as usize],
        }
    }

    fn turn(self, cfg: &mut FastFlagsConfig, on: bool) {
        match self {
            Self::Turn(switch) => *cfg.switch(switch) = on,
            // Saying no to one position of a list only matters while it is the chosen one.
            _ if !on && !self.is_on(cfg) => {}
            Self::Draw(with) => cfg.renderer = if on { with } else { Renderer::default() },
            Self::Light(with) => cfg.lighting = if on { with } else { Lighting::default() },
        }
    }
}

/// The value a choice gives its flag. A choice that is off leaves the flag out.
#[derive(Clone, Copy)]
enum Set {
    True,
    Zero,
}

impl From<Set> for Value {
    fn from(set: Set) -> Self {
        match set {
            Set::True => true.into(),
            Set::Zero => 0.into(),
        }
    }
}

/// Belongs to the frame limit, which is a setting of its own and not part of the choices.
const FRAME_LIMIT: &str = "DFIntTaskSchedulerTargetFps";

#[rustfmt::skip]
static CHOICES: [(&str, Set, Choice); 16] = {
    use Choice::{Draw, Light, Turn};
    [
        ("FFlagDebugGraphicsPreferD3D11", Set::True, Draw(Renderer::D3D11)),
        ("FFlagDebugGraphicsPreferVulkan", Set::True, Draw(Renderer::Vulkan)),
        ("FFlagDebugGraphicsPreferOpenGL", Set::True, Draw(Renderer::OpenGL)),
        ("FFlagDebugForceVoxel", Set::True, Light(Lighting::Voxel)),
        ("FFlagDebugForceShadowMap", Set::True, Light(Lighting::ShadowMap)),
        ("FFlagDebugForceFutureIsBrightPhase3", Set::True, Light(Lighting::Future)),
        ("FIntRenderShadowIntensity", Set::Zero, Turn(Switch::Shadows)),
        ("DFFlagTextureQualityOverrideEnabled", Set::True, Turn(Switch::Textures)),
        ("DFIntTextureQualityOverride", Set::Zero, Turn(Switch::Textures)),
        ("FFlagDisablePostFx", Set::True, Turn(Switch::PostFx)),
        ("FIntFRMMinGrassDistance", Set::Zero, Turn(Switch::Grass)),
        ("FIntFRMMaxGrassDistance", Set::Zero, Turn(Switch::Grass)),
        ("FFlagDebugDisableTelemetryV2", Set::True, Turn(Switch::Telemetry)),
        ("FFlagDebugDisableTelemetryEventIngest", Set::True, Turn(Switch::Telemetry)),
        ("FFlagDebugDisableTelemetryPoint", Set::True, Turn(Switch::Telemetry)),
        ("FFlagDebugDisableTelemetryCounter", Set::True, Turn(Switch::Telemetry)),
    ]
};

/// Everything this app wants in Roblox's file. The user's own flags come last, so they win.
fn wanted(cfg: &FastFlagsConfig, target_fps: Option<u32>) -> Flags {
    let chosen = CHOICES.iter().filter(|(_, _, choice)| choice.is_on(cfg)).map(|(name, set, _)| ((*name).to_owned(), (*set).into()));
    let limit = target_fps.map(|fps| (FRAME_LIMIT.to_owned(), fps.into()));
    let custom = cfg.custom_flags.iter().map(|(name, value)| (name.trim().to_owned(), value.clone()));
    chosen.chain(limit).chain(custom.filter(|(name, _)| !name.is_empty())).collect()
}

/// What Roblox's file should hold, given what it holds now.
fn merged(mut flags: Flags, cfg: &FastFlagsConfig, target_fps: Option<u32>, removed: &[&str]) -> Flags {
    let ours = |name: &str| name == FRAME_LIMIT || CHOICES.iter().any(|c| c.0 == name);
    flags.retain(|name, _| !ours(name) && !removed.contains(&name.as_str()));
    flags.extend(wanted(cfg, target_fps));
    flags
}

// ---------------------------------------------------------------- our own file

fn own_file() -> PathBuf {
    data_dir().join("fastflags.json")
}

/// The saved choices. Whatever cannot be read is left at its default.
pub fn load_fastflags() -> FastFlagsConfig {
    if DEMO {
        return FastFlagsConfig::default();
    }
    FastFlagsConfig::from_json(&read(&own_file()).unwrap_or_default())
}

pub fn save_fastflags(cfg: &FastFlagsConfig) -> Result<(), String> {
    if DEMO {
        return Ok(());
    }
    write(&own_file(), &cfg.to_json())
}

fn read(file: &Path) -> Option<Value> {
    let text = fs::read_to_string(file).ok()?;
    // Some Windows editors put a mark in front, which is not JSON.
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

fn write(file: &Path, content: &Value) -> Result<(), String> {
    let save = || {
        fs::create_dir_all(file.parent().unwrap_or(file))?;
        fs::write(file, format!("{content:#}"))
    };
    save().map_err(|e: std::io::Error| e.to_string())
}

// ---------------------------------------------------------------- values as text

/// The value somebody typed. Quotes force text: `"240"` is not a number.
pub fn parse_flag_value(raw: &str) -> Value {
    let text = raw.trim();
    match text.to_ascii_lowercase().as_str() {
        "true" => return true.into(),
        "false" => return false.into(),
        "null" => return Value::Null,
        _ => {}
    }
    if let Ok(whole) = text.parse::<i64>() {
        return whole.into();
    }
    // Rust also reads "inf" and "NaN" as numbers; JSON has no such thing.
    if let Some(number) = text.parse().ok().and_then(Number::from_f64) {
        return number.into();
    }
    serde_json::from_str::<String>(text).unwrap_or_else(|_| text.to_owned()).into()
}

/// For reading only: text that looks like a number is shown like one.
pub fn format_flag_value(val: &Value) -> String {
    match val {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

// ---------------------------------------------------------------- import and export

/// Takes over flags somebody pasted and tells how many of them are in effect now.
///
/// A flag that belongs to a switch or a list on the page moves that one. As a custom flag it would
/// win over the switch, which would then seem broken. For the same reason a value the switch cannot
/// give is left out and not counted, and so is the frame limit, which is kept with the settings.
pub fn import_custom_flags_json(raw: &str, cfg: &mut FastFlagsConfig) -> Result<usize, String> {
    let given = read_pasted(raw)?;
    let mut next = cfg.clone();
    let mut custom = given.clone();
    let mut off = Vec::new();

    for (name, set, choice) in &CHOICES {
        let Some(value) = custom.remove(*name) else { continue };
        if same(&value, &(*set).into()) {
            next.custom_flags.remove(*name);
            choice.turn(&mut next, true);
        } else if let Some(own) = next.custom_flags.get_mut(*name) {
            // The user had already put this one above the switch by hand.
            *own = value;
        } else {
            off.push(choice);
        }
    }
    // Last, because a switch that writes several flags is only on when none of them disagrees.
    for choice in off {
        choice.turn(&mut next, false);
    }
    if let Some(limit) = custom.remove(FRAME_LIMIT) {
        next.custom_flags.entry(FRAME_LIMIT.to_owned()).and_modify(|own| *own = limit);
    }
    next.custom_flags.extend(custom);

    let now = wanted(&next, None);
    let taken = given.iter().filter(|(name, value)| same(value, now.get(*name).unwrap_or(&Value::Bool(false)))).count();
    if taken == 0 {
        return Err("The frame limit and the switches on this page set these flags, so change them there".to_owned());
    }
    *cfg = next;
    Ok(taken)
}

fn read_pasted(raw: &str) -> Result<Flags, String> {
    let text = raw.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Err("Paste some FastFlags first".to_owned());
    }
    let Value::Object(all) = serde_json::from_str(text).map_err(|e| format!("This is not valid JSON: {e}"))? else {
        return Err(r#"FastFlags look like this: {"FFlagExample": true, "DFIntExample": 120}"#.to_owned());
    };
    let flags: Flags = all.into_iter().map(|(name, value)| (name.trim().to_owned(), value)).filter(|(name, _)| !name.is_empty()).collect();
    if flags.is_empty() {
        return Err("There are no FastFlags in this text".to_owned());
    }
    Ok(flags)
}

/// Lists on the internet often have every value as text, and Roblox reads `"True"` like `true`.
fn same(given: &Value, value: &Value) -> bool {
    given == value || given.as_str().is_some_and(|text| parse_flag_value(text) == *value)
}

/// What this app would write into an empty folder.
pub fn export_effective_flags_json(cfg: &FastFlagsConfig, target_fps: Option<u32>) -> String {
    format!("{:#}", json!(wanted(cfg, target_fps)))
}

// ---------------------------------------------------------------- Roblox's file

/// Brings the file in a version folder up to date. `removed` names flags that were ours until now.
/// Default choices without a frame limit take everything of ours out again.
pub fn sync_to_version_dir(dir: &Path, cfg: &FastFlagsConfig, target_fps: Option<u32>, removed: &[&str]) -> Result<(), String> {
    let file = dir.join("ClientSettings").join("ClientAppSettings.json");
    let old = read(&file);
    let new = merged(old.as_ref().map(flags_in).unwrap_or_default(), cfg, target_fps, removed);
    if new.is_empty() {
        // Nothing to say is the same as no file, so one that stays does no harm.
        let _ = fs::remove_file(&file);
        return Ok(());
    }
    let new = json!(new);
    // This runs before every game, and hardly ever with news.
    if old.as_ref() == Some(&new) { Ok(()) } else { write(&file, &new) }
}

/// Writes the flags for the next start of Roblox, and of Studio when the user wants them there.
pub fn sync_client_fastflags(cfg: &FastFlagsConfig, target_fps: Option<u32>, removed: &[&str]) -> Result<(), String> {
    if DEMO {
        return Ok(());
    }
    // Studio first: a PC may have only that one.
    if load_settings().studio.fastflags {
        studio::follow_flags(cfg, removed)?;
    }
    let player = find_player();
    let dir = player.as_deref().and_then(Path::parent).ok_or("Roblox is not on this PC yet, install it once from roblox.com")?;
    sync_to_version_dir(dir, cfg, target_fps, removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flags(v: Value) -> Flags {
        flags_in(&v)
    }

    fn custom(v: Value) -> FastFlagsConfig {
        FastFlagsConfig { custom_flags: flags(v), ..Default::default() }
    }

    fn with(on: &[Switch]) -> FastFlagsConfig {
        FastFlagsConfig { switches: Switch::ALL.map(|s| on.contains(&s)), ..Default::default() }
    }

    fn vulkan() -> FastFlagsConfig {
        FastFlagsConfig { renderer: Renderer::Vulkan, ..Default::default() }
    }

    fn max_fps() -> FastFlagsConfig {
        let mut cfg = FastFlagsConfig::default();
        cfg.choose_speed();
        cfg
    }

    #[test]
    fn lists_have_the_right_labels() {
        assert_eq!(Renderer::ALL.map(Renderer::label), ["Automatic (Default)", "Direct3D 11", "Vulkan", "OpenGL"]);
        assert_eq!(
            Lighting::ALL.map(Lighting::label),
            ["Game Default", "Voxel (Fastest)", "ShadowMap (Balanced)", "Future (High Quality)"]
        );
        assert_eq!(
            Switch::ALL.map(Switch::label),
            [
                "Disable player & world shadows", "Low texture quality", "Disable post-processing (bloom/blur)",
                "Disable 3D grass", "Disable telemetry",
            ]
        );
    }

    #[test]
    fn presets_keep_the_flags_of_the_user() {
        let mut cfg = custom(json!({ "FFlagMine": true }));
        cfg.choose_speed();
        assert_eq!(cfg, FastFlagsConfig { custom_flags: flags(json!({ "FFlagMine": true })), ..max_fps() });
        assert_eq!(cfg.switches, [true; 5]);
        assert_eq!((cfg.renderer, cfg.lighting), (Renderer::D3D11, Lighting::Voxel));
        cfg.choose_looks();
        let quality = FastFlagsConfig { lighting: Lighting::Future, custom_flags: flags(json!({ "FFlagMine": true })), ..with(&[Switch::Telemetry]) };
        assert_eq!(cfg, quality);
    }

    #[test]
    fn saved_choices_come_back() {
        let mut cfg = custom(json!({ "A": null, "B": "x", "C": [1, 2], "D": { "e": 1.5 }, "E": -3 }));
        assert_eq!(FastFlagsConfig::from_json(&cfg.to_json()), cfg);
        cfg.choose_speed();
        for (renderer, lighting) in Renderer::ALL.into_iter().zip(Lighting::ALL) {
            (cfg.renderer, cfg.lighting) = (renderer, lighting);
            let text = format!("{:#}", cfg.to_json());
            assert_eq!(FastFlagsConfig::from_json(&serde_json::from_str(&text).unwrap()), cfg);
        }
        assert_eq!(cfg.to_json().as_object().unwrap().len(), 8);
    }

    #[test]
    fn a_file_from_before_is_understood() {
        let text = r#"{
            "custom_flags": { "DFIntExample": 120, "FFlagExample": true },
            "disable_grass": false, "disable_post_fx": false, "disable_shadows": true, "disable_telemetry": true,
            "lighting": "voxel", "low_quality_textures": false, "renderer": "d3d11"
        }"#;
        let want = FastFlagsConfig {
            renderer: Renderer::D3D11,
            lighting: Lighting::Voxel,
            custom_flags: flags(json!({ "DFIntExample": 120, "FFlagExample": true })),
            ..with(&[Switch::Shadows, Switch::Telemetry])
        };
        assert_eq!(FastFlagsConfig::from_json(&serde_json::from_str(text).unwrap()), want);
    }

    #[test]
    fn whatever_is_wrong_in_our_file_is_the_default() {
        for v in [json!(null), json!([]), json!({}), json!(5), json!({ "custom_flags": [1] }), json!({ "more": 1 })] {
            assert_eq!(FastFlagsConfig::from_json(&v), FastFlagsConfig::default(), "{v}");
        }
        assert_eq!(FastFlagsConfig::from_json(&json!({ "renderer": "vulkan" })), vulkan());
        for word in [json!("Vulkan"), json!("metal"), json!(3)] {
            assert_eq!(FastFlagsConfig::from_json(&json!({ "renderer": word })), FastFlagsConfig::default(), "{word}");
        }
        let half = FastFlagsConfig::from_json(&json!({ "lighting": "shadow_map", "disable_grass": "yes" }));
        assert_eq!(half, FastFlagsConfig { lighting: Lighting::ShadowMap, ..Default::default() });
    }

    #[test]
    fn typed_values_get_the_right_type() {
        let cases = [
            ("true", json!(true)),
            (" TRUE ", json!(true)),
            (" FALSE ", json!(false)),
            ("Null", json!(null)),
            ("240", json!(240)),
            ("-5", json!(-5)),
            ("+5", json!(5)),
            ("005", json!(5)),
            ("1.5", json!(1.5)),
            (".5", json!(0.5)),
            ("1e3", json!(1000.0)),
            ("9223372036854775807", json!(i64::MAX)),
            ("9223372036854775808", json!(9.223372036854776e18)),
            ("1e999", json!("1e999")),
            ("hello", json!("hello")),
            (r#""quoted""#, json!("quoted")),
            (r#""240""#, json!("240")),
            (r#""a\nb""#, json!("a\nb")),
            (r#""open"#, json!(r#""open"#)),
            ("inf", json!("inf")),
            ("NaN", json!("NaN")),
            ("0x10", json!("0x10")),
            ("1_000", json!("1_000")),
            ("1,5", json!("1,5")),
            (" 12 34 ", json!("12 34")),
            (r#"{"a":1}"#, json!(r#"{"a":1}"#)),
            ("[1]", json!("[1]")),
            ("   ", json!("")),
        ];
        for (typed, value) in cases {
            assert_eq!(parse_flag_value(typed), value, "{typed}");
        }
    }

    #[test]
    fn values_are_shown_plainly() {
        let cases = [
            (json!(true), "true"),
            (json!(240), "240"),
            (json!(1000.0), "1000.0"),
            (json!("hello"), "hello"),
            (json!("240"), "240"),
            (json!(""), ""),
            (json!(null), "null"),
            (json!({ "a": [1, 2] }), r#"{"a":[1,2]}"#),
        ];
        for (value, shown) in cases {
            assert_eq!(format_flag_value(&value), shown);
        }
    }

    #[test]
    fn every_choice_writes_its_flags() {
        let all = wanted(&max_fps(), Some(240));
        let want = json!({
            "DFIntTaskSchedulerTargetFps": 240,
            "FFlagDebugGraphicsPreferD3D11": true,
            "FFlagDebugForceVoxel": true,
            "FIntRenderShadowIntensity": 0,
            "DFFlagTextureQualityOverrideEnabled": true,
            "DFIntTextureQualityOverride": 0,
            "FFlagDisablePostFx": true,
            "FIntFRMMinGrassDistance": 0,
            "FIntFRMMaxGrassDistance": 0,
            "FFlagDebugDisableTelemetryV2": true,
            "FFlagDebugDisableTelemetryEventIngest": true,
            "FFlagDebugDisableTelemetryPoint": true,
            "FFlagDebugDisableTelemetryCounter": true,
        });
        assert_eq!(all, flags(want));
        let one = |cfg: FastFlagsConfig| wanted(&cfg, None).into_keys().collect::<Vec<_>>().join(",");
        assert_eq!(Renderer::ALL.map(|renderer| one(FastFlagsConfig { renderer, ..Default::default() })), [
            "",
            "FFlagDebugGraphicsPreferD3D11",
            "FFlagDebugGraphicsPreferVulkan",
            "FFlagDebugGraphicsPreferOpenGL"
        ]);
        assert_eq!(Lighting::ALL.map(|lighting| one(FastFlagsConfig { lighting, ..Default::default() })), [
            "",
            "FFlagDebugForceVoxel",
            "FFlagDebugForceShadowMap",
            "FFlagDebugForceFutureIsBrightPhase3"
        ]);
    }

    #[test]
    fn only_our_own_flags_change_in_the_file_of_roblox() {
        let none = FastFlagsConfig::default;
        let telemetry = FastFlagsConfig { switches: with(&[Switch::Telemetry]).switches, renderer: Renderer::Vulkan, ..custom(json!({ "FFlagCustomFlag": true })) };
        let cases: [(Value, FastFlagsConfig, Option<u32>, &[&str], Value); 11] = [
            (json!({}), none(), None, &[], json!({})),
            (json!({}), vulkan(), Some(144), &[], json!({ "DFIntTaskSchedulerTargetFps": 144, "FFlagDebugGraphicsPreferVulkan": true })),
            (
                json!({ "FStringThirdPartyFlag": "keep", "FIntRenderShadowIntensity": 0 }),
                telemetry,
                Some(144),
                &[],
                json!({
                    "FStringThirdPartyFlag": "keep",
                    "DFIntTaskSchedulerTargetFps": 144,
                    "FFlagDebugGraphicsPreferVulkan": true,
                    "FFlagDebugDisableTelemetryV2": true,
                    "FFlagDebugDisableTelemetryEventIngest": true,
                    "FFlagDebugDisableTelemetryPoint": true,
                    "FFlagDebugDisableTelemetryCounter": true,
                    "FFlagCustomFlag": true,
                }),
            ),
            (json!({ "FIntRenderShadowIntensity": 0 }), none(), None, &[], json!({})),
            (json!({ "DFIntTaskSchedulerTargetFps": 240 }), none(), None, &[], json!({})),
            (json!({ "FFlagMine": true, "Other": 1 }), none(), None, &["FFlagMine"], json!({ "Other": 1 })),
            (json!({ "FFlagMine": true }), none(), None, &[], json!({ "FFlagMine": true })),
            (json!({ "FFlagMine": true }), custom(json!({ "FFlagMine": false })), None, &["FFlagMine"], json!({ "FFlagMine": false })),
            (json!({}), custom(json!({ "DFIntTaskSchedulerTargetFps": 30 })), Some(144), &[], json!({ "DFIntTaskSchedulerTargetFps": 30 })),
            (json!({}), custom(json!({ " FFlagX ": true, "  ": 1 })), None, &[], json!({ "FFlagX": true })),
            (json!({}), with(&[Switch::Shadows]), None, &[], json!({ "FIntRenderShadowIntensity": 0 })),
        ];
        for (before, cfg, fps, removed, after) in cases {
            let once = merged(flags(before.clone()), &cfg, fps, removed);
            assert_eq!(once, flags(after), "{before}");
            assert_eq!(merged(once.clone(), &cfg, fps, removed), once, "{before}, a second time");
        }
    }

    #[test]
    fn the_file_comes_and_goes_with_the_flags() {
        let dir = std::env::temp_dir().join(format!("dxm_fastflags_{}", std::process::id()));
        let file = dir.join("ClientSettings").join("ClientAppSettings.json");
        let sync = |cfg: &FastFlagsConfig, fps| sync_to_version_dir(&dir, cfg, fps, &[]).unwrap();
        sync(&FastFlagsConfig::default(), None);
        assert!(!dir.exists(), "nothing to write, so no folder either");

        sync(&vulkan(), Some(144));
        assert_eq!(read(&file), Some(json!({ "DFIntTaskSchedulerTargetFps": 144, "FFlagDebugGraphicsPreferVulkan": true })));
        // The same again leaves the file alone: its odd layout survives.
        fs::write(&file, "\u{feff}{\"FFlagDebugGraphicsPreferVulkan\":true,  \"Other\":1}").unwrap();
        sync(&vulkan(), None);
        assert!(fs::read_to_string(&file).unwrap().contains(",  "));
        sync(&FastFlagsConfig::default(), None);
        assert_eq!(read(&file), Some(json!({ "Other": 1 })));

        for broken in ["broken", "[1]", "{}"] {
            fs::write(&file, broken).unwrap();
            sync(&FastFlagsConfig::default(), None);
            assert!(!file.exists(), "{broken}");
            fs::write(&file, broken).unwrap();
            sync(&vulkan(), None);
            assert_eq!(read(&file), Some(json!({ "FFlagDebugGraphicsPreferVulkan": true })), "{broken}");
        }
        fs::remove_dir_all(&dir).unwrap();
        // A file where the folder should be.
        fs::write(&dir, b"x").unwrap();
        assert!(sync_to_version_dir(&dir, &vulkan(), None, &[]).is_err());
        fs::remove_file(&dir).unwrap();
    }

    #[test]
    fn pasted_flags_become_custom_flags() {
        let mut cfg = custom(json!({ "DFIntB": 1, "Old": 1 }));
        let text = r#"{"FFlagA": true, "DFIntB": 120, "FStringC": "abc"}"#;
        for _ in 0..2 {
            assert_eq!(import_custom_flags_json(text, &mut cfg), Ok(3));
            assert_eq!(cfg, custom(json!({ "FFlagA": true, "DFIntB": 120, "FStringC": "abc", "Old": 1 })));
        }
        let fresh = |text: &str| {
            let mut cfg = FastFlagsConfig::default();
            (import_custom_flags_json(text, &mut cfg), cfg.custom_flags)
        };
        assert_eq!(fresh(r#" {"  FFlagA ": 1, "": 2} "#), (Ok(1), flags(json!({ "FFlagA": 1 }))));
        assert_eq!(fresh(r#"{"FFlagA": {"x": 1}}"#), (Ok(1), flags(json!({ "FFlagA": { "x": 1 } }))));
    }

    #[test]
    fn what_cannot_be_imported_changes_nothing() {
        let cases = [
            ("", "Paste"),
            ("   ", "Paste"),
            (r#"{"FFlagA": }"#, "line 1 column 12"),
            ("[1]", "look like this"),
            ("5", "look like this"),
            (r#""x""#, "look like this"),
            ("null", "look like this"),
            ("{}", "no FastFlags"),
            (r#"{" ": 1}"#, "no FastFlags"),
            (r#"{"DFIntTaskSchedulerTargetFps": 144}"#, "frame limit"),
            (r#"{"FIntRenderShadowIntensity": 50}"#, "switches"),
        ];
        for (text, words) in cases {
            let mut cfg = max_fps();
            let error = import_custom_flags_json(text, &mut cfg).unwrap_err();
            assert!(error.contains(words), "{text}: {error}");
            assert_eq!(cfg, max_fps(), "{text}");
        }
    }

    #[test]
    fn an_exported_file_gives_back_the_same_switches() {
        let mut quality = custom(json!({ "FFlagMine": true, "FStringMine": "x" }));
        quality.choose_looks();
        let single = CHOICES.iter().map(|(_, _, choice)| {
            let mut cfg = FastFlagsConfig::default();
            choice.turn(&mut cfg, true);
            cfg
        });
        for cfg in single.chain([max_fps(), quality]) {
            let mut back = FastFlagsConfig::default();
            let taken = import_custom_flags_json(&export_effective_flags_json(&cfg, Some(144)), &mut back);
            assert_eq!(taken, Ok(wanted(&cfg, None).len()));
            assert_eq!(back, cfg);
            // Once more on top of itself.
            import_custom_flags_json(&export_effective_flags_json(&cfg, None), &mut back).unwrap();
            assert_eq!(back, cfg);
            // The switches still work afterwards.
            let mine = cfg.custom_flags.clone();
            (back.renderer, back.lighting) = Default::default();
            CHOICES.iter().for_each(|(_, _, choice)| choice.turn(&mut back, false));
            assert_eq!(wanted(&back, None), mine);
        }
    }

    #[test]
    fn pasted_flags_move_the_switches_they_belong_to() {
        let import = |mut cfg: FastFlagsConfig, v: Value| {
            let taken = import_custom_flags_json(&v.to_string(), &mut cfg).unwrap();
            (taken, cfg)
        };
        // Text is as good as the real thing.
        let grass = with(&[Switch::Grass, Switch::PostFx]);
        let text = json!({ "FIntFRMMinGrassDistance": "0", "FIntFRMMaxGrassDistance": 0, "FFlagDisablePostFx": "True" });
        assert_eq!(import(Default::default(), text), (3, grass));
        // A list has one answer, whatever it was before.
        assert_eq!(import(vulkan(), json!({ "FFlagDebugGraphicsPreferOpenGL": true })).1.renderer, Renderer::OpenGL);
        assert_eq!(import(vulkan(), json!({ "FFlagDebugGraphicsPreferVulkan": false })), (1, Default::default()));
        assert_eq!(import(vulkan(), json!({ "FFlagDebugGraphicsPreferOpenGL": false })), (1, vulkan()));
        // A custom flag that had been above the switch makes way for it.
        let both = json!({ "FFlagDebugGraphicsPreferVulkan": true });
        assert_eq!(import(custom(both.clone()), both), (1, vulkan()));
        // No switch gives quality 3, so neither of the two is in effect.
        let sharp = json!({ "DFFlagTextureQualityOverrideEnabled": true, "DFIntTextureQualityOverride": 3, "FFlagMine": true });
        assert_eq!(import(Default::default(), sharp.clone()), (1, custom(json!({ "FFlagMine": true }))));
        assert!(!*import(max_fps(), sharp).1.switch(Switch::Textures));
        // What the user had put above a switch by hand is still theirs.
        let above = custom(json!({ "FIntRenderShadowIntensity": 50, "DFIntTaskSchedulerTargetFps": 30 }));
        let by_hand = FastFlagsConfig { custom_flags: above.custom_flags, ..with(&[Switch::Shadows]) };
        assert_eq!(import(by_hand.clone(), json!(wanted(&by_hand, None))), (2, by_hand));
    }

    #[test]
    fn exported_text_is_sorted_and_easy_to_read() {
        assert_eq!(export_effective_flags_json(&FastFlagsConfig::default(), None), "{}");
        let cfg = FastFlagsConfig { renderer: Renderer::Vulkan, ..custom(json!({ " Zed ": 1, "Abc": "x" })) };
        let want = "{\n  \"Abc\": \"x\",\n  \"DFIntTaskSchedulerTargetFps\": 60,\n  \"FFlagDebugGraphicsPreferVulkan\": true,\n  \"Zed\": 1\n}";
        assert_eq!(export_effective_flags_json(&cfg, Some(60)), want);
    }
}
