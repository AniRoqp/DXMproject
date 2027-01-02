// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! From page to page, where Back leads, and what a page loads when somebody comes to it.

use std::mem;
use std::time::{Duration, Instant};

use super::questions::Ask;
use super::DxmApp;
use crate::types::*;

/// Back goes this many pages back at most.
const STEPS: usize = 20;
/// The home and charts pages are refreshed when somebody comes to them and they are older than this.
const OLD: Duration = Duration::from_secs(12);

/// Whether two pages are the same place. What is known about the game or person doesn't matter,
/// because that changes while it is open.
pub(super) fn same_page(a: &Page, b: &Page) -> bool {
    match (a, b) {
        (Page::Game(a), Page::Game(b)) => a.universe == b.universe,
        (Page::Friend(a), Page::Friend(b)) => a.id == b.id,
        _ => mem::discriminant(a) == mem::discriminant(b),
    }
}

/// A place to start from, reached through the menu. Going there ends the way back.
fn in_menu(page: &Page) -> bool {
    matches!(
        page,
        Page::Home
            | Page::Charts
            | Page::Avatar
            | Page::Shop
            | Page::Studio
            | Page::Robux
            | Page::Notifications
            | Page::Settings
    )
}

/// Goes from one page to another. `earlier` are the pages Back leads through, the next one last.
pub(super) fn step(earlier: &mut Vec<Page>, now: &Page, to: &Page) {
    if same_page(now, to) {
        return;
    }
    if earlier.last().is_some_and(|last| same_page(last, to)) {
        earlier.pop();
    } else if in_menu(to) {
        earlier.clear();
    } else {
        if earlier.len() == STEPS {
            earlier.remove(0);
        }
        earlier.push(now.clone());
    }
}

impl DxmApp {
    /// Opens a page, or goes back to it, and loads what it lacks.
    pub(super) fn go(&mut self, page: Page) {
        step(&mut self.earlier, &self.page, &page);
        self.page = page;
        self.update_back();
        if self.page != Page::Login {
            self.stop_sign_in();
        }
        self.arrive();
        self.show_marks();
    }

    /// Loads what takes longest to load, so that it is there when the page is opened.
    pub(super) fn prepare(&mut self, page: &Page) {
        match page {
            Page::Avatar if self.is_signed_in() => self.load_missing_avatar(),
            Page::Shop if self.is_signed_in() => self.load_missing_shop(),
            _ => {}
        }
    }

    /// Opens a page as the only one there is.
    pub(super) fn start_at(&mut self, page: Page) {
        self.earlier.clear();
        self.page = page;
        self.update_back();
    }

    pub(super) fn update_back(&mut self) {
        let start = if self.is_signed_in() { Page::Home } else { Page::Login };
        self.back = self.earlier.last().cloned().unwrap_or(start);
    }

    /// Loads what the open page lacks. What is there stays on screen meanwhile.
    fn arrive(&mut self) {
        match self.page.clone() {
            Page::Home | Page::Charts => self.refresh_older_than(OLD, &[Ask::Charts, Ask::Lists, Ask::Account]),
            Page::Avatar => self.load_missing_avatar(),
            Page::Shop => self.load_missing_shop(),
            Page::Profile => self.ensure_my_profile_loaded(),
            Page::AddFriend => self.load_missing_people(),
            Page::Game(game) => self.load_missing_facts(&game),
            Page::Friend(user) => self.load_missing_person(&user),
            _ => {}
        }
    }

    pub(super) fn refresh_older_than(&mut self, age: Duration, what: &[Ask]) {
        let now = Instant::now();
        for what in what {
            if self.asked.stale(*what, now, age) {
                self.sync(*what);
            }
        }
    }

    pub(super) fn open_chart(&mut self, row: usize) {
        self.chart = row;
        step(&mut self.earlier, &self.page, &Page::Charts);
        self.page = Page::Charts;
        self.update_back();
        self.stop_sign_in();
        self.refresh_older_than(OLD, &[Ask::Charts]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::game;

    fn person(id: u64) -> Page {
        Page::Friend(Player { id, ..Player::default() })
    }

    /// Goes through `way` from Home and then back until there is nothing left.
    fn back_from(way: &[Page]) -> Vec<Page> {
        let (mut earlier, mut now) = (Vec::new(), Page::Home);
        for page in way {
            step(&mut earlier, &now, page);
            now = page.clone();
        }
        let mut seen = Vec::new();
        while let Some(back) = earlier.last().cloned() {
            step(&mut earlier, &now, &back);
            assert!(!same_page(&now, &back), "Back led to the page that was open");
            now = back.clone();
            seen.push(back);
        }
        seen
    }

    #[test]
    fn back_goes_the_same_way_back() {
        let (a, b) = (Page::Game(game(1)), Page::Game(game(2)));
        assert_eq!(back_from(&[a.clone(), person(5), b]), [person(5), a.clone(), Page::Home]);
        // Returning by hand is the same as going back.
        assert_eq!(back_from(&[a.clone(), person(5), a.clone()]), [Page::Home]);
        // The same page again is no step.
        assert_eq!(back_from(&[a.clone(), a]), [Page::Home]);
    }

    #[test]
    fn the_menu_ends_the_way_back() {
        assert!(back_from(&[Page::Game(game(1)), Page::Settings]).is_empty());
        assert_eq!(back_from(&[Page::Charts, Page::Game(game(1))]), [Page::Charts]);
    }

    #[test]
    fn the_way_back_has_an_end() {
        let way: Vec<Page> = (1..=50).map(|id| Page::Game(game(id))).collect();
        assert_eq!(back_from(&way).len(), STEPS);
    }

    #[test]
    fn a_game_stays_the_same_page_while_it_is_loaded() {
        let busier = Game { playing: 900, ..game(1) };
        assert!(same_page(&Page::Game(game(1)), &Page::Game(busier)));
        assert!(!same_page(&Page::Game(game(1)), &Page::Game(game(2))));
        assert!(!same_page(&person(1), &Page::Game(game(1))));
    }

    #[test]
    fn back_never_leads_to_the_open_page() {
        let mut app = DxmApp::for_tests();
        app.go(Page::Game(game(1)));
        assert_eq!(app.back, Page::Home);
        app.go(person(5));
        app.go(app.back.clone());
        assert!(matches!(&app.page, Page::Game(g) if g.universe == 1));
        assert_eq!(app.back, Page::Home);
        app.go(Page::Settings);
        assert_eq!(app.back, Page::Home);
    }
}
