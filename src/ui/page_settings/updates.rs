// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! New versions of DXMproject itself.

use eframe::egui::{Align, Button, Frame, Label, Layout, ProgressBar, RichText, ScrollArea, Stroke, Ui};

use super::{badge, card, heading, in_demo, small_button};
use crate::app::{DxmApp, Patch};
use crate::auth::save_settings;
use crate::theme::{bold, pal, GREEN, ORANGE};
use crate::types::Action;
use crate::ui::widgets::{at_end, hint, muted, pill, toggle, Fill};
use crate::updater::{releases_url, Release, Way};

pub(super) fn show(app: &mut DxmApp, ui: &mut Ui, acts: &mut Vec<Action>) {
    let mut update = None;
    card(ui, |ui| {
        heading(ui, "DXMproject Updates", |ui| {
            if ui.button("Releases").clicked() {
                acts.extend(releases_url().map(Action::OpenUrl));
            }
            let (checking, loading) = (app.update.checking, app.update.loading.is_some());
            let label = if checking { "Checking..." } else { "Check for Updates" };
            if ui.add_enabled(!checking && !loading, Button::new(label)).clicked() {
                app.check_app_updates(true);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                badge(ui, concat!("v", env!("CARGO_PKG_VERSION")), 11.0, pal(ui).muted, false);
            });
        });
        ui.add_space(4.0);
        hint(
            ui,
            "Updates are the releases of this project on GitHub. A download has to match the checksum GitHub names for \
             it, and it is never installed without you pressing the button."
                .to_owned(),
        );
        ui.add_space(6.0);
        if toggle(ui, &mut app.settings.check_updates, "Tell me within 10 minutes when a new version is out").changed() {
            save_settings(&app.settings);
            app.status = match app.settings.check_updates {
                true => "You will hear about new versions",
                false => "No more looking for new versions. The button still does.",
            }
            .to_owned();
        }

        if let Some(loading) = &app.update.loading {
            let (done, total) = loading.now();
            let (share, text) = progress(done, total);
            ui.add_space(4.0);
            ui.add(ProgressBar::new(share).text(text));
        } else if let Some(release) = &app.update.newer {
            ui.add_space(4.0);
            update = news(ui, release, app.update.patched(release));
        } else if let Some(Ok(text)) = &app.update.outcome {
            ui.label(muted(ui, text, 12.0));
        }
        if let Some(error) = app.update.error() {
            ui.add_space(4.0);
            ui.label(RichText::new(error).size(12.0).color(ORANGE));
            if let Some(release) = &app.update.newer
                && pill(ui, None, "Download in Browser", Fill::Glass, 28.0).clicked()
            {
                acts.push(Action::OpenUrl(release.page.clone()));
            }
        }
    });
    if let Some(restart) = update
        && !in_demo(app)
    {
        app.start_app_update_download(restart);
    }
}

/// The box about a newer version. When its button was pressed: whether the program restarts for it.
fn news(ui: &mut Ui, r: &Release, patch: Option<&Patch>) -> Option<bool> {
    let offer = offer(r, patch);
    let mut pressed = false;
    let first_line = |ui: &mut Ui| {
        ui.label(RichText::new(headline(r, patch.is_some())).font(bold(13.5)).color(GREEN));
        if let Some(size) = size(r).filter(|_| patch.is_none()) {
            ui.label(muted(ui, size, 11.5));
        }
        let Some(o) = &offer else { return };
        at_end(ui, |ui| {
            let button = match patch {
                Some(_) => pill(ui, None, &o.label, Fill::Glass, 28.0),
                None => small_button(ui, &o.label, 12.0, true),
            };
            pressed = button.on_hover_text(o.about).clicked();
        });
    };
    let edge = Stroke::new(1.0, GREEN.gamma_multiply(0.5));
    Frame::new().stroke(edge).corner_radius(14).inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(first_line);
        if !r.title.is_empty() && r.title != r.tag {
            ui.label(RichText::new(&r.title).font(bold(12.5)));
        }
        if !r.notes.is_empty() {
            ScrollArea::vertical().id_salt("release-notes").max_height(110.0).auto_shrink([false, true]).show(ui, |ui| {
                ui.add(Label::new(RichText::new(&r.notes).size(12.0)).wrap());
            });
        }
    });
    offer.filter(|_| pressed).map(|o| o.restart)
}

struct Offer {
    label: String,
    about: &'static str,
    restart: bool,
}

/// What can be done about a release. `patch`: it is here already.
fn offer(r: &Release, patch: Option<&Patch>) -> Option<Offer> {
    let v = &r.version;
    let (label, about, restart) = match (r.way, patch) {
        (Way::WithRestart, _) if r.program.is_none() => {
            (format!("Open Release v{v}"), "There is no file to install, so the release opens in your browser", true)
        }
        (Way::WithRestart, _) => {
            (format!("Update v{v}"), "DXMproject closes, downloads the new version and opens again", true)
        }
        (Way::Quietly, None) => {
            (format!("Apply Patch v{v}"), "Loads in the background while DXMproject stays open", false)
        }
        (Way::Quietly, Some(Patch { program: Some(_), .. })) => {
            ("Restart Now".to_owned(), "The rest of the patch is used from the next start on", true)
        }
        (Way::Quietly, Some(_)) => return None,
    };
    Some(Offer { label, about, restart })
}

fn headline(r: &Release, applied: bool) -> String {
    let v = &r.version;
    match r.way {
        _ if applied => format!("You are using patch v{v}"),
        Way::Quietly => format!("Small patch v{v} is here, no restart needed"),
        Way::WithRestart => format!("DXMproject v{v} is here"),
    }
}

/// The file and how large it is, if that is known.
fn size(r: &Release) -> Option<String> {
    let program = r.program.as_ref().filter(|program| program.source.size > 0)?;
    Some(format!("({} · {:.1} MB)", program.name, mb(program.source.size)))
}

/// How full the bar is, from 0 to 1, and the words on it.
fn progress(done: u64, total: u64) -> (f32, String) {
    if total == 0 {
        return (0.0, format!("{:.1} MB downloaded...", mb(done)));
    }
    let done = done.min(total);
    let share = done as f64 / total as f64;
    (share as f32, format!("{:.1} / {:.1} MB ({:.0}%)", mb(done), mb(total), (share * 100.0).floor()))
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updater::{Program, Source};

    /// `bytes`: how large its program is. Without that it has none.
    fn release(way: Way, bytes: Option<u64>) -> Release {
        let source = |size| Source { size, ..Source::default() };
        Release {
            version: "1.2.3".to_owned(),
            tag: "v1.2.3".to_owned(),
            title: String::new(),
            notes: String::new(),
            page: String::new(),
            way,
            program: bytes.map(|size| Program { name: "DXMproject.exe".to_owned(), source: source(size) }),
        }
    }

    #[test]
    fn the_bar_says_how_far_it_is() {
        assert_eq!(progress(0, 0), (0.0, "0.0 MB downloaded...".to_owned()));
        assert_eq!(progress(12_897_485, 0), (0.0, "12.3 MB downloaded...".to_owned()));
        let (share, text) = progress(13_002_342, 47_815_065);
        assert!((share - 0.272).abs() < 0.001);
        assert_eq!(text, "12.4 / 45.6 MB (27%)");
        assert_eq!(progress(3 << 20, 2 << 20), (1.0, "2.0 / 2.0 MB (100%)".to_owned()));
        assert!(progress(999, 1000).1.ends_with("(99%)"), "100% is for when it is done");
    }

    #[test]
    fn every_kind_of_release_has_its_button() {
        use Way::{Quietly, WithRestart};
        let patch = |program: Option<&str>| Some(Patch { version: "1.2.3".into(), program: program.map(Into::into) });
        for (way, bytes, patch, want) in [
            (WithRestart, Some(1), None, Some(("Update v1.2.3", true))),
            (WithRestart, None, None, Some(("Open Release v1.2.3", true))),
            (Quietly, Some(1), None, Some(("Apply Patch v1.2.3", false))),
            (Quietly, None, None, Some(("Apply Patch v1.2.3", false))),
            (Quietly, Some(1), patch(Some("C:\\a.exe")), Some(("Restart Now", true))),
            (Quietly, Some(1), patch(None), None),
        ] {
            let got = offer(&release(way, bytes), patch.as_ref());
            assert_eq!(got.as_ref().map(|o| (o.label.as_str(), o.restart)), want);
        }
    }

    #[test]
    fn the_box_names_version_and_size() {
        for (way, applied) in [(Way::WithRestart, false), (Way::Quietly, false), (Way::Quietly, true)] {
            assert!(headline(&release(way, Some(1)), applied).contains("v1.2.3"));
        }
        let size = |bytes| size(&release(Way::WithRestart, bytes));
        assert_eq!(size(Some(47_290_778)).as_deref(), Some("(DXMproject.exe · 45.1 MB)"));
        assert_eq!((size(Some(0)), size(None)), (None, None));
    }
}
