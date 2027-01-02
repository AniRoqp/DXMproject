// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! `Action`: what the user wants. `Msg`: what a thread found out.

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;

use super::*;
use crate::{api, avatar_3d, robux, servers, shop, studio, tray, updater, video_preview, wardrobe};

/// Collected while a frame is drawn, and carried out in the same order right after it.
///
/// Numbers stand for a person, for a game (its universe) or, where it is about joining, for a place.
#[derive(Clone)]
pub enum Action {
    // Getting around
    Go(Page),
    /// The mouse is on its tab, so it will most likely be opened.
    Prepare(Page),
    /// The charts, with this row of the list open.
    GoChart(usize),
    Open(Game),
    OpenFriend(Player),
    OpenAddFriend,
    /// The same page, with the requests in front.
    OpenRequests,
    /// The home page, ready to be rearranged.
    Customize,
    /// In the browser.
    OpenUrl(String),
    /// In Explorer.
    ShowFolder(PathBuf),

    // Accounts
    /// With a code, also for one more account.
    SignIn,
    SwitchAccount(u64),
    /// Forgets a saved account. The first one left takes over if it was the one in use.
    RemoveAccount(u64),
    SignOut,

    // Games
    /// Charts, lists and account, all again.
    RefreshGames,
    /// The mouse is on this game. Sent in every frame for as long as it is.
    HoverGame(u64),
    /// Opens the "add by link" window.
    OpenManualGame,
    ToggleFav(Game),
    /// `None` takes the vote back.
    Vote(u64, Option<Vote>),
    SelectGameTab(GameTab),
    /// That many pictures on, or back. It goes round.
    GameMediaStep(i32),
    GameMediaSelect(usize),

    // Joining
    /// Through the nearest server, if the user set it so.
    Play(Game),
    JoinPlace(u64),
    /// Place, code of the link.
    JoinPrivateServer(u64, String),
    /// Place, job id.
    JoinServer(u64, String),
    JoinNearest(u64),
    /// Gives up on `JoinNearest`.
    StopSearching,

    // Servers
    /// Universe first, then place. The same for the next.
    RefreshServers(u64, u64),
    LoadMoreServers(u64, u64),
    /// Asks where the listed servers of this place are.
    LocateServers(u64),
    MeasurePings,

    // People
    SearchUsers(String),
    LoadMoreUsers,
    /// Here and below: who, and their @name.
    SendFriendRequest(u64, String),
    AcceptFriendRequest(u64, String),
    DeclineFriendRequest(u64, String),
    SelectSocialTab(SocialTab),
    RefreshSocialTab(SocialTab),
    LoadMoreSocialTab(SocialTab),
    RefreshMyProfile,
    SaveBio(String),

    // Avatar
    /// Also has Roblox draw the picture again.
    RefreshAvatar,
    SelectAvatarTab(AvatarTab),
    /// Only for tabs with an `inventory_query`.
    RefreshAvatarTab(AvatarTab),
    LoadMoreAvatarTab(AvatarTab),
    ToggleWorn(Wearable),
    /// By its number.
    WearItem(u64),
    WearOutfit(Outfit),
    /// The look of this moment, under this name.
    SaveOutfit(String),
    /// Puts the look of this moment in its place.
    OverwriteOutfit(Outfit),
    RenameOutfit(Outfit, String),
    DeleteOutfit(Outfit),
    DismissAvatarErr,

    Shop(shop::Wish),

    // Studio, Robux, Roblox
    LoadStudio,
    OpenInStudio(studio::Target),
    /// Asks for a place file, then opens it.
    ChoosePlaceFile,
    LoadRobux,
    /// Prices in the App Store of every country.
    ReadStores,
    KillRobloxProcesses,

    // This app
    /// The limits for memory and CPU were changed.
    ApplyLimits,
    /// Gives back what isn't needed right now.
    FreeMemory,
    /// Closes this app, updates it and opens it again.
    UpdateApp,
}

/// The text of an error is meant for the user.
///
/// It has no `Debug` on purpose: `SignedIn` holds a session, which must never reach the log.
/// Large contents go in a `Box` or an `Arc`, because most messages are tiny.
pub enum Msg {
    /// An answer that belongs to the account that was signed in when it was asked for.
    ///
    /// The app keeps a number that goes up with every sign-in, every switch and every sign-out.
    /// Whoever asks on behalf of an account takes the number along, and sends the answer wrapped in
    /// it. If the number has moved on by the time the answer arrives, it is thrown away unopened.
    /// Otherwise a slow answer would put the friends, the look or the name of the last account on
    /// the next one, and could even save that name together with the wrong session.
    ///
    /// What is the same for everybody, such as charts or pictures, needs no wrapping.
    ForAccount(u32, Box<Msg>),

    // Signing in
    /// `picture` is the same code as a PNG.
    LoginCode { code: String, picture: Option<Vec<u8>> },
    /// On the other device. `by` is the @name, if Roblox says so.
    CodeTyped { code: String, by: Option<String> },
    /// The session itself. A secret.
    SignedIn(Outcome<String>),
    /// Who is signed in, and their friends. `Session expired`, `401` or `403` in the error signs out.
    Account(Outcome<(Me, Vec<Player>)>),
    /// Whether Roblox ended the session.
    SignedOut(Outcome<()>),

    // Lists of games
    /// The first rows, ahead of `Charts`. Only for a page that is still empty.
    FirstCharts(Vec<Sort>),
    Charts(Outcome<Vec<Sort>>),
    /// What the search for `words` found.
    Found { words: String, games: Outcome<Vec<Game>> },
    Lists(SavedLists),
    /// A game that was joined by number, now with its name.
    RecentGame(Game),
    /// To add to those already known. Mostly only one of the two kinds is filled.
    Pictures(Covers),
    /// The game behind a link in the search field.
    LinkInSearch(Outcome<LinkedGame>),
    /// The same for the "add by link" window.
    LinkInWindow { wanted: LinkUse, found: Outcome<LinkedGame> },

    // One game
    /// `None`: nothing to report.
    Details(Option<Game>),
    Facts(Box<GameFacts>),
    Passes { universe: u64, passes: Outcome<Vec<GamePass>> },
    Servers { universe: u64, piece: Piece, servers: Outcome<Batch<Server>> },
    /// Whether Roblox took the vote, and whether it took the star.
    Voted { universe: u64, vote: Option<Vote>, done: Outcome<()> },
    Starred { universe: u64, on: bool, done: Outcome<()> },
    /// The number of a game's video. `None`: it has none.
    ClipOf { universe: u64, clip: Option<u64> },
    ClipReady { clip: u64, video: Outcome<Arc<video_preview::DecodedPreviewVideo>> },

    // Servers
    /// One for each of `servers::SITES`, then `PingsDone`. `None`: nothing answered.
    Ping { site: usize, ping: Option<servers::Ping> },
    PingsDone,
    /// One for each server that was asked about, then `LocatingDone`.
    Located { job: String, at: servers::Whereabouts },
    /// `search` is its number, here and below, because a newer one may have begun. `note`: why it
    /// stopped early.
    LocatingDone { search: u64, note: Option<String> },
    Nearest { search: u64, place: u64, found: Outcome<servers::Near> },

    // People
    MyProfile(Outcome<Profile>),
    /// The new text.
    BioSaved(Outcome<String>),
    Person { id: u64, profile: Outcome<Profile> },
    /// What the search for players found.
    Players { piece: Piece, found: Outcome<Batch<Player>> },
    /// `name` is the @name, here and in the next one.
    RequestSent { id: u64, name: String, done: Outcome<()> },
    RequestAnswered { id: u64, name: String, accepted: bool, done: Outcome<()> },
    People { tab: SocialTab, piece: Piece, people: Outcome<Batch<Player>> },

    // Avatar
    /// What the user wears at Roblox, and the skin colours to choose from. Without any they could not
    /// be read, so the old ones stay.
    Look(Outcome<(AvatarLook, Vec<SkinTone>)>),
    /// The whole body and the head. An empty one isn't ready yet.
    FlatPictures([String; 2]),
    Figure { of: u64, figure: Outcome<avatar_3d::Loaded> },
    /// The files of some accessories are there, or lost.
    Kits,
    Items { tab: AvatarTab, piece: Piece, items: Outcome<Batch<Wearable>> },
    Outfits { piece: Piece, outfits: Outcome<Batch<Outfit>> },
    /// The one the user typed the number of.
    Item(Outcome<Wearable>),
    /// What is in an outfit the user wants to wear.
    OutfitOpened { name: String, look: Outcome<wardrobe::OutfitLook> },
    /// What to tell the user.
    OutfitsChanged(Outcome<String>),
    /// What was sent, and the items Roblox refused.
    LookSaved { sent: Box<AvatarLook>, refused: Outcome<Vec<u64>> },

    Shop(shop::Answer),

    // Roblox
    /// What takes a moment to find out about this PC, once after the start.
    ThisPc {
        /// `None`: Roblox is not installed.
        player: Option<PathBuf>,
        /// In words: the program that opens Roblox links.
        handler: String,
        /// DXMproject starts with Windows.
        startup: bool,
        /// Studio is installed.
        studio: bool,
    },
    /// What to tell the user.
    Launched(Outcome<String>),
    /// The place being played. 0 if it can't be told, `None` if nothing is.
    Plays(Option<u64>),
    RobloxClosed,
    /// A player that runs on without a game, and one that was ended for that.
    PlayerStays { pid: u32 },
    PlayerEnded { pid: u32 },
    /// The game and its icon, for Discord.
    PlaceKnown { place: u64, found: Option<(Game, Option<String>)> },

    // Studio. The number is the account it was asked for
    StudioLocal(u64, studio::Local),
    StudioCreations(u64, Outcome<studio::Creations>),
    StudioNewest(Outcome<studio::Newest>),
    StudioOpened(Outcome<()>),
    /// How many are open.
    StudioRunning(usize),

    // Robux
    RobuxPacks(Outcome<Vec<robux::Pack>>),
    RobuxRates(Outcome<robux::Rates>),
    StoresRead(Outcome<robux::Stores>),

    // Files the user chose. `None`: changed their mind
    PlaceFileChosen(Option<String>),
    WallpaperChosen(Option<String>),
    /// For a block of the home page.
    BlockPicture { block: u32, path: String },
    /// The path comes along to see whether it is still the one that is set.
    Wallpaper { path: String, picture: Outcome<egui::ColorImage> },

    // This app
    Tray(tray::Pick),
    /// Whether there is a newer Roblox, and a newer DXMproject. `asked`: the user wants to hear it
    /// either way.
    RobloxChecked { asked: bool, newer: Outcome<Option<api::RobloxBuild>> },
    AppChecked { asked: bool, newer: Outcome<Option<updater::Release>> },
    /// The program to start the next time.
    PatchLoaded { version: String, program: Outcome<PathBuf> },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_can_come_from_any_thread() {
        fn sendable<T: Send + 'static>() {}
        sendable::<Msg>();
    }

    #[test]
    fn a_wrapped_answer_keeps_its_number_and_its_contents() {
        let (send, receive) = std::sync::mpsc::channel();
        send.send(Msg::ForAccount(7, Box::new(Msg::StudioRunning(2)))).unwrap();
        let Msg::ForAccount(7, inner) = receive.recv().unwrap() else { panic!("another message") };
        assert!(matches!(*inner, Msg::StudioRunning(2)));
    }
}
