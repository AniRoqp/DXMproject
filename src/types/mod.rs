// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The words the parts of the program use with each other. Plain data: no network, no disk, no
//! clock.
//!
//! They meet in `messages`. While a page is drawn it pushes `Action`s, which the app carries out
//! once the frame is done. Slow work runs on threads of its own, and each answers with a `Msg`.

/// What can be picked from a row or a list, in the order it is shown, each with the word on it.
///
/// A choice that is saved also gets its name in the file, behind an arrow. The word may change any
/// day, the name never.
macro_rules! choices {
    (
        $(#[$about:meta])*
        pub enum $name:ident { $($(#[$note:meta])* $choice:ident = $label:literal,)+ }
    ) => {
        $(#[$about])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub enum $name { $($(#[$note])* $choice,)+ }

        impl $name {
            #[allow(dead_code, reason = "not every choice is shown as a list")]
            pub const ALL: [Self; [$($label),+].len()] = [$(Self::$choice),+];

            pub fn label(self) -> &'static str {
                match self { $(Self::$choice => $label,)+ }
            }
        }
    };
    (
        $(#[$about:meta])*
        pub enum $name:ident { $($(#[$note:meta])* $choice:ident = $label:literal => $saved:literal,)+ }
    ) => {
        choices! {
            $(#[$about])*
            pub enum $name { $($(#[$note])* $choice = $label,)+ }
        }

        impl $crate::types::Saved for $name {
            const NAMES: &'static [(Self, &'static str)] = &[$((Self::$choice, $saved)),+];
        }
    };
}
pub(crate) use choices;

/// A choice with a name of its own in a file.
pub trait Saved: Copy + PartialEq + 'static {
    const NAMES: &'static [(Self, &'static str)];

    fn saved(self) -> &'static str {
        Self::NAMES.iter().find(|(choice, _)| *choice == self).map_or("", |(_, name)| name)
    }

    /// Nothing when the file says something else.
    fn from_saved(v: &Value) -> Option<Self> {
        Self::NAMES.iter().find(|(_, name)| v == name).map(|(choice, _)| *choice)
    }
}

use serde_json::Value;

mod avatar;
mod games;
mod lists;
mod messages;
mod notices;
mod pages;
mod people;
mod settings;

pub use avatar::*;
pub use games::*;
pub use lists::*;
pub use messages::*;
pub use notices::*;
pub use pages::*;
pub use people::*;
pub use settings::*;

/// Red, green, blue.
pub type Rgb = [u8; 3];

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::fmt::Debug;
    use std::hash::Hash;

    use super::*;

    fn check<T: Copy + Eq + Hash + Debug>(all: &[T], label: fn(T) -> &'static str, expected: &[&str]) {
        assert_eq!(all.iter().map(|c| label(*c)).collect::<Vec<_>>(), expected);
        assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len());
        assert_eq!(expected.iter().collect::<HashSet<_>>().len(), all.len(), "two look the same: {expected:?}");
    }

    #[test]
    fn rows_are_in_order_and_say_the_right_words() {
        check(&GameTab::ALL, GameTab::label, &["About", "Store", "Servers"]);
        check(&SocialTab::ALL, SocialTab::label, &["Requests", "Friends", "Followers", "Following"]);
        check(&OutfitFilter::ALL, OutfitFilter::label, &["All", "Saved", "Characters"]);
        check(
            &BodyPartFilter::ALL,
            BodyPartFilter::label,
            &["All", "Heads", "Torsos", "L Arms", "R Arms", "L Legs", "R Legs"],
        );
        check(
            &AvatarTab::ALL,
            AvatarTab::label,
            &[
                "Wearing", "Outfits", "Accessories", "Hair", "Shirts", "Pants", "T-Shirts", "Layered",
                "Faces & Heads", "Body Parts", "Animations", "Body & Skin",
            ],
        );
        assert_eq!(SocialTab::default(), SocialTab::Requests);
    }
}
