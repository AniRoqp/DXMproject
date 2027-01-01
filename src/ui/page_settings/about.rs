// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Who made DXMproject, what may be done with it, and whose work is in it.

use std::io::Read;
use std::sync::Arc;

use eframe::egui::{self, vec2, FontId, Label, RichText, ScrollArea, TextWrapMode, Vec2};

use super::{badge, card, heading, rule};
use crate::app::DxmApp;
use crate::theme::pal;
use crate::types::Action;
use crate::ui::widgets::{chip, hint};
use crate::updater::RELEASES_REPO;

pub const CREDIT: &str = "© 2027 AniRoqp";
const SITE: &str = "https://aniroqp.pages.dev/";

/// They go wherever the program goes, so they are in it. The last one is half a megabyte of other
/// people's terms, which `build.rs` packs.
const TEXTS: [(&str, &[u8]); 4] = [
    ("License", include_bytes!("../../../LICENSE")),
    ("Credits", include_bytes!("../../../NOTICE")),
    ("Fonts", include_bytes!("../../../assets/fonts/OFL.txt")),
    ("Libraries", include_bytes!(concat!(env!("OUT_DIR"), "/third-party.z"))),
];
const PACKED: usize = TEXTS.len() - 1;
const SIZE: f32 = 11.0;

pub(super) fn show(_: &mut DxmApp, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
    card(ui, |ui| {
        heading(ui, "DXMproject", |ui| {
            if let Some(repo) = RELEASES_REPO
                && ui.button("GitHub").clicked()
            {
                acts.push(Action::OpenUrl(format!("https://github.com/{repo}")));
            }
            if ui.button("aniroqp.pages.dev").clicked() {
                acts.push(Action::OpenUrl(SITE.to_owned()));
            }
            badge(ui, concat!("v", env!("CARGO_PKG_VERSION")), 11.0, pal(ui).muted, false);
        });
        ui.add_space(2.0);
        ui.label(CREDIT);
        hint(
            ui,
            "Free to use for anything noncommercial. It may not be changed, uploaded anywhere else, or passed off as \
             somebody else's. Not affiliated with Roblox Corporation."
                .to_owned(),
        );
        rule(ui);

        let id = ui.scope_id().with("text");
        let mut open: Option<usize> = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
            for (i, (name, _)) in TEXTS.iter().enumerate() {
                if chip(ui, name, open == Some(i)).clicked() {
                    open = (open != Some(i)).then_some(i);
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(id, open));
        match open {
            Some(i) => reader(ui, i),
            None => ui.data_mut(|d| d.remove::<Arc<Page>>(ui.scope_id())),
        }
    });
}

/// A text cut into lines for one width.
struct Page {
    text: usize,
    columns: usize,
    lines: Vec<String>,
}

fn reader(ui: &mut egui::Ui, text: usize) {
    let font = FontId::monospace(SIZE);
    let (glyph, height) = ui.fonts_mut(|f| (f.glyph_width(&font, 'm'), f.row_height(&font)));
    // The scroll bar needs some room too.
    let columns = ((ui.available_width() - 20.0) / glyph).max(20.0) as usize;
    let id = ui.scope_id();
    let known = ui.data(|d| d.get_temp::<Arc<Page>>(id)).filter(|p| (p.text, p.columns) == (text, columns));
    let page = known.unwrap_or_else(|| {
        let page = Arc::new(Page { text, columns, lines: lines(&read(text), columns) });
        ui.data_mut(|d| d.insert_temp(id, page.clone()));
        page
    });

    ui.add_space(8.0);
    let color = pal(ui).muted;
    let area = ScrollArea::vertical().id_salt((text, columns)).max_height(320.0).auto_shrink([false, true]);
    ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
    area.show_rows(ui, height, page.lines.len(), |ui, seen| {
        for line in &page.lines[seen] {
            let line = RichText::new(line).font(font.clone()).color(color);
            ui.add(Label::new(line).wrap_mode(TextWrapMode::Extend));
        }
    });
}

fn read(text: usize) -> String {
    let bytes = TEXTS[text].1;
    if text != PACKED {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let mut all = String::new();
    // `build.rs` packed it, and a test unpacks it.
    let _ = flate2::read::ZlibDecoder::new(bytes).read_to_string(&mut all);
    all
}

/// Breaks long lines between words, or anywhere if a word alone is too long.
fn lines(text: &str, columns: usize) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut rest = line.trim_end();
        while let Some((end, _)) = rest.char_indices().nth(columns) {
            let space = rest[..end].rfind(' ').filter(|at| !rest[..*at].trim().is_empty());
            let cut = if rest[end..].starts_with(' ') { end } else { space.unwrap_or(end) };
            out.push(rest[..cut].trim_end().to_owned());
            rest = rest[cut..].trim_start();
        }
        out.push(rest.to_owned());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_credit_is_in_every_text_that_needs_it() {
        for i in [0, 1] {
            assert!(read(i).contains("Copyright (c) 2027 AniRoqp"), "{}", TEXTS[i].0);
        }
        assert!(read(0).contains("PolyForm Strict License 1.0.0") && read(1).contains("No license is given to remove"));
        assert!(read(2).contains("Noto Sans") || read(2).contains("The Noto Project Authors"));
    }

    #[test]
    fn the_libraries_can_be_unpacked() {
        let all = read(PACKED);
        assert!(all.starts_with("DXMproject.exe contains the libraries below.") && all.contains("egui 0.37"));
        assert!(all.len() > 100_000, "{}", all.len());
    }

    #[test]
    fn long_lines_break_between_words() {
        assert_eq!(lines("one two three\n\nfour", 8), ["one two", "three", "", "four"]);
        assert_eq!(lines("abcdefghij kl", 4), ["abcd", "efgh", "ij", "kl"]);
        assert_eq!(lines("    indented words", 12), ["    indented", "words"]);
        assert_eq!(lines("ก ข ค ง", 3), ["ก ข", "ค ง"]);
        for columns in [20, 60, 110] {
            assert!(lines(&read(PACKED), columns).iter().all(|l| l.chars().count() <= columns));
        }
    }

    /// Whoever takes a file out of here takes the name along, or removes it on purpose.
    #[test]
    fn every_source_file_says_who_wrote_it() {
        let mut folders = vec![std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src"))];
        let mut files = 0;
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                let mut top = text.lines();
                assert_eq!(top.next(), Some("// SPDX-FileCopyrightText: 2027 AniRoqp"), "{}", path.display());
                let license = "// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0";
                assert_eq!(top.next(), Some(license), "{}", path.display());
                files += 1;
            }
        }
        assert!(files > 100, "{files}");
    }
}
