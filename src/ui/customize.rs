//! Arranging the home page and the menu, and writing your own blocks.

use std::time::Instant;

use eframe::egui::{self, pos2, vec2, Color32, FontId, Rect, RichText, Sense, Stroke, Vec2};

use crate::app::DxmApp;
use crate::layout::{picture_uri, shift, web_address, Block, HomeItem, Layout, LinkButton, Tab, TextCard};
use crate::theme::{bold, card_frame, pal, GREEN, ORANGE};
use crate::types::{Action, Page};
use crate::ui::icons::{paint_icon, Icon};
use crate::ui::widgets::*;

const ROW_H: f32 = 46.0;
const ROW_GAP: f32 = 6.0;

/// Colours offered for headings; any other can be picked too.
const COLORS: [[u8; 3]; 8] = [
    [88, 176, 255],
    [50, 215, 96],
    [255, 210, 90],
    [255, 149, 64],
    [255, 105, 97],
    [255, 122, 190],
    [186, 140, 255],
    [120, 230, 220],
];

/// What is open while customising.
#[derive(Default)]
pub struct Editor {
    pub open: bool,
    block: Option<u32>,
    /// The layout before the last thing that can't be undone by hand.
    before: Option<Layout>,
    paste: Option<String>,
    changed: Option<Instant>,
}

/// Rows that can be dragged by their grip into another order. Returns the move to make.
///
/// All rows are the same height, so the place under the pointer is a division and a row never
/// jumps back and forth between two places.
fn rows(ui: &mut egui::Ui, name: &str, n: usize, mut draw: impl FnMut(&mut egui::Ui, usize)) -> Option<(usize, usize)> {
    let step = ROW_H + ROW_GAP;
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), (n as f32 * step - ROW_GAP).max(0.0)), Sense::hover());
    let key = egui::Id::NULL.with(("rows", name));
    let held: Option<(usize, f32)> = ui.data(|d| d.get_temp(key)).filter(|h: &(usize, f32)| h.0 < n);
    let (pointer, down) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.primary_down()));
    let mut next = held;
    let mut moved = None;

    let mut row = |ui: &mut egui::Ui, i: usize, top: f32, lifted: bool| {
        let p = pal(ui);
        let rect = Rect::from_min_size(pos2(area.left(), top), vec2(area.width(), ROW_H));
        if lifted {
            let shade = egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(120) };
            ui.painter().add(shade.as_shape(rect, 14));
            ui.painter().rect_filled(rect, 14, p.window_bg);
        }
        ui.painter().rect_filled(rect, 14, if lifted { p.selected_bg } else { p.surface_bg });
        let grip = Rect::from_min_size(rect.min, vec2(36.0, ROW_H));
        let r = ui.interact(grip, key.with(("grip", i)), Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Drag to move"));
        paint_icon(ui, Icon::Grip, grip.center() + vec2(2.0, 0.0), 18.0, if r.hovered() || lifted { p.text } else { p.muted });
        let inner = Rect::from_min_max(pos2(grip.right() + 2.0, rect.top()), rect.max - vec2(8.0, 0.0));
        let mut side = ui.new_child(
            egui::UiBuilder::new()
                .id_salt((name, i))
                .max_rect(inner)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        side.spacing_mut().item_spacing.x = 4.0;
        draw(&mut side, i);
        r.drag_started().then(|| pointer.map_or(0.0, |at| at.y - rect.top()))
    };

    for i in (0..n).filter(|i| held.is_none_or(|h| h.0 != *i)) {
        if let Some(offset) = row(ui, i, area.top() + i as f32 * step, false) {
            next = Some((i, offset));
        }
    }
    if let Some((i, offset)) = held {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        let y = pointer.map_or(area.top(), |at| at.y - offset).clamp(area.top(), area.bottom() - ROW_H);
        row(ui, i, y, true);
        let to = (((y - area.top() + ROW_H * 0.5) / step) as usize).min(n - 1);
        if to != i {
            moved = Some((i, to));
            next = Some((to, offset));
        }
        if !down {
            next = None;
        }
    }
    ui.data_mut(|d| match next {
        Some(h) => drop(d.insert_temp(key, h)),
        None => drop(d.remove_temp::<(usize, f32)>(key)),
    });
    moved
}

/// Up and down for those who don't drag.
fn step_buttons(ui: &mut egui::Ui, i: usize, n: usize, moved: &mut Option<(usize, usize)>) {
    if ui.add_enabled_ui(i + 1 < n, |ui| icon_button(ui, Icon::Down, 28.0, "Move down")).inner.clicked() {
        *moved = Some((i, i + 1));
    }
    if ui.add_enabled_ui(i > 0, |ui| icon_button(ui, Icon::Up, 28.0, "Move up")).inner.clicked() {
        *moved = Some((i, i - 1));
    }
}

fn eye(ui: &mut egui::Ui, shown: &mut bool) {
    let (icon, tip) = if *shown { (Icon::Eye, "Shown. Click to hide") } else { (Icon::EyeOff, "Hidden. Click to show") };
    if icon_button(ui, icon, 28.0, tip).clicked() {
        *shown = !*shown;
    }
}

fn block_icon(b: &Block) -> Icon {
    match b {
        Block::Hero => Icon::Play,
        Block::Friends => Icon::Users,
        Block::Recent => Icon::Clock,
        Block::Favorites => Icon::Star,
        Block::Charts => Icon::Charts,
        Block::Text(_) => Icon::Edit,
        Block::Links { .. } => Icon::Globe,
        Block::Picture { .. } => Icon::Photo,
    }
}

pub fn tab_icon(t: Tab) -> Icon {
    match t {
        Tab::Home => Icon::Home,
        Tab::Charts => Icon::Charts,
        Tab::Friends => Icon::Users,
        Tab::Avatar => Icon::Shirt,
        Tab::Robux => Icon::Robux,
        Tab::Alerts => Icon::Bell,
        Tab::Settings => Icon::Gear,
    }
}

impl DxmApp {
    /// Saves the layout once the user stops changing it, or at once.
    pub fn save_layout(&mut self, now: bool) {
        const SETTLE: std::time::Duration = std::time::Duration::from_millis(700);
        let Some(at) = self.editor.changed else { return };
        let waited = at.elapsed();
        if now || waited >= SETTLE {
            self.editor.changed = None;
            crate::auth::save_settings(&self.settings);
        } else {
            self.ctx.request_repaint_after(SETTLE - waited);
        }
    }

    pub(super) fn customize_card(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let mut layout = self.settings.layout.clone();
        card_frame(ui, 20).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("Customise").font(bold(20.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if pill(ui, Some(Icon::Check), "Done", Fill::Primary, 36.0).clicked() {
                        self.editor.open = false;
                        self.editor.block = None;
                    }
                    if pill(ui, None, "Back to normal", Fill::Glass, 36.0).clicked() {
                        self.editor.before = Some(std::mem::take(&mut layout));
                        self.editor.block = None;
                    }
                    if pill(ui, None, "Paste", Fill::Glass, 36.0).on_hover_text("Use a layout somebody sent you").clicked() {
                        self.editor.paste = if self.editor.paste.is_some() { None } else { Some(String::new()) };
                    }
                    if pill(ui, None, "Copy", Fill::Glass, 36.0).on_hover_text("Copy this layout as text, to keep or to share").clicked() {
                        ui.ctx().copy_text(layout.share());
                        self.status = "Layout copied.".to_owned();
                    }
                    if let Some(before) = self.editor.before.clone() {
                        if pill(ui, Some(Icon::Undo), "Undo", Fill::Glass, 36.0).clicked() {
                            layout = before;
                            self.editor.before = None;
                        }
                    }
                });
            });
            hint(ui, "Drag the dots to move things. The page below and the menu above change as you go.".to_owned());
            if let Some(text) = &mut self.editor.paste {
                ui.add_space(6.0);
                let w = ui.available_width();
                ui.add(egui::TextEdit::multiline(text).desired_rows(3).desired_width(w).hint_text("Paste the layout text here"));
                ui.add_space(4.0);
                if pill(ui, None, "Use it", Fill::Glass, 34.0).clicked() {
                    match Layout::from_shared(text) {
                        Some(new) => {
                            self.editor.before = Some(std::mem::replace(&mut layout, new));
                            self.editor.paste = None;
                            self.editor.block = None;
                        }
                        None => self.status = "That is not a DXMproject layout.".to_owned(),
                    }
                }
            }
            ui.add_space(10.0);
            let w = ui.available_width();
            if w >= 820.0 {
                const GAP: f32 = 22.0;
                let left = ((w - GAP) * 0.58).floor();
                ui.horizontal_top(|ui| {
                    let usual = ui.spacing().item_spacing;
                    ui.spacing_mut().item_spacing.x = GAP;
                    for (i, w) in [left, w - GAP - left].into_iter().enumerate() {
                        ui.allocate_ui_with_layout(vec2(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.spacing_mut().item_spacing = usual;
                            ui.set_width(w);
                            if i == 0 { self.arrange_home(ui, &mut layout) } else { arrange_menu(ui, &mut layout) }
                        });
                    }
                });
            } else {
                self.arrange_home(ui, &mut layout);
                ui.add_space(16.0);
                arrange_menu(ui, &mut layout);
            }
        });
        if layout != self.settings.layout {
            self.settings.layout = layout;
            self.editor.changed = Some(Instant::now());
        }
        if !self.editor.open {
            self.save_layout(true);
            acts.push(Action::Go(Page::Home));
        }
    }

    fn arrange_home(&mut self, ui: &mut egui::Ui, layout: &mut Layout) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Home page").font(bold(15.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let new = [
                    (Icon::Photo, "Picture", Block::Picture { source: String::new(), height: 220 }),
                    (
                        Icon::Globe,
                        "Links",
                        Block::Links {
                            title: "My links".to_owned(),
                            buttons: vec![LinkButton { label: "My page".to_owned(), target: "https://".to_owned() }],
                        },
                    ),
                    (
                        Icon::Edit,
                        "Text",
                        Block::Text(TextCard {
                            title: "Hello {name}".to_owned(),
                            body: "Write anything here.".to_owned(),
                            size: 1,
                            ..Default::default()
                        }),
                    ),
                ];
                for (icon, label, block) in new {
                    if pill(ui, Some(icon), label, Fill::Glass, 30.0).on_hover_text("Add to the page").clicked() {
                        self.editor.block = layout.add(block).or(self.editor.block);
                    }
                }
                ui.label(RichText::new("Add").color(pal(ui).muted));
            });
        });
        ui.add_space(6.0);

        let n = layout.home.len();
        let mut stepped = None;
        let mut gone = None;
        let moved = rows(ui, "home", n, |ui, i| {
            let item = &mut layout.home[i];
            step_buttons(ui, i, n, &mut stepped);
            eye(ui, &mut item.shown);
            if item.block.is_own() {
                if icon_button(ui, Icon::Trash, 28.0, "Delete").clicked() {
                    gone = Some(i);
                }
                let open = self.editor.block == Some(item.id);
                let fill = if open { Fill::Primary } else { Fill::Glass };
                if pill(ui, None, "Edit", fill, 28.0).clicked() {
                    self.editor.block = (!open).then_some(item.id);
                }
            }
            row_name(ui, block_icon(&item.block), &item.block.name(), item.shown);
        });
        if let Some((from, to)) = moved.or(stepped) {
            shift(&mut layout.home, from, to);
        }
        if let Some(i) = gone {
            self.editor.before = Some(layout.clone());
            layout.home.remove(i);
        }

        let open = self.editor.block;
        if let Some(item) = layout.home.iter_mut().find(|h| Some(h.id) == open && h.block.is_own()) {
            ui.add_space(10.0);
            let p = pal(ui);
            egui::Frame::new().fill(p.surface_bg).corner_radius(16).inner_margin(14).show(ui, |ui| {
                ui.set_width(ui.available_width());
                match &mut item.block {
                    Block::Text(t) => edit_text(ui, t),
                    Block::Links { title, buttons } => edit_links(ui, title, buttons),
                    Block::Picture { source, height } => {
                        if edit_picture(ui, source, height) {
                            self.pick_picture(item.id);
                        }
                    }
                    _ => {}
                }
            });
        }
    }

    pub(super) fn own_block(&self, ui: &mut egui::Ui, item: &HomeItem, acts: &mut Vec<Action>) {
        match &item.block {
            Block::Text(t) => self.text_block(ui, t),
            Block::Links { title, buttons } => {
                if !title.trim().is_empty() {
                    ui.label(RichText::new(self.fill_in(ui, title)).font(bold(18.0)));
                    ui.add_space(8.0);
                }
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(10.0);
                    for b in buttons {
                        let label = if b.label.trim().is_empty() { b.target.trim() } else { b.label.trim() };
                        let place = b.target.trim().parse::<u64>().ok().filter(|n| *n > 0);
                        let web = web_address(&b.target);
                        let icon = if place.is_some() { Icon::Play } else { Icon::Globe };
                        let works = place.is_some() || web.is_some();
                        let r = ui.add_enabled_ui(works, |ui| pill(ui, Some(icon), label, Fill::Glass, 42.0)).inner;
                        if r.on_hover_text(b.target.trim()).clicked() {
                            acts.extend(place.map(Action::JoinPlace).or(web.map(Action::OpenUrl)));
                        }
                    }
                });
            }
            Block::Picture { source, height } => picture_block(ui, source, f32::from(*height)),
            _ => {}
        }
    }

    fn text_block(&self, ui: &mut egui::Ui, t: &TextCard) {
        let p = pal(ui);
        let (big, small) = [(16.0, 13.0), (20.0, 14.5), (32.0, 18.0)][usize::from(t.size.min(2))];
        let color = t.color.map_or(p.text, |[r, g, b]| Color32::from_rgb(r, g, b));
        let words = |ui: &mut egui::Ui| {
            ui.set_width(ui.available_width());
            let align = if t.center { egui::Align::Center } else { egui::Align::Min };
            ui.with_layout(egui::Layout::top_down(align), |ui| {
                if !t.title.trim().is_empty() {
                    ui.add(egui::Label::new(RichText::new(self.fill_in(ui, &t.title)).font(bold(big)).color(color)).wrap());
                }
                if !t.body.trim().is_empty() {
                    let body = RichText::new(self.fill_in(ui, &t.body)).font(FontId::proportional(small)).color(p.text.gamma_multiply(0.86));
                    ui.add(egui::Label::new(body).wrap());
                }
            });
        };
        if t.bare {
            words(ui);
        } else {
            card_frame(ui, 20).show(ui, words);
        }
    }

    /// Puts live values where the text asks for them.
    fn fill_in(&self, ui: &egui::Ui, text: &str) -> String {
        if !text.contains('{') {
            return text.to_owned();
        }
        let me = self.me.as_ref();
        let name = me.map_or("", |m| if m.user.display.is_empty() { &m.user.name } else { &m.user.display });
        let online = self.friends.iter().filter(|f| f.presence > 0).count();
        let now = local_time();
        if text.contains("{time}") {
            // The next minute needs one redraw, not a running clock.
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(u64::from(60 - now.wSecond.min(59))));
        }
        text.replace("{name}", name)
            .replace("{friends}", &me.map_or("--".to_owned(), |m| m.friends.to_string()))
            .replace("{online}", &online.to_string())
            .replace("{robux}", &me.and_then(|m| m.robux).map_or("--".to_owned(), crate::api::format_commas))
            .replace("{time}", &format!("{:02}:{:02}", now.wHour, now.wMinute))
            .replace("{date}", &format!("{}/{}/{}", now.wDay, now.wMonth, now.wYear))
    }

    pub(super) fn settings_layout_card(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        card_frame(ui, 18).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Layout").font(bold(17.0)));
            ui.add_space(8.0);
            if pill(ui, Some(Icon::Edit), "Customise the home page and menu", Fill::Primary, 40.0).clicked() {
                self.editor.open = true;
                acts.push(Action::Go(Page::Home));
            }
            ui.add_space(6.0);
            if toggle(ui, &mut self.settings.native_frame, "Use the Windows title bar").changed() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Decorations(self.settings.native_frame));
                crate::auth::save_settings(&self.settings);
            }
        });
    }
}

fn local_time() -> windows_sys::Win32::Foundation::SYSTEMTIME {
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    t
}

fn row_name(ui: &mut egui::Ui, icon: Icon, name: &str, shown: bool) {
    let p = pal(ui);
    let color = if shown { p.text } else { p.muted.gamma_multiply(0.7) };
    let all = ui.max_rect();
    let room = ui.min_rect().left() - all.left() - 36.0;
    paint_icon(ui, icon, pos2(all.left() + 12.0, all.center().y), 18.0, color);
    line(ui, pos2(all.left() + 28.0, all.center().y - 9.0), name, bold(13.5), color, room.max(20.0));
}

fn arrange_menu(ui: &mut egui::Ui, layout: &mut Layout) {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_height(30.0);
        ui.label(RichText::new("Menu").font(bold(15.0)));
    });
    ui.add_space(6.0);
    let n = layout.tabs.len();
    let mut stepped = None;
    let moved = rows(ui, "menu", n, |ui, i| {
        let item = &mut layout.tabs[i];
        step_buttons(ui, i, n, &mut stepped);
        // Settings stays: it is the way back.
        if item.tab == Tab::Settings {
            ui.add_space(32.0);
        } else {
            eye(ui, &mut item.shown);
        }
        let p = pal(ui);
        let all = ui.max_rect();
        let color = if item.shown { p.text } else { p.muted.gamma_multiply(0.7) };
        paint_icon(ui, tab_icon(item.tab), pos2(all.left() + 12.0, all.center().y), 18.0, color);
        let field = Rect::from_min_max(pos2(all.left() + 28.0, all.top() + 8.0), pos2(ui.min_rect().left() - 8.0, all.bottom() - 8.0));
        let edit = egui::TextEdit::singleline(&mut item.label)
            .hint_text(RichText::new(item.tab.name()).color(color))
            .char_limit(16)
            .frame(egui::Frame::NONE)
            .align(egui::Align2::LEFT_CENTER)
            .text_color(color);
        ui.put(field, edit).on_hover_text("Click to give it another name");
    });
    if let Some((from, to)) = moved.or(stepped) {
        shift(&mut layout.tabs, from, to);
    }
    ui.add_space(12.0);
    ui.label(RichText::new("Name next to the logo").font(bold(13.5)));
    ui.add_space(4.0);
    let w = ui.available_width();
    text_box(ui, &mut layout.name, "DXMproject", w);
}

fn edit_text(ui: &mut egui::Ui, t: &mut TextCard) {
    let w = ui.available_width();
    text_box(ui, &mut t.title, "Heading", w);
    ui.add_space(6.0);
    ui.add(egui::TextEdit::multiline(&mut t.body).desired_rows(4).desired_width(w).char_limit(4000).hint_text("Text"));
    ui.add_space(4.0);
    hint(ui, "{name} {friends} {online} {robux} {time} {date} turn into the real thing.".to_owned());
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        if let Some(i) = segmented(ui, &["Small", "Normal", "Large"], usize::from(t.size.min(2))) {
            t.size = i as u8;
        }
        if chip(ui, "Centred", t.center).clicked() {
            t.center = !t.center;
        }
        if chip(ui, "No card", t.bare).clicked() {
            t.bare = !t.bare;
        }
    });
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let text = pal(ui).text;
        if swatch(ui, text, t.color.is_none()).on_hover_text("Same as other text").clicked() {
            t.color = None;
        }
        for c in COLORS {
            if swatch(ui, Color32::from_rgb(c[0], c[1], c[2]), t.color == Some(c)).clicked() {
                t.color = Some(c);
            }
        }
        let mut own = t.color.unwrap_or([255; 3]);
        if ui.color_edit_button_srgb(&mut own).on_hover_text("Any colour").changed() {
            t.color = Some(own);
        }
    });
}

fn swatch(ui: &mut egui::Ui, color: Color32, on: bool) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
    ui.painter().circle_filled(rect.center(), 10.0, color);
    if on || r.hovered() {
        let ring = if on { crate::theme::accent_color(ui) } else { pal(ui).muted };
        ui.painter().circle_stroke(rect.center(), 12.0, Stroke::new(2.0, ring));
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn edit_links(ui: &mut egui::Ui, title: &mut String, buttons: &mut Vec<LinkButton>) {
    let w = ui.available_width();
    text_box(ui, title, "Heading", w);
    ui.add_space(6.0);
    let mut gone = None;
    for (i, b) in buttons.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.push_id(i, |ui| {
                text_box(ui, &mut b.label, "Name", w * 0.3);
                text_box(ui, &mut b.target, "https://... or a place ID", w * 0.7 - 78.0);
                let fine = web_address(&b.target).is_some() || b.target.trim().parse::<u64>().is_ok_and(|n| n > 0);
                let (icon, color, tip) =
                    if fine { (Icon::Check, GREEN, "Works") } else { (Icon::Close, ORANGE, "Needs a web address or a place ID") };
                crate::ui::icons::icon(ui, icon, 18.0, color).on_hover_text(tip);
                if icon_button(ui, Icon::Trash, 30.0, "Remove").clicked() {
                    gone = Some(i);
                }
            });
        });
        ui.add_space(4.0);
    }
    if let Some(i) = gone {
        buttons.remove(i);
    }
    if buttons.len() < 24 && pill(ui, Some(Icon::Plus), "Add a button", Fill::Glass, 32.0).clicked() {
        buttons.push(LinkButton::default());
    }
}

/// Returns true when the user wants to choose a file.
fn edit_picture(ui: &mut egui::Ui, source: &mut String, height: &mut u16) -> bool {
    let w = ui.available_width();
    let browse = ui
        .horizontal(|ui| {
            text_box(ui, source, "https://... or a picture on this PC", w - 104.0);
            pill(ui, None, "Browse", Fill::Glass, 34.0).clicked()
        })
        .inner;
    if !source.trim().is_empty() && picture_uri(source).is_none() {
        ui.colored_label(ORANGE, "Needs an https:// address, or a file on a drive of this PC.");
    }
    ui.horizontal(|ui| {
        ui.label("Height");
        ui.add(egui::Slider::new(height, 60..=600).suffix(" px"));
    });
    browse
}

fn picture_block(ui: &mut egui::Ui, source: &str, height: f32) {
    let p = pal(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    ui.painter().rect_filled(rect, p.corner_radius, p.placeholder);
    let Some(uri) = picture_uri(source) else {
        paint_icon(ui, Icon::Photo, rect.center(), 34.0, p.muted);
        return;
    };
    let image = egui::Image::new(uri);
    match image.load_for_size(ui.ctx(), rect.size()) {
        Ok(egui::load::TexturePoll::Ready { texture }) => {
            egui::Image::from_texture(texture)
                .uv(crate::ui::glass::cover_uv(texture.size, rect))
                .corner_radius(p.corner_radius)
                .paint_at(ui, rect);
        }
        Ok(_) => {}
        Err(_) => paint_icon(ui, Icon::Photo, rect.center(), 34.0, p.muted),
    }
}
