// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Inter and Noto Sans Thai from the program itself, and Windows' own fonts for everything else.

use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use std::{env, fs};

use eframe::egui::{
    self, epaint::text::{HintingTarget, SmoothHinting}, FontData, FontDefinitions, FontFamily, FontId, FontTweak,
};

/// The in-game overlay hands these bytes to Windows as well.
pub static INTER_SEMIBOLD: &[u8] = include_bytes!("../../assets/fonts/Inter-SemiBold.ttf");

static BOLD: LazyLock<FontFamily> = LazyLock::new(|| FontFamily::Name("Bold".into()));

pub fn bold(size: f32) -> FontId {
    FontId::new(size, BOLD.clone())
}

/// A few megabytes, so this belongs on a worker thread. A font that can't be read is left out.
pub fn read_system_fonts() -> Vec<(&'static str, Vec<u8>)> {
    let windows = env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    // The embedded Inter has little more than basic Latin; these bring Cyrillic, Greek and arrows.
    ["segoeui", "seguisym"]
        .into_iter()
        .filter_map(|name| Some((name, fs::read(windows.join(format!(r"Fonts\{name}.ttf"))).ok()?)))
        .collect()
}

/// Has to come before the first text: egui panics over a family it doesn't know.
pub fn install_fonts(ctx: &egui::Context, system: Vec<(&'static str, Vec<u8>)>) {
    ctx.set_fonts(definitions(system));
}

/// A character comes from the first font of its family that has it.
fn definitions(system: Vec<(&'static str, Vec<u8>)>) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let last = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut add = |name: &str, font: FontData| {
        fonts.font_data.insert(name.to_owned(), Arc::new(font.tweak(crisp())));
        name.to_owned()
    };
    let embedded = [
        (FontFamily::Proportional, [
            add("Inter", FontData::from_static(include_bytes!("../../assets/fonts/Inter-Regular.ttf"))),
            add("Thai", FontData::from_static(include_bytes!("../../assets/fonts/NotoSansThai-Regular.ttf"))),
        ]),
        (BOLD.clone(), [
            add("Inter SemiBold", FontData::from_static(INTER_SEMIBOLD)),
            add("Thai SemiBold", FontData::from_static(include_bytes!("../../assets/fonts/NotoSansThai-SemiBold.ttf"))),
        ]),
    ];
    let mut shared: Vec<String> = system.into_iter().map(|(name, font)| add(name, FontData::from_owned(font))).collect();
    shared.extend(last);
    for (family, own) in embedded {
        fonts.families.insert(family, own.into_iter().chain(shared.iter().cloned()).collect());
    }
    fonts
}

/// Snaps letters to whole pixels. egui's own choice is blurry for small text at 100 % scale.
fn crisp() -> FontTweak {
    FontTweak {
        hinting: Some(true),
        hinting_target: HintingTarget::Smooth(SmoothHinting {
            light: false,
            symmetric_rendering: false,
            preserve_linear_metrics: false,
        }),
        subpixel_binning: Some(false),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_family_asks_our_fonts_first_then_windows_then_egui() {
        let egui_own = FontDefinitions::default().families[&FontFamily::Proportional].clone();
        let f = definitions(vec![("segoeui", INTER_SEMIBOLD.to_vec()), ("seguisym", INTER_SEMIBOLD.to_vec())]);
        for (family, own) in [(FontFamily::Proportional, ["Inter", "Thai"]), (BOLD.clone(), ["Inter SemiBold", "Thai SemiBold"])] {
            let list = &f.families[&family];
            assert_eq!(list[..4], [own[0], own[1], "segoeui", "seguisym"]);
            assert_eq!(list[4..], egui_own);
            assert!(list[..4].iter().all(|name| f.font_data[name].tweak == crisp()));
        }
        assert_eq!(f.families[&FontFamily::Monospace], FontDefinitions::default().families[&FontFamily::Monospace]);
    }

    #[test]
    fn latin_and_thai_need_nothing_from_windows() {
        let ctx = egui::Context::default();
        install_fonts(&ctx, Vec::new());
        let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.label(egui::RichText::new("Bold ตัวหนา").font(bold(13.0)));
            ui.ctx().fonts_mut(|f| {
                for font in [FontId::proportional(14.0), bold(14.0)] {
                    assert!(f.has_glyphs(&font, "DXMproject 0123 ภาษาไทยกี่ชั้น"), "{font:?}");
                }
            });
        });
        frame.textures_delta.clear();
    }
}
