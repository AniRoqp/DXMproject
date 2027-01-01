// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! `settings.json`: every setting under its own name, in a form people can read and edit.
//!
//! Each one is judged alone. What is missing or makes no sense gets its default and doesn't
//! disturb the others.

use std::path::PathBuf;

use serde_json::{json, Value};

use super::files::{data_dir, read_text, replace};
use crate::layout::Layout;
use crate::overlay::OverlayConfig;
use crate::servers::ServerConfig;
use crate::studio::StudioConfig;
use crate::types::{Limits, Rgb, Saved, Settings, Style};

/// Counts redesigns. Colours picked for another design don't fit this one, so they start over.
const LOOK: u64 = 2;

/// Every setting by its name in the file, which stays the same however the program sorts them. Both
/// directions are made from this one list, and a test fails if a setting is missing here.
macro_rules! settings {
    (style: $($look:literal: $($part:ident).+;)+ the rest: $($name:literal: $($other:ident).+;)+) => {
        fn to_json(s: &Settings) -> Value {
            let mut file = json!({ "look": LOOK });
            $(file[$look] = s.style.$($part).+.write();)+
            $(file[$name] = s.$($other).+.write();)+
            file
        }

        fn from_json(v: &Value) -> Settings {
            let mut s = Settings::default();
            let look = if v["look"] == LOOK { v } else { &Value::Null };
            $(take(&mut s.style.$($part).+, &look[$look]);)+
            $(take(&mut s.$($other).+, &v[$name]);)+
            within_limits(s)
        }
    };
}

settings! {
    style:
        "dark": dark;
        "bg_mode": back.shows;
        "bg_color": back.color;
        "bg_wallpaper": back.picture;
        "bg_overlay": back.dim;
        "glass_edition": frost.on;
        "glass_opacity": frost.opacity;
        "glass_highlight": frost.light;
        "corner_roundness": radius;
        "borders_color": lines.all;
        "profile_color": lines.profile;
        "friends_color": lines.friends;
        "games_border_color": lines.games;
        "text_border_color": lines.fields;
        "text_mode": text;
    the rest:
        "layout": layout;
        "native_frame": native_frame;
        "notifications_silent": silent;
        "auto_check_updates": check_updates;
        "tray_enabled": tray.on;
        "tray_minimize_on_close": tray.close_hides;
        "start_with_windows": startup.with_windows;
        "start_minimized_to_tray": startup.hidden;
        "ram_limit_mb": limits.ram_mb;
        "cpu_limit_pct": limits.cpu_percent;
        "discord_rpc_enabled": discord.on;
        "discord_rpc_show_idle": discord.when_idle;
        "discord_rpc_app_id": discord.app_id;
        "target_fps": fps;
        "auto_close_roblox": close_roblox;
        "overlay": overlay;
        "servers": servers;
        "studio": studio;
        "avatar_stack": avatar.stack;
        "avatar_autosave": avatar.autosave;
        "robux_currency": currency;
}

/// Leaves the setting alone if the file says nothing useful about it.
fn take<T: Stored>(setting: &mut T, v: &Value) {
    if let Some(stored) = T::read(v) {
        *setting = stored;
    }
}

/// The file may have been edited by hand, so it can say things the program has no use for.
fn within_limits(mut s: Settings) -> Settings {
    let Style { back, frost, radius, .. } = &mut s.style;
    back.dim = back.dim.clamp(0.0, 0.85);
    frost.opacity = frost.opacity.clamp(0.20, 0.92);
    frost.light = frost.light.clamp(0.0, 1.0);
    *radius = (*radius).clamp(6, 28);
    s.limits = Limits {
        ram_mb: s.limits.ram_mb.map(|mb| mb.clamp(128, 4096)),
        cpu_percent: s.limits.cpu_percent.filter(|percent| *percent < 100).map(|percent| percent.max(10)),
    };
    for text in [&mut back.picture, &mut s.discord.app_id] {
        *text = text.trim().to_owned();
    }
    if s.currency.len() != 3 {
        s.currency.clear();
    }
    s
}

/// A value the way it is written in the file. Reading gives `None` if it is something else.
trait Stored: Sized {
    fn read(v: &Value) -> Option<Self>;
    fn write(&self) -> Value;
}

macro_rules! stored {
    ($($kind:ty: $read:expr, $write:expr;)+) => {$(
        impl Stored for $kind {
            fn read(v: &Value) -> Option<Self> {
                let read: fn(&Value) -> Option<Self> = $read;
                read(v)
            }

            fn write(&self) -> Value {
                let write: fn(&Self) -> Value = $write;
                write(self)
            }
        }
    )+};
}

stored! {
    bool: Value::as_bool, |on| json!(on);
    String: |v| v.as_str().map(str::to_owned), |text| json!(text);
    u8: |v| v.as_u64()?.try_into().ok(), |n| json!(n);
    u32: |v| v.as_u64()?.try_into().ok(), |n| json!(n);
    f32: |v| v.as_f64().map(|n| n as f32), |n| json!(n);
    Rgb: color, |rgb| json!(rgb);
    // These check themselves, and take `null` for "nothing saved".
    OverlayConfig: |v| Some(Self::from_json(v)), |c| c.to_json();
    ServerConfig: |v| Some(Self::from_json(v)), |c| c.to_json();
    StudioConfig: |v| Some(Self::from_json(v)), |c| c.to_json();
    Layout: |v| Some(Self::from_json(v)), |c| c.to_json();
}

impl<T: Saved> Stored for T {
    fn read(v: &Value) -> Option<Self> {
        T::from_saved(v)
    }

    fn write(&self) -> Value {
        self.saved().into()
    }
}

/// `null` is what a setting looks like that isn't made.
impl<T: Stored> Stored for Option<T> {
    fn read(v: &Value) -> Option<Self> {
        T::read(v).map(Some)
    }

    fn write(&self) -> Value {
        self.as_ref().map_or(Value::Null, T::write)
    }
}

fn color(v: &Value) -> Option<Rgb> {
    let [r, g, b] = v.as_array()?.as_slice() else { return None };
    let part = |v: &Value| v.as_u64().map(|n| n.min(255) as u8);
    Some([part(r)?, part(g)?, part(b)?])
}

fn file() -> PathBuf {
    data_dir().join("settings.json")
}

fn from_text(text: &str) -> Settings {
    from_json(&serde_json::from_str(text).unwrap_or_default())
}

fn to_text(s: &Settings) -> String {
    format!("{:#}", to_json(s))
}

/// Always gives something to work with, and never writes.
pub fn load_settings() -> Settings {
    from_text(&read_text(&file()).unwrap_or_default())
}

/// Quick enough for every frame of a slider movement, so a power cut may cost the last change.
pub fn save_settings(s: &Settings) {
    let _ = replace(&file(), to_text(s).as_bytes(), false);
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;

    use super::*;
    use crate::layout::{Block, LinkButton};
    use crate::overlay::Spot;
    use crate::servers::SortBy;
    use crate::types::{AvatarSettings, Backdrop, Background, DiscordSettings, Frost, Lines, Startup, TextColor, TraySettings};

    /// Somebody who has changed every single setting.
    fn changed() -> Settings {
        let mut layout = Layout { name: "Base".to_owned(), ..Layout::default() };
        // Blocks are numbered from the top when a layout is read, so this one is made that way.
        layout.home.push(layout.home[0].clone());
        layout.home.rotate_right(1);
        for (item, id) in layout.home.iter_mut().zip(1..) {
            item.id = id;
        }
        let buttons = vec![LinkButton { label: "Bio".to_owned(), target: "https://aniroqp.pages.dev/".to_owned() }];
        layout.home[0].block = Block::Links { title: "ลิงก์".to_owned(), buttons };
        layout.tabs[1].shown = false;
        let style = Style {
            dark: false,
            back: Backdrop { shows: Background::Picture, color: [1, 2, 3], picture: r"C:\รูป\a b.png".to_owned(), dim: 0.3 },
            frost: Frost { on: true, opacity: 0.9, light: 0.1 },
            radius: 7,
            lines: Lines {
                all: Some([0, 0, 0]),
                profile: Some([255, 255, 255]),
                friends: Some([10, 20, 30]),
                games: Some([40, 50, 60]),
                fields: Some([70, 80, 90]),
            },
            text: TextColor::Green,
        };
        // No `..` in here: a new setting has to be added, and then saving it is put to the test.
        Settings {
            style,
            layout,
            native_frame: true,
            silent: true,
            check_updates: false,
            tray: TraySettings { on: false, close_hides: false },
            startup: Startup { with_windows: true, hidden: false },
            limits: Limits { ram_mb: Some(256), cpu_percent: Some(50) },
            discord: DiscordSettings { on: false, when_idle: false, app_id: "1234567890".to_owned() },
            fps: Some(144),
            close_roblox: false,
            overlay: OverlayConfig { on: false, spot: Spot::BottomLeft, studio: true, ..Default::default() },
            servers: ServerConfig { sort: SortBy::Fps, scan: 60, min_fps: 0, ..Default::default() },
            studio: StudioConfig { fastflags: true, discord: false },
            avatar: AvatarSettings { stack: false, autosave: false },
            currency: "THB".to_owned(),
        }
    }

    fn keys(v: &Value) -> BTreeSet<&str> {
        v.as_object().unwrap().keys().map(String::as_str).collect()
    }

    /// What `line` alone gives, in a file of this design.
    fn with(line: &str) -> Settings {
        from_text(&format!(r#"{{"look":2,{line}}}"#))
    }

    #[test]
    fn every_setting_survives_saving() {
        let (own, usual) = (to_json(&changed()), to_json(&Settings::default()));
        for key in keys(&own).into_iter().filter(|key| *key != "look") {
            assert_ne!(own[key], usual[key], "{key} is not put to the test, change it in `changed`");
        }
        assert_eq!(from_text(&to_text(&changed())), changed());
        assert_eq!(from_text(&to_text(&Settings::default())), Settings::default());
    }

    #[test]
    fn the_file_has_exactly_these_keys() {
        let expected = [
            "look", "dark", "bg_mode", "bg_color", "bg_wallpaper", "bg_overlay", "text_mode", "borders_color",
            "profile_color", "friends_color", "games_border_color", "text_border_color", "target_fps", "ram_limit_mb",
            "cpu_limit_pct", "glass_edition", "glass_opacity", "glass_highlight", "corner_roundness",
            "discord_rpc_enabled", "discord_rpc_show_idle", "discord_rpc_app_id", "tray_enabled",
            "tray_minimize_on_close", "start_with_windows", "start_minimized_to_tray", "auto_close_roblox",
            "notifications_silent", "auto_check_updates", "overlay", "avatar_stack", "avatar_autosave", "servers",
            "studio", "robux_currency", "layout", "native_frame",
        ];
        for s in [Settings::default(), changed()] {
            assert_eq!(keys(&to_json(&s)), BTreeSet::from(expected));
        }
        let text = to_text(&changed());
        assert!(text.starts_with("{\n  \""), "people read it: {text}");
    }

    #[test]
    fn a_key_that_is_missing_or_wrong_only_loses_itself() {
        let (own, usual) = (to_json(&changed()), to_json(&Settings::default()));
        for key in keys(&own).into_iter().filter(|key| *key != "look") {
            let mut expected = own.clone();
            expected[key] = usual[key].clone();

            let mut missing = own.clone();
            missing.as_object_mut().unwrap().remove(key);
            assert_eq!(to_json(&from_json(&missing)), expected, "{key} is missing");

            for wrong in [Value::Null, json!([true]), json!({ "a": 1 })] {
                let mut file = own.clone();
                file[key] = wrong.clone();
                assert_eq!(to_json(&from_json(&file)), expected, "{key} is {wrong}");
            }
        }
    }

    #[test]
    fn a_file_that_is_no_use_gives_the_defaults() {
        for text in ["", "not json", "[]", "7", "null", "\"look\"", "{}", r#"{"look":2}"#, r#"{"look":2,"#] {
            assert_eq!(from_text(text), Settings::default(), "{text}");
        }
    }

    #[test]
    fn whole_numbers_are_held_to_what_makes_sense() {
        let radius = |n: &str| with(&format!(r#""corner_roundness":{n}"#)).style.radius;
        assert_eq!(["0", "3", "6", "20", "28", "200", "255"].map(radius), [6, 6, 6, 20, 28, 28, 28]);
        assert_eq!(["256", "999", "-1", "7.0", "\"7\""].map(radius), [24; 5]);

        let ram = |n: &str| with(&format!(r#""ram_limit_mb":{n}"#)).limits.ram_mb;
        assert_eq!(["0", "64", "512", "9000", "4294967295"].map(ram), [128, 128, 512, 4096, 4096].map(Some));
        assert_eq!(["4294967296", "-1", "512.0", "\"512\"", "null"].map(ram), [None; 5]);

        let cpu = |n: &str| with(&format!(r#""cpu_limit_pct":{n}"#)).limits.cpu_percent;
        assert_eq!(["0", "5", "10", "50", "99"].map(cpu), [10, 10, 10, 50, 99].map(Some));
        assert_eq!(["100", "255", "256", "300", "50.0", "null"].map(cpu), [None; 6]);

        let fps = |n: &str| with(&format!(r#""target_fps":{n}"#)).fps;
        assert_eq!(["0", "144", "4294967295"].map(fps), [0, 144, u32::MAX].map(Some));
        assert_eq!(["4294967296", "144.5", "60.0", "-1", "\"60\"", "null"].map(fps), [None; 6]);
    }

    #[test]
    fn fractions_are_held_to_what_makes_sense() {
        let dim = |n: &str| with(&format!(r#""bg_overlay":{n}"#)).style.back.dim;
        assert_eq!(["3", "1e300", "0.85", "0.3", "0", "-1"].map(dim), [0.85, 0.85, 0.85, 0.3, 0.0, 0.0]);
        assert_eq!(["0.42", "0.41999998688697815", "\"0.5\"", "true"].map(dim), [0.42; 4]);

        let opacity = |n: &str| with(&format!(r#""glass_opacity":{n}"#)).style.frost.opacity;
        assert_eq!(["5", "0.5", "0", "null"].map(opacity), [0.92, 0.5, 0.20, 0.56]);
        let highlight = |n: &str| with(&format!(r#""glass_highlight":{n}"#)).style.frost.light;
        assert_eq!(["5", "1", "0.5", "-1", "null"].map(highlight), [1.0, 1.0, 0.5, 0.0, 0.72]);
    }

    #[test]
    fn colors_have_three_parts() {
        for (given, expected) in [
            ("[300,0,5]", Some([255, 0, 5])),
            ("[1,2,3]", Some([1, 2, 3])),
            ("[1,2]", None),
            ("[1,2,3,4]", None),
            ("[1,2,-3]", None),
            ("[1,2,3.0]", None),
            ("[1,2,\"3\"]", None),
            ("\"#010203\"", None),
        ] {
            let s = with(&format!(r#""bg_color":{given},"borders_color":{given}"#)).style;
            assert_eq!((s.back.color, s.lines.all), (expected.unwrap_or([22, 30, 46]), expected), "{given}");
        }
    }

    #[test]
    fn words_and_texts_are_understood() {
        for (word, bg, text) in [
            ("default", Background::Waves, TextColor::Auto),
            ("color", Background::Color, TextColor::Auto),
            ("wallpaper", Background::Picture, TextColor::Auto),
            ("auto", Background::Waves, TextColor::Auto),
            ("white", Background::Waves, TextColor::White),
            ("green", Background::Waves, TextColor::Green),
            ("dark", Background::Waves, TextColor::Dark),
            ("Dark", Background::Waves, TextColor::Auto),
        ] {
            let s = with(&format!(r#""bg_mode":"{word}","text_mode":"{word}""#)).style;
            assert_eq!((s.back.shows, s.text), (bg, text), "{word}");
        }
        for (given, expected) in [("THB", "THB"), ("thb", "thb"), ("baht", ""), ("", ""), ("฿", "฿")] {
            assert_eq!(with(&format!(r#""robux_currency":"{given}""#)).currency, expected);
        }
        assert_eq!(with(r#""discord_rpc_app_id":" 123 ""#).discord.app_id, "123");
        assert_eq!(with(r#""bg_wallpaper":" C:\\a b.png ""#).style.back.picture, r"C:\a b.png");
        assert!(with(r#""dark":"no""#).style.dark);
    }

    #[test]
    fn another_design_loses_its_look_and_nothing_else() {
        let expected = Settings { style: Style::default(), ..changed() };
        for look in [json!(1), json!(3), json!(2.0), json!("2"), Value::Null] {
            let mut file = to_json(&changed());
            file["look"] = look.clone();
            assert_eq!(from_json(&file), expected, "{look}");
        }

        let s = from_text(r#"{"dark":false,"bg_mode":"color","target_fps":60}"#);
        assert_eq!(s, Settings { fps: Some(60), ..Settings::default() });
    }

    #[test]
    fn a_file_of_the_first_version_loads() {
        let text = r#"{
          "auto_check_updates": true, "auto_close_roblox": false, "avatar_autosave": true, "avatar_stack": true,
          "bg_color": [12, 14, 20], "bg_mode": "color", "bg_overlay": 0.41999998688697815, "bg_wallpaper": "",
          "borders_color": null, "corner_roundness": 20, "cpu_limit_pct": null, "dark": true,
          "discord_rpc_app_id": "", "discord_rpc_enabled": true, "discord_rpc_show_idle": false,
          "friends_color": [90, 160, 255], "games_border_color": null, "glass_edition": false,
          "glass_highlight": 0.7200000286102295, "glass_opacity": 0.5600000023841858,
          "layout": { "name": "DXMproject", "tabs": [], "home": [] }, "look": 2, "native_frame": false,
          "notifications_silent": false, "overlay": { "on": true, "spot": "top_right" }, "profile_color": null,
          "ram_limit_mb": 512, "robux_currency": "THB", "servers": { "sort": 2 }, "start_minimized_to_tray": true,
          "start_with_windows": false, "target_fps": 240, "text_border_color": null, "text_mode": "auto",
          "tray_enabled": true, "tray_minimize_on_close": true
        }"#;
        let mut expected = Settings {
            close_roblox: false,
            currency: "THB".to_owned(),
            fps: Some(240),
            limits: Limits { ram_mb: Some(512), cpu_percent: None },
            overlay: OverlayConfig { spot: Spot::TopRight, ..Default::default() },
            servers: ServerConfig { sort: SortBy::Emptiest, ..Default::default() },
            ..Settings::default()
        };
        expected.discord.when_idle = false;
        expected.style.back = Backdrop { shows: Background::Color, color: [12, 14, 20], ..Default::default() };
        expected.style.lines.friends = Some([90, 160, 255]);
        expected.style.radius = 20;
        assert_eq!(from_text(text), expected);
    }

    #[test]
    fn settings_are_kept_on_disk() {
        assert_eq!(load_settings(), Settings::default());
        assert!(!file().exists(), "loading never writes");
        save_settings(&changed());
        assert_eq!(load_settings(), changed());
        for broken in [&b"{\"look\":2,\"dark\":fal"[..], &[0xff, 0xfe, 0x7b]] {
            fs::write(file(), broken).unwrap();
            assert_eq!(load_settings(), Settings::default());
            assert_eq!(fs::read(file()).unwrap(), broken, "left alone");
        }
        fs::remove_file(file()).unwrap();
    }
}
