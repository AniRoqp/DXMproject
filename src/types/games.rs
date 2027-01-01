// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Games, and everything Roblox tells about one.
//!
//! Here and in `people` and `avatar`, pictures are links as text, and an empty one means that there
//! is none yet. Counts are 0 when Roblox doesn't say.

use std::collections::HashMap;

/// Roblox calls it an experience.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Game {
    /// The experience itself. Pictures, votes and favourites go by this number.
    pub universe: u64,
    /// The place it starts in. Joining goes by this one, and so do the lists on disk. 0 if unknown.
    pub place: u64,
    pub name: String,
    /// What its makers wrote.
    pub about: String,
    pub creator: Creator,
    /// People in it right now.
    pub playing: u64,
    pub votes: Votes,
}

/// The player or the group behind something.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Creator {
    pub name: String,
    pub verified: bool,
}

/// Thumbs up or thumbs down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vote {
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Votes {
    pub up: u64,
    pub down: u64,
}

impl Votes {
    /// How many are good ones, such as `90%`.
    pub fn rating(self) -> String {
        let (up, down) = (u128::from(self.up), u128::from(self.down));
        (up * 100).checked_div(up + down).map_or_else(|| "--".to_owned(), |percent| format!("{percent}%"))
    }

    /// The same as a part of 1, for a bar.
    pub fn share_up(self) -> Option<f32> {
        let all = self.up.saturating_add(self.down);
        (all > 0).then(|| (self.up as f64 / all as f64) as f32)
    }

    /// One player thinks differently than before.
    pub fn change(&mut self, before: Option<Vote>, after: Option<Vote>) {
        for (count, way) in [(&mut self.up, Vote::Up), (&mut self.down, Vote::Down)] {
            let by = i64::from(after == Some(way)) - i64::from(before == Some(way));
            *count = count.saturating_add_signed(by);
        }
    }
}

/// One row of games, as Roblox puts them together. Never empty.
#[derive(Clone, Debug, Default)]
pub struct Sort {
    pub title: String,
    pub games: Vec<Game>,
    /// From the player's own page on Roblox. The others are the charts, which are the same for everybody.
    pub home: bool,
}

/// Links to the pictures of games, by universe.
#[derive(Clone, Debug, Default)]
pub struct Covers {
    pub wide: HashMap<u64, String>,
    /// The square ones.
    pub icon: HashMap<u64, String>,
}

/// Recently played and favourite games.
#[derive(Clone, Debug, Default)]
pub struct SavedLists {
    /// This PC knows a game that was started a moment ago, which Roblox's list doesn't have yet.
    pub recent: BothSides,
    /// Those of this PC are only looked up when Roblox gave no list.
    pub favs: BothSides,
}

/// A list as Roblox has it, and as it is remembered here.
///
/// `None` means it could not be found out, so what is on screen stays. An empty list is a real answer.
#[derive(Clone, Debug, Default)]
pub struct BothSides {
    pub roblox: Option<Vec<Game>>,
    pub here: Option<Vec<Game>>,
}

/// What a pasted link or number leads to.
#[derive(Clone, Debug)]
pub struct LinkedGame {
    pub game: Game,
    /// The place to join. Not always the one the game starts in.
    pub place: u64,
    /// The code that opens a private server.
    pub private_server: Option<String>,
}

/// The button pressed under "add by link". It travels with the question, so the answer knows what to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LinkUse {
    Open,
    Favorite,
    Play,
}

/// What the page of a game shows beyond `Game`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameFacts {
    pub universe: u64,
    /// Newer than the one in `Game`; the badge shows if either says so.
    pub creator_verified: bool,
    pub genre: Genre,
    pub dates: Dates,
    pub visits: u64,
    pub favorites: u64,
    /// People one server holds.
    pub server_size: u64,
    pub chat: Chat,
    pub maturity: Maturity,
    pub mine: Opinion,
    pub gallery: Gallery,
}

/// Roblox's words for it. Either may be empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Genre {
    pub main: String,
    pub sub: String,
}

/// Month/day/year. `None`: Roblox didn't say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dates {
    pub created: Option<String>,
    pub updated: Option<String>,
}

/// Whether players can talk to each other. Roblox only says it to somebody who is signed in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Chat {
    pub voice: Option<bool>,
    pub camera: Option<bool>,
}

/// Who it is for, in Roblox's words, and what in it is the reason.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Maturity {
    pub label: String,
    pub reasons: String,
}

/// What the signed-in player thinks of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Opinion {
    /// `None`: Roblox didn't say, so the list on this PC decides.
    pub favorite: Option<bool>,
    pub vote: Option<Vote>,
    /// Roblox would take a vote from this account.
    pub may_vote: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gallery {
    pub pictures: Vec<String>,
    /// The number of the preview video.
    pub clip: Option<u64>,
}

/// Something a game sells for good.
#[derive(Clone, Debug)]
pub struct GamePass {
    pub id: u64,
    pub name: String,
    pub about: String,
    pub picture: String,
    pub offer: Offer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    /// The signed-in player has it already.
    Owned,
    /// The price in Robux.
    ForSale(u64),
    NotForSale,
}

/// One public server.
#[derive(Clone, Debug)]
pub struct Server {
    /// Roblox's name for it, which joining goes by.
    pub job: String,
    pub seats: Seats,
    /// The average of the people in it, in milliseconds. Says nothing about this PC.
    pub ping: Option<u64>,
    pub fps: Option<f64>,
}

#[derive(Clone, Copy, Debug)]
pub struct Seats {
    pub taken: u64,
    pub all: u64,
}

impl Seats {
    pub fn full(self) -> bool {
        self.taken >= self.all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rating_rounds_down_and_never_overflows() {
        for (up, down, expected) in [
            (0, 0, "--"),
            (9, 1, "90%"),
            (2, 1, "66%"),
            (999, 1, "99%"),
            (1, 0, "100%"),
            (0, 5, "0%"),
            (u64::MAX, 0, "100%"),
            (u64::MAX, u64::MAX, "50%"),
        ] {
            assert_eq!(Votes { up, down }.rating(), expected, "{up} up, {down} down");
        }
    }

    #[test]
    fn the_share_of_votes_up_fits_a_bar() {
        let share = |up, down| Votes { up, down }.share_up();
        assert!((share(13_100_000, 1_100_000).unwrap() - 0.92).abs() < 0.005);
        assert_eq!((share(0, 0), share(0, 3), share(u64::MAX, u64::MAX)), (None, Some(0.0), Some(1.0)));
    }

    #[test]
    fn a_vote_moves_the_numbers() {
        let (up, down) = (Some(Vote::Up), Some(Vote::Down));
        for (before, after, expected) in [
            (None, up, (6, 5)),
            (None, down, (5, 6)),
            (up, down, (4, 6)),
            (down, up, (6, 4)),
            (up, None, (4, 5)),
            (down, None, (5, 4)),
            (up, up, (5, 5)),
            (None, None, (5, 5)),
        ] {
            let mut votes = Votes { up: 5, down: 5 };
            votes.change(before, after);
            assert_eq!((votes.up, votes.down), expected, "{before:?} to {after:?}");
        }
        let mut none = Votes::default();
        none.change(up, None);
        assert_eq!(none, Votes::default(), "never below nothing");
    }
}
