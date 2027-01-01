// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What all answers have in common, and lists that Roblox hands out piece by piece.

use std::collections::HashSet;
use std::hash::Hash;

/// What came of asking somebody else. The text of an error is meant for the user.
pub type Outcome<T> = Result<T, String>;

/// A piece of a long list, or all of it that was asked for so far.
#[derive(Clone, Debug, PartialEq)]
pub struct Batch<T> {
    pub items: Vec<T>,
    /// Roblox's word for where the next piece begins. `None`: that was all.
    pub next: Option<String>,
}

impl<T> Default for Batch<T> {
    fn default() -> Self {
        Self { items: Vec::new(), next: None }
    }
}

impl<T> Batch<T> {
    /// Puts the next piece behind this one, without what is in it already. `key` tells the items
    /// apart.
    pub fn join<K: Eq + Hash>(&mut self, more: Self, key: impl Fn(&T) -> K) {
        self.next = more.next;
        self.add(more.items, key);
    }

    /// The same, but the list goes on where it did before.
    pub fn add<K: Eq + Hash>(&mut self, more: Vec<T>, key: impl Fn(&T) -> K) {
        let mut known: HashSet<K> = self.items.iter().map(&key).collect();
        self.items.extend(more.into_iter().filter(|item| known.insert(key(item))));
    }
}

/// Which piece it is: the one a list begins with, or the one after those that are there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    First,
    Next,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_are_joined_without_repeating_anything() {
        let piece = |items: &[i32], next: Option<&str>| Batch { items: items.to_vec(), next: next.map(str::to_owned) };
        let mut list = Batch::default();
        list.join(piece(&[1, 2], Some("b")), |n| *n);
        list.join(piece(&[2, 3], Some("c")), |n| *n);
        assert_eq!(list, piece(&[1, 2, 3], Some("c")));
        list.add(vec![3, 4, 4], |n| *n);
        assert_eq!(list, piece(&[1, 2, 3, 4], Some("c")));
        list.join(Batch::default(), |n| *n);
        assert_eq!(list, piece(&[1, 2, 3, 4], None));
    }
}
