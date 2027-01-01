// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! FastFlags: switches inside Roblox, as ready-made choices and by name.

use eframe::egui::{
    text::LayoutJob, Align, ComboBox, FontId, Key, Label, Layout, RichText, ScrollArea, TextEdit,
    TextFormat, TextStyle, Ui,
};
use serde_json::Value;

use super::{card, heading, in_demo, row, rule};
use crate::app::DxmApp;
use crate::fastflags::{
    export_effective_flags_json, format_flag_value, import_custom_flags_json, parse_flag_value, save_fastflags,
    sync_client_fastflags, FastFlagsConfig, Lighting, Renderer, Switch,
};
use crate::roblox_process::find_player;
use crate::theme::{pal, RED};
use crate::types::Action;
use crate::ui::widgets::{at_end, headed, hint, text_box, toggle};

pub(super) fn show(app: &mut DxmApp, ui: &mut Ui, _: &mut Vec<Action>) {
    let before = app.fastflags.clone();
    let mut news = None;
    card(ui, |ui| {
        let flags = &mut app.fastflags;
        heading(ui, "FastFlags", |ui| {
            if ui.button("Reset").on_hover_text("Back to what Roblox does by itself. Your custom flags go too.").clicked() {
                *flags = FastFlagsConfig::default();
            }
            if ui.button("Quality").clicked() {
                flags.choose_looks();
            }
            if ui.button("Max FPS").clicked() {
                flags.choose_speed();
            }
        });
        ui.add_space(8.0);
        choices(ui, flags);
        hint(ui, "Roblox reads all of this when it starts, so a game that is open keeps what it has.");
        rule(ui);
        headed(ui, "Custom Flags", 14.0, |ui| {
            if ui.button(if app.ff_json_open { "Hide JSON" } else { "JSON" }).clicked() {
                app.ff_json_open ^= true;
                if app.ff_json_open && app.ff_json_buf.trim().is_empty() {
                    app.ff_json_buf = export_effective_flags_json(&app.fastflags, app.settings.fps);
                }
            }
        });
        ui.add_space(4.0);
        add_by_hand(app, ui);
        list(ui, &mut app.fastflags);
        if app.ff_json_open {
            news = json_box(app, ui);
        }
        if let Some(error) = &app.ff_err {
            ui.label(RichText::new(error).color(RED));
        }
    });
    if app.fastflags != before {
        put_to_use(app, &before);
    }
    if let Some(news) = news {
        app.status = news;
    }
}

/// Saves the flags and gives them to Roblox.
fn put_to_use(app: &mut DxmApp, before: &FastFlagsConfig) {
    if let Err(why) = save_fastflags(&app.fastflags) {
        app.ff_err = Some(format!("fastflags.json could not be written: {why}"));
        return;
    }
    if in_demo(app) {
        return;
    }
    app.player_path = find_player();
    app.ff_err = sync_client_fastflags(&app.fastflags, app.settings.fps, &removed(before, &app.fastflags)).err();
    if app.ff_err.is_none() {
        app.status = "FastFlags saved. Roblox uses them from its next start.".to_owned();
    }
}

/// Custom flags that are gone. Roblox's own file still has them, and would keep them for good.
fn removed<'a>(before: &'a FastFlagsConfig, now: &FastFlagsConfig) -> Vec<&'a str> {
    before.custom_flags.keys().filter(|name| !now.custom_flags.contains_key(*name)).map(String::as_str).collect()
}

fn choices(ui: &mut Ui, f: &mut FastFlagsConfig) {
    row(ui, 31.0, 10.0, |ui| {
        ui.label("Renderer:");
        ComboBox::from_id_salt("renderer").selected_text(f.renderer.label()).show_ui(ui, |ui| {
            for mode in Renderer::ALL {
                ui.selectable_value(&mut f.renderer, mode, mode.label());
            }
        });
        ui.add_space(12.0);
        ui.label("Lighting:");
        ComboBox::from_id_salt("lighting").selected_text(f.lighting.label()).show_ui(ui, |ui| {
            for mode in Lighting::ALL {
                ui.selectable_value(&mut f.lighting, mode, mode.label());
            }
        });
    });
    ui.add_space(6.0);
    for switch in Switch::ALL {
        toggle(ui, f.switch(switch), switch.label());
    }
}

fn add_by_hand(app: &mut DxmApp, ui: &mut Ui) {
    row(ui, 34.0, 10.0, |ui| {
        let name = text_box(ui, &mut app.ff_new_key, "FFlag name", 230.0);
        let value = text_box(ui, &mut app.ff_new_val, "Value", 120.0);
        let enter = (name.lost_focus() || value.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter));
        if !ui.button("Add").clicked() && !enter {
            return;
        }
        match flag(&app.ff_new_key, &app.ff_new_val) {
            Some((name, value)) => {
                app.fastflags.custom_flags.insert(name, value);
                app.ff_new_key.clear();
                app.ff_new_val.clear();
                app.ff_err = None;
            }
            None => app.ff_err = Some("The flag needs a name".to_owned()),
        }
        if enter {
            // The next one can be typed right away.
            name.request_focus();
        }
    });
}

/// A flag without a value is switched on.
fn flag(name: &str, value: &str) -> Option<(String, Value)> {
    let name = name.trim();
    let value = if value.trim().is_empty() { Value::Bool(true) } else { parse_flag_value(value) };
    (!name.is_empty()).then(|| (name.to_owned(), value))
}

fn list(ui: &mut Ui, f: &mut FastFlagsConfig) {
    let p = pal(ui);
    f.custom_flags.retain(|name, value| {
        let keep = ui.horizontal(|ui| {
            at_end(ui, |ui| {
                let remove = ui.button(RichText::new("Remove").size(11.0).color(RED)).on_hover_text(format!("Removes {name}"));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let mono = FontId::monospace(12.0);
                    let mut text = LayoutJob::simple_singleline(name.clone(), mono.clone(), p.text);
                    text.append(&format!(" = {}", format_flag_value(value)), 0.0, TextFormat::simple(mono, p.muted));
                    ui.add(Label::new(text).truncate());
                });
                !remove.clicked()
            })
        });
        keep.inner
    });
}

/// The flags as text, to take them along or to bring some in. Returns news for the status line.
fn json_box(app: &mut DxmApp, ui: &mut Ui) -> Option<String> {
    let mut news = None;
    ScrollArea::vertical().id_salt("flags-json").max_height(130.0).show(ui, |ui| {
        let text = TextEdit::multiline(&mut app.ff_json_buf).font(TextStyle::Monospace);
        ui.add(text.desired_rows(6).desired_width(f32::INFINITY));
    });
    row(ui, 31.0, 10.0, |ui| {
        let fps = app.settings.fps;
        if ui.button("Import JSON").on_hover_text("Adds the flags above to yours").clicked() {
            let taken = import_custom_flags_json(&app.ff_json_buf, &mut app.fastflags);
            news = taken.as_ref().ok().map(|n| imported(*n));
            app.ff_err = taken.err();
        }
        if ui.button("Load Current").clicked() {
            app.ff_json_buf = export_effective_flags_json(&app.fastflags, fps);
            app.ff_err = None;
        }
        if ui.button("Copy").on_hover_text("Copies the flags in use, not the text above").clicked() {
            ui.ctx().copy_text(export_effective_flags_json(&app.fastflags, fps));
            news = Some("Your FastFlags are on the clipboard".to_owned());
        }
    });
    news
}

fn imported(n: usize) -> String {
    match n {
        1 => "1 flag imported".to_owned(),
        n => format!("{n} flags imported"),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn with(names: &[&str]) -> FastFlagsConfig {
        let custom_flags = names.iter().map(|n| (n.to_string(), json!(true))).collect();
        FastFlagsConfig { custom_flags, ..Default::default() }
    }

    #[test]
    fn flags_that_are_gone_are_named() {
        assert_eq!(removed(&with(&["A", "B", "C"]), &with(&["B", "D"])), ["A", "C"]);
        assert_eq!(removed(&with(&["A", "B"]), &FastFlagsConfig::default()), ["A", "B"]);
        assert!(removed(&with(&["A"]), &with(&["A"])).is_empty());
    }

    #[test]
    fn a_flag_needs_a_name_but_no_value() {
        assert_eq!(flag(" FFlagX ", "  "), Some(("FFlagX".to_owned(), json!(true))));
        assert_eq!((flag("", ""), flag("   ", "")), (None, None));
    }

    #[test]
    fn a_flag_gets_the_value_that_was_typed() {
        assert_eq!(flag("FIntX", " 3 ").map(|f| f.1), Some(json!(3)));
    }

    #[test]
    fn the_number_of_flags_reads_well() {
        assert_eq!((imported(1).as_str(), imported(12).as_str()), ("1 flag imported", "12 flags imported"));
    }
}
