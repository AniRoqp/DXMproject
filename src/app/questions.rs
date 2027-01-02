// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What is being asked for, what was, and when it may be asked again.
//!
//! Every request of the program has a name here. Under that name it is kept when it began, when
//! the last answer came and how often in a row it failed. The pages' loading marks are read from
//! that, timed refreshes go by it, and a failure makes the next try wait.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::shop::Key;
use crate::types::{AvatarTab, SocialTab};

/// Numbers are universes, unless it says otherwise.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Ask {
    Charts,
    /// Recently played and favourites.
    Lists,
    /// Who is signed in, and their friends.
    Account,

    /// Words or a link in the search field.
    Search,
    LinkWindow,
    Facts(u64),
    Passes(u64),
    Servers(u64),
    Vote(u64),
    Favourite(u64),
    /// The two pictures of a game.
    Wide(u64),
    Icon(u64),
    /// Which clip a game has.
    ClipOf(u64),
    /// By the number of the clip.
    Clip(u64),

    Launch,
    Pings,
    /// Where servers stand, one after the other. These go by the number of the search instead, as
    /// the newest may begin while the last one is still on its way to stopping.
    Places,
    /// Name and icon for Discord, by place.
    Place(u64),

    People(SocialTab),
    MorePeople(SocialTab),
    Players,
    MorePlayers,
    /// From here on by person.
    Befriend(u64),
    Reply(u64),
    Person(u64),
    MyProfile,
    Bio,

    Look,
    SaveLook,
    Figure,
    /// The files of accessories, so that they can be moved here.
    Kits,
    Items(AvatarTab),
    Outfits,
    /// Putting one on, or changing the saved ones.
    OutfitChange,
    Item,

    Departments,
    Store,
    Shop,
    MoreShop,
    /// The item that is open.
    ShopItem,
    Recommended,
    /// Whole avatars, and more of them.
    Styles,
    MoreStyles,
    /// What one of them consists of.
    StyleInside,
    Suggestions,
    /// Prices of what is going to be bought.
    Checkout,
    /// By item: making it a favourite, or taking that back.
    Mark(Key),
    /// The avatar with something on that is only tried.
    Fitting,

    Login,
    /// Small jobs nobody waits for, that count whoever is signed in by then.
    Errand,
    Studio,
    /// Any of Windows' windows for choosing a file.
    Dialog,
    Wallpaper,
    Packs,
    Rates,
    Stores,
    RobloxUpdate,
    AppUpdate,
    Patch,
}

const SECOND: Duration = Duration::from_secs(1);

impl Ask {
    /// The answer is about this PC or the same for everybody, so it counts whoever is signed in by
    /// then. Everything else belongs to the account it was asked for.
    pub fn for_everybody(self) -> bool {
        use Ask::*;
        matches!(
            self,
            Launch | Pings | Place(_) | Errand | Dialog | Wallpaper | Packs | Rates | Stores | RobloxUpdate | AppUpdate | Patch
        )
    }

    /// Asking again takes the place of the question under way, and its answer is not wanted any
    /// more. Everything else is simply not asked twice at the same time.
    pub fn newest_counts(self) -> bool {
        use Ask::*;
        matches!(
            self,
            Search | LinkWindow | Players | MorePlayers | People(_) | MorePeople(_) | Servers(_) | Items(_) | Outfits
                | Shop | MoreShop | ShopItem | Styles | MoreStyles | StyleInside | Suggestions | Checkout | Fitting
                | Login | Wallpaper
        )
    }

    /// After this long without an answer it counts as lost. Every worker answers, even one that
    /// breaks, so this is for threads that never began.
    fn patience(self) -> Duration {
        use Ask::*;
        match self {
            Launch => 20 * SECOND,
            Charts | Lists | Account => 30 * SECOND,
            Login | Dialog | Patch => Duration::MAX,
            _ => 180 * SECOND,
        }
    }
}

/// How long to leave something alone that failed this often in a row: 30 seconds, then twice as
/// long each time, and never more than 10 minutes.
pub(super) fn pause_after(failures: u32) -> Duration {
    (SECOND * 30 * (1 << failures.clamp(1, 6) >> 1)).min(SECOND * 600)
}

#[derive(Default)]
struct Timer {
    /// Under way since.
    started: Option<Instant>,
    /// When the last answer came, good or bad.
    ended: Option<Instant>,
    /// In a row.
    failures: u32,
    error: Option<String>,
}

#[derive(Default)]
pub(super) struct Asked {
    timers: HashMap<Ask, Timer>,
    /// Counts what was begun, so that it can be seen whether anything was.
    pub begun: u64,
}

impl Asked {
    pub fn begin(&mut self, what: Ask, now: Instant) {
        self.timers.entry(what).or_default().started = Some(now);
        self.begun += 1;
    }

    pub fn end(&mut self, what: Ask, now: Instant, error: Option<&str>) {
        let timer = self.timers.entry(what).or_default();
        timer.started = None;
        timer.ended = Some(now);
        timer.failures = if error.is_some() { timer.failures + 1 } else { 0 };
        timer.error = error.map(str::to_owned);
    }

    /// Nobody waits for the answer any more.
    pub fn give_up(&mut self, what: Ask) {
        if let Some(timer) = self.timers.get_mut(&what) {
            timer.started = None;
        }
    }

    /// These were never asked for.
    pub fn forget(&mut self, these: impl Fn(Ask) -> bool) {
        self.timers.retain(|what, _| !these(*what));
    }

    pub fn since(&self, what: Ask, now: Instant) -> Option<Instant> {
        let started = self.timers.get(&what)?.started?;
        (now.saturating_duration_since(started) < what.patience()).then_some(started)
    }

    pub fn running(&self, what: Ask, now: Instant) -> bool {
        self.since(what, now).is_some()
    }

    /// What is under way.
    pub fn all_running(&self, now: Instant) -> impl Iterator<Item = Ask> {
        self.timers.keys().copied().filter(move |what| self.running(*what, now))
    }

    pub fn ended(&self, what: Ask) -> Option<Instant> {
        self.timers.get(&what)?.ended
    }

    /// Why the last try failed, if it did.
    pub fn error(&self, what: Ask) -> Option<&String> {
        self.timers.get(&what)?.error.as_ref()
    }

    /// When this is due, if it is to be renewed this often. After a failure the pause counts
    /// instead. `None`: it was never asked for, so at once.
    pub fn next(&self, what: Ask, now: Instant, every: Duration) -> Option<Instant> {
        let timer = self.timers.get(&what)?;
        let last = timer.ended.or(timer.started)?;
        let next = last + if timer.failures > 0 { pause_after(timer.failures) } else { every };
        Some(match self.since(what, now) {
            Some(started) => next.max(started + what.patience().min(SECOND * 3600)),
            None => next,
        })
    }

    pub fn due(&self, what: Ask, now: Instant, every: Duration) -> bool {
        self.next(what, now, every).is_none_or(|at| at <= now)
    }

    /// For what is asked once: not under way, not there yet, and no pause after a failure.
    pub fn may(&self, what: Ask, now: Instant) -> bool {
        self.due(what, now, Duration::ZERO)
    }

    /// Everything that failed up to this often in a row, with the time for the next try.
    pub fn failed(&self, up_to: u32) -> impl Iterator<Item = (Ask, Instant)> {
        self.timers
            .iter()
            .filter(move |(_, timer)| timer.started.is_none() && (1..=up_to).contains(&timer.failures))
            .filter_map(|(what, timer)| Some((*what, timer.ended? + pause_after(timer.failures))))
    }

    /// The user came back and it is older than this. Pauses don't count then.
    pub fn stale(&self, what: Ask, now: Instant, age: Duration) -> bool {
        !self.running(what, now) && self.ended(what).is_none_or(|at| now.saturating_duration_since(at) >= age)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    /// A moment far enough from the start of the PC to go back from.
    fn now() -> Instant {
        Instant::now() + 24 * 60 * MINUTE
    }

    fn ago(now: Instant, secs: u64) -> Instant {
        now - SECOND * secs as u32
    }

    fn with(started: Option<Instant>, ended: Option<Instant>) -> Asked {
        let mut asked = Asked::default();
        asked.timers.insert(Ask::Charts, Timer { started, ended, ..Default::default() });
        asked
    }

    #[test]
    fn a_refresh_is_due_at_the_right_time() {
        let now = now();
        let at = |secs| Some(ago(now, secs));
        assert!(Asked::default().due(Ask::Charts, now, MINUTE), "never asked");
        for (started, ended, due) in [
            (None, at(59), false),
            (None, at(60), true),
            (at(10), at(500), false),
            (at(31), at(500), true),
            (at(10), None, false),
            (at(31), None, false),
            (at(60), None, true),
        ] {
            assert_eq!(with(started, ended).due(Ask::Charts, now, MINUTE), due, "{started:?} {ended:?}");
        }
    }

    #[test]
    fn running_ends_after_half_a_minute_without_an_answer() {
        let now = now();
        assert!(with(Some(ago(now, 10)), None).running(Ask::Charts, now));
        assert!(!with(Some(ago(now, 31)), None).running(Ask::Charts, now));
        assert!(!with(None, Some(now)).running(Ask::Charts, now));
    }

    #[test]
    fn pauses_grow_up_to_ten_minutes() {
        let secs = |n| pause_after(n).as_secs();
        assert_eq!([1, 2, 3, 4, 5, 6, 7, 99].map(secs), [30, 60, 120, 240, 480, 600, 600, 600]);
    }

    #[test]
    fn a_failure_waits_and_a_success_forgets_it() {
        let (now, mut asked) = (now(), Asked::default());
        asked.begin(Ask::MyProfile, now);
        asked.end(Ask::MyProfile, now, Some("No answer."));
        assert_eq!(asked.error(Ask::MyProfile).unwrap(), "No answer.");
        assert!(!asked.may(Ask::MyProfile, now + 29 * SECOND));
        assert!(asked.may(Ask::MyProfile, now + 30 * SECOND));
        asked.end(Ask::MyProfile, now, Some("No answer."));
        assert!(!asked.may(Ask::MyProfile, now + 59 * SECOND));
        asked.end(Ask::MyProfile, now, None);
        assert!(asked.error(Ask::MyProfile).is_none() && asked.may(Ask::MyProfile, now));
        // The pause is also sooner than a long interval.
        asked.end(Ask::Charts, now, Some("No answer."));
        assert!(asked.due(Ask::Charts, now + 30 * SECOND, 60 * MINUTE));
    }

    #[test]
    fn a_new_account_keeps_only_what_is_for_everybody() {
        let (now, mut asked) = (now(), Asked::default());
        for what in [Ask::Lists, Ask::Person(7), Ask::Dialog, Ask::Place(1818)] {
            asked.begin(what, now);
        }
        asked.forget(|what| !what.for_everybody());
        let mut left: Vec<Ask> = asked.all_running(now).collect();
        left.sort_by_key(|what| matches!(what, Ask::Place(_)));
        assert_eq!(left, [Ask::Dialog, Ask::Place(1818)]);
    }
}
