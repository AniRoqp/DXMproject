// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What the user can set. `crate::auth` keeps it on disk, checks it there, and explains the file.

use super::{Rgb, Saved};
use crate::layout::Layout;
use crate::overlay::OverlayConfig;
use crate::servers::ServerConfig;
use crate::studio::StudioConfig;

choices! {
    /// What is behind the pages.
    #[derive(Default)]
    pub enum Background {
        /// The built-in picture, or a plain light background in the light theme.
        #[default]
        Waves = "Waves" => "default",
        Color = "Solid Color" => "color",
        /// The user's own, dimmed.
        Picture = "Wallpaper" => "wallpaper",
    }
}

/// Only a settings file edited by hand ever says anything but `Auto`, and no page is drawn by it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TextColor {
    #[default]
    Auto,
    White,
    Green,
    Dark,
}

impl Saved for TextColor {
    const NAMES: &'static [(Self, &'static str)] =
        &[(Self::Auto, "auto"), (Self::White, "white"), (Self::Green, "green"), (Self::Dark, "dark")];
}

#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    pub style: Style,
    pub layout: Layout,
    /// Windows draws the title bar and its buttons.
    pub native_frame: bool,
    /// News only goes on the list, without a pop-up.
    pub silent: bool,
    /// Look for new versions without being asked.
    pub check_updates: bool,
    pub tray: TraySettings,
    pub startup: Startup,
    pub limits: Limits,
    pub discord: DiscordSettings,

    // Roblox
    /// Written into Roblox's own settings. `None` leaves those alone.
    pub fps: Option<u32>,
    /// Close what Roblox leaves running after a game.
    pub close_roblox: bool,
    pub overlay: OverlayConfig,
    pub servers: ServerConfig,
    pub studio: StudioConfig,
    pub avatar: AvatarSettings,
    /// Three letters, such as `THB`. Empty: the currency of Roblox's own price list.
    pub currency: String,
}

/// How the program looks.
#[derive(Clone, PartialEq, Debug)]
pub struct Style {
    pub dark: bool,
    pub back: Backdrop,
    pub frost: Frost,
    /// How round cards are, in points from 6 to 28.
    pub radius: u8,
    pub lines: Lines,
    pub text: TextColor,
}

/// What is behind the pages. The colour and the picture are kept while something else is shown.
#[derive(Clone, PartialEq, Debug)]
pub struct Backdrop {
    pub shows: Background,
    pub color: Rgb,
    /// Its path, or empty.
    pub picture: String,
    /// How much the picture is dimmed, 0 to 0.85.
    pub dim: f32,
}

/// Frosted cards on a flat background.
#[derive(Clone, PartialEq, Debug)]
pub struct Frost {
    pub on: bool,
    /// 0.20 to 0.92.
    pub opacity: f32,
    /// How much light their edge catches, 0 to 1.
    pub light: f32,
}

/// Outlines in a colour of the user's own. `None` leaves one to the theme.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Lines {
    /// The four below win over this one.
    pub all: Option<Rgb>,
    /// Profile cards: the outline, and a hint of it on the card itself.
    pub profile: Option<Rgb>,
    /// The same for cards of friends.
    pub friends: Option<Rgb>,
    /// Around pictures of games.
    pub games: Option<Rgb>,
    /// Text boxes and plain buttons.
    pub fields: Option<Rgb>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct TraySettings {
    pub on: bool,
    /// The close button only hides the window. Needs the icon.
    pub close_hides: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Startup {
    /// The registry decides; this is put right at every start.
    pub with_windows: bool,
    /// In the tray, if it was Windows that started the program.
    pub hidden: bool,
}

/// How much of the PC this app may take. `None` leaves it to the app.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Limits {
    /// 128 to 4096.
    pub ram_mb: Option<u32>,
    /// Of the whole processor, 10 to 99.
    pub cpu_percent: Option<u8>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct DiscordSettings {
    pub on: bool,
    /// Also say so while only this app is open.
    pub when_idle: bool,
    /// The user's own Discord application. Empty: the built-in one.
    pub app_id: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct AvatarSettings {
    /// Two hats, or two jackets, at the same time. Off: the new one replaces the old.
    pub stack: bool,
    /// Changes go to Roblox by themselves. Off: there is a Save button.
    pub autosave: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            style: Style::default(),
            layout: Layout::default(),
            native_frame: false,
            silent: false,
            check_updates: true,
            tray: TraySettings { on: true, close_hides: true },
            startup: Startup { with_windows: false, hidden: true },
            limits: Limits::default(),
            discord: DiscordSettings { on: true, when_idle: true, app_id: String::new() },
            fps: None,
            close_roblox: true,
            overlay: OverlayConfig::default(),
            servers: ServerConfig::default(),
            studio: StudioConfig::default(),
            avatar: AvatarSettings { stack: true, autosave: true },
            currency: String::new(),
        }
    }
}

impl Default for Style {
    fn default() -> Self {
        let (back, frost) = (Backdrop::default(), Frost::default());
        Self { dark: true, back, frost, radius: 24, lines: Lines::default(), text: TextColor::Auto }
    }
}

impl Default for Backdrop {
    fn default() -> Self {
        Self { shows: Background::Waves, color: [22, 30, 46], picture: String::new(), dim: 0.42 }
    }
}

impl Default for Frost {
    fn default() -> Self {
        Self { on: false, opacity: 0.56, light: 0.72 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_user_starts_with_these() {
        let s = Settings::default();
        let on = [
            s.style.dark, s.discord.on, s.discord.when_idle, s.tray.on, s.tray.close_hides,
            s.startup.hidden, s.close_roblox, s.check_updates, s.avatar.stack, s.avatar.autosave,
        ];
        let off = [s.style.frost.on, s.startup.with_windows, s.silent, s.native_frame];
        assert_eq!((on, off), ([true; 10], [false; 4]));

        let Style { back, frost, radius, lines, text, .. } = s.style;
        assert_eq!((back.shows, back.color, text), (Background::Waves, [22, 30, 46], TextColor::Auto));
        assert_eq!((back.dim, frost.opacity, frost.light, radius), (0.42, 0.56, 0.72, 24));
        assert_eq!([lines.all, lines.profile, lines.friends, lines.games, lines.fields], [None; 5]);
        assert_eq!((s.fps, s.limits.ram_mb, s.limits.cpu_percent), (None, None, None));
        assert_eq!([back.picture, s.discord.app_id, s.currency], [""; 3]);
        assert_eq!((s.overlay, s.servers), (OverlayConfig::default(), ServerConfig::default()));
        assert_eq!((s.studio, s.layout), (StudioConfig::default(), Layout::default()));
    }
}
