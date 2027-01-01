// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! A window without a screen, for the tests of everything in `ui`.

use std::sync::LazyLock;
use std::time::Duration;

use eframe::egui::{
    self, epaint::Shape, util::IdTypeMap, vec2, Event, FullOutput, Modifiers, PointerButton, Pos2,
    RawInput, Rect, Ui, Vec2, ViewportId,
};

use crate::ui::glass::{install, SkinPixels};

/// The icons and the glass. Reading them takes a second in a test build, so all windows share them.
static ART: LazyLock<IdTypeMap> = LazyLock::new(|| {
    let ctx = egui::Context::default();
    install(&ctx, SkinPixels::decode());
    ctx.data(|d| d.clone())
});

pub struct Bench {
    pub ctx: egui::Context,
    /// When the last frame wanted the next one.
    pub wait: Duration,
    size: Vec2,
    time: f64,
}

impl Bench {
    pub fn new(width: f32, height: f32) -> Self {
        let ctx = egui::Context::default();
        ctx.data_mut(|d| d.clone_from(&ART));
        crate::theme::install_fonts(&ctx, Vec::new());
        crate::theme::apply_theme(&ctx, &crate::types::Style::default());
        Self { ctx, wait: Duration::ZERO, size: vec2(width, height), time: 0.0 }
    }

    /// One frame, 50 ms after the last.
    pub fn frame(&mut self, events: Vec<Event>, add: impl FnMut(&mut Ui)) -> FullOutput {
        self.time += 0.05;
        let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, self.size));
        let input = RawInput { screen_rect, time: Some(self.time), events, focused: true, ..Default::default() };
        let mut out = self.ctx.run_ui(input, add);
        out.textures_delta.clear();
        self.wait = out.viewport_output[&ViewportId::ROOT].repaint_delay;
        out
    }

    /// Enough frames for every short movement to end.
    pub fn settle(&mut self, mut add: impl FnMut(&mut Ui)) -> FullOutput {
        for _ in 0..20 {
            self.frame(vec![], &mut add);
        }
        self.frame(vec![], add)
    }

    pub fn point(&mut self, at: Pos2, mut add: impl FnMut(&mut Ui)) -> FullOutput {
        self.frame(vec![], &mut add);
        self.frame(vec![Event::PointerMoved(at)], &mut add);
        self.frame(vec![], add)
    }

    /// Goes there, presses and lets go, with a frame for each.
    pub fn click(&mut self, at: Pos2, mut add: impl FnMut(&mut Ui)) {
        self.point(at, &mut add);
        for pressed in [true, false] {
            let press = Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            self.frame(vec![press], &mut add);
        }
    }
}

/// Everything that was painted, with groups taken apart.
pub fn shapes(out: &FullOutput) -> Vec<&Shape> {
    fn walk<'a>(shape: &'a Shape, into: &mut Vec<&'a Shape>) {
        match shape {
            Shape::Vec(all) => all.iter().for_each(|s| walk(s, into)),
            one => into.push(one),
        }
    }
    let mut all = Vec::new();
    out.shapes.iter().for_each(|s| walk(&s.shape, &mut all));
    all
}

pub fn texts(out: &FullOutput) -> Vec<String> {
    shapes(out).into_iter().filter_map(|s| if let Shape::Text(t) = s { Some(t.galley.text().to_owned()) } else { None }).collect()
}

/// Where a text was painted.
pub fn find(out: &FullOutput, text: &str) -> Rect {
    let here = |s: &&Shape| matches!(s, Shape::Text(t) if t.galley.text() == text);
    shapes(out).into_iter().find(here).unwrap_or_else(|| panic!("no {text:?} in {:?}", texts(out))).visual_bounding_rect()
}
