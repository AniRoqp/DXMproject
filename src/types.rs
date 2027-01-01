use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use eframe::egui;
use serde_json::Value;
use crate::avatar_3d;
use crate::video_preview;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum BgMode {
    #[default]
    ThemeDefault,
    SolidColor,
    Wallpaper,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TextColorMode {
    #[default]
    Auto,
    White,
    Green,
    Dark,
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub dark: bool,
    pub bg_mode: BgMode,
    pub bg_color: [u8; 3],
    pub bg_wallpaper: String,
    pub bg_overlay: f32,
    pub text_mode: TextColorMode,
    pub borders_color: Option<[u8; 3]>,
    pub profile_color: Option<[u8; 3]>,
    pub friends_color: Option<[u8; 3]>,
    pub games_border_color: Option<[u8; 3]>,
    pub text_border_color: Option<[u8; 3]>,
    pub target_fps: Option<u32>,
    pub ram_limit_mb: Option<u32>,
    pub cpu_limit_pct: Option<u8>,
    pub glass_edition: bool,
    pub glass_opacity: f32,
    pub glass_highlight: f32,
    pub corner_roundness: u8,
    pub discord_rpc_enabled: bool,
    pub discord_rpc_show_idle: bool,
    pub discord_rpc_app_id: String,
    pub tray_enabled: bool,
    pub tray_minimize_on_close: bool,
    pub start_with_windows: bool,
    pub start_minimized_to_tray: bool,
    pub auto_close_roblox: bool,
    pub notifications_silent: bool,
    pub auto_check_updates: bool,
    pub overlay: crate::overlay::OverlayConfig,
    /// Accessories and layers go on next to each other instead of replacing the same kind.
    pub avatar_stack: bool,
    /// Send avatar changes to Roblox right away.
    pub avatar_autosave: bool,
    pub servers: crate::servers::ServerConfig,
    /// Currency prices are shown in. Empty: whatever Roblox charges here.
    pub robux_currency: String,
    pub layout: crate::layout::Layout,
    /// The grey Windows title bar instead of the app's own.
    pub native_frame: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dark: true,
            bg_mode: BgMode::ThemeDefault,
            bg_color: [22, 30, 46],
            bg_wallpaper: String::new(),
            bg_overlay: 0.42,
            text_mode: TextColorMode::Auto,
            borders_color: None,
            profile_color: None,
            friends_color: None,
            games_border_color: None,
            text_border_color: None,
            target_fps: None,
            ram_limit_mb: None,
            cpu_limit_pct: None,
            glass_edition: false,
            glass_opacity: 0.56,
            glass_highlight: 0.72,
            corner_roundness: 24,
            discord_rpc_enabled: true,
            discord_rpc_show_idle: true,
            discord_rpc_app_id: String::new(),
            tray_enabled: true,
            tray_minimize_on_close: true,
            start_with_windows: false,
            start_minimized_to_tray: true,
            auto_close_roblox: true,
            notifications_silent: false,
            auto_check_updates: true,
            overlay: Default::default(),
            avatar_stack: true,
            avatar_autosave: true,
            servers: Default::default(),
            robux_currency: String::new(),
            layout: Default::default(),
            native_frame: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Game {
    pub universe_id: u64,
    pub place_id: u64,
    pub name: String,
    pub creator: String,
    pub creator_verified: bool,
    pub playing: u64,
    pub up: u64,
    pub down: u64,
    pub description: String,
}

impl Game {
    pub fn rating(&self) -> String {
        let total = self.up + self.down;
        if total == 0 {
            "--".to_string()
        } else {
            format!("{}%", self.up * 100 / total)
        }
    }
}

#[derive(Clone, Debug)]
pub struct Sort {
    pub title: String,
    pub games: Vec<Game>,
}

#[derive(Clone, Debug)]
pub struct ResolvedGameLink {
    pub game: Game,
    pub place_id: u64,
    pub private_server_code: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ManualGameIntent {
    Open,
    Favorite,
    Play,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GameTab {
    About,
    Store,
    Servers,
}

impl GameTab {
    pub fn label(self) -> &'static str {
        match self {
            Self::About => "About",
            Self::Store => "Store",
            Self::Servers => "Servers",
        }
    }
}

#[derive(Clone, Debug)]
pub struct GamePassItem {
    pub id: u64,
    pub name: String,
    pub description: String,
    pub price: Option<u64>,
    pub is_for_sale: bool,
    pub is_owned: bool,
    pub thumb: String,
}

#[derive(Clone, Debug)]
pub struct ServerItem {
    pub id: String,
    pub playing: u64,
    pub max_players: u64,
    pub ping: Option<u64>,
    pub fps: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct GameExtra {
    pub universe_id: u64,
    pub verified_creator: bool,
    pub favorites: u64,
    pub visits: u64,
    pub max_players: u64,
    pub created: String,
    pub updated: String,
    pub genre: String,
    pub subgenre: String,
    pub maturity_short: String,
    pub maturity_detail: String,
    pub voice_chat: Option<bool>,
    pub camera: Option<bool>,
    pub is_favorited_api: Option<bool>,
    pub can_vote: bool,
    pub user_vote: Option<bool>,
    pub media: Vec<String>,
    pub preview_video_id: Option<u64>,
    pub passes: Vec<GamePassItem>,
    pub passes_loaded: bool,
    pub servers: Vec<ServerItem>,
    pub servers_cursor: Option<String>,
    pub servers_loaded: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct User {
    pub id: u64,
    pub name: String,
    pub display: String,
    pub headshot: String,
    pub presence: u8,
    pub location: String,
    pub place_id: Option<u64>,
    pub verified: bool,
}

#[derive(Clone, Debug)]
pub struct Profile {
    pub user: User,
    pub friends: u64,
    pub avatar: String,
    pub robux: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AvatarAsset {
    pub id: u64,
    pub name: String,
    pub asset_type_id: u64,
    pub asset_type_name: String,
    pub thumb: String,
    pub meta: Option<Value>,
    pub creator_name: String,
    pub creator_verified: bool,
    pub price: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AvatarScales {
    pub height: f32,
    pub width: f32,
    pub head: f32,
    pub depth: f32,
    pub proportion: f32,
    pub body_type: f32,
}

/// Exact colours of head, torso, right arm, left arm, right leg and left leg.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyColors(pub [[u8; 3]; 6]);

#[derive(Clone, Debug)]
pub struct OutfitItem {
    pub id: u64,
    pub name: String,
    pub thumb: String,
    pub is_editable: bool,
}

#[derive(Clone, Debug)]
pub struct PaletteColor {
    pub name: String,
    pub color: [u8; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct AvatarState {
    pub avatar_type: String,
    pub scales: AvatarScales,
    pub colors: BodyColors,
    pub wearing: Vec<AvatarAsset>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AvatarTab {
    Wearing,
    Outfits,
    Accessories,
    Hair,
    Shirts,
    Pants,
    TShirts,
    Layered,
    Faces,
    BodyParts,
    Animations,
    Body,
}

impl AvatarTab {
    pub const ALL: [Self; 12] = [
        Self::Wearing,
        Self::Outfits,
        Self::Accessories,
        Self::Hair,
        Self::Shirts,
        Self::Pants,
        Self::TShirts,
        Self::Layered,
        Self::Faces,
        Self::BodyParts,
        Self::Animations,
        Self::Body,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Wearing => "Wearing",
            Self::Outfits => "Outfits",
            Self::Accessories => "Accessories",
            Self::Hair => "Hair",
            Self::Shirts => "Shirts",
            Self::Pants => "Pants",
            Self::TShirts => "T-Shirts",
            Self::Layered => "Layered",
            Self::Faces => "Faces & Heads",
            Self::BodyParts => "Body Parts",
            Self::Animations => "Animations",
            Self::Body => "Body & Skin",
        }
    }

    pub fn inventory_query(self) -> Option<&'static str> {
        match self {
            Self::Accessories => {
                Some("Hat,FaceAccessory,NeckAccessory,ShoulderAccessory,FrontAccessory,BackAccessory,WaistAccessory")
            }
            Self::Hair => Some("HairAccessory"),
            Self::Shirts => Some("Shirt"),
            Self::Pants => Some("Pants"),
            Self::TShirts => Some("TShirt"),
            Self::Layered => Some(
                "ShirtAccessory,TShirtAccessory,PantsAccessory,JacketAccessory,SweaterAccessory,ShortsAccessory,LeftShoeAccessory,RightShoeAccessory,DressSkirtAccessory",
            ),
            Self::Faces => Some("Face,DynamicHead"),
            Self::BodyParts => Some("Head,DynamicHead,Torso,LeftArm,RightArm,LeftLeg,RightLeg"),
            Self::Animations => Some(
                "IdleAnimation,WalkAnimation,RunAnimation,JumpAnimation,FallAnimation,ClimbAnimation,SwimAnimation",
            ),
            Self::Wearing | Self::Outfits | Self::Body => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyPartFilter {
    All,
    Head,
    Torso,
    LeftArm,
    RightArm,
    LeftLeg,
    RightLeg,
}

impl BodyPartFilter {
    pub const ALL: [Self; 7] = [
        Self::All,
        Self::Head,
        Self::Torso,
        Self::LeftArm,
        Self::RightArm,
        Self::LeftLeg,
        Self::RightLeg,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Head => "Heads",
            Self::Torso => "Torsos",
            Self::LeftArm => "L Arms",
            Self::RightArm => "R Arms",
            Self::LeftLeg => "L Legs",
            Self::RightLeg => "R Legs",
        }
    }

    pub fn matches(self, asset: &AvatarAsset) -> bool {
        let tid = asset.asset_type_id;
        let tname = asset.asset_type_name.as_str();
        match self {
            Self::All => true,
            Self::Head => matches!(tid, 17 | 79) || tname == "Head" || tname == "DynamicHead",
            Self::Torso => tid == 27 || tname == "Torso",
            Self::LeftArm => tid == 29 || tname == "LeftArm" || tname == "Left Arm",
            Self::RightArm => tid == 28 || tname == "RightArm" || tname == "Right Arm",
            Self::LeftLeg => tid == 30 || tname == "LeftLeg" || tname == "Left Leg",
            Self::RightLeg => tid == 31 || tname == "RightLeg" || tname == "Right Leg",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutfitFilter {
    All,
    Saved,
    Characters,
}

impl OutfitFilter {
    pub const ALL: [Self; 3] = [Self::All, Self::Saved, Self::Characters];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Saved => "Saved",
            Self::Characters => "Characters",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct OmniHome {
    pub continue_unis: Option<Vec<u64>>,
    pub topics: Vec<(String, Vec<u64>)>,
}

#[derive(Clone, Debug, Default)]
pub struct SavedSyncData {
    pub remote_recent: Option<Vec<Game>>,
    pub fallback_recent: Option<Vec<Game>>,
    pub remote_favs: Option<Vec<Game>>,
    pub fallback_favs: Option<Vec<Game>>,
}

#[derive(Clone, Debug, Default)]
pub struct UserSearchPage {
    pub users: Vec<User>,
    pub verified: HashSet<u64>,
    pub next_cursor: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct PlayerBadge {
    pub id: u64,
    pub name: String,
    pub description: String,
    pub icon: String,
    pub awarded_date: String,
}

#[derive(Clone, Debug, Default)]
pub struct FriendProfile {
    pub user: User,
    pub description: String,
    pub created: String,
    pub verified: bool,
    pub friends: u64,
    pub followers: u64,
    pub following: u64,
    pub avatar: String,
    pub playing_game: Option<Game>,
    pub experiences: Vec<Game>,
    pub favorites: Vec<Game>,
    pub badges: Vec<PlayerBadge>,
    pub currently_wearing: Vec<AvatarAsset>,
}

#[derive(Clone, Copy)]
pub struct CardPreview<'a> {
    pub universe_id: u64,
    pub texture: Option<&'a egui::TextureHandle>,
    pub is_loading: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Home,
    Charts,
    Search,
    Game(Game),
    Friend(User),
    AddFriend,
    Profile,
    Avatar,
    Notifications,
    Robux,
    Settings,
    Login,
}

pub struct QuickLoginState {
    pub code: String,
    pub qr_uri: String,
    pub qr_bytes: Option<Vec<u8>>,
    pub status_text: String,
    pub error: Option<String>,
    pub cancel: Arc<AtomicBool>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum SocialTab {
    #[default]
    Requests,
    Friends,
    Followers,
    Following,
}

impl SocialTab {
    pub const ALL: [SocialTab; 4] = [
        SocialTab::Requests,
        SocialTab::Friends,
        SocialTab::Followers,
        SocialTab::Following,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SocialTab::Requests => "Requests",
            SocialTab::Friends => "Friends",
            SocialTab::Followers => "Followers",
            SocialTab::Following => "Following",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToastKind {
    FriendRequest,
    UpdateAvailable,
    Success,
    Error,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotificationSource {
    RobloxApi,
    App,
    Process,
}

impl NotificationSource {
    pub fn label(self) -> &'static str {
        match self {
            NotificationSource::RobloxApi => "Roblox API",
            NotificationSource::App => "DXMproject",
            NotificationSource::Process => "Process",
        }
    }
}

#[derive(Clone, Debug)]
pub enum ToastAction {
    AcceptFriendRequest { uid: u64, uname: String },
    OpenRequests,
    UpdateApp,
    OpenUrl(String),
    KillRoblox,
}

#[derive(Clone, Debug)]
pub struct NotificationItem {
    pub id: u64,
    pub source: NotificationSource,
    pub kind: ToastKind,
    pub title: String,
    pub body: String,
    pub avatar: Option<String>,
    pub primary_action: Option<(String, ToastAction)>,
    pub secondary_action: Option<(String, ToastAction)>,
    pub created_secs: f64,
    pub read: bool,
}

#[derive(Clone, Debug)]
pub struct ToastNotification {
    pub id: u64,
    pub kind: ToastKind,
    pub title: String,
    pub body: String,
    pub avatar: Option<String>,
    pub primary_action: Option<(String, ToastAction)>,
    pub secondary_action: Option<(String, ToastAction)>,
    pub created_at: f64,
    pub duration: f64,
    pub paused_at: Option<f64>,
    pub dismissed_at: Option<f64>,
}

pub enum Action {
    Go(Page),
    GoChart(usize),
    RefreshGames,
    HoverGame(u64),
    Open(Game),
    OpenFriend(User),
    OpenAddFriend,
    SearchUsers(String),
    LoadMoreUsers,
    SendFriendRequest(u64, String),
    SelectSocialTab(SocialTab),
    RefreshSocialTab(SocialTab),
    LoadMoreSocialTab(SocialTab),
    AcceptFriendRequest(u64, String),
    DeclineFriendRequest(u64, String),
    Play(Game),
    JoinPlace(u64),
    JoinPrivateServer(u64, String),
    OpenManualGame,
    ToggleFav(Game),
    SelectGameTab(GameTab),
    GameMediaStep(i32),
    GameMediaSelect(usize),
    JoinServer(u64, String),
    /// Finds the nearest open server of a place and joins it.
    JoinNearest(u64),
    StopSearching,
    MeasurePings,
    Customize,
    /// Reads Roblox's prices and the exchange rates.
    LoadRobux,
    /// Reads the App Store page of every country.
    ReadStores,
    /// Asks where the listed servers of a place are.
    LocateServers(u64),
    VoteGame(u64, Option<bool>),
    RefreshServers(u64, u64),
    LoadMoreServers(u64, u64),
    SelectAvatarTab(AvatarTab),
    RefreshAvatar,
    RefreshAvatarTab(AvatarTab),
    LoadMoreAvatarTab(AvatarTab),
    ToggleWearAsset(AvatarAsset),
    WearAssetId(u64),
    WearOutfit(OutfitItem),
    SaveOutfit(String),
    OverwriteOutfit(OutfitItem),
    RenameOutfit(OutfitItem, String),
    DeleteOutfit(OutfitItem),
    DismissAvatarErr,
    RefreshMyProfile,
    SaveBio(String),
    OpenUrl(String),
    StartQuickLogin,
    AddAccount,
    SwitchAccount(u64),
    RemoveAccount(u64),
    SignOut,
    KillRobloxProcesses,
}

pub enum Msg {
    Sorts(Result<Vec<Sort>, String>),
    /// First page of `Sorts`, sent early so an empty home screen fills in sooner.
    SortsEarly(Vec<Sort>),
    /// Slow startup facts gathered off the UI thread.
    SystemInfo {
        player_path: Option<std::path::PathBuf>,
        handler: String,
        startup_enabled: bool,
    },
    Search(String, Result<Vec<Game>, String>),
    Lookup(Result<ResolvedGameLink, String>),
    ManualGameLookup {
        intent: ManualGameIntent,
        result: Result<ResolvedGameLink, String>,
    },
    Details(Option<Game>),
    SavedSynced(SavedSyncData),
    RecentPlaceResolved(Game),
    Thumbs {
        wide: HashMap<u64, String>,
        icon: HashMap<u64, String>,
    },
    MyProfile(Result<FriendProfile, String>),
    BioSaved(Result<String, String>),
    FriendProfile(u64, Result<FriendProfile, String>),
    FriendSearchResult(bool, Result<UserSearchPage, String>),
    FriendRequestDone(u64, String, Result<(), String>),
    SocialListLoaded {
        tab: SocialTab,
        append: bool,
        res: Result<(Vec<User>, Option<String>), String>,
    },
    FriendRequestResponded {
        uid: u64,
        uname: String,
        accepted: bool,
        res: Result<(), String>,
    },
    GameExtraLoaded(Box<GameExtra>),
    GamePassesLoaded(u64, Result<Vec<GamePassItem>, String>),
    GameServersLoaded(u64, bool, Result<(Vec<ServerItem>, Option<String>), String>),
    /// Data centre and how far it is.
    RegionPing(usize, Option<crate::servers::Ping>),
    RegionPingsDone,
    /// The picture chosen for a block of the home page.
    BlockPicture(u32, String),
    RobuxPacks(Result<Vec<crate::robux::Pack>, String>),
    RobuxRates(Result<crate::robux::Rates, String>),
    StoresRead(Result<crate::robux::Stores, String>),
    /// Server id, where it is.
    ServerPlace(String, crate::servers::Whereabouts),
    LocateDone(u64, Option<String>),
    /// Search number, place, and the chosen server with its data centre and distance.
    NearestFound(u64, u64, Result<(String, usize, f32), String>),
    GameVoteDone(u64, Option<bool>, Result<(), String>),
    GameFavDone(u64, bool, Result<(), String>),
    AvatarLoaded(Result<(AvatarState, Vec<PaletteColor>), String>),
    AvatarInventory(AvatarTab, bool, Result<(Vec<AvatarAsset>, Option<String>), String>),
    AvatarOutfits(u32, Result<(Vec<OutfitItem>, bool), String>),
    OutfitActionDone(Result<String, String>),
    /// What was sent, and the items Roblox refused.
    AvatarSaved(Box<AvatarState>, Result<Vec<u64>, String>),
    /// Full body and headshot.
    AvatarPictures([String; 2]),
    AvatarItemFound(Result<AvatarAsset, String>),
    OutfitFound(String, Result<crate::wardrobe::OutfitLook, String>),
    Avatar3DLoaded(u64, Result<avatar_3d::Loaded, String>),
    AuthSession(Result<(Profile, Vec<User>), String>),
    QuickLoginCreated {
        code: String,
        qr_bytes: Option<Vec<u8>>,
    },
    QuickLoginStatus {
        code: String,
        status: String,
        account: Option<String>,
    },
    QuickLoginDone(Result<String, String>),
    ServerLogoutDone(Result<(), String>),
    LaunchResult(Result<String, String>),
    RobloxAppClosed,
    RobloxSessionUpdated(Option<u64>),
    DiscordGameResolved(u64, Option<(Game, Option<String>)>),
    TrayAction(crate::tray::TrayEvent),
    RobloxBackgroundDetected { pid: u32, is_playing: bool },
    RobloxBackgroundKilled { pid: u32 },
    GameVideoIdResolved(u64, Option<u64>),
    VideoPreviewLoaded(u64, Result<Arc<video_preview::DecodedPreviewVideo>, String>),
    WallpaperPicked(Option<String>),
    WallpaperLoaded(String, Result<egui::ColorImage, String>),
    UpdateCheckResult(bool, Result<Option<(String, String)>, String>),
    AppUpdateCheckResult(bool, Result<Option<crate::updater::AppRelease>, String>),
    AppPatchDone(
        String,
        Result<(Option<crate::updater::LiveHotfix>, Option<std::path::PathBuf>), String>,
    ),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_asset(id: u64, type_id: u64, type_name: &str) -> AvatarAsset {
        AvatarAsset {
            id,
            name: type_name.to_string(),
            asset_type_id: type_id,
            asset_type_name: type_name.to_string(),
            thumb: String::new(),
            meta: None,
            creator_name: String::new(),
            creator_verified: false,
            price: None,
        }
    }

    #[test]
    fn body_parts_tab_and_filters_match_expected_slots() {
        let q = AvatarTab::BodyParts.inventory_query().unwrap();
        for token in ["Head", "Torso", "LeftArm", "RightArm", "LeftLeg", "RightLeg"] {
            assert!(q.contains(token), "missing {token} in query {q}");
        }

        let head = mk_asset(1, 17, "Head");
        let torso = mk_asset(2, 27, "Torso");
        let r_arm = mk_asset(3, 28, "Right Arm");
        let l_leg = mk_asset(4, 30, "LeftLeg");

        assert!(BodyPartFilter::All.matches(&torso));
        assert!(BodyPartFilter::Head.matches(&head));
        assert!(!BodyPartFilter::Head.matches(&torso));
        assert!(BodyPartFilter::Torso.matches(&torso));
        assert!(BodyPartFilter::RightArm.matches(&r_arm));
        assert!(BodyPartFilter::LeftLeg.matches(&l_leg));
        assert!(!BodyPartFilter::LeftArm.matches(&r_arm));
    }
}
