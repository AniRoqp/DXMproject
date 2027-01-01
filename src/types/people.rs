// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Players: as a line in a list, the one who is signed in, and a whole profile.

use super::{Wearable, Game};

/// Anybody on Roblox, the way a list shows them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Player {
    pub id: u64,
    pub names: Names,
    pub verified: bool,
    /// A picture of the head.
    pub face: String,
    pub now: Now,
}

/// What somebody is called.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Names {
    /// The one written with an @. Nobody else has it.
    pub user: String,
    /// The one they chose to be seen by. May be empty.
    pub shown: String,
}

impl Names {
    pub fn new(user: impl Into<String>, shown: impl Into<String>) -> Self {
        Self { user: user.into(), shown: shown.into() }
    }

    /// What to call them, as not everybody chose a name of their own.
    pub fn best(&self) -> &str {
        if self.shown.trim().is_empty() { &self.user } else { &self.shown }
    }
}

/// What somebody is up to, as far as they let us know.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Now {
    pub doing: Doing,
    /// Roblox's words for where they are, mostly the name of the game.
    pub at: String,
    /// The place to join them in.
    pub place: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Doing {
    #[default]
    Offline,
    /// On the website or in the app.
    Online,
    Playing,
    /// In Studio.
    Building,
}

/// The account that is signed in.
#[derive(Clone, Debug)]
pub struct Me {
    pub player: Player,
    /// A picture of the whole body.
    pub body: String,
    pub friends: u64,
    /// `None` is not 0: it could not be read, and then no number is shown.
    pub robux: Option<u64>,
}

/// What a profile page tells, somebody else's or one's own.
#[derive(Clone, Debug, Default)]
pub struct Profile {
    pub player: Player,
    /// The whole body, for when there is no picture of the head.
    pub body: String,
    pub bio: String,
    /// The day they came to Roblox: `YYYY-MM-DD`, or empty.
    pub joined: String,
    pub circle: Circle,
    pub games: TheirGames,
    pub worn: Vec<Wearable>,
    /// Newest first.
    pub badges: Vec<Badge>,
}

/// How many people somebody knows.
#[derive(Clone, Copy, Debug, Default)]
pub struct Circle {
    pub friends: u64,
    pub followers: u64,
    pub following: u64,
}

#[derive(Clone, Debug, Default)]
pub struct TheirGames {
    /// The one they are in right now, if it may be known.
    pub playing: Option<Game>,
    pub made: Vec<Game>,
    pub liked: Vec<Game>,
}

/// Something a game gave them for what they did in it.
#[derive(Clone, Debug, Default)]
pub struct Badge {
    pub id: u64,
    pub name: String,
    /// What it takes to get it.
    pub about: String,
    pub picture: String,
    /// `YYYY-MM-DD`, or empty.
    pub earned: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everybody_has_something_to_be_called_by() {
        for (user, shown, best) in [("lea_01", "Lea", "Lea"), ("lea_01", "", "lea_01"), ("lea_01", "  ", "lea_01"), ("", "", "")] {
            assert_eq!(Names::new(user, shown).best(), best);
        }
    }
}
