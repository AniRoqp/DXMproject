// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What a build with the feature `demo` shows in place of an account, and what it refuses. Charts,
//! games, pictures and servers come from Roblox as always, which needs no account.

use super::{DxmApp, DEMO};
use crate::api;
use crate::servers::Whereabouts;
use crate::types::*;

/// What would change something at Roblox, on this PC, or in the list of accounts. This is the one
/// place where that is stopped; the pages only leave out a few buttons.
pub(super) fn refused(action: &Action) -> bool {
    use Action::*;
    DEMO && matches!(
        action,
        SignIn
            | SwitchAccount(_)
            | RemoveAccount(_)
            | SignOut
            | Vote(..)
            | Play(_)
            | JoinPlace(_)
            | JoinPrivateServer(..)
            | JoinServer(..)
            | JoinNearest(_)
            | SendFriendRequest(..)
            | AcceptFriendRequest(..)
            | DeclineFriendRequest(..)
            | SaveBio(_)
            | SaveOutfit(_)
            | OverwriteOutfit(_)
            | RenameOutfit(..)
            | DeleteOutfit(_)
            | OpenInStudio(_)
            | ChoosePlaceFile
            | KillRobloxProcesses
    )
}

/// Somebody who doesn't exist, with Roblox's oldest accounts as friends. Slow: it asks for faces.
pub(super) fn account() -> (Me, Vec<Player>) {
    let person = |id, name: &str, shown: &str, doing| Player {
        id,
        names: Names::new(name, shown),
        now: Now { doing, ..Now::default() },
        ..Player::default()
    };
    let mut friends = vec![
        Player {
            now: Now { doing: Doing::Playing, at: "Crossroads".to_owned(), place: Some(1818) },
            ..person(156, "builderman", "builderman", Doing::Playing)
        },
        person(2, "John", "John Doe", Doing::Online),
        person(3, "Jane", "Jane Doe", Doing::Building),
        person(1, "demo", "Demo Player", Doing::Online),
    ];
    api::enrich_users(&mut friends, None);
    let player = friends.pop().unwrap_or_default();
    (Me { player, body: String::new(), friends: 128, robux: Some(12_345) }, friends)
}

impl DxmApp {
    /// Lists of games for somebody who never played: some from the charts.
    pub(super) fn fill_demo_lists(&mut self) {
        let Some(Ok(rows)) = &self.sorts else { return };
        let (Some(first), Some(last)) = (rows.first(), rows.last()) else { return };
        if self.recent.is_empty() {
            self.recent = first.games.iter().skip(2).take(10).cloned().collect();
            self.favs = last.games.iter().take(5).cloned().collect();
            self.fav_ids = self.favs.iter().map(|game| game.place).collect();
        }
        // Real games, but nobody recommended them.
        if !rows.iter().any(|row| row.home) {
            let mut games: Vec<Game> = Vec::new();
            for game in rows.iter().rev().flat_map(|row| &row.games) {
                if games.len() < 40 && games.iter().all(|known| known.universe != game.universe) {
                    games.push(game.clone());
                }
            }
            let few = Sort { title: "Because you played".to_owned(), games: first.games.iter().rev().take(10).cloned().collect(), home: true };
            let many = Sort { title: "Recommended For You".to_owned(), games, home: true };
            if many.games.len() >= 30 {
                self.sorts.iter_mut().flatten().for_each(|rows| rows.extend([few.clone(), many.clone()]));
            }
        }
    }

    /// Only somebody who is signed in may ask where servers are.
    pub(super) fn make_up_places(&mut self, jobs: Vec<String>) {
        let sites = [0, 0, 1, 0, 3, 11].into_iter().cycle().map(Whereabouts::Site);
        self.atlas.places.extend(jobs.into_iter().zip(sites));
        self.atlas.note = Some("These places are made up for the demo.".to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::game;

    #[test]
    fn places_are_made_up_in_turn() {
        let mut app = DxmApp::for_tests();
        app.make_up_places((0..7).map(|n| format!("job {n}")).collect());
        let sites: Vec<_> = (0..7).map(|n| app.atlas.site(&format!("job {n}")).unwrap()).collect();
        assert_eq!(sites, [0, 0, 1, 0, 3, 11, 0]);
        assert!(app.atlas.note.is_some());
    }

    #[test]
    fn lists_come_from_the_charts() {
        let mut app = DxmApp::for_tests();
        let row = |ids: std::ops::Range<u64>| Sort { title: "Top".into(), games: ids.map(game).collect(), ..Sort::default() };
        app.sorts = Some(Ok(vec![row(1..30), row(50..60)]));
        app.fill_demo_lists();
        let ids = |games: &[Game]| games.iter().map(|game| game.universe).collect::<Vec<_>>();
        assert_eq!(ids(&app.recent), (3..13).collect::<Vec<_>>());
        assert_eq!(ids(&app.favs), (50..55).collect::<Vec<_>>());
        app.sorts = Some(Ok(vec![row(80..99)]));
        app.fill_demo_lists();
        assert_eq!(app.recent[0].universe, 3, "they stay as they are");
    }

    #[cfg(feature = "demo")]
    #[test]
    fn the_demo_leaves_everything_outside_alone() {
        let mut app = DxmApp::for_tests();
        let outfit = || Outfit { id: 7, name: "Mine".into(), picture: String::new(), own: true };
        let all = vec![
            Action::SignIn,
            Action::SwitchAccount(2),
            Action::RemoveAccount(2),
            Action::SignOut,
            Action::Vote(5, Some(Vote::Up)),
            Action::Play(game(5)),
            Action::JoinPlace(50),
            Action::JoinPrivateServer(50, "abc".into()),
            Action::JoinServer(50, "job".into()),
            Action::JoinNearest(50),
            Action::SendFriendRequest(7, "mika".into()),
            Action::AcceptFriendRequest(7, "mika".into()),
            Action::DeclineFriendRequest(7, "mika".into()),
            Action::SaveBio("Hello".into()),
            Action::SaveOutfit("Mine".into()),
            Action::OverwriteOutfit(outfit()),
            Action::RenameOutfit(outfit(), "Mine".into()),
            Action::DeleteOutfit(outfit()),
            Action::OpenInStudio(crate::studio::Target::Start),
            Action::ChoosePlaceFile,
            Action::KillRobloxProcesses,
        ];
        for action in all {
            app.status.clear();
            assert_eq!(app.questions(|app| app.do_action(action)), 0);
            assert!(app.status.contains("demo"), "{}", app.status);
        }
        assert!(app.is_signed_in() && app.sign_in.is_none() && app.just_launched.is_empty());
    }
}
