// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Headings, small print, and lines painted at a fixed place.

use std::sync::Arc;

use eframe::egui::{
    pos2, text::{LayoutJob, TextWrapping}, vec2, Align, Align2, Color32, FontId, Galley, Label,
    Layout, Pos2, Rect, RichText, Role, Sense, Ui, Vec2,
};

use super::{lit, named};
use crate::theme::{bold, pal, BLUE};
use crate::ui::icons::{icon as icon_widget, paint_icon, Icon};

/// Free above and below a heading inside a page, on top of the usual spacing.
pub(in crate::ui) const ABOVE_SECTION: f32 = 26.0;
const BELOW_SECTION: f32 = 10.0;

pub fn page_title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(bold(28.0)).color(pal(ui).text));
}

/// A smaller one, with `end` at the other end of its line.
pub fn headed<R>(ui: &mut Ui, text: &str, size: f32, end: impl FnOnce(&mut Ui) -> R) -> R {
    let whole = ui.horizontal(|ui| {
        ui.label(RichText::new(text).font(bold(size)));
        at_end(ui, end)
    });
    whole.inner
}

/// Fills what is left of a line from its right end: what is added first stands last.
pub fn at_end<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.with_layout(Layout::right_to_left(Align::Center), add).inner
}

/// The name of one part of a page.
pub fn section(ui: &mut Ui, text: &str) {
    ui.add_space(ABOVE_SECTION);
    ui.label(RichText::new(text).font(bold(18.0)).color(pal(ui).text));
    ui.add_space(BELOW_SECTION);
}

/// A heading that leads somewhere, with a small arrow behind it. True when it was clicked.
pub fn section_link(ui: &mut Ui, text: &str) -> bool {
    const ARROW: f32 = 18.0;
    ui.add_space(ABOVE_SECTION);
    let font = bold(18.0);
    let high = ui.ctx().fonts_mut(|f| f.row_height(&font));
    let (id, row) = ui.allocate_space(vec2(ui.available_width(), high));
    ui.add_space(BELOW_SECTION);
    if !ui.is_rect_visible(row) {
        return false;
    }
    let p = pal(ui);
    let words = one_line(ui, text, font, p.text, row.width() - ARROW - 2.0);
    let arrow = pos2(row.left() + words.size().x + 2.0 + ARROW * 0.5, row.center().y + 1.0);
    let link = Rect::from_min_max(row.min, pos2(arrow.x + ARROW * 0.5, row.bottom()));
    let resp = named(ui.interact(link, id, Sense::click()), Role::Link, text);
    ui.painter().galley(row.min, words, p.text);
    paint_icon(ui, Icon::Forward, arrow, ARROW, if lit(&resp) { p.text } else { p.muted });
    resp.clicked()
}

/// Words that stay in the background.
pub fn muted(ui: &Ui, text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).size(size).color(pal(ui).muted)
}

/// A remark on one line. What doesn't fit is cut off.
pub fn remark(ui: &mut Ui, text: impl Into<String>) {
    let words = Label::new(muted(ui, text, 12.0));
    ui.add(words.truncate());
}

/// What a control does, in the lines under it.
pub fn hint(ui: &mut Ui, text: impl Into<String>) {
    let words = Label::new(muted(ui, text, 12.5));
    ui.add(words.wrap());
}

/// Text on a single line, cut with an ellipsis where the room ends.
pub(super) fn one_line(ui: &Ui, text: &str, font: FontId, color: Color32, max_w: f32) -> Arc<Galley> {
    // A line break would show up as a box.
    let mut job = LayoutJob::simple_singleline(text.replace(['\n', '\r'], " "), font, color);
    job.wrap = TextWrapping::truncate_at_width(max_w.max(1.0));
    ui.painter().layout_job(job)
}

/// Paints one line with its upper left corner at `at`. Returns how much of `max_w` it took.
pub fn line(ui: &Ui, at: Pos2, text: &str, font: FontId, color: Color32, max_w: f32) -> f32 {
    let words = one_line(ui, text, font, color, max_w);
    let used = words.size().x.min(max_w.max(0.0));
    ui.painter().galley(at, words, color);
    used
}

/// The mark behind a verified name. `whose` is in the words it shows: an account or a creator.
pub fn verified_mark(ui: &mut Ui, whose: &str, size: f32) {
    let (id, spot) = ui.allocate_space(Vec2::splat(size));
    // The icon has air around it, so it is painted a little larger.
    paint_icon(ui, Icon::Verified, spot.center(), size * 1.2, BLUE);
    ui.interact(spot, id, Sense::hover()).on_hover_text(format!("Verified {whose}"));
}

/// How many are waiting, on the corner of an icon.
pub fn count_badge(ui: &Ui, at: Pos2, n: usize, color: Color32) {
    if n > 0 {
        ui.painter().circle_filled(at, 8.0, color);
        ui.painter().text(at, Align2::CENTER_CENTER, badge_text(n), bold(9.5), Color32::from_rgb(20, 14, 4));
    }
}

fn badge_text(n: usize) -> String {
    if n > 9 { "9+".to_owned() } else { n.to_string() }
}

/// Stands where something would be if there was anything, or if it had worked.
pub fn notice(ui: &mut Ui, icon: Icon, title: &str, hint: &str) {
    let p = pal(ui);
    ui.vertical_centered(|ui| {
        ui.add_space(18.0);
        icon_widget(ui, icon, 34.0, p.muted);
        ui.add(Label::new(RichText::new(title).font(bold(15.0)).color(p.text)).wrap());
        if !hint.is_empty() {
            ui.add(Label::new(muted(ui, hint, 13.0)).wrap());
        }
        ui.add_space(18.0);
    });
}

#[cfg(test)]
mod tests {
    use super::super::bench::{texts, Bench};
    use super::*;

    #[test]
    fn a_line_never_takes_more_than_it_may() {
        Bench::new(800.0, 300.0).frame(vec![], |ui| {
            for text in ["", "Short", "A name that is a good deal longer than that", "ชื่อเกมภาษาไทยที่ค่อนข้างยาวมาก"] {
                for max_w in [-5.0, 0.0, 1.0, 40.0, 200.0, 2000.0] {
                    let used = line(ui, Pos2::ZERO, text, bold(14.0), Color32::WHITE, max_w);
                    assert!((0.0..=max_w.max(0.0)).contains(&used), "{text:?} in {max_w}: {used}");
                }
            }
            let free = line(ui, Pos2::ZERO, "Short", bold(14.0), Color32::WHITE, 2000.0);
            assert!((20.0..60.0).contains(&free), "{free}");
        });
    }

    #[test]
    fn line_breaks_do_not_make_a_second_line() {
        Bench::new(800.0, 300.0).frame(vec![], |ui| {
            let words = one_line(ui, "two\r\nlines\nhere", bold(14.0), Color32::WHITE, 500.0);
            assert_eq!((words.rows.len(), words.text()), (1, "two  lines here"));
        });
    }

    #[test]
    fn badges_stop_counting_at_nine() {
        assert_eq!([1, 9, 10, 250].map(badge_text), ["1", "9", "9+", "9+"]);
        let badge = |n| texts(&Bench::new(100.0, 100.0).frame(vec![], |ui| count_badge(ui, pos2(50.0, 50.0), n, BLUE)));
        assert_eq!((badge(0), badge(12)), (vec![], vec!["9+".to_owned()]));
    }

    #[test]
    fn a_heading_that_leads_somewhere_is_a_link_up_to_its_arrow() {
        for (x, want) in [(20.0, 1), (134.0, 1), (300.0, 0)] {
            let mut clicks = 0;
            Bench::new(600.0, 300.0).click(pos2(x, 37.0), |ui| clicks += usize::from(section_link(ui, "Up and coming")));
            assert_eq!(clicks, want, "{x}");
        }
    }

    #[test]
    fn an_endless_word_stays_in_the_window() {
        Bench::new(400.0, 600.0).frame(vec![], |ui| {
            notice(ui, Icon::Close, "Could not load", &"x".repeat(400));
            remark(ui, "y".repeat(400));
            hint(ui, "z".repeat(400));
            assert!(ui.min_rect().right() <= 400.0, "{:?}", ui.min_rect());
        });
    }
}
