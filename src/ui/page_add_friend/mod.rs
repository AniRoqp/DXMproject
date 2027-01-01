// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Friends and requests: looking for players, and the four lists of the own account.

mod card;

use eframe::egui::{self, pos2, vec2, FontId, Label, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2};

use crate::app::DxmApp;
use crate::theme::{accent_color, bold, card_frame_of, pal};
use crate::types::{Action, Batch, Outcome, Page, Player, SocialTab};
use crate::ui::icons::{paint_icon, Icon};
use crate::ui::people::{
    back_button, column, cut, failure, nothing, pill_width, text_width, tinted, waiting, way_back,
};
use crate::ui::shell::arrive;
use crate::ui::widgets::{at_end, muted, pill, remark, Fill};

const WIDTH: f32 = 940.0;

impl DxmApp {
    pub fn page_add_friend(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let first = acts.len();
        // The search was closed before its answer came.
        if self.friend_searched.is_empty() {
            self.friend_search_results = None;
        }
        column(ui, WIDTH, |ui| {
            ui.add_space(10.0);
            arrive(ui, 0, |ui| self.friends_top(ui, acts));
            ui.add_space(14.0);
            arrive(ui, 1, |ui| {
                let closed = match &self.friend_search_results {
                    _ if self.friend_searching => {
                        let text = format!("Looking for \"{}\"...", self.friend_searched);
                        friends_card(ui, 20, |ui| waiting(ui, &text));
                        false
                    }
                    Some(found) => self.search_result(ui, found, acts),
                    None => {
                        self.social(ui, acts);
                        false
                    }
                };
                if closed {
                    self.close_friend_search();
                }
            });
            ui.add_space(20.0);
        });
        self.demo_stays_offline(acts, first);
    }

    fn friends_top(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        friends_card(ui, 20, |ui| {
            ui.horizontal(|ui| {
                back_button(ui, way_back(&self.back, &Page::AddFriend, Page::Home), acts);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(RichText::new("Friends & Requests").font(bold(22.0)));
                    remark(ui, "Find players, answer requests, and see who you know and follow.");
                });
            });
            ui.add_space(13.0);
            self.search_row(ui, acts);
        });
    }

    fn search_row(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        const BUTTON: Vec2 = vec2(78.0, 30.0);
        let p = pal(ui);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        let mid = rect.center().y;
        ui.painter().rect_filled(rect, 18, p.inside.tile);
        paint_icon(ui, Icon::Search, pos2(rect.left() + 23.0, mid), 18.0, p.muted);

        let button = Rect::from_min_size(pos2(rect.right() - 13.0 - BUTTON.x, mid - BUTTON.y * 0.5), BUTTON);
        let cross = Rect::from_center_size(pos2(button.left() - 23.0, mid), Vec2::splat(28.0));
        let busy = self.friend_searching || self.friend_search_results.is_some();
        let clearable = busy || !self.new_friend.is_empty();
        let end = if clearable { cross.left() } else { button.left() } - 8.0;
        let field = Rect::from_min_max(pos2(rect.left() + 41.0, rect.top()), pos2(end, rect.bottom()));

        let mut row = ui.new_child(UiBuilder::new().id_salt("search").max_rect(rect));
        let typed = row.put(
            field,
            egui::TextEdit::singleline(&mut self.new_friend)
                .frame(egui::Frame::NONE)
                .font(FontId::proportional(14.0))
                .align(egui::Align2::LEFT_CENTER)
                .hint_text("A @username or display name"),
        );
        let edge = if typed.has_focus() { accent_color(ui) } else { p.inside.field.line };
        ui.painter().rect_stroke(rect, 18, Stroke::new(1.0, edge), StrokeKind::Inside);

        if clearable {
            let clear = |ui: &mut Ui| pill(ui, Some(Icon::Close), "", Fill::Plain, cross.height());
            if row.put(cross, clear).on_hover_text("Clear the search").clicked() {
                self.new_friend.clear();
                self.close_friend_search();
            }
        }
        let go = row.put(button, |ui: &mut Ui| tinted(ui, None, "Search", p.accent.fill, BUTTON)).clicked()
            || typed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let text = self.new_friend.trim();
        if go && !text.is_empty() {
            acts.push(Action::SearchUsers(text.to_owned()));
        }
    }

    /// Returns whether the search was closed.
    fn search_result(&self, ui: &mut Ui, found: &Outcome<Batch<Player>>, acts: &mut Vec<Action>) -> bool {
        const CLOSE: &str = "Back to Lists";
        let text = &self.friend_searched;
        let mut closed = false;
        match found {
            Err(e) => friends_card(ui, 20, |ui| match failure(ui, &format!("The search failed: {e}"), &["Retry", CLOSE]) {
                Some(0) => acts.push(Action::SearchUsers(text.clone())),
                pressed => closed = pressed.is_some(),
            }),
            Ok(people) if people.items.is_empty() => friends_card(ui, 20, |ui| {
                let title = format!("Nobody found for \"{text}\"");
                nothing(ui, &title, "Check the spelling, or try the exact user name.");
                ui.vertical_centered(|ui| closed = pill(ui, None, CLOSE, Fill::Glass, 30.0).clicked());
            }),
            Ok(people) => {
                ui.horizontal(|ui| {
                    let count = match people.items.len() {
                        1 => "(1 player)".to_owned(),
                        n => format!("({n} players)"),
                    };
                    let beside = pill_width(ui, false, CLOSE, 32.0) + text_width(ui, &count, FontId::proportional(13.0)) + 30.0;
                    let title = RichText::new(format!("Results for \"{text}\"")).font(bold(15.5));
                    cut(ui, ui.available_width() - beside, Label::new(title));
                    ui.label(muted(ui, count, 13.0));
                    at_end(ui, |ui| {
                        closed = pill(ui, None, CLOSE, Fill::Glass, 32.0).clicked();
                    });
                });
                ui.add_space(4.0);
                self.people(ui, &people.items, None, acts);
                let (more, loading) = (people.next.is_some(), self.friend_search_loading_more);
                if more_of(ui, more, loading, "Load More Players", "Loading more players...") {
                    acts.push(Action::LoadMoreUsers);
                }
            }
        }
        closed
    }

    fn social(&self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let tab = self.social_tab;
        // The friends come with the session, so they can be on the way without this tab asking.
        let with_session =
            tab == SocialTab::Friends && self.last_auth_sync.is_none() && Self::is_sync_active(&self.auth_sync_started);
        let loading = self.social_loading.contains(&tab);
        let err = self.social_errs.get(&tab).or(self.friends_err.as_ref().filter(|_| tab == SocialTab::Friends));
        self.tab_row(ui, loading, acts);
        ui.add_space(12.0);

        let list = self.social_list(tab);
        let name = tab.label().to_lowercase();
        match standing(list.map(<[Player]>::len), loading || with_session, err) {
            Standing::Loading => friends_card(ui, 20, |ui| waiting(ui, &format!("Loading {name}..."))),
            Standing::Failed(e) => friends_card(ui, 20, |ui| {
                if failure(ui, &format!("Your {name} could not be loaded: {e}"), &["Retry"]).is_some() {
                    acts.push(Action::RefreshSocialTab(tab));
                }
            }),
            Standing::Empty => friends_card(ui, 20, |ui| {
                ui.add_space(4.0);
                nothing(ui, none_of(tab), "You can find players with the search above.");
                ui.add_space(4.0);
            }),
            Standing::People => {
                self.people(ui, list.unwrap_or_default(), Some(tab), acts);
                let more = self.has_more(tab);
                if more_of(ui, more, self.social_loading_more.contains(&tab), "Load More", "Loading more...") {
                    acts.push(Action::LoadMoreSocialTab(tab));
                }
            }
        }
    }

    fn tab_row(&self, ui: &mut Ui, loading: bool, acts: &mut Vec<Action>) {
        const H: f32 = 32.0;
        const BUSY: &str = "Refreshing...";
        // The lists also refresh by themselves; only a refresh that was asked for shows on the button.
        let id = egui::Id::NULL.with("friends_refresh");
        let asked = loading && ui.data(|d| d.get_temp(id)) == Some(self.social_tab);
        let end = pill_width(ui, false, BUSY, H);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(8.0);
            let room = ui.available_width() - end - 8.0;
            ui.vertical(|ui| {
                ui.set_width(room);
                ui.horizontal_wrapped(|ui| {
                    for tab in SocialTab::ALL {
                        let count = match tab {
                            SocialTab::Friends => Some(self.friends.len()),
                            _ => self.social_list(tab).map(<[Player]>::len),
                        };
                        let text = tab_text(tab.label(), count, self.has_more(tab));
                        if tab == self.social_tab {
                            tinted(ui, None, &text, pal(ui).accent.fill, vec2(0.0, H));
                        } else if pill(ui, None, &text, Fill::Glass, H).clicked() {
                            acts.push(Action::SelectSocialTab(tab));
                        }
                    }
                });
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                let label = if asked { BUSY } else { "Refresh" };
                let button = ui.add_enabled_ui(!asked, |ui| pill(ui, None, label, Fill::Glass, H)).inner;
                if button.clicked() {
                    ui.data_mut(|d| d.insert_temp(id, self.social_tab));
                    acts.push(Action::RefreshSocialTab(self.social_tab));
                } else if !loading {
                    ui.data_mut(|d| d.remove::<SocialTab>(id));
                }
            });
        });
    }

    /// `None` as long as nobody knows. The friends aren't kept with the other lists.
    fn social_list(&self, tab: SocialTab) -> Option<&[Player]> {
        match tab {
            SocialTab::Friends => (!self.friends.is_empty() || self.last_auth_sync.is_some()).then_some(&self.friends[..]),
            _ => self.social_lists.get(&tab).map(|list| &list.items[..]),
        }
    }

    fn has_more(&self, tab: SocialTab) -> bool {
        tab != SocialTab::Friends && self.social_lists.get(&tab).is_some_and(|list| list.next.is_some())
    }
}

fn friends_card(ui: &mut Ui, margin: i8, add: impl FnOnce(&mut Ui)) {
    let p = pal(ui);
    card_frame_of(ui, margin, p.friends).wide(ui, |ui| {
        add(ui);
    });
}

/// The button under a list that goes on, or the ring while the rest is on its way.
fn more_of(ui: &mut Ui, more: bool, loading: bool, label: &str, busy: &str) -> bool {
    if !more && !loading {
        return false;
    }
    ui.add_space(8.0);
    if loading {
        ui.add_space(8.0);
        waiting(ui, busy);
        return false;
    }
    ui.vertical_centered(|ui| pill(ui, None, label, Fill::Glass, 36.0).clicked()).inner
}

#[derive(PartialEq, Debug)]
enum Standing<'a> {
    Loading,
    Failed(&'a String),
    Empty,
    People,
}

/// What stands below the tabs. People who are known stay, whatever happens to a refresh, and an
/// empty list is an answer too. `known` is how many there are, if that was ever heard.
fn standing(known: Option<usize>, loading: bool, err: Option<&String>) -> Standing<'_> {
    match (known, err) {
        (Some(1..), _) => Standing::People,
        (None, _) | (_, Some(_)) if loading => Standing::Loading,
        (_, Some(e)) => Standing::Failed(e),
        _ => Standing::Empty,
    }
}

fn tab_text(label: &str, count: Option<usize>, more: bool) -> String {
    match count {
        Some(n) => format!("{label} ({n}{})", if more { "+" } else { "" }),
        None => label.to_owned(),
    }
}

fn none_of(tab: SocialTab) -> &'static str {
    match tab {
        SocialTab::Requests => "No friend requests are waiting",
        SocialTab::Friends => "No friends here yet",
        SocialTab::Followers => "Nobody follows you yet",
        SocialTab::Following => "You don't follow anybody yet",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_say_how_many_they_hold() {
        for (label, count, more, want) in [
            ("Friends", Some(3), false, "Friends (3)"),
            ("Friends", Some(0), false, "Friends (0)"),
            ("Requests", None, false, "Requests"),
            ("Followers", Some(57), false, "Followers (57)"),
            ("Followers", Some(100), true, "Followers (100+)"),
            ("Followers", Some(0), false, "Followers (0)"),
        ] {
            assert_eq!(tab_text(label, count, more), want);
        }
    }

    #[test]
    fn a_known_list_is_never_hidden() {
        let e = "offline".to_owned();
        for (known, loading, err, want) in [
            (None, true, None, Standing::Loading),
            (None, true, Some(&e), Standing::Loading),
            (None, false, Some(&e), Standing::Failed(&e)),
            (None, false, None, Standing::Empty),
            (Some(0), false, None, Standing::Empty),
            (Some(0), true, None, Standing::Empty),
            (Some(0), false, Some(&e), Standing::Failed(&e)),
            (Some(0), true, Some(&e), Standing::Loading),
            (Some(5), true, None, Standing::People),
            (Some(5), false, Some(&e), Standing::People),
        ] {
            assert_eq!(standing(known, loading, err), want, "{known:?}, loading {loading}, {err:?}");
        }
    }
}
