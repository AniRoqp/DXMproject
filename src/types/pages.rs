// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What the window is showing.

use std::sync::Arc;

use eframe::egui;

use super::{Game, Player};

/// `Game` and `Friend` carry what is known already, so there is something to see while the rest loads.
#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Login,
    Home,
    Charts,
    Search,
    Game(Game),
    /// Friends, requests, and the search for players.
    AddFriend,
    /// Somebody else's profile.
    Friend(Player),
    /// One's own.
    Profile,
    Avatar,
    /// Roblox's Marketplace.
    Shop,
    Studio,
    Robux,
    Notifications,
    Settings,
}

choices! {
    pub enum GameTab {
        About = "About",
        Store = "Store",
        Servers = "Servers",
    }
}

choices! {
    /// Tabs of the friends page.
    #[derive(Default)]
    pub enum SocialTab {
        #[default]
        Requests = "Requests",
        Friends = "Friends",
        Followers = "Followers",
        Following = "Following",
    }
}

/// The video of the game under the mouse, lent to the pages for one frame.
#[derive(Clone, Copy)]
pub struct Preview<'a> {
    pub universe: u64,
    pub clip: Clip<'a>,
}

#[derive(Clone, Copy)]
pub enum Clip<'a> {
    Loading,
    Picture(&'a egui::TextureHandle),
}

impl<'a> Preview<'a> {
    pub fn of(self, universe: u64) -> Option<Clip<'a>> {
        (self.universe == universe).then_some(self.clip)
    }
}

/// The own bio while it is being rewritten.
pub struct BioDraft {
    pub text: String,
    /// Why Roblox would not have it.
    pub refused: Option<String>,
}

/// Signing in with a code, while its window is open.
pub struct SignIn {
    pub step: SignInStep,
    /// Only kept. The thread behind it asks Roblox until this is dropped.
    pub _wanted: Arc<()>,
}

/// How far that has come.
pub enum SignInStep {
    /// Roblox hasn't sent the code yet.
    Asking,
    Code(LoginCode),
    /// Why there is no code, or why it is of no use any more.
    Failed(String),
}

pub struct LoginCode {
    pub text: String,
    /// The same as a picture. Without it the text alone will do.
    pub picture: Option<CodePicture>,
    pub typed: Typed,
}

pub struct CodePicture {
    /// What egui knows it by. Each code needs its own, or the previous one stays on screen.
    pub uri: String,
    pub png: Vec<u8>,
}

/// Whether somebody has typed the code and only has to approve it there.
pub enum Typed {
    NotYet,
    By(String),
    /// Roblox didn't say who.
    BySomebody,
}
