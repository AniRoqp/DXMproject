use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};
use eframe::egui::{self, RichText, Sense};

use crate::avatar_3d::{Avatar3DState, load_avatar_3d_data};
use crate::cache::{self, HomeSnapshot};
use crate::images::{self, RemoteImages};
use crate::overlay::Overlay;
use crate::pace::{sync_pace, Presence, REFOCUS_STALE};
use crate::discord_rpc::{DiscordActivity, DiscordRpcClient, DiscordRpcConfig};
use crate::fastflags::{load_fastflags, save_fastflags, sync_client_fastflags, FastFlagsConfig};
use crate::tray::{
    is_windows_startup_enabled, sync_windows_startup_path_if_enabled, TrayController, TrayEvent,
    TrayState,
};
use crate::types::*;
use crate::theme::*;
use crate::auth::*;
use crate::roblox_process::*;
use crate::api::*;
use crate::video_preview;
use crate::ui::glass::SkinPixels;
use crate::ui::shell::{Shell, BAR_H, PAGE_W};
use crate::updater::*;

/// Pictures and fonts, decoded while the window and the graphics device are still being created.
pub struct StartupArt {
    skin: SkinPixels,
    fonts: Vec<(&'static str, Vec<u8>)>,
}

impl StartupArt {
    pub fn load() -> Self {
        Self { skin: SkinPixels::decode(), fonts: read_system_fonts() }
    }
}

pub struct DxmApp {
    pub ctx: egui::Context,
    pub tx: Sender<Msg>,
    pub rx: Receiver<Msg>,
    pub sid: String,
    pub images: RemoteImages,
    pub shell: Shell,
    snapshot_dirty: bool,
    snapshot_saved: Instant,

    pub page: Page,
    pub back: Page,
    pub status: String,
    pub settings: Settings,
    pub player_path: Option<PathBuf>,
    pub handler: String,

    pub cookie: Option<String>,
    pub quick_login: Option<QuickLoginState>,

    pub search: String,
    pub searched: String,
    pub searching: bool,
    pub results: Option<Result<Vec<Game>, String>>,
    pub manual_game_open: bool,
    pub manual_game_input: String,
    pub manual_game_loading: bool,
    pub manual_game_focus_requested: bool,
    pub manual_game_err: Option<String>,
    pub active_private_server: Option<(u64, u64, String)>,

    pub sorts: Option<Result<Vec<Sort>, String>>,
    pub chart: usize,

    pub recent_ids: Vec<u64>, // place ids
    pub recent: Vec<Game>,
    pub fav_ids: Vec<u64>, // place ids
    pub favs: Vec<Game>,

    pub wide: HashMap<u64, String>,
    pub icon: HashMap<u64, String>,
    pub requested: HashMap<u64, Instant>,
    pub game_video_ids: HashMap<u64, Option<u64>>,
    pub video_id_requested: HashSet<u64>,
    pub decoded_videos: HashMap<u64, Arc<video_preview::DecodedPreviewVideo>>,
    pub video_lru: Vec<u64>,
    pub video_decode_requested: HashSet<u64>,
    pub hovered_game_id: Option<u64>,
    pub hover_start: Option<Instant>,
    pub hover_play_start: Option<Instant>,
    pub active_video_texture: Option<(u64, u64, egui::TextureHandle)>,

    pub sorts_sync_started: Option<Instant>,
    pub saved_sync_started: Option<Instant>,
    pub auth_sync_started: Option<Instant>,
    pub last_sorts_sync: Option<Instant>,
    pub last_saved_sync: Option<Instant>,
    pub last_auth_sync: Option<Instant>,
    pub just_launched: Vec<(u64, Instant)>,
    pub pending_favs: HashMap<u64, (bool, Instant)>,
    pub was_focused: bool,
    pub auto_close_flag: Arc<AtomicBool>,
    pub watcher_stop: Arc<AtomicBool>,
    pub last_roblox_launch_ms: Arc<AtomicU64>,

    pub friend_names: Vec<String>,
    pub friends: Vec<User>,
    pub friends_err: Option<String>,
    pub adding_friend: bool,
    pub new_friend: String,
    pub friend_searched: String,
    pub friend_searching: bool,
    pub friend_search_loading_more: bool,
    pub friend_search_cursor: Option<String>,
    pub friend_search_verified: HashSet<u64>,
    pub friend_search_results: Option<Result<Vec<User>, String>>,
    pub friend_sent: HashSet<u64>,
    pub social_tab: SocialTab,
    pub social_lists: HashMap<SocialTab, Vec<User>>,
    pub social_cursors: HashMap<SocialTab, Option<String>>,
    pub social_loading: HashSet<SocialTab>,
    pub social_loading_more: HashSet<SocialTab>,
    pub social_errs: HashMap<SocialTab, String>,
    pub social_responding: HashSet<u64>,
    pub toasts: Vec<ToastNotification>,
    pub next_toast_id: u64,
    pub known_friend_requests: Option<HashSet<u64>>,
    pub last_requests_poll: Option<Instant>,
    pub notification_history: Vec<NotificationItem>,
    pub roblox_update_available: Option<(String, String)>,
    pub seen_notifications: SeenNotifications,
    pub notified_kill_pids: HashSet<u32>,
    pub last_autokill_toast: Option<Instant>,
    pub app_update_available: Option<AppRelease>,
    pub app_update_checking: bool,
    pub app_update_checked: Option<Instant>,
    pub app_update_status: Option<String>,
    pub app_update_downloading: bool,
    pub app_update_progress: Option<(Arc<AtomicU64>, Arc<AtomicU64>)>,
    pub app_update_error: Option<String>,
    pub app_patch_applied: Option<String>,
    pub app_staged_patch: Option<PathBuf>,

    pub username: String,
    pub me: Option<Profile>,
    pub me_err: Option<String>,

    pub my_profile: Option<FriendProfile>,
    pub my_profile_loading: bool,
    pub my_profile_err: Option<String>,
    pub profile_bio_expanded: bool,
    pub profile_editing: bool,
    pub profile_edit_bio: String,
    pub profile_saving_bio: bool,
    pub profile_save_err: Option<String>,

    pub friend_profile: Option<FriendProfile>,
    pub friend_loading: bool,
    pub friend_err: Option<String>,

    pub wardrobe: crate::wardrobe::Wardrobe,
    pub avatar_palette: Vec<PaletteColor>,
    pub avatar_loading: bool,
    pub avatar_err: Option<String>,
    pub avatar_tab: AvatarTab,
    pub avatar_search: String,
    /// Which body part gets the next colour; none means all of them.
    pub avatar_part: Option<usize>,
    /// What is typed in the colour and item ID boxes.
    pub avatar_hex: String,
    pub avatar_item_id: String,
    pub avatar_item_loading: bool,
    /// Accessory whose sliders are open.
    pub avatar_fitting: Option<u64>,
    pub avatar_renaming: Option<(u64, String)>,
    pub avatar_items: HashMap<AvatarTab, Vec<AvatarAsset>>,
    pub avatar_cursors: HashMap<AvatarTab, Option<String>>,
    pub avatar_items_loading: Option<AvatarTab>,
    pub avatar_items_err: Option<String>,
    pub avatar_outfits: Option<Vec<OutfitItem>>,
    pub avatar_outfits_page: u32,
    pub avatar_outfits_more: bool,
    pub avatar_outfits_loading: bool,
    pub avatar_outfits_err: Option<String>,
    pub avatar_body_part_filter: BodyPartFilter,
    pub avatar_outfit_filter: OutfitFilter,
    pub avatar_save_outfit_open: bool,
    pub avatar_save_outfit_name: String,
    pub avatar_outfit_saving: bool,
    pub avatar_3d: Avatar3DState,

    pub game_tab: GameTab,
    pub game_extra: Option<GameExtra>,
    pub game_media_idx: usize,
    pub game_passes_loading: bool,
    pub game_passes_err: Option<String>,
    pub game_servers_loading: bool,
    pub game_servers_err: Option<String>,
    pub atlas: crate::servers::Atlas,
    /// Number of the newest server search; older ones stop when it changes.
    pub server_search: Arc<AtomicU64>,
    /// The place whose nearest server is being looked for.
    pub joining_nearest: Option<u64>,
    pub show_all_regions: bool,
    pub shelf: crate::robux::Shelf,
    pub settings_part: usize,
    pub editor: crate::ui::customize::Editor,

    pub wallpaper_tex: Option<(String, egui::TextureHandle)>,
    pub wallpaper_loading: Option<String>,
    pub wallpaper_err: Option<String>,
    pub settings_advanced_open: bool,
    pub last_ram_trim_check: Option<Instant>,
    pub discord_rpc: DiscordRpcClient,
    pub app_started_epoch_secs: u64,
    pub active_roblox_place_id: Option<u64>,
    pub active_roblox_started_at: Option<u64>,
    pub pending_discord_launch: Option<(u64, Option<Game>, Instant)>,
    pub discord_resolved_games: HashMap<u64, (Game, Option<String>)>,
    pub discord_resolving_places: HashSet<u64>,
    pub tray: TrayController,
    pub overlay: Overlay,
    pub window_visible: bool,
    pub tray_minimize_balloon_shown: bool,
    pub allow_close_exit: bool,
    pub pending_start_in_tray_frames: u8,
    pub startup_err: Option<String>,

    pub saved_accounts: Vec<StoredAccount>,
    pub fastflags: FastFlagsConfig,
    pub ff_new_key: String,
    pub ff_new_val: String,
    pub ff_json_buf: String,
    pub ff_json_open: bool,
    pub ff_err: Option<String>,
}


impl DxmApp {
    pub fn new(cc: &eframe::CreationContext<'_>, start_in_tray: bool, art: StartupArt) -> Self {
        let (tx, rx) = channel();
        let sid = new_session_id();
        let cookie = if DEMO { Some("demo".to_owned()) } else { load_cookie() };
        let logged_in = cookie.is_some();
        let mut settings = load_settings();
        if DEMO {
            settings.tray_enabled = false;
            settings.discord_rpc_enabled = false;
            settings.auto_close_roblox = false;
            settings.auto_check_updates = false;
        }
        let settings = settings;
        let tray = TrayController::new(
            TrayState {
                enabled: settings.tray_enabled && !DEMO,
                window_visible: !start_in_tray,
                status_line: if logged_in {
                    "Starting session...".to_string()
                } else {
                    "Not signed in".to_string()
                },
                tooltip: "DXMproject".to_string(),
                discord_rpc_enabled: settings.discord_rpc_enabled,
            },
            tx.clone(),
            cc.egui_ctx.clone(),
        );
        let overlay = Overlay::new(&settings.overlay);
        let saved_accounts = load_accounts();
        let fastflags = load_fastflags();
        if !DEMO {
            probe_system(tx.clone(), cc.egui_ctx.clone(), fastflags.clone(), &settings);
        }
        let images = RemoteImages::install(&cc.egui_ctx);
        crate::ui::glass::install(&cc.egui_ctx, art.skin);
        install_fonts(&cc.egui_ctx, art.fonts);
        apply_theme(&cc.egui_ctx, &settings);
        let auto_close_flag = Arc::new(AtomicBool::new(settings.auto_close_roblox));
        let watcher_stop = Arc::new(AtomicBool::new(false));
        let last_roblox_launch_ms = Arc::new(AtomicU64::new(0));
        if !DEMO {
            start_roblox_watcher(
                tx.clone(),
                cc.egui_ctx.clone(),
                Arc::clone(&auto_close_flag),
                Arc::clone(&watcher_stop),
                Arc::clone(&last_roblox_launch_ms),
            );
        }
        let mut app = Self {
            ctx: cc.egui_ctx.clone(),
            tx,
            rx,
            sid,
            images,
            shell: Shell::default(),
            snapshot_dirty: false,
            snapshot_saved: Instant::now(),
            page: if logged_in { Page::Home } else { Page::Login },
            back: Page::Login,
            status: if logged_in {
                String::new()
            } else {
                "Sign in with Quick Login to use DXMproject.".to_string()
            },
            settings,
            player_path: None,
            handler: "Checking...".to_string(),
            cookie,
            quick_login: None,
            search: String::new(),
            searched: String::new(),
            searching: false,
            results: None,
            manual_game_open: false,
            manual_game_input: String::new(),
            manual_game_loading: false,
            manual_game_focus_requested: false,
            manual_game_err: None,
            active_private_server: None,
            sorts: None,
            chart: 0,
            recent_ids: read_ids("recent.txt"),
            recent: Vec::new(),
            fav_ids: read_ids("favorites.txt"),
            favs: Vec::new(),
            wide: HashMap::new(),
            icon: HashMap::new(),
            requested: HashMap::new(),
            game_video_ids: HashMap::new(),
            video_id_requested: HashSet::new(),
            decoded_videos: HashMap::new(),
            video_lru: Vec::new(),
            video_decode_requested: HashSet::new(),
            hovered_game_id: None,
            hover_start: None,
            hover_play_start: None,
            active_video_texture: None,
            sorts_sync_started: None,
            saved_sync_started: None,
            auth_sync_started: None,
            last_sorts_sync: None,
            last_saved_sync: None,
            last_auth_sync: None,
            just_launched: Vec::new(),
            pending_favs: HashMap::new(),
            was_focused: true,
            auto_close_flag,
            watcher_stop,
            last_roblox_launch_ms,
            friend_names: Vec::new(),
            friends: Vec::new(),
            friends_err: None,
            adding_friend: false,
            new_friend: String::new(),
            friend_searched: String::new(),
            friend_searching: false,
            friend_search_loading_more: false,
            friend_search_cursor: None,
            friend_search_verified: HashSet::new(),
            friend_search_results: None,
            friend_sent: HashSet::new(),
            social_tab: SocialTab::Requests,
            social_lists: HashMap::new(),
            social_cursors: HashMap::new(),
            social_loading: HashSet::new(),
            social_loading_more: HashSet::new(),
            social_errs: HashMap::new(),
            social_responding: HashSet::new(),
            toasts: Vec::new(),
            next_toast_id: 0,
            known_friend_requests: None,
            last_requests_poll: None,
            notification_history: Vec::new(),
            roblox_update_available: None,
            seen_notifications: load_seen_notifications(),
            notified_kill_pids: HashSet::new(),
            last_autokill_toast: None,
            app_update_available: None,
            app_update_checking: false,
            app_update_checked: None,
            app_update_status: None,
            app_update_downloading: false,
            app_update_progress: None,
            app_update_error: None,
            app_patch_applied: None,
            app_staged_patch: None,
            username: String::new(),
            me: None,
            me_err: None,
            my_profile: None,
            my_profile_loading: false,
            my_profile_err: None,
            profile_bio_expanded: false,
            profile_editing: false,
            profile_edit_bio: String::new(),
            profile_saving_bio: false,
            profile_save_err: None,
            friend_profile: None,
            friend_loading: false,
            friend_err: None,
            wardrobe: Default::default(),
            avatar_palette: Vec::new(),
            avatar_loading: false,
            avatar_err: None,
            avatar_tab: AvatarTab::Wearing,
            avatar_search: String::new(),
            avatar_part: None,
            avatar_hex: String::new(),
            avatar_item_id: String::new(),
            avatar_item_loading: false,
            avatar_fitting: None,
            avatar_renaming: None,
            avatar_items: HashMap::new(),
            avatar_cursors: HashMap::new(),
            avatar_items_loading: None,
            avatar_items_err: None,
            avatar_outfits: None,
            avatar_outfits_page: 1,
            avatar_outfits_more: false,
            avatar_outfits_loading: false,
            avatar_outfits_err: None,
            avatar_body_part_filter: BodyPartFilter::All,
            avatar_outfit_filter: OutfitFilter::All,
            avatar_save_outfit_open: false,
            avatar_save_outfit_name: String::new(),
            avatar_outfit_saving: false,
            avatar_3d: Avatar3DState {
                gpu: cc.wgpu_render_state.as_ref().and_then(crate::avatar_gpu::AvatarGpu::new),
                ..Default::default()
            },
            game_tab: GameTab::About,
            game_extra: None,
            game_media_idx: 0,
            game_passes_loading: false,
            game_passes_err: None,
            game_servers_loading: false,
            game_servers_err: None,
            atlas: Default::default(),
            server_search: Default::default(),
            joining_nearest: None,
            show_all_regions: false,
            shelf: Default::default(),
            settings_part: 0,
            editor: Default::default(),
            wallpaper_tex: None,
            wallpaper_loading: None,
            wallpaper_err: None,
            settings_advanced_open: false,
            last_ram_trim_check: None,
            discord_rpc: DiscordRpcClient::new(),
            app_started_epoch_secs: now_unix_ms() / 1000,
            active_roblox_place_id: None,
            active_roblox_started_at: None,
            pending_discord_launch: None,
            discord_resolved_games: HashMap::new(),
            discord_resolving_places: HashSet::new(),
            tray,
            overlay,
            window_visible: !start_in_tray,
            tray_minimize_balloon_shown: false,
            allow_close_exit: false,
            pending_start_in_tray_frames: if start_in_tray { 2 } else { 0 },
            startup_err: None,
            saved_accounts,
            fastflags,
            ff_new_key: String::new(),
            ff_new_val: String::new(),
            ff_json_buf: String::new(),
            ff_json_open: false,
            ff_err: None,
        };
        app.apply_runtime_resource_limits(false);
        app.sync_discord_presence();
        app.sync_tray_state();
        if app.settings.bg_mode == BgMode::Wallpaper && !app.settings.bg_wallpaper.trim().is_empty() {
            let path = app.settings.bg_wallpaper.clone();
            app.request_wallpaper_load(path);
        }
        if app.cookie.is_some() {
            app.restore_snapshot();
            app.sync_sorts(true);
            app.sync_saved(true);
            app.sync_auth_session(true);
        }
        app
    }

    /// Shows the last known home screen right away; the live data replaces it as it arrives.
    fn restore_snapshot(&mut self) {
        let Some(snap) = cache::load() else { return };
        // Links from a recent run are still good. Older ones are asked for again right away.
        let fresh = now_unix_ms().saturating_sub(snap.saved_ms) < 24 * 3600 * 1000;
        if fresh {
            let now = Instant::now();
            self.requested = snap.wide.keys().map(|id| (*id, now)).collect();
        }
        self.wide = snap.wide;
        self.icon = snap.icon;
        self.me = snap.me;
        self.friends = snap.friends;
        self.recent = snap.recent;
        self.favs = snap.favs;
        if !snap.sorts.is_empty() {
            self.sorts = Some(Ok(snap.sorts));
        }
    }

    fn snapshot(&self) -> HomeSnapshot {
        HomeSnapshot {
            saved_ms: now_unix_ms(),
            me: self.me.clone(),
            friends: self.friends.clone(),
            sorts: self.sorts.as_ref().and_then(|s| s.as_ref().ok()).cloned().unwrap_or_default(),
            recent: self.recent.clone(),
            favs: self.favs.clone(),
            ..HomeSnapshot::default()
        }
        .with_thumbs(&self.wide, &self.icon)
    }

    /// Writes at most once a minute; `on_exit_cleanup` catches whatever is left.
    fn maybe_save_snapshot(&mut self) {
        if self.snapshot_dirty && self.snapshot_saved.elapsed() >= Duration::from_secs(60) {
            self.snapshot_dirty = false;
            self.snapshot_saved = Instant::now();
            let snap = self.snapshot();
            thread::spawn(move || cache::save(&snap));
        }
    }

    pub fn spawn(&self, job: impl FnOnce() -> Msg + Send + 'static) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
    }

    pub fn is_sync_active(started: &Option<Instant>) -> bool {
        started.is_some_and(|t| t.elapsed() < Duration::from_secs(30))
    }

    pub fn is_stale(last: &Option<Instant>, started: &Option<Instant>, interval: Duration) -> bool {
        if Self::is_sync_active(started) {
            return false;
        }
        match (last, started) {
            (Some(t), _) => t.elapsed() >= interval,
            (None, None) => true,
            (None, Some(s)) => s.elapsed() >= interval,
        }
    }

    pub fn sync_sorts(&mut self, force: bool) {
        if self.cookie.is_none() {
            return;
        }
        if !force && Self::is_sync_active(&self.sorts_sync_started) {
            return;
        }
        self.sid = new_session_id();
        self.sorts_sync_started = Some(Instant::now());
        let sid = self.sid.clone();
        // The demo account has no session, but the charts themselves are public.
        let cookie = self.cookie.clone().filter(|_| !DEMO);
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        self.spawn(move || {
            Msg::Sorts(fetch_sorts(&sid, cookie.as_deref(), |first| {
                let _ = tx.send(Msg::SortsEarly(first));
                ctx.request_repaint();
            }))
        });
    }

    pub fn sync_saved(&mut self, force: bool) {
        let Some(cookie) = self.cookie.clone() else {
            return;
        };
        if !force && Self::is_sync_active(&self.saved_sync_started) {
            return;
        }
        if DEMO {
            self.last_saved_sync = Some(Instant::now());
            return;
        }
        self.saved_sync_started = Some(Instant::now());
        let uid = self.me.as_ref().map(|p| p.user.id);
        let r = self.recent_ids.clone();
        let f = self.fav_ids.clone();
        self.spawn(move || Msg::SavedSynced(fetch_saved_synced(&cookie, uid, r, f)));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push_toast(
        &mut self,
        source: NotificationSource,
        kind: ToastKind,
        title: impl Into<String>,
        body: impl Into<String>,
        avatar: Option<String>,
        primary_action: Option<(String, ToastAction)>,
        secondary_action: Option<(String, ToastAction)>,
        duration: f64,
        show_popup: bool,
    ) {
        self.next_toast_id = self.next_toast_id.wrapping_add(1);
        let id = self.next_toast_id;
        let now = self.ctx.input(|i| i.time);
        let title_s = title.into();
        let body_s = body.into();

        if self.notification_history.len() >= 50 {
            self.notification_history.remove(0);
        }
        self.notification_history.push(NotificationItem {
            id,
            source,
            kind,
            title: title_s.clone(),
            body: body_s.clone(),
            avatar: avatar.clone(),
            primary_action: primary_action.clone(),
            secondary_action: secondary_action.clone(),
            created_secs: now,
            read: matches!(self.page, Page::Notifications),
        });

        if show_popup && !self.settings.notifications_silent {
            if self.toasts.len() >= 4 {
                self.toasts.remove(0);
            }
            self.toasts.push(ToastNotification {
                id,
                kind,
                title: title_s,
                body: body_s,
                avatar,
                primary_action,
                secondary_action,
                created_at: now,
                duration,
                paused_at: None,
                dismissed_at: None,
            });
        }
        self.ctx.request_repaint();
    }

    pub fn check_updates(&mut self, manual: bool) {
        let player = self.player_path.clone();
        if manual {
            self.status = "Checking for Roblox updates...".to_string();
        }
        self.spawn(move || Msg::UpdateCheckResult(manual, check_roblox_update(player.as_deref())));
    }

    /// Asks GitHub for a new version at the start and every few minutes after that, in the tray too.
    fn look_for_updates(&mut self, ctx: &egui::Context) {
        if !self.settings.auto_check_updates || RELEASES_REPO.is_none() {
            return;
        }
        let every = crate::updater::CHECK_EVERY;
        let left = self.app_update_checked.map_or(Duration::ZERO, |t| every.saturating_sub(t.elapsed()));
        if left.is_zero() {
            self.app_update_checked = Some(Instant::now());
            self.check_app_updates(false);
        } else {
            ctx.request_repaint_after(left);
        }
    }

    pub fn check_app_updates(&mut self, manual: bool) {
        if self.app_update_checking || self.app_update_downloading {
            return;
        }
        self.app_update_checking = true;
        self.app_update_error = None;
        if manual {
            self.app_update_status = Some("Checking GitHub releases...".to_string());
        }
        self.spawn(move || Msg::AppUpdateCheckResult(manual, check_app_update()));
    }

    pub fn start_app_update_download(&mut self, force_restart: bool) {
        if self.app_update_downloading {
            return;
        }
        let Some(release) = self.app_update_available.clone() else {
            return;
        };
        if force_restart || release.kind == UpdateKind::Full {
            if release.exe_url.is_none() {
                let _ = open::that(&release.html_url);
                return;
            }
            self.app_update_error = None;
            match launch_updater_process(&release) {
                Ok(()) => {
                    self.app_staged_patch = None;
                    self.allow_close_exit = true;
                    self.tray.shutdown();
                    self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Err(e) => {
                    self.app_update_error = Some(e.clone());
                    self.status = format!("Updater launch failed: {e}");
                }
            }
            return;
        }

        let ver = release.version.clone();
        let downloaded = Arc::new(AtomicU64::new(0));
        let total = Arc::new(AtomicU64::new(release.exe_size));
        self.app_update_progress = Some((Arc::clone(&downloaded), Arc::clone(&total)));
        self.app_update_downloading = true;
        self.app_update_error = None;
        self.app_update_status = Some(format!("Applying patch v{ver} in background..."));
        let ctx = self.ctx.clone();
        self.spawn(move || {
            Msg::AppPatchDone(
                ver,
                apply_small_patch_without_restart(&release, &downloaded, &total, &ctx),
            )
        });
    }

    pub fn sync_auth_session(&mut self, force: bool) {
        let Some(cookie) = self.cookie.clone() else {
            return;
        };
        if !force && Self::is_sync_active(&self.auth_sync_started) {
            return;
        }
        self.auth_sync_started = Some(Instant::now());
        if DEMO {
            self.spawn(|| Msg::AuthSession(Ok(demo_session())));
            return;
        }
        self.spawn(move || Msg::AuthSession(fetch_authenticated_session(&cookie)));
    }

    pub fn force_refresh_games(&mut self) {
        if self.cookie.is_none() {
            return;
        }
        self.requested.clear();
        let thumb_ids: Vec<u64> = self
            .recent
            .iter()
            .chain(self.favs.iter())
            .map(|g| g.universe_id)
            .collect();
        self.request_thumbs(thumb_ids);
        self.sync_sorts(true);
        self.sync_saved(true);
        self.sync_auth_session(true);
    }

    pub fn maybe_auto_sync(&mut self, ctx: &egui::Context) {
        if self.cookie.is_none() {
            return;
        }
        let presence = self.presence(ctx);
        let focused = presence == Presence::Focused;
        let gained_focus = focused && !self.was_focused;
        self.was_focused = focused;

        let on_discovery = matches!(self.page, Page::Home | Page::Charts);
        let mut pace = sync_pace(presence, on_discovery);
        if gained_focus {
            pace.saved = pace.saved.min(REFOCUS_STALE);
            pace.social = pace.social.min(REFOCUS_STALE);
            pace.requests = pace.requests.min(REFOCUS_STALE);
        }

        if Self::is_stale(&self.last_saved_sync, &self.saved_sync_started, pace.saved) {
            self.sync_saved(false);
        }
        if Self::is_stale(&self.last_sorts_sync, &self.sorts_sync_started, pace.sorts) {
            self.sync_sorts(false);
        }
        if Self::is_stale(&self.last_auth_sync, &self.auth_sync_started, pace.social) {
            self.sync_auth_session(false);
        }
        let due_in = |last: &Option<Instant>, every: Duration| {
            last.map_or(every, |t| every.saturating_sub(t.elapsed()))
        };
        if due_in(&self.last_requests_poll, pace.requests).is_zero()
            && !self.social_loading.contains(&SocialTab::Requests)
        {
            self.last_requests_poll = Some(Instant::now());
            self.load_social_tab(SocialTab::Requests, false);
        }

        // Sleep until the next refresh is due instead of ticking.
        let next = [
            due_in(&self.last_saved_sync, pace.saved),
            due_in(&self.last_sorts_sync, pace.sorts),
            due_in(&self.last_auth_sync, pace.social),
            due_in(&self.last_requests_poll, pace.requests),
        ]
        .into_iter()
        .min()
        .unwrap_or_default();
        ctx.request_repaint_after(next.max(Duration::from_secs(5)));
    }

    pub fn presence(&self, ctx: &egui::Context) -> Presence {
        let (minimized, focused) = ctx.input(|i| {
            let v = i.viewport();
            (v.minimized.unwrap_or(false), v.focused.unwrap_or(false))
        });
        Presence::of(self.window_visible, minimized, focused)
    }

    pub fn find_known_game_by_place(&self, pid: u64) -> Option<Game> {
        if let Page::Game(g) = &self.page {
            if g.place_id == pid {
                return Some(g.clone());
            }
        }
        for g in self.recent.iter().chain(self.favs.iter()) {
            if g.place_id == pid {
                return Some(g.clone());
            }
        }
        if let Some(Ok(sorts)) = &self.sorts {
            for s in sorts {
                if let Some(g) = s.games.iter().find(|g| g.place_id == pid) {
                    return Some(g.clone());
                }
            }
        }
        if let Some(Ok(res)) = &self.results {
            if let Some(g) = res.iter().find(|g| g.place_id == pid) {
                return Some(g.clone());
            }
        }
        if let Some(g) = self
            .friend_profile
            .as_ref()
            .and_then(|fp| fp.playing_game.as_ref())
            .filter(|g| g.place_id == pid)
        {
            return Some(g.clone());
        }
        if let Some(g) = self
            .my_profile
            .as_ref()
            .and_then(|fp| fp.playing_game.as_ref())
            .filter(|g| g.place_id == pid)
        {
            return Some(g.clone());
        }
        None
    }

    pub fn record_recent_game(&mut self, g: Game) {
        let now = Instant::now();
        self.just_launched
            .retain(|(p, t)| *p != g.place_id && t.elapsed() < Duration::from_secs(600));
        self.just_launched.insert(0, (g.place_id, now));
        self.just_launched.truncate(8);

        self.recent_ids.retain(|p| *p != g.place_id);
        self.recent_ids.insert(0, g.place_id);
        self.recent_ids.truncate(24);
        write_ids("recent.txt", &self.recent_ids);

        self.recent.retain(|x| x.universe_id != g.universe_id && x.place_id != g.place_id);
        self.recent.insert(0, g.clone());
        self.recent.truncate(24);
        self.request_thumbs(vec![g.universe_id]);
    }

    pub fn record_recent_place_id(&mut self, pid: u64) {
        if pid == 0 {
            return;
        }
        if let Some(g) = self.find_known_game_by_place(pid) {
            self.record_recent_game(g);
            return;
        }
        let now = Instant::now();
        self.just_launched
            .retain(|(p, t)| *p != pid && t.elapsed() < Duration::from_secs(600));
        self.just_launched.insert(0, (pid, now));
        self.just_launched.truncate(8);

        self.recent_ids.retain(|p| *p != pid);
        self.recent_ids.insert(0, pid);
        self.recent_ids.truncate(24);
        write_ids("recent.txt", &self.recent_ids);

        self.spawn(move || {
            if let Some(g) = games_by_places(&[pid]).into_iter().next() {
                Msg::RecentPlaceResolved(g)
            } else {
                Msg::Details(None)
            }
        });
    }

    pub fn load_avatar(&mut self) {
        if self.avatar_loading {
            return;
        }
        if let Some(cookie) = self.cookie.clone() {
            self.avatar_loading = true;
            self.avatar_err = None;
            self.spawn(move || Msg::AvatarLoaded(fetch_avatar_session(&cookie)));
        }
    }

    pub fn load_avatar_3d(&mut self) {
        if self.avatar_3d.loading {
            self.avatar_3d.reload_pending = true;
            return;
        }
        let Some(uid) = self.me.as_ref().map(|p| p.user.id) else {
            return;
        };
        if DEMO {
            if let Some(look) = &self.wardrobe.look {
                self.avatar_3d.show(uid, crate::avatar_3d::demo_figure(look));
            }
            return;
        }
        let cookie = self.cookie.clone();
        let shown = self.avatar_3d.url.clone();
        self.avatar_3d.loading = true;
        self.avatar_3d.reload_pending = false;
        self.avatar_3d.err = None;
        self.spawn(move || {
            let res = load_avatar_3d_data(uid, cookie.as_deref(), shown.as_deref());
            Msg::Avatar3DLoaded(uid, res)
        });
    }

    fn outfit_action(&mut self, run: impl FnOnce(&str) -> Result<String, String> + Send + 'static) {
        let Some(cookie) = self.cookie.clone().filter(|_| !self.avatar_outfit_saving) else { return };
        self.avatar_err = None;
        self.avatar_outfit_saving = true;
        self.spawn(move || {
            Msg::OutfitActionDone(if DEMO { Err("The demo can't change outfits.".to_owned()) } else { run(&cookie) })
        });
    }

    /// Puts an item on, or takes it off when it is already worn.
    pub fn toggle_worn(&mut self, item: AvatarAsset) {
        let stack = self.settings.avatar_stack;
        let worn = self.wardrobe.look.as_ref().is_some_and(|l| crate::wardrobe::wears(l, item.id));
        let name = item.name.clone();
        let done = self.wardrobe.edit(0, |look| {
            if worn {
                crate::wardrobe::take_off(look, item.id);
                Ok(())
            } else {
                crate::wardrobe::wear(look, item, stack)
            }
        });
        match done {
            Ok(()) => {
                self.avatar_err = None;
                self.status = format!("{} \"{name}\".", if worn { "Took off" } else { "Put on" });
                self.avatar_edited();
            }
            Err(e) => self.avatar_err = Some(e),
        }
    }

    /// Call after every change to the draft.
    pub fn avatar_edited(&mut self) {
        if DEMO {
            self.load_avatar_3d();
        }
        self.ctx.request_repaint();
    }

    /// Sends the newest look once the clicking has settled, one request at a time.
    pub fn save_avatar(&mut self, now_or_never: bool) {
        if !self.settings.avatar_autosave && !now_or_never {
            return;
        }
        let Some(cookie) = self.cookie.clone() else { return };
        match self.wardrobe.next_save(Instant::now()) {
            Ok(Some((from, to))) => self.spawn(move || {
                let done = crate::wardrobe::save(&cookie, &from, &to);
                Msg::AvatarSaved(Box::new(to), done)
            }),
            Ok(None) => {}
            Err(wait) => self.ctx.request_repaint_after(wait),
        }
    }

    fn reload_avatar_pictures(&mut self) {
        self.load_avatar_3d();
        let Some(me) = self.me.as_ref().filter(|_| !DEMO) else { return };
        let (uid, avatar, face) = (me.user.id, me.avatar.clone(), me.user.headshot.clone());
        self.spawn(move || Msg::AvatarPictures(fetch_user_renders(uid, [&avatar, &face])));
    }

    pub fn ensure_avatar_loaded(&mut self) {
        if self.wardrobe.look.is_none() && !self.avatar_loading {
            self.load_avatar();
        }
        if self.avatar_3d.model.is_none() && !self.avatar_3d.loading {
            self.load_avatar_3d();
        }
        self.ensure_avatar_tab_loaded(self.avatar_tab);
    }

    pub fn ensure_my_profile_loaded(&mut self) {
        if self.my_profile_loading {
            return;
        }
        let Some(me) = self.me.as_ref() else {
            return;
        };
        let user = me.user.clone();
        let cookie = self.cookie.clone();
        self.my_profile_loading = true;
        self.my_profile_err = None;
        self.spawn(move || Msg::MyProfile(fetch_friend_profile(user, cookie)));
    }

    pub fn load_avatar_tab(&mut self, tab: AvatarTab, append: bool) {
        let Some(cookie) = self.cookie.clone() else {
            return;
        };
        let Some(uid) = self.me.as_ref().map(|p| p.user.id) else {
            return;
        };
        match tab {
            AvatarTab::Outfits => {
                if self.avatar_outfits_loading {
                    return;
                }
                let page = if append {
                    self.avatar_outfits_page + 1
                } else {
                    1
                };
                self.avatar_outfits_loading = true;
                self.avatar_outfits_err = None;
                self.spawn(move || Msg::AvatarOutfits(page, fetch_avatar_outfits(uid, page, &cookie)));
            }
            t if t.inventory_query().is_some() => {
                if self.avatar_items_loading == Some(t) {
                    return;
                }
                let cursor = if append {
                    let Some(c) = self.avatar_cursors.get(&t).and_then(|c| c.clone()) else {
                        return;
                    };
                    Some(c)
                } else {
                    None
                };
                self.avatar_items_loading = Some(t);
                self.avatar_items_err = None;
                self.spawn(move || {
                    Msg::AvatarInventory(
                        t,
                        append,
                        fetch_avatar_inventory(uid, t, &cookie, cursor.as_deref()),
                    )
                });
            }
            _ => {}
        }
    }

    pub fn ensure_avatar_tab_loaded(&mut self, tab: AvatarTab) {
        match tab {
            AvatarTab::Outfits if self.avatar_outfits.is_none() => self.load_avatar_tab(tab, false),
            t if t.inventory_query().is_some() && !self.avatar_items.contains_key(&t) => {
                self.load_avatar_tab(t, false)
            }
            _ => {}
        }
    }

    pub fn cancel_quick_login(&mut self) {
        if let Some(ql) = self.quick_login.take() {
            ql.cancel.store(true, Ordering::Relaxed);
            if !ql.qr_uri.is_empty() {
                self.ctx.forget_image(&ql.qr_uri);
            }
        }
    }

    pub fn begin_quick_login(&mut self) {
        self.cancel_quick_login();
        if !matches!(self.page, Page::Login) {
            self.back = self.page.clone();
        }
        self.page = Page::Login;
        let cancel = start_quick_login(self.tx.clone(), self.ctx.clone());
        self.quick_login = Some(QuickLoginState {
            code: String::new(),
            qr_uri: String::new(),
            qr_bytes: None,
            status_text: "Requesting Quick Login code...".to_string(),
            error: None,
            cancel,
        });
    }

    pub fn reset_session_caches(&mut self) {
        self.username.clear();
        self.me = None;
        self.me_err = None;
        self.friends.clear();
        self.friends_err = None;
        self.friend_names.clear();
        self.adding_friend = false;
        self.new_friend.clear();
        self.friend_searched.clear();
        self.friend_searching = false;
        self.friend_search_loading_more = false;
        self.friend_search_cursor = None;
        self.friend_search_verified.clear();
        self.friend_search_results = None;
        self.friend_sent.clear();
        self.social_tab = SocialTab::Requests;
        self.social_lists.clear();
        self.social_cursors.clear();
        self.social_loading.clear();
        self.social_loading_more.clear();
        self.social_errs.clear();
        self.social_responding.clear();
        self.known_friend_requests = None;
        self.last_requests_poll = None;
        self.notification_history.clear();
        self.search.clear();
        self.searched.clear();
        self.searching = false;
        self.results = None;
        self.manual_game_open = false;
        self.manual_game_input.clear();
        self.manual_game_loading = false;
        self.manual_game_focus_requested = false;
        self.manual_game_err = None;
        self.active_private_server = None;
        self.pending_discord_launch = None;
        self.sorts = None;
        self.recent.clear();
        self.favs.clear();
        self.wide.clear();
        self.icon.clear();
        self.requested.clear();
        self.game_video_ids.clear();
        self.video_id_requested.clear();
        self.decoded_videos.clear();
        self.video_lru.clear();
        self.video_decode_requested.clear();
        self.hovered_game_id = None;
        self.hover_start = None;
        self.hover_play_start = None;
        self.active_video_texture = None;
        self.sorts_sync_started = None;
        self.saved_sync_started = None;
        self.auth_sync_started = None;
        self.last_sorts_sync = None;
        self.last_saved_sync = None;
        self.last_auth_sync = None;
        self.just_launched.clear();
        self.pending_favs.clear();
        self.my_profile = None;
        self.my_profile_loading = false;
        self.my_profile_err = None;
        self.profile_bio_expanded = false;
        self.profile_editing = false;
        self.profile_edit_bio.clear();
        self.profile_saving_bio = false;
        self.profile_save_err = None;
        self.friend_profile = None;
        self.friend_loading = false;
        self.friend_err = None;
        self.wardrobe = Default::default();
        self.avatar_palette.clear();
        self.avatar_loading = false;
        self.avatar_err = None;
        self.avatar_tab = AvatarTab::Wearing;
        self.avatar_search.clear();
        self.avatar_part = None;
        self.avatar_fitting = None;
        self.avatar_renaming = None;
        self.avatar_item_loading = false;
        self.avatar_items.clear();
        self.avatar_cursors.clear();
        self.avatar_items_loading = None;
        self.avatar_items_err = None;
        self.avatar_outfits = None;
        self.avatar_outfits_page = 1;
        self.avatar_outfits_more = false;
        self.avatar_outfits_loading = false;
        self.avatar_outfits_err = None;
        self.avatar_body_part_filter = BodyPartFilter::All;
        self.avatar_outfit_filter = OutfitFilter::All;
        self.avatar_save_outfit_open = false;
        self.avatar_save_outfit_name.clear();
        self.avatar_outfit_saving = false;
        self.avatar_3d.clear();
        self.game_tab = GameTab::About;
        self.game_extra = None;
        self.game_media_idx = 0;
        self.game_passes_loading = false;
        self.game_passes_err = None;
        self.game_servers_loading = false;
        self.game_servers_err = None;
        self.stop_server_search();
        self.snapshot_dirty = false;
        cache::clear();
        self.ctx.forget_all_images();
    }

    pub fn record_active_account(&mut self, prof: &Profile) {
        if DEMO {
            return;
        }
        let Some(cookie) = self.cookie.as_deref() else {
            return;
        };
        upsert_stored_account(&mut self.saved_accounts, &prof.user, cookie, now_unix_ms());
        let _ = save_accounts(&self.saved_accounts);
    }

    pub fn switch_account(&mut self, user_id: u64) {
        let Some(pos) = self.saved_accounts.iter().position(|a| a.id == user_id) else {
            return;
        };
        let target_cookie = self.saved_accounts[pos].cookie.clone();
        let target_name = self.saved_accounts[pos].name.clone();
        if self.cookie.as_deref() == Some(target_cookie.as_str())
            && self.me.as_ref().is_some_and(|p| p.user.id == user_id)
        {
            return;
        }
        self.cancel_quick_login();
        self.saved_accounts[pos].last_used_ms = now_unix_ms();
        let _ = save_accounts(&self.saved_accounts);
        if let Err(e) = save_cookie(&target_cookie) {
            self.status = format!("Switched account, but could not save session: {e}");
        } else {
            self.status = format!("Switched to @{target_name}");
        }
        self.reset_session_caches();
        self.cookie = Some(target_cookie);
        if matches!(self.page, Page::Login | Page::Friend(_)) {
            self.page = Page::Home;
        }
        self.back = Page::Home;
        self.sync_sorts(true);
        self.sync_saved(true);
        self.sync_auth_session(true);
        self.sync_discord_presence();
    }

    pub fn remove_saved_account(&mut self, user_id: u64) {
        let is_active = self.me.as_ref().is_some_and(|p| p.user.id == user_id)
            || self
                .saved_accounts
                .iter()
                .find(|a| a.id == user_id)
                .is_some_and(|a| self.cookie.as_deref() == Some(a.cookie.as_str()));
        let removed = remove_stored_account(&mut self.saved_accounts, user_id);
        let _ = save_accounts(&self.saved_accounts);
        if is_active {
            if let Some(next_id) = self.saved_accounts.first().map(|a| a.id) {
                self.switch_account(next_id);
                if let Some(acc) = removed {
                    self.status = format!(
                        "Removed @{} — switched to @{}",
                        acc.name,
                        self.saved_accounts
                            .first()
                            .map(|a| a.name.as_str())
                            .unwrap_or("")
                    );
                }
            } else {
                self.cancel_quick_login();
                self.cookie = None;
                clear_cookie();
                let _ = fs::remove_file(data_dir().join("username.txt"));
                self.reset_session_caches();
                self.page = Page::Login;
                self.back = Page::Login;
                self.status = "Account removed — sign in with Quick Login to continue.".to_string();
                self.sync_discord_presence();
            }
        } else if let Some(acc) = removed {
            self.status = format!("Removed saved account @{}", acc.name);
        }
    }

    pub fn sign_out(&mut self) {
        self.cancel_quick_login();
        let active_id = self.me.as_ref().map(|p| p.user.id);
        if let Some(old_cookie) = self.cookie.take() {
            if let Some(uid) = active_id {
                remove_stored_account(&mut self.saved_accounts, uid);
            } else if let Some(pos) = self.saved_accounts.iter().position(|a| a.cookie == old_cookie) {
                self.saved_accounts.remove(pos);
            }
            let _ = save_accounts(&self.saved_accounts);
            self.spawn(move || {
                let res = post_csrf(
                    "https://auth.roblox.com/v2/logout",
                    serde_json::json!({}),
                    Some(&old_cookie),
                    Some("https://www.roblox.com/"),
                )
                .map(|_| ());
                Msg::ServerLogoutDone(res)
            });
        }
        if let Some(next_id) = self.saved_accounts.first().map(|a| a.id) {
            self.switch_account(next_id);
            return;
        }
        clear_cookie();
        let _ = fs::remove_file(data_dir().join("username.txt"));
        self.reset_session_caches();
        self.page = Page::Login;
        self.back = Page::Login;
        self.status = "Signed out — sign in with Quick Login to continue.".to_string();
        self.sync_discord_presence();
    }

    pub fn request_thumbs(&mut self, ids: Vec<u64>) {
        let now = Instant::now();
        let retry_missing = Duration::from_secs(25);
        let refresh_existing = Duration::from_secs(300);
        let mut new = Vec::new();
        let mut queued = HashSet::new();
        for id in ids {
            if id == 0 || !queued.insert(id) {
                continue;
            }
            let have_both = self.wide.contains_key(&id) && self.icon.contains_key(&id);
            let min_age = if have_both {
                refresh_existing
            } else {
                retry_missing
            };
            let ready = self.requested.get(&id).is_none_or(|t| t.elapsed() >= min_age);
            if ready {
                self.requested.insert(id, now);
                new.push(id);
            }
        }
        // One job per batch: each fills in as soon as it answers, so a slow one delays only itself.
        for batch in new.chunks(THUMB_BATCH) {
            let (wide, icon) = (batch.to_vec(), batch.to_vec());
            self.spawn(move || fetch_wide_thumbs(&wide));
            self.spawn(move || fetch_icon_thumbs(&icon));
        }
    }

    pub fn start_search(&mut self) {
        let q = self.search.trim().to_string();
        if q.is_empty() {
            return;
        }
        self.searched = q.clone();
        self.searching = true;
        self.results = None;
        self.page = Page::Search;
        if parse_game_link(&q).is_some() {
            // URLs and numeric Place IDs resolve directly to the game page
            let cookie = self.cookie.clone();
            self.spawn(move || Msg::Lookup(resolve_game_link(&q, cookie.as_deref())));
        } else {
            let sid = new_session_id();
            self.sid = sid.clone();
            self.spawn(move || {
                let r = search_games(&q, &sid);
                Msg::Search(q, r)
            });
        }
    }

    pub fn start_manual_game_lookup(&mut self, intent: ManualGameIntent) {
        if self.manual_game_loading || self.cookie.is_none() {
            return;
        }
        let raw = self.manual_game_input.trim().to_string();
        if parse_game_link(&raw).is_none() {
            self.manual_game_err = Some(
                "Enter a valid Roblox game URL or numeric Place ID (e.g. https://www.roblox.com/games/1818/...)."
                    .to_string(),
            );
            return;
        }
        self.manual_game_loading = true;
        self.manual_game_err = None;
        let cookie = self.cookie.clone();
        self.spawn(move || Msg::ManualGameLookup {
            intent,
            result: resolve_game_link(&raw, cookie.as_deref()),
        });
    }

    pub fn poll(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            let logged_in = self.cookie.is_some();
            match msg {
                Msg::SystemInfo { player_path, handler, startup_enabled } => {
                    self.player_path = player_path;
                    self.handler = handler;
                    if self.settings.start_with_windows != startup_enabled {
                        self.settings.start_with_windows = startup_enabled;
                        save_settings(&self.settings);
                    }
                    // Needs to know which Roblox build is installed.
                    self.check_updates(false);
                }
                Msg::SortsEarly(first) => {
                    if logged_in && !matches!(self.sorts, Some(Ok(_))) {
                        self.request_thumbs(
                            first.iter().flat_map(|s| s.games.iter().map(|g| g.universe_id)).collect(),
                        );
                        self.sorts = Some(Ok(first));
                    }
                }
                Msg::Sorts(r) => {
                    if !logged_in {
                        continue;
                    }
                    self.snapshot_dirty = true;
                    self.sorts_sync_started = None;
                    self.last_sorts_sync = Some(Instant::now());
                    match r {
                        Ok(s) => {
                            let ids: Vec<u64> = s
                                .iter()
                                .flat_map(|sort| sort.games.iter().map(|g| g.universe_id))
                                .collect();
                            if !s.is_empty() {
                                if self.chart >= s.len() {
                                    self.chart = 0;
                                }
                                if DEMO && self.recent.is_empty() {
                                    self.recent = s[0].games.iter().skip(2).take(10).cloned().collect();
                                    self.favs = s.last().map_or(Vec::new(), |s| s.games.iter().take(5).cloned().collect());
                                }
                                self.sorts = Some(Ok(s));
                            } else if self.sorts.is_none() || matches!(self.sorts, Some(Err(_))) {
                                self.sorts = Some(Ok(s));
                            }
                            self.request_thumbs(ids);
                        }
                        Err(e) => {
                            if self.sorts.is_none() || matches!(self.sorts, Some(Err(_))) {
                                self.sorts = Some(Err(e));
                            }
                        }
                    }
                }
                Msg::Search(q, r) => {
                    if !logged_in {
                        continue;
                    }
                    if q == self.searched {
                        self.searching = false;
                        if let Ok(v) = &r {
                            let ids = v.iter().map(|g| g.universe_id).collect();
                            self.request_thumbs(ids);
                        }
                        self.results = Some(r);
                    }
                }
                Msg::Lookup(r) => {
                    if !logged_in {
                        continue;
                    }
                    self.searching = false;
                    match r {
                        Ok(resolved) => {
                            self.back = Page::Home;
                            self.apply_resolved_game_link(resolved, ManualGameIntent::Open);
                        }
                        Err(e) => self.results = Some(Err(e)),
                    }
                }
                Msg::ManualGameLookup { intent, result } => {
                    if !logged_in {
                        continue;
                    }
                    self.manual_game_loading = false;
                    match result {
                        Ok(resolved) => {
                            self.manual_game_open = false;
                            self.manual_game_err = None;
                            self.manual_game_input.clear();
                            self.apply_resolved_game_link(resolved, intent);
                        }
                        Err(e) => self.manual_game_err = Some(e),
                    }
                }
                Msg::Details(Some(full)) => {
                    if !logged_in {
                        continue;
                    }
                    let mut updated_current = false;
                    if let Page::Game(cur) = &mut self.page {
                        if cur.universe_id == full.universe_id {
                            *cur = full;
                            updated_current = true;
                        }
                    }
                    if updated_current {
                        self.sync_discord_presence();
                    }
                }
                Msg::Details(None) => {}
                Msg::GameExtraLoaded(ex) => {
                    if !logged_in {
                        continue;
                    }
                    self.game_video_ids.insert(ex.universe_id, ex.preview_video_id);
                    if let Page::Game(cur) = &self.page {
                        if cur.universe_id == ex.universe_id {
                            self.game_extra = Some(*ex);
                        }
                    }
                }
                Msg::GameVideoIdResolved(uid, vid_opt) => {
                    self.video_id_requested.remove(&uid);
                    self.game_video_ids.insert(uid, vid_opt);
                    if let Some(vid) = vid_opt {
                        if !self.decoded_videos.contains_key(&vid)
                            && !self.video_decode_requested.contains(&vid)
                        {
                            self.video_decode_requested.insert(vid);
                            let cookie = self.cookie.clone();
                            self.spawn(move || {
                                let res = fetch_and_decode_preview_video(vid, 360, cookie.as_deref()).map(Arc::new);
                                Msg::VideoPreviewLoaded(vid, res)
                            });
                        }
                    }
                }
                Msg::VideoPreviewLoaded(vid, res) => {
                    self.video_decode_requested.remove(&vid);
                    if let Ok(video) = res {
                        if !self.decoded_videos.contains_key(&vid) {
                            let max_videos = crate::telemetry::max_video_cache_for_ram_limit(
                                self.settings.ram_limit_mb,
                            );
                            while self.video_lru.len() >= max_videos {
                                if let Some(old_vid) = self.video_lru.pop() {
                                    self.decoded_videos.remove(&old_vid);
                                }
                            }
                            self.video_lru.insert(0, vid);
                            self.decoded_videos.insert(vid, video);
                        }
                        if self.hover_play_start.is_none() {
                            self.hover_play_start = Some(Instant::now());
                        }
                    }
                }
                Msg::WallpaperPicked(path_opt) => {
                    if let Some(path) = path_opt {
                        self.settings.bg_mode = BgMode::Wallpaper;
                        self.settings.bg_wallpaper = path.clone();
                        save_settings(&self.settings);
                        apply_theme(&self.ctx, &self.settings);
                        self.request_wallpaper_load(path);
                    }
                }
                Msg::WallpaperLoaded(path, res) => {
                    if self.wallpaper_loading.as_deref() == Some(path.as_str()) {
                        self.wallpaper_loading = None;
                    }
                    if path == self.settings.bg_wallpaper {
                        match res {
                            Ok(img) => {
                                let tex = self.ctx.load_texture(
                                    "app_wallpaper",
                                    img,
                                    egui::TextureOptions::LINEAR,
                                );
                                self.wallpaper_tex = Some((path, tex));
                                self.wallpaper_err = None;
                            }
                            Err(e) => {
                                self.wallpaper_tex = None;
                                self.wallpaper_err = Some(e);
                            }
                        }
                    }
                }
                Msg::GamePassesLoaded(uid, r) => {
                    if !logged_in {
                        continue;
                    }
                    if matches!(&self.page, Page::Game(cur) if cur.universe_id == uid) {
                        self.game_passes_loading = false;
                        match r {
                            Ok(passes) => {
                                if let Some(ex) = &mut self.game_extra {
                                    ex.passes = passes;
                                    ex.passes_loaded = true;
                                }
                                self.game_passes_err = None;
                            }
                            Err(e) => {
                                self.game_passes_err = Some(e);
                            }
                        }
                    }
                }
                Msg::GameServersLoaded(uid, append, r) => {
                    if !logged_in {
                        continue;
                    }
                    if matches!(&self.page, Page::Game(cur) if cur.universe_id == uid) {
                        self.game_servers_loading = false;
                        match r {
                            Ok((mut list, next_cursor)) => {
                                if let Some(ex) = &mut self.game_extra {
                                    if append {
                                        ex.servers.append(&mut list);
                                    } else {
                                        ex.servers = list;
                                    }
                                    ex.servers_cursor = next_cursor;
                                    ex.servers_loaded = true;
                                }
                                self.game_servers_err = None;
                                let place = match &self.page {
                                    Page::Game(g) => g.place_id,
                                    _ => 0,
                                };
                                if self.settings.servers.auto_locate && self.joining_nearest.is_none() {
                                    self.locate_servers(place);
                                }
                            }
                            Err(e) => {
                                self.game_servers_err = Some(e);
                            }
                        }
                    }
                }
                Msg::RegionPing(site, ping) => {
                    self.atlas.pings.resize(crate::servers::SITES.len(), None);
                    self.atlas.pings[site] = ping;
                }
                Msg::RegionPingsDone => self.atlas.measuring = false,
                Msg::BlockPicture(id, path) => {
                    let block = self.settings.layout.home.iter_mut().find(|h| h.id == id).map(|h| &mut h.block);
                    if let Some(crate::layout::Block::Picture { source, .. }) = block {
                        *source = path;
                        save_settings(&self.settings);
                    }
                }
                Msg::RobuxPacks(r) => {
                    self.shelf.loading = false;
                    self.shelf.packs = Some(r);
                }
                Msg::RobuxRates(r) => self.shelf.rates = Some(r),
                Msg::StoresRead(r) => {
                    self.shelf.reading_stores = false;
                    match r {
                        Ok(s) => {
                            let n = s.prices.iter().flatten().count();
                            self.status = format!("Read the prices of {n} countries just now.");
                            self.shelf.stores = Some(s);
                        }
                        Err(e) => self.status = format!("The App Store pages could not be read: {e}"),
                    }
                }
                Msg::ServerPlace(job, place) => {
                    self.atlas.asking.remove(&job);
                    self.atlas.places.insert(job, place);
                }
                Msg::LocateDone(n, note) => {
                    if n == self.server_search.load(Ordering::Relaxed) {
                        self.atlas.asking.clear();
                        self.atlas.note = note;
                    }
                }
                Msg::NearestFound(n, place, found) => {
                    if n != self.server_search.load(Ordering::Relaxed) || !logged_in {
                        continue;
                    }
                    self.joining_nearest = None;
                    match found {
                        Ok((job, site, ms)) => {
                            let city = crate::servers::SITES[site].label();
                            self.status = format!("Joining a server in {city}, about {ms:.0} ms away.");
                            self.launch_server(place, job);
                        }
                        Err(e) => {
                            self.status = format!("{e} Roblox picks the server instead.");
                            self.launch_place_id(place);
                        }
                    }
                }
                Msg::GameVoteDone(uid, vote, r) => {
                    if !logged_in {
                        continue;
                    }
                    match r {
                        Ok(()) => {
                            self.status = match vote {
                                Some(true) => "Upvoted experience.".to_string(),
                                Some(false) => "Downvoted experience.".to_string(),
                                None => "Cleared vote.".to_string(),
                            };
                        }
                        Err(e) => {
                            self.status = format!("Could not submit vote: {e}");
                            let cookie = self.cookie.clone();
                            self.spawn(move || {
                                Msg::GameExtraLoaded(Box::new(fetch_game_extra(
                                    uid,
                                    cookie.as_deref(),
                                )))
                            });
                        }
                    }
                }
                Msg::GameFavDone(uid, is_fav, r) => {
                    if !logged_in {
                        continue;
                    }
                    match r {
                        Ok(()) => {
                            if let Some(ex) = &mut self.game_extra {
                                if ex.universe_id == uid {
                                    ex.is_favorited_api = Some(is_fav);
                                }
                            }
                        }
                        Err(e) => {
                            self.status = format!("Saved locally (Roblox favorite sync: {e})");
                        }
                    }
                }
                Msg::SavedSynced(sync) => {
                    if !logged_in {
                        continue;
                    }
                    self.saved_sync_started = None;
                    self.last_saved_sync = Some(Instant::now());
                    self.snapshot_dirty = true;
                    let mut thumb_ids = Vec::new();

                    self.just_launched
                        .retain(|(_, t)| t.elapsed() < Duration::from_secs(600));
                    let next_recent = if let Some(remote) = sync.remote_recent {
                        if !remote.is_empty() || self.just_launched.is_empty() {
                            let mut merged = Vec::new();
                            let mut fallback_by_pid: HashMap<u64, Game> = self
                                .recent
                                .iter()
                                .chain(sync.fallback_recent.iter().flatten())
                                .map(|g| (g.place_id, g.clone()))
                                .collect();
                            for (pid, _) in &self.just_launched {
                                if !remote.iter().any(|g| g.place_id == *pid)
                                    && !merged.iter().any(|g: &Game| g.place_id == *pid)
                                {
                                    if let Some(g) = fallback_by_pid.remove(pid) {
                                        merged.push(g);
                                    }
                                }
                            }
                            for g in remote {
                                if !merged.iter().any(|x| x.universe_id == g.universe_id) {
                                    merged.push(g);
                                }
                            }
                            merged.truncate(24);
                            Some(merged)
                        } else {
                            sync.fallback_recent
                        }
                    } else {
                        sync.fallback_recent
                    };
                    if let Some(v) = next_recent {
                        thumb_ids.extend(v.iter().map(|g| g.universe_id));
                        let next_ids: Vec<u64> =
                            v.iter().filter(|g| g.place_id > 0).map(|g| g.place_id).collect();
                        if !next_ids.is_empty() || !self.recent.is_empty() {
                            self.recent_ids = next_ids;
                            write_ids("recent.txt", &self.recent_ids);
                        }
                        self.recent = v;
                    }

                    self.pending_favs
                        .retain(|_, (_, t)| t.elapsed() < Duration::from_secs(15));
                    let next_favs = if let Some(mut remote) = sync.remote_favs {
                        for (uid, (want_fav, _)) in &self.pending_favs {
                            if *want_fav {
                                if !remote.iter().any(|g| g.universe_id == *uid) {
                                    if let Some(existing) =
                                        self.favs.iter().find(|g| g.universe_id == *uid)
                                    {
                                        remote.insert(0, existing.clone());
                                    }
                                }
                            } else {
                                remote.retain(|g| g.universe_id != *uid);
                            }
                        }
                        remote.truncate(24);
                        Some(remote)
                    } else {
                        sync.fallback_favs
                    };
                    if let Some(v) = next_favs {
                        thumb_ids.extend(v.iter().map(|g| g.universe_id));
                        let next_ids: Vec<u64> =
                            v.iter().filter(|g| g.place_id > 0).map(|g| g.place_id).collect();
                        self.fav_ids = next_ids;
                        write_ids("favorites.txt", &self.fav_ids);
                        self.favs = v;
                    }

                    self.request_thumbs(thumb_ids);
                }
                Msg::RecentPlaceResolved(g) => {
                    if !logged_in {
                        continue;
                    }
                    self.recent
                        .retain(|x| x.universe_id != g.universe_id && x.place_id != g.place_id);
                    self.recent.insert(0, g.clone());
                    self.recent.truncate(24);
                    self.request_thumbs(vec![g.universe_id]);
                }
                Msg::Thumbs { wide, icon } => {
                    if !logged_in {
                        continue;
                    }
                    for (uid, url) in wide {
                        if let Some(old) = self.wide.get(&uid) {
                            if old != &url {
                                self.ctx.forget_image(old);
                            }
                        }
                        self.wide.insert(uid, url);
                    }
                    for (uid, url) in icon {
                        if let Some(old) = self.icon.get(&uid) {
                            if old != &url {
                                self.ctx.forget_image(old);
                            }
                        }
                        self.icon.insert(uid, url);
                    }
                    self.sync_discord_presence();
                }
                Msg::MyProfile(r) => {
                    self.my_profile_loading = false;
                    match r {
                        Ok(fp) => {
                            let mut ids: Vec<u64> =
                                fp.experiences.iter().map(|g| g.universe_id).collect();
                            ids.extend(fp.favorites.iter().map(|g| g.universe_id));
                            if let Some(g) = &fp.playing_game {
                                ids.push(g.universe_id);
                            }
                            self.request_thumbs(ids);
                            self.my_profile = Some(fp);
                            self.my_profile_err = None;
                        }
                        Err(e) => {
                            self.my_profile = None;
                            self.my_profile_err = Some(e);
                        }
                    }
                }
                Msg::BioSaved(r) => {
                    self.profile_saving_bio = false;
                    match r {
                        Ok(new_bio) => {
                            if let Some(p) = &mut self.my_profile {
                                p.description = new_bio;
                            }
                            self.profile_editing = false;
                            self.profile_save_err = None;
                            self.status = "Bio updated successfully!".to_string();
                        }
                        Err(e) => {
                            self.profile_save_err = Some(e);
                        }
                    }
                }
                Msg::FriendProfile(uid, r) => {
                    if !logged_in {
                        continue;
                    }
                    if matches!(&self.page, Page::Friend(u) if u.id == uid) {
                        self.friend_loading = false;
                        match r {
                            Ok(fp) => {
                                let mut ids: Vec<u64> =
                                    fp.experiences.iter().map(|g| g.universe_id).collect();
                                ids.extend(fp.favorites.iter().map(|g| g.universe_id));
                                if let Some(g) = &fp.playing_game {
                                    ids.push(g.universe_id);
                                }
                                self.request_thumbs(ids);
                                self.friend_profile = Some(fp);
                                self.friend_err = None;
                            }
                            Err(e) => {
                                self.friend_profile = None;
                                self.friend_err = Some(e);
                            }
                        }
                    }
                }
                Msg::FriendSearchResult(append, r) => {
                    if !logged_in {
                        continue;
                    }
                    self.friend_searching = false;
                    self.friend_search_loading_more = false;
                    match r {
                        Ok(page) => {
                            self.friend_search_cursor = page.next_cursor;
                            self.friend_search_verified.extend(page.verified);
                            if append {
                                if let Some(Ok(existing)) = &mut self.friend_search_results {
                                    let seen: HashSet<u64> = existing.iter().map(|u| u.id).collect();
                                    for u in page.users {
                                        if !seen.contains(&u.id) {
                                            existing.push(u);
                                        }
                                    }
                                }
                            } else {
                                self.friend_search_results = Some(Ok(page.users));
                            }
                        }
                        Err(e) => {
                            if !append {
                                self.friend_search_results = Some(Err(e));
                                self.friend_search_cursor = None;
                            } else {
                                self.status = format!("Could not load more players: {e}");
                            }
                        }
                    }
                }
                Msg::FriendRequestDone(uid, uname, r) => {
                    if !logged_in {
                        continue;
                    }
                    match r {
                        Ok(()) => {
                            self.friend_sent.insert(uid);
                            self.status = format!("Friend request sent to @{uname}!");
                        }
                        Err(e) => {
                            self.status = format!("Could not add @{uname}: {e}");
                        }
                    }
                }
                Msg::SocialListLoaded { tab, append, res } => {
                    if !logged_in {
                        continue;
                    }
                    self.social_loading.remove(&tab);
                    self.social_loading_more.remove(&tab);
                    match res {
                        Ok((users, next_cursor)) => {
                            self.social_errs.remove(&tab);
                            if tab == SocialTab::Friends {
                                self.friends = users;
                                self.friends_err = None;
                                if let Some(prof) = &mut self.me {
                                    prof.friends = self.friends.len() as u64;
                                }
                            } else {
                                if !append && tab == SocialTab::Requests {
                                    self.last_requests_poll = Some(Instant::now());
                                    let current_ids: HashSet<u64> =
                                        users.iter().map(|u| u.id).collect();
                                    let viewing_requests = matches!(self.page, Page::AddFriend)
                                        && self.social_tab == SocialTab::Requests;
                                    let account_uid = self.me.as_ref().map(|p| p.user.id).unwrap_or(0);
                                    let mut notify_single: Option<(u64, String, String, String)> = None;
                                    let mut notify_group: Option<(usize, String, String)> = None;
                                    let mut changed_seen = false;
                                    {
                                        let seen_set = self
                                            .seen_notifications
                                            .friend_requests_by_user
                                            .entry(account_uid)
                                            .or_default();
                                        let unseen: Vec<&User> = users
                                            .iter()
                                            .filter(|u| !seen_set.contains(&u.id))
                                            .collect();
                                        if !unseen.is_empty() {
                                            if !viewing_requests {
                                                if unseen.len() == 1 {
                                                    let u = unseen[0];
                                                    let disp = if u.display.is_empty() {
                                                        u.name.clone()
                                                    } else {
                                                        u.display.clone()
                                                    };
                                                    notify_single = Some((
                                                        u.id,
                                                        u.name.clone(),
                                                        disp,
                                                        u.headshot.clone(),
                                                    ));
                                                } else {
                                                    let first = unseen[0];
                                                    notify_group = Some((
                                                        unseen.len(),
                                                        first.name.clone(),
                                                        first.headshot.clone(),
                                                    ));
                                                }
                                            }
                                            for u in unseen {
                                                if seen_set.insert(u.id) {
                                                    changed_seen = true;
                                                }
                                            }
                                        }
                                    }
                                    if changed_seen {
                                        save_seen_notifications(&self.seen_notifications);
                                    }
                                    if let Some((uid, uname, disp, headshot)) = notify_single {
                                        self.push_toast(
                                            NotificationSource::RobloxApi,
                                            ToastKind::FriendRequest,
                                            "Friend Request",
                                            format!("{disp} (@{uname}) wants to add you."),
                                            (!headshot.is_empty()).then_some(headshot),
                                            Some((
                                                "Accept".to_string(),
                                                ToastAction::AcceptFriendRequest { uid, uname },
                                            )),
                                            Some(("View".to_string(), ToastAction::OpenRequests)),
                                            8.5,
                                            true,
                                        );
                                    } else if let Some((count, first_name, headshot)) = notify_group {
                                        self.push_toast(
                                            NotificationSource::RobloxApi,
                                            ToastKind::FriendRequest,
                                            format!("{count} Friend Requests"),
                                            format!(
                                                "@{first_name} and {} more waiting to accept.",
                                                count - 1
                                            ),
                                            (!headshot.is_empty()).then_some(headshot),
                                            Some((
                                                "View Requests".to_string(),
                                                ToastAction::OpenRequests,
                                            )),
                                            None,
                                            8.5,
                                            true,
                                        );
                                    }
                                    self.known_friend_requests = Some(current_ids);
                                }
                                if append {
                                    let entry = self.social_lists.entry(tab).or_default();
                                    let seen: HashSet<u64> = entry.iter().map(|u| u.id).collect();
                                    for u in users {
                                        if !seen.contains(&u.id) {
                                            entry.push(u);
                                        }
                                    }
                                } else {
                                    self.social_lists.insert(tab, users);
                                }
                                self.social_cursors.insert(tab, next_cursor);
                            }
                        }
                        Err(e) => {
                            if !append {
                                self.social_errs.insert(tab, e);
                            } else {
                                self.status = format!("Could not load more {}: {e}", tab.label());
                            }
                        }
                    }
                }
                Msg::FriendRequestResponded {
                    uid,
                    uname,
                    accepted,
                    res,
                } => {
                    if !logged_in {
                        continue;
                    }
                    self.social_responding.remove(&uid);
                    match res {
                        Ok(()) => {
                            if let Some(known) = &mut self.known_friend_requests {
                                known.remove(&uid);
                            }
                            let account_uid = self.me.as_ref().map(|p| p.user.id).unwrap_or(0);
                            if let Some(seen) = self
                                .seen_notifications
                                .friend_requests_by_user
                                .get_mut(&account_uid)
                            {
                                if seen.remove(&uid) {
                                    save_seen_notifications(&self.seen_notifications);
                                }
                            }
                            let mut removed_user = None;
                            if let Some(list) = self.social_lists.get_mut(&SocialTab::Requests) {
                                if let Some(pos) = list.iter().position(|u| u.id == uid) {
                                    removed_user = Some(list.remove(pos));
                                }
                            }
                            if accepted {
                                if let Some(mut u) = removed_user {
                                    if !self.friends.iter().any(|f| f.id == u.id) {
                                        if u.name.is_empty() {
                                            u.name = uname.clone();
                                        }
                                        self.friends.insert(0, u);
                                    }
                                }
                                if let Some(prof) = &mut self.me {
                                    prof.friends = self.friends.len() as u64;
                                }
                                if let Some(fp) = &mut self.my_profile {
                                    fp.friends = self.friends.len() as u64;
                                }
                                self.status = format!("Accepted friend request from @{uname}!");
                            } else {
                                self.status = format!("Declined friend request from @{uname}.");
                            }
                        }
                        Err(e) => {
                            self.status = format!("Could not update request from @{uname}: {e}");
                        }
                    }
                }
                Msg::AvatarLoaded(r) => {
                    if !logged_in {
                        continue;
                    }
                    self.avatar_loading = false;
                    match r {
                        Ok((state, palette)) => {
                            self.wardrobe.load(state);
                            if DEMO {
                                self.load_avatar_3d();
                            }
                            if !palette.is_empty() {
                                self.avatar_palette = palette;
                            }
                            self.avatar_err = None;
                        }
                        Err(e) => {
                            self.avatar_err = Some(e);
                        }
                    }
                }
                Msg::AvatarInventory(tab, append, r) => {
                    if !logged_in {
                        continue;
                    }
                    if self.avatar_items_loading == Some(tab) {
                        self.avatar_items_loading = None;
                    }
                    match r {
                        Ok((mut items, next_cursor)) => {
                            if append {
                                let entry = self.avatar_items.entry(tab).or_default();
                                entry.append(&mut items);
                            } else {
                                self.avatar_items.insert(tab, items);
                            }
                            self.avatar_cursors.insert(tab, next_cursor);
                            if self.avatar_tab == tab {
                                self.avatar_items_err = None;
                            }
                        }
                        Err(e) => {
                            if self.avatar_tab == tab {
                                self.avatar_items_err = Some(e);
                            }
                        }
                    }
                }
                Msg::AvatarOutfits(page, r) => {
                    if !logged_in {
                        continue;
                    }
                    self.avatar_outfits_loading = false;
                    match r {
                        Ok((mut outfits, has_more)) => {
                            self.avatar_outfits_page = page;
                            self.avatar_outfits_more = has_more;
                            if page > 1 {
                                let list = self.avatar_outfits.get_or_insert_with(Vec::new);
                                list.append(&mut outfits);
                            } else {
                                self.avatar_outfits = Some(outfits);
                            }
                            self.avatar_outfits_err = None;
                        }
                        Err(e) => {
                            self.avatar_outfits_err = Some(e);
                        }
                    }
                }
                Msg::OutfitActionDone(r) => {
                    if !logged_in {
                        continue;
                    }
                    self.avatar_outfit_saving = false;
                    match r {
                        Ok(msg) => {
                            self.status = msg;
                            self.avatar_err = None;
                            self.avatar_save_outfit_open = false;
                            self.avatar_save_outfit_name.clear();
                            self.avatar_outfits = None;
                            self.avatar_outfits_page = 1;
                            self.avatar_outfits_more = false;
                            self.load_avatar_tab(AvatarTab::Outfits, false);
                        }
                        Err(e) => {
                            self.avatar_err = Some(e);
                        }
                    }
                }
                Msg::AvatarSaved(sent, r) => {
                    if !logged_in {
                        continue;
                    }
                    if self.wardrobe.saved(*sent, r) {
                        self.status = "Avatar saved.".to_string();
                        self.reload_avatar_pictures();
                    } else if let Some(e) = &self.wardrobe.problem {
                        self.status = format!("Avatar not saved: {e}");
                    }
                }
                Msg::AvatarPictures([avatar_url, headshot_url]) => {
                    let Some(prof) = self.me.as_mut().filter(|_| logged_in) else { continue };
                    for (old, new) in [(&mut prof.avatar, avatar_url), (&mut prof.user.headshot, headshot_url)] {
                        if !new.is_empty() && *old != new {
                            if !old.is_empty() {
                                self.ctx.forget_image(old);
                            }
                            *old = new;
                        }
                    }
                }
                Msg::AvatarItemFound(r) => {
                    self.avatar_item_loading = false;
                    match r {
                        Ok(item) => {
                            self.avatar_item_id.clear();
                            self.avatar_err = None;
                            self.toggle_worn(item);
                        }
                        Err(e) => self.avatar_err = Some(e),
                    }
                }
                Msg::OutfitFound(name, r) => {
                    self.avatar_outfit_saving = false;
                    let stack = self.settings.avatar_stack;
                    match r.and_then(|o| self.wardrobe.edit(0, |look| o.put_on(look, stack))) {
                        Ok(()) => {
                            self.avatar_err = None;
                            self.status = format!("Wearing \"{name}\".");
                            self.avatar_edited();
                        }
                        Err(e) => self.avatar_err = Some(format!("Could not wear \"{name}\": {e}")),
                    }
                }
                Msg::Avatar3DLoaded(uid, res) => {
                    self.avatar_3d.loading = false;
                    match res {
                        Ok(loaded) => self.avatar_3d.show(uid, loaded),
                        Err(e) => {
                            self.avatar_3d.err = Some(e);
                        }
                    }
                    if std::mem::take(&mut self.avatar_3d.reload_pending) {
                        self.load_avatar_3d();
                    }
                }
                Msg::AuthSession(r) => {
                    if !logged_in {
                        continue;
                    }
                    self.auth_sync_started = None;
                    self.last_auth_sync = Some(Instant::now());
                    self.snapshot_dirty = true;
                    match r {
                        Ok((profile, friends)) => {
                            self.status.clear();
                            if let Some(prev) = &self.me {
                                if prev.user.headshot != profile.user.headshot
                                    && !prev.user.headshot.is_empty()
                                {
                                    self.ctx.forget_image(&prev.user.headshot);
                                }
                            }
                            let prev_shots: HashMap<u64, String> = self
                                .friends
                                .iter()
                                .map(|u| (u.id, u.headshot.clone()))
                                .collect();
                            for f in &friends {
                                if let Some(old) = prev_shots.get(&f.id) {
                                    if old != &f.headshot && !old.is_empty() {
                                        self.ctx.forget_image(old);
                                    }
                                }
                            }
                            self.record_active_account(&profile);
                            self.me = Some(profile);
                            self.me_err = None;
                            self.friends = friends;
                            self.friends_err = None;
                            self.sync_tray_state();
                            if self.known_friend_requests.is_none()
                                && !self.social_loading.contains(&SocialTab::Requests)
                            {
                                self.last_requests_poll = Some(Instant::now());
                                self.load_social_tab(SocialTab::Requests, false);
                            }
                            if matches!(self.page, Page::Avatar) {
                                self.ensure_avatar_loaded();
                            }
                            if matches!(self.page, Page::Profile) {
                                self.ensure_my_profile_loaded();
                            }
                        }
                        Err(e) => {
                            if e.contains("Session expired") || e.contains("401") || e.contains("403")
                            {
                                self.sign_out();
                                self.status = format!("Session expired — please sign in again ({e})");
                            } else if self.me.is_none() {
                                self.me_err = Some(e.clone());
                                self.status = e;
                            }
                        }
                    }
                }
                Msg::QuickLoginCreated { code, qr_bytes } => {
                    if let Some(ql) = &mut self.quick_login {
                        ql.qr_uri = format!("bytes://ql_qr_{code}.png");
                        ql.code = code;
                        ql.qr_bytes = qr_bytes;
                        ql.status_text =
                            "Waiting for you to enter this code in Roblox...".to_string();
                    }
                }
                Msg::QuickLoginStatus {
                    code,
                    status,
                    account,
                } => {
                    if let Some(ql) = &mut self.quick_login {
                        if ql.code == code {
                            ql.status_text = match (status.as_str(), account) {
                                ("UserLinked", Some(acc)) => {
                                    format!("Linked to {acc}! Confirm on your device to finish...")
                                }
                                ("UserLinked", None) => {
                                    "Code linked! Confirm on your device to finish...".to_string()
                                }
                                _ => "Waiting for you to enter this code in Roblox...".to_string(),
                            };
                        }
                    }
                }
                Msg::QuickLoginDone(r) => match r {
                    Ok(cookie) => {
                        self.cancel_quick_login();
                        self.reset_session_caches();
                        if let Err(e) = save_cookie(&cookie) {
                            self.status = format!("Signed in, but could not save session: {e}");
                        } else {
                            self.status = "Signed in! Loading your Roblox profile...".to_string();
                        }
                        self.cookie = Some(cookie);
                        self.page = Page::Home;
                        self.back = Page::Home;
                        self.sync_sorts(true);
                        self.sync_saved(true);
                        self.sync_auth_session(true);
                        self.sync_discord_presence();
                    }
                    Err(e) => {
                        if let Some(ql) = &mut self.quick_login {
                            ql.error = Some(e);
                            ql.status_text.clear();
                        }
                    }
                },
                Msg::ServerLogoutDone(r) => {
                    if self.cookie.is_none() {
                        self.status = match r {
                            Ok(()) => "Signed out — session revoked on Roblox.".to_string(),
                            Err(_) => "Signed out locally (could not reach Roblox to revoke token).".to_string(),
                        };
                    }
                }
                Msg::LaunchResult(r) => {
                    if r.is_err() {
                        self.pending_discord_launch = None;
                        if self.active_roblox_place_id.is_none() {
                            self.active_roblox_started_at = None;
                        }
                        self.sync_discord_presence();
                    }
                    self.status = match r {
                        Ok(s) => s,
                        Err(e) => format!("Launch error: {e}"),
                    };
                }
                Msg::RobloxAppClosed => {
                    self.active_roblox_place_id = None;
                    self.active_roblox_started_at = None;
                    self.pending_discord_launch = None;
                    self.sync_discord_presence();
                    if self.status.contains("Launching")
                        || self.status.contains("Joining")
                        || self.status.contains("Getting launch ticket")
                    {
                        self.status = "Closed Roblox app after session.".to_string();
                    }
                    if logged_in {
                        self.sync_saved(true);
                        self.sync_auth_session(true);
                    }
                }
                Msg::RobloxSessionUpdated(place_opt) => {
                    if self.active_roblox_place_id != place_opt {
                        match place_opt {
                            Some(pid) => {
                                let matching_pending = self
                                    .pending_discord_launch
                                    .as_ref()
                                    .is_some_and(|(p, _, _)| *p == pid);
                                if let Some((p, Some(g), _)) = self.pending_discord_launch.take() {
                                    if p == pid {
                                        let icon = self.icon.get(&g.universe_id).cloned();
                                        self.discord_resolved_games
                                            .entry(pid)
                                            .or_insert((g, icon));
                                    }
                                }
                                self.active_roblox_place_id = Some(pid);
                                if !matching_pending || self.active_roblox_started_at.is_none() {
                                    self.active_roblox_started_at = Some(now_unix_ms() / 1000);
                                }
                            }
                            None => {
                                self.active_roblox_place_id = None;
                                self.active_roblox_started_at = None;
                            }
                        }
                        self.sync_discord_presence();
                    }
                }
                Msg::DiscordGameResolved(pid, resolved) => {
                    self.discord_resolving_places.remove(&pid);
                    if let Some((g, icon_url)) = resolved {
                        self.request_thumbs(vec![g.universe_id]);
                        self.discord_resolved_games.insert(pid, (g, icon_url));
                        self.sync_discord_presence();
                    }
                }
                Msg::TrayAction(ev) => match ev {
                    TrayEvent::ShowAndFocus => self.restore_from_tray(),
                    TrayEvent::HideToTray => {
                        let ctx = self.ctx.clone();
                        self.hide_to_tray(&ctx, false);
                    }
                    TrayEvent::OpenSettings => {
                        self.restore_from_tray();
                        if self.cookie.is_some() {
                            self.page = Page::Settings;
                            self.sync_discord_presence();
                        }
                        self.sync_tray_state();
                    }
                    TrayEvent::ToggleDiscordRpc => {
                        self.settings.discord_rpc_enabled = !self.settings.discord_rpc_enabled;
                        save_settings(&self.settings);
                        self.sync_discord_presence();
                        self.sync_tray_state();
                    }
                    TrayEvent::CheckUpdates => {
                        self.restore_from_tray();
                        self.check_app_updates(true);
                        self.sync_tray_state();
                    }
                    TrayEvent::QuitApp => self.quit_app(),
                }
                Msg::RobloxBackgroundDetected { pid, is_playing } => {
                    if !is_playing
                        && !self.settings.auto_close_roblox
                        && self.notified_kill_pids.insert(pid)
                        && self
                            .last_autokill_toast
                            .is_none_or(|t| t.elapsed() >= Duration::from_secs(30))
                    {
                        self.last_autokill_toast = Some(Instant::now());
                        self.push_toast(
                            NotificationSource::Process,
                            ToastKind::Error,
                            "Roblox Running in Background",
                            format!("RobloxPlayerBeta.exe (PID {pid}) is open in the background."),
                            None,
                            Some(("Kill Process".to_string(), ToastAction::KillRoblox)),
                            None,
                            7.5,
                            true,
                        );
                    }
                }
                Msg::RobloxBackgroundKilled { pid } => {
                    self.status = format!("Closed background Roblox process (PID {pid}).");
                    if self.notified_kill_pids.insert(pid)
                        && self
                            .last_autokill_toast
                            .is_none_or(|t| t.elapsed() >= Duration::from_secs(30))
                    {
                        self.last_autokill_toast = Some(Instant::now());
                        self.push_toast(
                            NotificationSource::Process,
                            ToastKind::Success,
                            "Closed Background Roblox",
                            format!("Terminated lingering Roblox process (PID {pid})."),
                            None,
                            None,
                            None,
                            5.0,
                            true,
                        );
                    }
                }
                Msg::UpdateCheckResult(manual, res) => match res {
                    Ok(Some((ver, upload))) => {
                        self.roblox_update_available = Some((ver.clone(), upload.clone()));
                        if manual {
                            self.status = format!("Roblox update available: v{ver}");
                        }
                        if self.seen_notifications.update_uploads.insert(upload) {
                            save_seen_notifications(&self.seen_notifications);
                            self.push_toast(
                                NotificationSource::RobloxApi,
                                ToastKind::UpdateAvailable,
                                "Roblox Update Available",
                                format!(
                                    "Version {ver} is live and newer than your installed Roblox build."
                                ),
                                None,
                                Some((
                                    "Download Update".to_string(),
                                    ToastAction::OpenUrl(
                                        "https://www.roblox.com/download/client".to_string(),
                                    ),
                                )),
                                None,
                                10.0,
                                true,
                            );
                        }
                    }
                    Ok(None) => {
                        self.roblox_update_available = None;
                        if manual {
                            self.status = "Roblox Player is up to date.".to_string();
                        }
                    }
                    Err(e) => {
                        if manual {
                            self.status = format!("Update check failed: {e}");
                        }
                    }
                },
                Msg::AppUpdateCheckResult(manual, res) => {
                    self.app_update_checking = false;
                    match res {
                        Ok(Some(release)) => {
                            let ver = release.version.clone();
                            let key = format!("dxmproject:{}", release.tag_name);
                            self.app_update_status = Some(format!("Update available: v{ver}"));
                            self.app_update_available = Some(release.clone());
                            if manual {
                                self.status = format!("DXMproject v{ver} is available!");
                            }
                            if self.seen_notifications.update_uploads.insert(key) {
                                save_seen_notifications(&self.seen_notifications);
                                self.push_toast(
                                    NotificationSource::App,
                                    ToastKind::UpdateAvailable,
                                    format!("DXMproject v{ver} Available"),
                                    if release.notes.is_empty() {
                                        "A new version is ready. It closes DXMproject, updates it and opens it again."
                                            .to_string()
                                    } else {
                                        release
                                            .notes
                                            .lines()
                                            .find(|l| !l.trim().is_empty())
                                            .unwrap_or("New DXMproject update ready.")
                                            .trim()
                                            .chars()
                                            .take(90)
                                            .collect()
                                    },
                                    None,
                                    Some(("Update now".to_string(), ToastAction::UpdateApp)),
                                    None,
                                    10.0,
                                    true,
                                );
                            }
                        }
                        Ok(None) => {
                            self.app_update_available = None;
                            if manual {
                                let msg = format!(
                                    "You are on the latest version (v{}).",
                                    env!("CARGO_PKG_VERSION")
                                );
                                self.app_update_status = Some(msg.clone());
                                self.status = msg;
                            } else {
                                self.app_update_status = Some(format!(
                                    "Up to date (v{})",
                                    env!("CARGO_PKG_VERSION")
                                ));
                            }
                        }
                        Err(e) => {
                            self.app_update_error = if manual { Some(e.clone()) } else { None };
                            if manual {
                                self.app_update_status = None;
                                self.status = format!("DXMproject update check failed: {e}");
                            }
                        }
                    }
                }
                Msg::AppPatchDone(ver, res) => {
                    self.app_update_downloading = false;
                    match res {
                        Ok((hotfix, staged)) => {
                            let mut note = None;
                            if let Some(hf) = hotfix {
                                let mut ff_changed = false;
                                for (k, v) in hf.fastflag_overrides {
                                    self.fastflags.custom_flags.insert(k, v);
                                    ff_changed = true;
                                }
                                if ff_changed {
                                    let _ = save_fastflags(&self.fastflags);
                                    let _ = sync_client_fastflags(
                                        &self.fastflags,
                                        self.settings.target_fps,
                                        &[],
                                    );
                                }
                                if let Some(auto_kill) = hf.auto_close_roblox {
                                    self.settings.auto_close_roblox = auto_kill;
                                    save_settings(&self.settings);
                                    self.auto_close_flag.store(auto_kill, Ordering::Relaxed);
                                }
                                note = hf.status_note;
                            }
                            if let Some(staged_path) = staged {
                                self.app_staged_patch = Some(staged_path);
                            }
                            self.app_patch_applied = Some(ver.clone());
                            let summary = note.unwrap_or_else(|| {
                                if self.app_staged_patch.is_some() {
                                    format!(
                                        "Patch v{ver} applied — no restart needed (finishes on exit)."
                                    )
                                } else {
                                    format!("Patch v{ver} applied live.")
                                }
                            });
                            self.app_update_status = Some(summary.clone());
                            self.status = summary;
                        }
                        Err(e) => {
                            self.app_update_error = Some(e.clone());
                            self.app_update_status = None;
                            self.status = format!("Patch failed: {e}");
                        }
                    }
                }
            }
        }
        if let Some((_, _, started)) = self.pending_discord_launch {
            if started.elapsed() >= Duration::from_secs(20) {
                self.pending_discord_launch = None;
                self.sync_discord_presence();
            }
        }
    }

    pub fn current_card_preview(&self) -> Option<CardPreview<'_>> {
        let uid = self.hovered_game_id?;
        let vid_opt = self.game_video_ids.get(&uid);
        let is_loading = match vid_opt {
            Some(Some(vid)) => !self.decoded_videos.contains_key(vid),
            None => self.video_id_requested.contains(&uid),
            Some(None) => false,
        };
        let tex = if let Some((active_uid, _, tex)) = &self.active_video_texture {
            if *active_uid == uid {
                Some(tex)
            } else {
                None
            }
        } else {
            None
        };
        Some(CardPreview {
            universe_id: uid,
            texture: tex,
            is_loading,
        })
    }

    pub fn handle_game_hover(&mut self, hovered: Option<u64>, ctx: &egui::Context) {
        let now = Instant::now();
        if hovered != self.hovered_game_id {
            self.hovered_game_id = hovered;
            self.hover_start = hovered.map(|_| now);
            self.hover_play_start = None;
            self.active_video_texture = None;
        }

        let Some(uid) = self.hovered_game_id else {
            return;
        };

        // If video is already decoded in memory, start playing immediately!
        let has_cached_video = self
            .game_video_ids
            .get(&uid)
            .and_then(|opt| *opt)
            .map(|vid| self.decoded_videos.contains_key(&vid))
            .unwrap_or(false);

        if !has_cached_video {
            let dwell_passed = self
                .hover_start
                .map(|t| now.duration_since(t).as_millis() >= 450)
                .unwrap_or(false);
            if !dwell_passed {
                ctx.request_repaint_after(Duration::from_millis(460));
                return;
            }
        }

        // 1. Resolve video_id if not yet known
        match self.game_video_ids.get(&uid) {
            None => {
                if !self.video_id_requested.contains(&uid) {
                    self.video_id_requested.insert(uid);
                    self.spawn(move || {
                        let vid = fetch_game_preview_video_id(uid);
                        Msg::GameVideoIdResolved(uid, vid)
                    });
                }
                ctx.request_repaint_after(Duration::from_millis(60));
            }
            Some(None) => {
                // Confirmed no video for this game
            }
            Some(Some(vid)) => {
                let vid = *vid;
                // 2. Fetch and decode if not in decoded_videos
                if let Some(video) = self.decoded_videos.get(&vid) {
                    if self.hover_play_start.is_none() {
                        self.hover_play_start = Some(now);
                    }
                    let elapsed_ms = self.hover_play_start.unwrap().elapsed().as_millis() as u64;
                    if let Some(frame) = video.frame_at(elapsed_ms) {
                        let mut need_new_tex = false;
                        if let Some((cur_uid, cur_ts, tex)) = &mut self.active_video_texture {
                            if *cur_uid == uid {
                                if *cur_ts != frame.timestamp_ms {
                                    tex.set(frame.image.clone(), egui::TextureOptions::LINEAR);
                                    *cur_ts = frame.timestamp_ms;
                                }
                            } else {
                                need_new_tex = true;
                            }
                        } else {
                            need_new_tex = true;
                        }

                        if need_new_tex {
                            let tex_name = format!("preview_video_{vid}");
                            let tex = ctx.load_texture(
                                tex_name,
                                frame.image.clone(),
                                egui::TextureOptions::LINEAR,
                            );
                            self.active_video_texture = Some((uid, frame.timestamp_ms, tex));
                        }

                        // Schedule next frame redraw
                        ctx.request_repaint_after(Duration::from_millis(33));
                    }
                } else if !self.video_decode_requested.contains(&vid) {
                    self.video_decode_requested.insert(vid);
                    let cookie = self.cookie.clone();
                    self.spawn(move || {
                        let res = fetch_and_decode_preview_video(vid, 360, cookie.as_deref()).map(Arc::new);
                        Msg::VideoPreviewLoaded(vid, res)
                    });
                    ctx.request_repaint_after(Duration::from_millis(60));
                } else {
                    ctx.request_repaint_after(Duration::from_millis(60));
                }
            }
        }
    }

    pub fn open_game_details(&mut self, g: Game) {
        if !matches!(self.page, Page::Game(_)) {
            self.back = self.page.clone();
        }
        let uid = g.universe_id;
        let cookie = self.cookie.clone();
        self.request_thumbs(vec![uid]);
        self.game_tab = GameTab::About;
        self.game_extra = None;
        self.game_media_idx = 0;
        self.game_passes_loading = false;
        self.game_passes_err = None;
        self.game_servers_loading = false;
        self.game_servers_err = None;
        if self.joining_nearest.is_none() {
            self.stop_server_search();
        }
        self.page = Page::Game(g);
        self.spawn(move || Msg::Details(games_by_universe(&[uid]).into_iter().next()));
        self.spawn(move || Msg::GameExtraLoaded(Box::new(fetch_game_extra(uid, cookie.as_deref()))));
    }

    pub fn load_game_passes(&mut self, universe_id: u64) {
        if self.game_passes_loading {
            return;
        }
        let cookie = self.cookie.clone();
        self.game_passes_loading = true;
        self.game_passes_err = None;
        self.spawn(move || {
            Msg::GamePassesLoaded(universe_id, fetch_game_passes(universe_id, cookie.as_deref()))
        });
    }

    pub fn load_social_tab(&mut self, tab: SocialTab, append: bool) {
        if self.social_loading.contains(&tab) || self.social_loading_more.contains(&tab) {
            return;
        }
        let cursor = if append {
            let Some(Some(c)) = self.social_cursors.get(&tab).cloned() else {
                return;
            };
            Some(c)
        } else {
            None
        };
        let Some(cookie) = self.cookie.clone().filter(|_| !DEMO) else {
            return;
        };
        let my_id = self.me.as_ref().map(|p| p.user.id).unwrap_or(0);
        if tab != SocialTab::Requests && my_id == 0 {
            return;
        }
        if append {
            self.social_loading_more.insert(tab);
        } else {
            self.social_loading.insert(tab);
            self.social_errs.remove(&tab);
        }
        self.spawn(move || {
            let res = match tab {
                SocialTab::Requests => fetch_friend_requests_api(cursor.as_deref(), &cookie),
                SocialTab::Friends => fetch_user_friends(my_id, Some(&cookie)).map(|u| (u, None)),
                SocialTab::Followers => {
                    fetch_follow_list_api(my_id, false, cursor.as_deref(), Some(&cookie))
                }
                SocialTab::Following => {
                    fetch_follow_list_api(my_id, true, cursor.as_deref(), Some(&cookie))
                }
            };
            Msg::SocialListLoaded { tab, append, res }
        });
    }

    pub fn load_game_servers(&mut self, universe_id: u64, place_id: u64, append: bool) {
        if self.game_servers_loading {
            return;
        }
        let cursor = if append {
            let Some(c) = self
                .game_extra
                .as_ref()
                .filter(|ex| ex.universe_id == universe_id)
                .and_then(|ex| ex.servers_cursor.clone())
            else {
                return;
            };
            Some(c)
        } else {
            None
        };
        let cookie = self.cookie.clone();
        let hide_full = self.settings.servers.hide_full;
        self.game_servers_loading = true;
        self.game_servers_err = None;
        self.measure_pings(false);
        self.spawn(move || {
            Msg::GameServersLoaded(
                universe_id,
                append,
                fetch_game_servers(place_id, cursor.as_deref(), cookie.as_deref().filter(|_| !DEMO), hide_full),
            )
        });
    }

    /// Times the way to every data centre, unless that was done already.
    pub fn measure_pings(&mut self, again: bool) {
        if self.atlas.measuring || (!again && !self.atlas.pings.is_empty()) {
            return;
        }
        self.atlas.measuring = true;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        self.spawn(move || {
            crate::servers::measure_all(|site, ping| {
                let _ = tx.send(Msg::RegionPing(site, ping));
                ctx.request_repaint();
            });
            Msg::RegionPingsDone
        });
    }

    pub fn stop_server_search(&mut self) {
        self.server_search.fetch_add(1, Ordering::Relaxed);
        self.atlas.asking.clear();
        self.joining_nearest = None;
    }

    /// Asks where the servers on the page are, one by one, up to the limit from the settings.
    pub fn locate_servers(&mut self, place_id: u64) {
        let Some(cookie) = self.cookie.clone() else { return };
        let Some(ex) = &self.game_extra else { return };
        let mut open: Vec<&ServerItem> = ex.servers.iter().filter(|s| !self.atlas.places.contains_key(&s.id)).collect();
        open.sort_by_key(|s| s.ping.unwrap_or(u64::MAX));
        let jobs: Vec<String> = open.iter().map(|s| s.id.clone()).take(self.settings.servers.scan as usize).collect();
        if DEMO {
            // Roblox only answers this to signed-in players.
            for (i, job) in jobs.into_iter().enumerate() {
                self.atlas.places.insert(job, crate::servers::Whereabouts::Site([0, 0, 1, 0, 3, 11][i % 6]));
            }
            self.atlas.note = Some("Demo: the cities are examples. Sign in to see the real ones.".to_owned());
            return;
        }
        if jobs.is_empty() {
            return;
        }
        self.stop_server_search();
        self.atlas.note = None;
        self.atlas.asking = jobs.iter().cloned().collect();
        let (mine, newest) = (self.server_search.load(Ordering::Relaxed), self.server_search.clone());
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        thread::spawn(move || {
            let note = crate::servers::locate_each(place_id, &jobs, &cookie, |job, place| {
                let _ = tx.send(Msg::ServerPlace(job.to_owned(), place));
                ctx.request_repaint();
                newest.load(Ordering::Relaxed) == mine
            });
            let _ = tx.send(Msg::LocateDone(mine, note));
            ctx.request_repaint();
        });
    }

    /// Looks through open servers until the nearest data centre has one, then joins it.
    pub fn join_nearest(&mut self, place_id: u64) {
        let Some(cookie) = self.cookie.clone() else { return };
        if DEMO {
            self.status = "The demo can't join games.".to_owned();
            return;
        }
        self.stop_server_search();
        self.joining_nearest = Some(place_id);
        self.status = "Looking for the nearest server...".to_owned();
        let (mine, newest) = (self.server_search.load(Ordering::Relaxed), self.server_search.clone());
        let config = self.settings.servers.clone();
        let mut atlas = crate::servers::Atlas {
            // Half a measurement could name the wrong city.
            pings: if self.atlas.measuring { Vec::new() } else { self.atlas.pings.clone() },
            places: self.atlas.places.clone(),
            ..Default::default()
        };
        let tx = self.tx.clone();
        self.spawn(move || {
            let mut find = || -> Result<(String, usize, f32), String> {
                if atlas.pings.is_empty() {
                    atlas.pings = crate::servers::measure_all(|site, ping| {
                        let _ = tx.send(Msg::RegionPing(site, ping));
                    });
                }
                let first = atlas.nearest().first().map(|n| n.0).ok_or("No Roblox data centre answered.")?;
                let (list, _) = fetch_game_servers(place_id, None, Some(&cookie), true)?;
                // Roblox's own number is lower for servers near their players, who are mostly near
                // you too: a good order to ask in.
                let mut order: Vec<&ServerItem> = list.iter().collect();
                order.sort_by_key(|s| s.ping.unwrap_or(u64::MAX));
                let jobs: Vec<String> = order
                    .iter()
                    .filter(|s| !atlas.places.contains_key(&s.id))
                    .map(|s| s.id.clone())
                    .take(config.scan as usize)
                    .collect();
                let note = crate::servers::locate_each(place_id, &jobs, &cookie, |job, place| {
                    atlas.places.insert(job.to_owned(), place.clone());
                    let _ = tx.send(Msg::ServerPlace(job.to_owned(), place));
                    let there = atlas.best(&list, &config).and_then(|s| atlas.site(&s.id));
                    there != Some(first) && newest.load(Ordering::Relaxed) == mine
                });
                let best = atlas.best(&list, &config).ok_or_else(|| note.unwrap_or("No open server with a known place.".to_owned()))?;
                let site = atlas.site(&best.id).ok_or("That server moved.")?;
                Ok((best.id.clone(), site, atlas.ping_to(site).map_or(0.0, |p| p.typical)))
            };
            let found = find();
            Msg::NearestFound(mine, place_id, found)
        });
    }

    pub fn launch_place_id(&self, place_id: u64) {
        if let Some(cookie) = self.cookie.clone() {
            self.last_roblox_launch_ms
                .store(now_unix_ms(), Ordering::Relaxed);
            self.spawn(move || Msg::LaunchResult(launch_authenticated(place_id, &cookie)));
        }
    }

    pub fn launch_server(&self, place_id: u64, job_id: String) {
        if let Some(cookie) = self.cookie.clone() {
            self.last_roblox_launch_ms
                .store(now_unix_ms(), Ordering::Relaxed);
            self.spawn(move || {
                Msg::LaunchResult(launch_authenticated_server(place_id, Some(&job_id), &cookie))
            });
        }
    }

    pub fn launch_private_server(&self, place_id: u64, link_code: String) {
        if let Some(cookie) = self.cookie.clone() {
            self.last_roblox_launch_ms
                .store(now_unix_ms(), Ordering::Relaxed);
            self.spawn(move || {
                Msg::LaunchResult(launch_authenticated_private_server(
                    place_id,
                    &link_code,
                    &cookie,
                ))
            });
        }
    }

    pub fn apply_resolved_game_link(
        &mut self,
        resolved: ResolvedGameLink,
        intent: ManualGameIntent,
    ) {
        self.request_thumbs(vec![resolved.game.universe_id]);
        match intent {
            ManualGameIntent::Open => {
                self.active_private_server = resolved
                    .private_server_code
                    .map(|code| (resolved.game.universe_id, resolved.place_id, code));
                self.open_game_details(resolved.game);
            }
            ManualGameIntent::Favorite => {
                self.add_favorite(&resolved.game);
            }
            ManualGameIntent::Play => {
                self.record_recent_game(resolved.game.clone());
                self.note_discord_game_launch(resolved.place_id, Some(resolved.game.clone()));
                if let Some(code) = resolved.private_server_code {
                    self.status = format!("Joining private server for {}...", resolved.game.name);
                    self.launch_private_server(resolved.place_id, code);
                } else {
                    self.status = format!("Launching {}...", resolved.game.name);
                    self.launch_place_id(resolved.place_id);
                }
            }
        }
    }

    pub fn play(&mut self, g: &Game) {
        if self.cookie.is_none() {
            return;
        }
        self.status = "Getting launch ticket...".to_string();
        self.note_discord_game_launch(g.place_id, Some(g.clone()));
        if self.settings.servers.play_nearest {
            self.join_nearest(g.place_id);
        } else {
            self.launch_place_id(g.place_id);
        }
        self.record_recent_game(g.clone());
    }

    // ----- pages -----

    pub fn toggle_fav(&mut self, g: &Game) {
        let now_fav = if self.fav_ids.contains(&g.place_id) {
            self.fav_ids.retain(|p| *p != g.place_id);
            self.favs.retain(|x| x.universe_id != g.universe_id);
            self.status = format!("Removed {} from favorites", g.name);
            false
        } else {
            self.fav_ids.push(g.place_id);
            self.favs.retain(|x| x.universe_id != g.universe_id);
            self.favs.insert(0, g.clone());
            self.status = format!("Added {} to favorites", g.name);
            true
        };
        self.pending_favs
            .insert(g.universe_id, (now_fav, Instant::now()));
        if let Some(ex) = &mut self.game_extra {
            if ex.universe_id == g.universe_id {
                ex.is_favorited_api = Some(now_fav);
                ex.favorites = if now_fav {
                    ex.favorites.saturating_add(1)
                } else {
                    ex.favorites.saturating_sub(1)
                };
            }
        }
        write_ids("favorites.txt", &self.fav_ids);
        if let Some(cookie) = self.cookie.clone() {
            let uid = g.universe_id;
            self.spawn(move || Msg::GameFavDone(uid, now_fav, favorite_game_api(uid, now_fav, &cookie)));
        }
    }

    pub fn add_favorite(&mut self, g: &Game) {
        if self.fav_ids.contains(&g.place_id) {
            self.status = format!("{} is already in Favorites", g.name);
        } else {
            self.toggle_fav(g);
        }
    }

    pub fn render_manual_game_modal(&mut self, ctx: &egui::Context) {
        if !self.manual_game_open {
            return;
        }
        let screen_rect = ctx.input(|i| i.content_rect());
        if !screen_rect.is_positive() {
            return;
        }
        let mut close_modal = ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !self.manual_game_loading;
        let mut trigger_intent: Option<ManualGameIntent> = None;

        egui::Area::new(egui::Id::NULL.with("manual_game_backdrop"))
            .fixed_pos(screen_rect.min)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let (rect, resp) =
                    ui.allocate_exact_size(screen_rect.size(), Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, egui::Color32::from_black_alpha(140));
                if resp.clicked() && !self.manual_game_loading {
                    close_modal = true;
                }
            });

        let modal_w = (screen_rect.width() - 48.0).clamp(320.0, 480.0);
        egui::Area::new(egui::Id::NULL.with("manual_game_modal"))
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let p = pal(ui);
                // Opaque: the page behind must not show through the text.
                egui::Frame::new()
                    .fill(p.window_bg)
                    .stroke(egui::Stroke::new(1.0, p.border))
                    .corner_radius(p.corner_radius)
                    .inner_margin(egui::Margin::same(20))
                    .show(ui, |ui| {
                        ui.set_width(modal_w);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Open or Add Game by Link").font(crate::theme::bold(18.0)));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let close_btn = ui.add_enabled(
                                        !self.manual_game_loading,
                                        egui::Button::new(
                                            RichText::new("\u{00D7}").size(16.0).color(p.muted),
                                        )
                                        .frame(false),
                                    );
                                    if close_btn.clicked() {
                                        close_modal = true;
                                    }
                                },
                            );
                        });
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Paste a Roblox game link, private server link, share link, or Place ID.",
                            )
                            .size(12.5)
                            .color(p.muted),
                        );
                        ui.add_space(12.0);

                        egui::Frame::new()
                            .fill(p.surface_bg)
                            .stroke(egui::Stroke::new(1.2, p.text_border))
                            .corner_radius(14)
                            .inner_margin(egui::Margin::symmetric(12, 9))
                            .show(ui, |ui| {
                                ui.set_width((modal_w - 26.0).max(200.0));
                                let resp = ui.add_enabled(
                                    !self.manual_game_loading,
                                    egui::TextEdit::singleline(&mut self.manual_game_input)
                                        .frame(egui::Frame::NONE).align(egui::Align2::LEFT_CENTER)
                                        .hint_text(
                                            "https://www.roblox.com/games/2753915549/... or Place ID",
                                        )
                                        .desired_width(ui.available_width()),
                                );
                                if self.manual_game_focus_requested {
                                    resp.request_focus();
                                    self.manual_game_focus_requested = false;
                                }
                                if resp.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                    && !self.manual_game_loading
                                {
                                    trigger_intent = Some(ManualGameIntent::Open);
                                }
                            });

                        ui.add_space(8.0);
                        let parsed = parse_game_link(&self.manual_game_input);
                        if let Some(info) = &parsed {
                            let summary = if let Some(pid) = info.place_id {
                                if info.private_server_code.is_some() {
                                    format!("Detected Place ID {pid} • Private server link")
                                } else {
                                    format!("Detected Place ID {pid}")
                                }
                            } else {
                                "Detected Roblox share link".to_string()
                            };
                            ui.label(RichText::new(summary).size(12.0).color(GREEN));
                        } else if !self.manual_game_input.trim().is_empty() {
                            ui.label(
                                RichText::new(
                                    "Examples: roblox.com/games/<id>/..., roblox://placeId=<id>, or Place ID",
                                )
                                .size(12.0)
                                .color(p.muted),
                            );
                        }

                        if let Some(err) = &self.manual_game_err {
                            ui.add_space(6.0);
                            ui.add(egui::Label::new(RichText::new(err).size(12.5).color(RED)).wrap());
                        }

                        ui.add_space(14.0);
                        let has_private = parsed
                            .as_ref()
                            .is_some_and(|info| info.private_server_code.is_some());
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            ui.add_enabled_ui(!self.manual_game_loading, |ui| {
                                let play_label = if has_private {
                                    "Join Private Server"
                                } else {
                                    "Play"
                                };
                                let play_btn = egui::Button::image_and_text(
                                    crate::ui::icons::icon_image(ui, crate::ui::icons::Icon::Play, 18.9)
                                        .tint(egui::Color32::WHITE),
                                    RichText::new(play_label)
                                        .font(crate::theme::bold(13.0))
                                        .color(egui::Color32::WHITE),
                                )
                                .fill(BLUE)
                                .corner_radius(14)
                                .min_size(egui::vec2(0.0, 34.0));
                                if ui.add(play_btn).clicked() {
                                    trigger_intent = Some(ManualGameIntent::Play);
                                }

                                let fav_btn = egui::Button::image_and_text(
                                    crate::ui::icons::icon_image(ui, crate::ui::icons::Icon::Star, 17.6)
                                    .tint(p.muted),
                                    RichText::new("Put in Favorites")
                                        .font(crate::theme::bold(13.0))
                                        .color(p.text),
                                )
                                .fill(p.surface_bg)
                                .stroke(egui::Stroke::new(1.0, p.border))
                                .corner_radius(14)
                                .min_size(egui::vec2(0.0, 34.0));
                                if ui.add(fav_btn).clicked() {
                                    trigger_intent = Some(ManualGameIntent::Favorite);
                                }

                                let open_btn = egui::Button::new(
                                    RichText::new("Open Page")
                                        .font(crate::theme::bold(13.0))
                                        .color(p.text),
                                )
                                .fill(p.surface_bg)
                                .stroke(egui::Stroke::new(1.0, p.border))
                                .corner_radius(14)
                                .min_size(egui::vec2(0.0, 34.0));
                                if ui.add(open_btn).clicked() {
                                    trigger_intent = Some(ManualGameIntent::Open);
                                }
                            });
                            if self.manual_game_loading {
                                ui.add_space(4.0);
                                crate::ui::widgets::loader(ui, 16.0);
                            }
                        });
                    });
            });

        if close_modal {
            self.manual_game_open = false;
            self.manual_game_err = None;
        } else if let Some(intent) = trigger_intent {
            self.start_manual_game_lookup(intent);
        }
    }

    pub fn request_wallpaper_load(&mut self, path: String) {
        let trimmed = path.trim().to_string();
        if trimmed.is_empty() {
            self.wallpaper_tex = None;
            self.wallpaper_loading = None;
            self.wallpaper_err = None;
            return;
        }
        self.wallpaper_loading = Some(trimmed.clone());
        self.wallpaper_err = None;
        self.spawn(move || {
            let res = (|| -> Result<egui::ColorImage, String> {
                let bytes = fs::read(&trimmed).map_err(|e| format!("Could not read image: {e}"))?;
                let mut dyn_img = image::load_from_memory(&bytes)
                    .map_err(|e| format!("Unsupported or invalid image: {e}"))?;
                if dyn_img.width() > 1920 || dyn_img.height() > 1080 {
                    dyn_img = dyn_img.resize(1920, 1080, image::imageops::FilterType::Triangle);
                }
                let rgba = dyn_img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                Ok(egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
            })();
            Msg::WallpaperLoaded(trimmed, res)
        });
    }

    pub fn open_wallpaper_picker(&mut self) {
        self.spawn(|| Msg::WallpaperPicked(ask_for_picture()));
    }

    pub fn pick_picture(&mut self, block: u32) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            if let Some(path) = ask_for_picture() {
                let _ = tx.send(Msg::BlockPicture(block, path));
                ctx.request_repaint();
            }
        });
    }

    pub fn apply_runtime_resource_limits(&mut self, manual_trim: bool) {
        crate::telemetry::apply_resource_limits(
            self.settings.ram_limit_mb,
            self.settings.cpu_limit_pct,
        );
        self.enforce_ram_cache_budget(manual_trim);
    }

    pub fn enforce_ram_cache_budget(&mut self, manual_trim: bool) {
        let max_videos = crate::telemetry::max_video_cache_for_ram_limit(self.settings.ram_limit_mb);
        // A quarter of the allowance for pictures; the rest is fonts, the UI and the graphics driver.
        self.images.set_budget_mb(self.settings.ram_limit_mb.map_or(96, |mb| (mb / 4).clamp(24, 160) as usize));
        if manual_trim {
            self.images.clear_unused();
            self.active_video_texture = None;
            self.decoded_videos.clear();
            self.video_lru.clear();
            self.requested.clear();
            self.last_ram_trim_check = Some(Instant::now());
            let _ = crate::telemetry::trim_process_memory();
            if let Some(mb) = crate::telemetry::current_process_ram_mb() {
                self.status = format!("Trimmed DXMproject RAM ({mb:.0} MB in use)");
            } else {
                self.status = "Trimmed DXMproject RAM caches".to_string();
            }
            return;
        }

        while self.video_lru.len() > max_videos {
            if let Some(old_vid) = self.video_lru.pop() {
                self.decoded_videos.remove(&old_vid);
            }
        }

        if let Some(cap_mb) = self.settings.ram_limit_mb {
            let now = Instant::now();
            let due = self
                .last_ram_trim_check
                .map(|t| now.saturating_duration_since(t) >= Duration::from_secs(12))
                .unwrap_or(true);
            if due {
                self.last_ram_trim_check = Some(now);
                if crate::telemetry::current_process_ram_mb()
                    .is_some_and(|used| used > cap_mb as f32)
                {
                    let keep = max_videos.min(1);
                    while self.video_lru.len() > keep {
                        if let Some(old_vid) = self.video_lru.pop() {
                            self.decoded_videos.remove(&old_vid);
                        }
                    }
                    let _ = crate::telemetry::trim_process_memory();
                }
            }
        }
    }

    pub fn note_discord_game_launch(&mut self, place_id: u64, game: Option<Game>) {
        if place_id == 0 {
            return;
        }
        let resolved_game = game.or_else(|| self.find_known_game_by_place(place_id));
        if let Some(ref g) = resolved_game {
            self.request_thumbs(vec![g.universe_id]);
        }
        self.pending_discord_launch = Some((place_id, resolved_game, Instant::now()));
        if self.active_roblox_started_at.is_none() {
            self.active_roblox_started_at = Some(now_unix_ms() / 1000);
        }
        self.sync_discord_presence();
    }

    pub fn sync_discord_presence(&mut self) {
        self.sync_tray_state();
        let cfg = DiscordRpcConfig {
            enabled: self.settings.discord_rpc_enabled,
            show_launcher_idle: self.settings.discord_rpc_show_idle,
            app_id: self.settings.discord_rpc_app_id.clone(),
        };
        if !cfg.enabled {
            self.discord_rpc.sync(cfg, None);
            return;
        }

        let active_place = self.active_roblox_place_id.or_else(|| {
            self.pending_discord_launch
                .as_ref()
                .and_then(|(pid, _, started)| {
                    (started.elapsed() < Duration::from_secs(20)).then_some(*pid)
                })
        });

        if let Some(pid) = active_place {
            let cached = self.discord_resolved_games.get(&pid).cloned();
            let known_game = cached
                .as_ref()
                .map(|(g, _)| g.clone())
                .or_else(|| self.find_known_game_by_place(pid))
                .or_else(|| {
                    self.pending_discord_launch
                        .as_ref()
                        .and_then(|(p, g, _)| (*p == pid).then(|| g.clone()).flatten())
                });

            let icon_url = cached.and_then(|(_, u)| u).or_else(|| {
                known_game
                    .as_ref()
                    .and_then(|g| self.icon.get(&g.universe_id).cloned())
            });

            if (known_game.is_none() || icon_url.is_none())
                && self.discord_resolving_places.insert(pid)
            {
                self.spawn(move || {
                    Msg::DiscordGameResolved(pid, resolve_game_and_icon_by_place(pid))
                });
            }

            let details = known_game
                .as_ref()
                .map(|g| g.name.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "Playing Roblox".to_string());
            let state = match known_game.as_ref() {
                Some(g) if !g.creator.trim().is_empty() => format!("By {}", g.creator),
                _ if self.active_roblox_place_id.is_none() => "Launching via DXMproject".to_string(),
                _ => "In-game via DXMproject".to_string(),
            };
            let large_text = known_game
                .as_ref()
                .map(|g| g.name.clone())
                .filter(|s| !s.trim().is_empty());
            let start_epoch_secs = self
                .active_roblox_started_at
                .unwrap_or_else(|| now_unix_ms() / 1000);

            self.discord_rpc.sync(
                cfg,
                Some(DiscordActivity {
                    details,
                    state,
                    start_epoch_secs,
                    large_image: icon_url,
                    large_text,
                    small_image: None,
                    small_text: None,
                    button_label: Some("Open on Roblox".to_string()),
                    button_url: Some(format!("https://www.roblox.com/games/{pid}")),
                }),
            );
            return;
        }

        if cfg.show_launcher_idle && self.cookie.is_some() {
            let (state, large_image, large_text) = match &self.page {
                Page::Game(g) => (
                    format!("Viewing {}", g.name),
                    self.icon.get(&g.universe_id).cloned(),
                    Some(g.name.clone()),
                ),
                Page::Home => ("Home".to_string(), None, None),
                Page::Charts => ("Charts".to_string(), None, None),
                Page::Search => ("Searching games".to_string(), None, None),
                Page::Avatar => ("Customizing Avatar".to_string(), None, None),
                Page::Profile | Page::Friend(_) => ("Viewing Profile".to_string(), None, None),
                Page::AddFriend => ("Adding Friends".to_string(), None, None),
                Page::Notifications => ("Notifications".to_string(), None, None),
                Page::Robux => ("Robux".to_string(), None, None),
                Page::Settings => ("Settings".to_string(), None, None),
                Page::Login => ("Signing in".to_string(), None, None),
            };
            self.discord_rpc.sync(
                cfg,
                Some(DiscordActivity {
                    details: "Browsing DXMproject".to_string(),
                    state,
                    start_epoch_secs: self.app_started_epoch_secs,
                    large_image,
                    large_text,
                    small_image: None,
                    small_text: None,
                    button_label: None,
                    button_url: None,
                }),
            );
        } else {
            self.discord_rpc.sync(cfg, None);
        }
    }

    pub fn tray_state_snapshot(&self) -> TrayState {
        let playing_name = self.active_roblox_place_id.map(|pid| {
            self.discord_resolved_games
                .get(&pid)
                .map(|(g, _)| g.name.clone())
                .or_else(|| self.find_known_game_by_place(pid).map(|g| g.name))
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "Roblox".to_string())
        });
        let user_tag = self.me.as_ref().map(|p| format!("@{}", p.user.name));
        let status_line = match (&playing_name, &user_tag) {
            (Some(game), _) => format!("Playing: {game}"),
            (None, Some(user)) => format!("Signed in: {user}"),
            (None, None) => "Not signed in".to_string(),
        };
        let tooltip = match (&playing_name, &user_tag) {
            (Some(game), Some(user)) => format!("DXMproject ({user}) — Playing {game}"),
            (Some(game), None) => format!("DXMproject — Playing {game}"),
            (None, Some(user)) => format!("DXMproject — {user}"),
            (None, None) => "DXMproject".to_string(),
        };
        TrayState {
            enabled: self.settings.tray_enabled,
            window_visible: self.window_visible,
            status_line,
            tooltip,
            discord_rpc_enabled: self.settings.discord_rpc_enabled,
        }
    }

    pub fn sync_tray_state(&self) {
        self.tray.sync(self.tray_state_snapshot());
    }

    pub fn hide_to_tray(&mut self, ctx: &egui::Context, show_balloon: bool) {
        self.window_visible = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        self.sync_tray_state();
        if show_balloon && self.settings.tray_enabled {
            self.tray.show_balloon(
                "DXMproject is still running",
                "Minimized to the system tray. Right-click the icon to quit.",
            );
        }
    }

    pub fn restore_from_tray(&mut self) {
        self.window_visible = true;
        self.pending_start_in_tray_frames = 0;
        self.ctx
            .send_viewport_cmd(egui::ViewportCommand::Visible(true));
        self.ctx
            .send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        self.ctx.request_repaint();
        self.sync_tray_state();
    }

    pub fn quit_app(&mut self) {
        self.allow_close_exit = true;
        self.tray.shutdown();
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        self.ctx.request_repaint();
    }

}

/// Work that used to hold up the first frame: registry reads, scanning for Roblox, rewriting its
/// client settings, and trimming the image cache.
fn probe_system(tx: Sender<Msg>, ctx: egui::Context, flags: FastFlagsConfig, settings: &Settings) {
    let (target_fps, start_minimized) = (settings.target_fps, settings.start_minimized_to_tray);
    thread::spawn(move || {
        let startup_enabled = is_windows_startup_enabled();
        if startup_enabled {
            sync_windows_startup_path_if_enabled(start_minimized);
        }
        let _ = tx.send(Msg::SystemInfo {
            player_path: find_player(),
            handler: handler_status(),
            startup_enabled,
        });
        ctx.request_repaint();
        let _ = sync_client_fastflags(&flags, target_fps, &[]);
        images::prune_disk_cache();
    });
}

/// Three of Roblox's own accounts stand in for friends.
fn demo_session() -> (Profile, Vec<User>) {
    let who = |id, presence, location: &str| User {
        id,
        name: String::new(),
        display: String::new(),
        headshot: String::new(),
        presence,
        location: location.to_owned(),
        place_id: (presence == 2).then_some(1818),
        verified: false,
    };
    let mut users = vec![who(156, 2, "Crossroads"), who(2, 1, ""), who(3, 3, ""), who(1, 0, "")];
    enrich_users(&mut users, None);
    let mut user = users.pop().unwrap_or_default();
    user.name = "demo".to_owned();
    user.display = "Demo Player".to_owned();
    (Profile { user, friends: 128, avatar: String::new(), robux: Some(12_345) }, users)
}

/// Runs the app as a made-up account with public charts: no session, tray, registry or Roblox
/// process access. For screenshots and benchmarks.
pub const DEMO: bool = cfg!(feature = "demo");

impl DxmApp {
    fn page(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        if self.cookie.is_none() {
            return self.page_login(ui, acts);
        }
        match self.page.clone() {
            Page::Home => self.page_home(ui, acts),
            Page::Charts => self.page_charts(ui, acts),
            Page::Search => self.page_search(ui, acts),
            Page::Game(g) => self.page_game(ui, &g, acts),
            Page::Friend(u) => self.page_friend(ui, &u, acts),
            Page::AddFriend => self.page_add_friend(ui, acts),
            Page::Profile => self.page_my_profile(ui, acts),
            Page::Avatar => self.page_avatar(ui, acts),
            Page::Notifications => self.page_notifications(ui, acts),
            Page::Robux => self.page_robux(ui, acts),
            Page::Settings => self.page_settings(ui, acts),
            Page::Login => self.page_login(ui, acts),
        }
    }
}

impl eframe::App for DxmApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        self.save_avatar(false);
        self.save_layout(false);
        self.look_for_updates(ctx);
        self.maybe_save_snapshot();
        if self.pending_start_in_tray_frames > 0 {
            self.pending_start_in_tray_frames -= 1;
            if self.pending_start_in_tray_frames == 0 {
                self.hide_to_tray(ctx, false);
            } else {
                ctx.request_repaint();
            }
        }
        if ctx.input(|i| i.viewport().close_requested())
            && !self.allow_close_exit
            && self.settings.tray_enabled
            && self.settings.tray_minimize_on_close
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            let show_tip = !self.tray_minimize_balloon_shown;
            self.tray_minimize_balloon_shown = true;
            self.hide_to_tray(ctx, show_tip);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.maybe_auto_sync(ui.ctx());
        if matches!(self.page, Page::Settings) {
            let dropped: Vec<PathBuf> = ui.ctx().input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_path_buf())
                    .filter(|p| !p.as_os_str().is_empty())
                    .collect()
            });
            if let Some(img_path) = dropped.into_iter().find(|p| {
                p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| {
                        matches!(
                            e.to_ascii_lowercase().as_str(),
                            "png" | "jpg" | "jpeg" | "webp" | "bmp"
                        )
                    })
                    .unwrap_or(false)
            }) {
                let s = img_path.display().to_string();
                self.settings.bg_mode = BgMode::Wallpaper;
                self.settings.bg_wallpaper = s.clone();
                save_settings(&self.settings);
                apply_theme(ui.ctx(), &self.settings);
                self.request_wallpaper_load(s);
            }
        }
        self.paint_app_background(ui.ctx());
        if !self.settings.native_frame {
            crate::ui::frame::window_frame(ui);
        }
        if self.boot_screen(ui) {
            if !self.settings.native_frame {
                crate::ui::frame::window_edges(ui.ctx());
            }
            return;
        }
        self.track_page(ui);
        let logged_in = self.cookie.is_some();
        let mut acts: Vec<Action> = Vec::new();
        let mut do_search = false;
        let mut tele_actions = crate::telemetry::TelemetryActions::default();
        if logged_in {
            egui::Panel::top("top")
                .resizable(false)
                .show_separator_line(false)
                .exact_size(BAR_H)
                .frame(egui::Frame::NONE)
                .show(ui, |ui| tele_actions = self.top_bar(ui, &mut acts));
            do_search = self.search_overlay(ui.ctx(), &mut acts);
        }

        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            let view = ui.max_rect();
            egui::ScrollArea::vertical()
                .id_salt(self.page_key())
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let side = ((ui.available_width() - PAGE_W) * 0.5).max(20.0);
                    let column = egui::Rect::from_min_size(
                        ui.cursor().min + egui::vec2(side, 8.0),
                        egui::vec2(ui.available_width() - side * 2.0, view.height() - 36.0),
                    );
                    let mut page_ui = ui.new_child(egui::UiBuilder::new().max_rect(column).id_salt("page"));
                    self.page(&mut page_ui, &mut acts);
                    let used = page_ui.min_rect().union(egui::Rect::from_min_size(column.min, egui::Vec2::ZERO));
                    ui.allocate_space(egui::vec2(ui.available_width(), used.height() + 36.0));
                });
            // Content dissolves under the top bar instead of being cut off by it.
            if logged_in && pal(ui).liquid {
                let screen = ui.ctx().input(|i| i.content_rect());
                let edge = egui::Rect::from_min_size(view.min, egui::vec2(view.width(), 14.0));
                ui.painter().add(crate::ui::glass::wall_fade(ui.ctx(), screen, edge));
            }
        });
        self.status_pill(ui.ctx());

        if tele_actions.settings_changed {
            save_settings(&self.settings);
        }
        if tele_actions.settings_changed || tele_actions.trim_ram_requested {
            self.apply_runtime_resource_limits(tele_actions.trim_ram_requested);
        } else {
            self.enforce_ram_cache_budget(false);
        }

        if logged_in {
            self.render_manual_game_modal(ui.ctx());
        }
        self.render_notifications(ui.ctx(), &mut acts);
        if !self.settings.native_frame {
            crate::ui::frame::window_edges(ui.ctx());
        }

        let hovered_game = acts.iter().find_map(|a| {
            if let Action::HoverGame(uid) = a {
                Some(*uid)
            } else {
                None
            }
        });
        self.handle_game_hover(hovered_game, ui.ctx());

        // Apply clicks after drawing
        let prev_page_disc = std::mem::discriminant(&self.page);
        let prev_page_game_id = match &self.page {
            Page::Game(g) => Some(g.universe_id),
            _ => None,
        };
        for a in acts {
            match a {
                Action::HoverGame(_) => {}
                Action::StartQuickLogin => self.begin_quick_login(),
                Action::AddAccount => self.begin_quick_login(),
                Action::SwitchAccount(uid) => self.switch_account(uid),
                Action::RemoveAccount(uid) => self.remove_saved_account(uid),
                Action::SignOut => self.sign_out(),
                Action::KillRobloxProcesses => {
                    let killed = kill_all_roblox_processes();
                    if killed > 0 {
                        self.status = format!("Closed {killed} Roblox process(es).");
                    } else {
                        self.status = "No background Roblox processes found.".to_string();
                    }
                }
                Action::OpenUrl(u) => {
                    if let Err(e) = open::that(&u) {
                        self.status = format!("Error: {e}");
                    }
                }
                _ if !self.cookie.is_some() => {}
                Action::Go(p) => {
                    if !matches!(p, Page::Login) {
                        self.cancel_quick_login();
                    }
                    if matches!(p, Page::Avatar) {
                        self.ensure_avatar_loaded();
                    }
                    if matches!(p, Page::Profile) {
                        self.ensure_my_profile_loaded();
                    }
                    if matches!(p, Page::Home | Page::Charts) {
                        if Self::is_stale(
                            &self.last_sorts_sync,
                            &self.sorts_sync_started,
                            Duration::from_secs(12),
                        ) {
                            self.sync_sorts(false);
                        }
                        if Self::is_stale(
                            &self.last_saved_sync,
                            &self.saved_sync_started,
                            Duration::from_secs(12),
                        ) {
                            self.sync_saved(false);
                        }
                        if Self::is_stale(
                            &self.last_auth_sync,
                            &self.auth_sync_started,
                            Duration::from_secs(12),
                        ) {
                            self.sync_auth_session(false);
                        }
                    }
                    self.page = p;
                }
                Action::RefreshGames => self.force_refresh_games(),
                Action::RefreshMyProfile => {
                    self.my_profile = None;
                    self.my_profile_err = None;
                    self.ensure_my_profile_loaded();
                }
                Action::SaveBio(bio) => {
                    if let Some(cookie) = self.cookie.clone() {
                        self.profile_saving_bio = true;
                        self.profile_save_err = None;
                        let bio_clone = bio.clone();
                        self.spawn(move || {
                            let res = update_user_description(&cookie, &bio_clone);
                            Msg::BioSaved(res)
                        });
                    }
                }
                Action::SelectAvatarTab(tab) => {
                    self.avatar_tab = tab;
                    self.ensure_avatar_tab_loaded(tab);
                }
                Action::RefreshAvatar => {
                    self.load_avatar();
                    self.avatar_3d.url = None;
                    if let Some(cookie) = self.cookie.clone().filter(|_| !DEMO) {
                        self.status = "Asked Roblox to draw your avatar again.".to_string();
                        // Too many requests in a row are refused; the newest picture still loads.
                        thread::spawn(move || crate::wardrobe::redraw(&cookie));
                    }
                    self.reload_avatar_pictures();
                }
                Action::RefreshAvatarTab(tab) => {
                    match tab {
                        AvatarTab::Wearing | AvatarTab::Body => self.load_avatar(),
                        AvatarTab::Outfits => {
                            self.avatar_outfits = None;
                            self.avatar_outfits_page = 1;
                            self.avatar_outfits_more = false;
                            self.load_avatar_tab(tab, false);
                        }
                        t => {
                            self.avatar_items.remove(&t);
                            self.avatar_cursors.remove(&t);
                            self.load_avatar_tab(t, false);
                        }
                    }
                }
                Action::LoadMoreAvatarTab(tab) => {
                    self.load_avatar_tab(tab, true);
                }
                Action::ToggleWearAsset(item) => self.toggle_worn(item),
                Action::WearAssetId(id) => {
                    if !self.avatar_item_loading {
                        self.avatar_item_loading = true;
                        self.avatar_err = None;
                        self.spawn(move || Msg::AvatarItemFound(crate::wardrobe::find_asset(id)));
                    }
                }
                Action::WearOutfit(outfit) => {
                    if let Some(cookie) = self.cookie.clone().filter(|_| !self.avatar_outfit_saving) {
                        self.avatar_outfit_saving = true;
                        self.avatar_err = None;
                        self.status = format!("Putting on \"{}\"...", outfit.name);
                        self.spawn(move || {
                            Msg::OutfitFound(outfit.name, crate::wardrobe::OutfitLook::fetch(outfit.id, &cookie))
                        });
                    }
                }
                Action::SaveOutfit(name) => {
                    if let Some(look) = self.wardrobe.look.clone() {
                        self.outfit_action(move |cookie| crate::wardrobe::create_outfit(cookie, name.trim(), &look));
                    }
                }
                Action::OverwriteOutfit(o) => {
                    if let Some(look) = self.wardrobe.look.clone() {
                        self.outfit_action(move |cookie| crate::wardrobe::overwrite_outfit(cookie, o.id, &o.name, &look));
                    }
                }
                Action::RenameOutfit(o, name) => {
                    self.outfit_action(move |cookie| crate::wardrobe::rename_outfit(cookie, o.id, name.trim()));
                }
                Action::DeleteOutfit(o) => {
                    self.outfit_action(move |cookie| crate::wardrobe::delete_outfit(cookie, o.id, &o.name));
                }
                Action::DismissAvatarErr => {
                    self.avatar_err = None;
                }
                Action::GoChart(i) => {
                    self.chart = i;
                    self.page = Page::Charts;
                    if Self::is_stale(
                        &self.last_sorts_sync,
                        &self.sorts_sync_started,
                        Duration::from_secs(12),
                    ) {
                        self.sync_sorts(false);
                    }
                }
                Action::Open(g) => {
                    if self
                        .active_private_server
                        .as_ref()
                        .is_some_and(|(uid, _, _)| *uid != g.universe_id)
                    {
                        self.active_private_server = None;
                    }
                    self.open_game_details(g);
                }
                Action::SelectGameTab(tab) => {
                    self.game_tab = tab;
                    if let Page::Game(g) = &self.page {
                        let uid = g.universe_id;
                        let pid = g.place_id;
                        let need_passes = tab == GameTab::Store
                            && !self
                                .game_extra
                                .as_ref()
                                .is_some_and(|e| e.universe_id == uid && e.passes_loaded);
                        let need_servers = tab == GameTab::Servers
                            && !self
                                .game_extra
                                .as_ref()
                                .is_some_and(|e| e.universe_id == uid && e.servers_loaded);
                        if need_passes {
                            self.load_game_passes(uid);
                        }
                        if need_servers {
                            self.load_game_servers(uid, pid, false);
                        }
                    }
                }
                Action::GameMediaStep(delta) => {
                    let len = self
                        .game_extra
                        .as_ref()
                        .map(|e| e.media.len())
                        .unwrap_or(0);
                    if len > 1 {
                        let n = len as isize;
                        self.game_media_idx = ((self.game_media_idx as isize + delta as isize)
                            .rem_euclid(n)) as usize;
                    }
                }
                Action::GameMediaSelect(idx) => {
                    self.game_media_idx = idx;
                }
                Action::JoinServer(pid, job_id) => {
                    self.status = "Getting launch ticket for server...".to_string();
                    self.record_recent_place_id(pid);
                    self.note_discord_game_launch(pid, None);
                    self.launch_server(pid, job_id);
                }
                Action::JoinNearest(pid) => {
                    self.record_recent_place_id(pid);
                    self.note_discord_game_launch(pid, None);
                    self.join_nearest(pid);
                }
                Action::StopSearching => {
                    self.stop_server_search();
                    self.status = "Stopped looking for a server.".to_owned();
                }
                Action::MeasurePings => self.measure_pings(true),
                Action::Customize => {
                    self.editor.open = true;
                    self.page = Page::Home;
                }
                Action::LoadRobux => {
                    if !self.shelf.loading {
                        self.shelf.loading = true;
                        self.shelf.stores.get_or_insert_with(crate::robux::Stores::load);
                        self.spawn(|| Msg::RobuxPacks(crate::robux::fetch_packs()));
                        self.spawn(|| Msg::RobuxRates(crate::robux::Rates::fetch()));
                    }
                }
                Action::ReadStores => {
                    if !self.shelf.reading_stores {
                        self.shelf.reading_stores = true;
                        self.spawn(|| Msg::StoresRead(crate::robux::Stores::refresh()));
                    }
                }
                Action::LocateServers(pid) => self.locate_servers(pid),
                Action::VoteGame(uid, vote) => {
                    if let Some(cookie) = self.cookie.clone() {
                        let prev = self
                            .game_extra
                            .as_ref()
                            .filter(|e| e.universe_id == uid)
                            .and_then(|e| e.user_vote);
                        if let Some(ex) = &mut self.game_extra {
                            if ex.universe_id == uid {
                                ex.user_vote = vote;
                            }
                        }
                        if let Page::Game(g) = &mut self.page {
                            if g.universe_id == uid {
                                match (prev, vote) {
                                    (Some(true), Some(false)) => {
                                        g.up = g.up.saturating_sub(1);
                                        g.down = g.down.saturating_add(1);
                                    }
                                    (Some(false), Some(true)) => {
                                        g.down = g.down.saturating_sub(1);
                                        g.up = g.up.saturating_add(1);
                                    }
                                    (None, Some(true)) => g.up = g.up.saturating_add(1),
                                    (None, Some(false)) => g.down = g.down.saturating_add(1),
                                    (Some(true), None) => g.up = g.up.saturating_sub(1),
                                    (Some(false), None) => g.down = g.down.saturating_sub(1),
                                    _ => {}
                                }
                            }
                        }
                        self.spawn(move || {
                            Msg::GameVoteDone(uid, vote, vote_game(uid, vote, &cookie))
                        });
                    }
                }
                Action::RefreshServers(uid, pid) => {
                    if let Some(ex) = &mut self.game_extra {
                        if ex.universe_id == uid {
                            ex.servers.clear();
                            ex.servers_cursor = None;
                        }
                    }
                    self.load_game_servers(uid, pid, false);
                }
                Action::LoadMoreServers(uid, pid) => {
                    self.load_game_servers(uid, pid, true);
                }
                Action::OpenAddFriend => {
                    if !matches!(self.page, Page::AddFriend) {
                        self.back = self.page.clone();
                    }
                    self.page = Page::AddFriend;
                    if !self.social_lists.contains_key(&SocialTab::Requests)
                        && !self.social_loading.contains(&SocialTab::Requests)
                    {
                        self.load_social_tab(SocialTab::Requests, false);
                    }
                    let tab = self.social_tab;
                    if tab != SocialTab::Requests
                        && tab != SocialTab::Friends
                        && !self.social_lists.contains_key(&tab)
                        && !self.social_loading.contains(&tab)
                    {
                        self.load_social_tab(tab, false);
                    }
                }
                Action::SelectSocialTab(tab) => {
                    self.social_tab = tab;
                    if tab != SocialTab::Friends
                        && !self.social_lists.contains_key(&tab)
                        && !self.social_loading.contains(&tab)
                    {
                        self.load_social_tab(tab, false);
                    }
                }
                Action::RefreshSocialTab(tab) => {
                    self.load_social_tab(tab, false);
                }
                Action::LoadMoreSocialTab(tab) => {
                    self.load_social_tab(tab, true);
                }
                Action::AcceptFriendRequest(uid, uname) => {
                    if self.social_responding.insert(uid) {
                        if let Some(cookie) = self.cookie.clone() {
                            self.status = format!("Accepting @{uname}...");
                            self.spawn(move || Msg::FriendRequestResponded {
                                uid,
                                uname,
                                accepted: true,
                                res: respond_friend_request_api(uid, true, &cookie),
                            });
                        } else {
                            self.social_responding.remove(&uid);
                        }
                    }
                }
                Action::DeclineFriendRequest(uid, uname) => {
                    if self.social_responding.insert(uid) {
                        if let Some(cookie) = self.cookie.clone() {
                            self.status = format!("Declining @{uname}...");
                            self.spawn(move || Msg::FriendRequestResponded {
                                uid,
                                uname,
                                accepted: false,
                                res: respond_friend_request_api(uid, false, &cookie),
                            });
                        } else {
                            self.social_responding.remove(&uid);
                        }
                    }
                }
                Action::SearchUsers(q) => {
                    let q = q.trim().to_string();
                    if !q.is_empty() {
                        let cookie = self.cookie.clone();
                        let sid = self.sid.clone();
                        self.friend_searched = q.clone();
                        self.friend_searching = true;
                        self.friend_search_loading_more = false;
                        self.friend_search_cursor = None;
                        self.friend_search_results = None;
                        self.friend_search_verified.clear();
                        self.spawn(move || {
                            Msg::FriendSearchResult(
                                false,
                                search_users_api(&q, None, &sid, cookie.as_deref()),
                            )
                        });
                    }
                }
                Action::LoadMoreUsers => {
                    if !self.friend_search_loading_more && self.friend_search_cursor.is_some() {
                        let q = self.friend_searched.clone();
                        let cursor = self.friend_search_cursor.clone();
                        let cookie = self.cookie.clone();
                        let sid = self.sid.clone();
                        self.friend_search_loading_more = true;
                        self.spawn(move || {
                            Msg::FriendSearchResult(
                                true,
                                search_users_api(
                                    &q,
                                    cursor.as_deref(),
                                    &sid,
                                    cookie.as_deref(),
                                ),
                            )
                        });
                    }
                }
                Action::SendFriendRequest(uid, uname) => {
                    self.friend_sent.insert(uid);
                    if let Some(cookie) = self.cookie.clone() {
                        self.status = format!("Sending friend request to @{uname}...");
                        self.spawn(move || {
                            Msg::FriendRequestDone(
                                uid,
                                uname,
                                send_friend_request_api(uid, &cookie),
                            )
                        });
                    }
                }
                Action::OpenFriend(user) => {
                    if !matches!(self.page, Page::Friend(_)) {
                        self.back = self.page.clone();
                    }
                    let uid = user.id;
                    let cookie = self.cookie.clone();
                    self.friend_profile = None;
                    self.friend_err = None;
                    self.friend_loading = true;
                    self.page = Page::Friend(user.clone());
                    self.spawn(move || Msg::FriendProfile(uid, fetch_friend_profile(user, cookie)));
                }
                Action::Play(g) => self.play(&g),
                Action::JoinPlace(pid) => {
                    self.status = "Joining...".to_string();
                    self.record_recent_place_id(pid);
                    self.note_discord_game_launch(pid, None);
                    self.launch_place_id(pid);
                }
                Action::JoinPrivateServer(pid, code) => {
                    self.status = "Joining private server...".to_string();
                    let known_game = match &self.page {
                        Page::Game(g) if g.place_id == pid => Some(g.clone()),
                        _ => None,
                    };
                    if let Some(ref g) = known_game {
                        self.record_recent_game(g.clone());
                    } else {
                        self.record_recent_place_id(pid);
                    }
                    self.note_discord_game_launch(pid, known_game);
                    self.launch_private_server(pid, code);
                }
                Action::OpenManualGame => {
                    self.manual_game_open = true;
                    self.manual_game_err = None;
                    self.manual_game_loading = false;
                    self.manual_game_focus_requested = true;
                }
                Action::ToggleFav(g) => self.toggle_fav(&g),
            }
        }
        if do_search && self.cookie.is_some() {
            self.start_search();
        }
        let next_page_game_id = match &self.page {
            Page::Game(g) => Some(g.universe_id),
            _ => None,
        };
        if std::mem::discriminant(&self.page) != prev_page_disc
            || next_page_game_id != prev_page_game_id
        {
            self.sync_discord_presence();
        }
    }

    #[cfg(feature = "glow")]
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.on_exit_cleanup();
    }

    #[cfg(not(feature = "glow"))]
    fn on_exit(&mut self) {
        self.on_exit_cleanup();
    }
}

/// Windows' own file dialog, for pictures. Waits until the user is done.
fn ask_for_picture() -> Option<String> {
    use std::os::windows::process::CommandExt;
    let script = concat!(
        "Add-Type -AssemblyName System.Windows.Forms;",
        "$d = New-Object System.Windows.Forms.OpenFileDialog;",
        "$d.Title = 'Choose a picture';",
        "$d.Filter = 'Image Files|*.png;*.jpg;*.jpeg;*.webp;*.bmp|All Files|*.*';",
        "if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { ",
        "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; ",
        "Write-Output $d.FileName }"
    );
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Sta", "-Command", script])
        .creation_flags(0x08000000)
        .output();
    out.ok().and_then(|o| {
        if !o.status.success() {
            return None;
        }
        let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    })
}

impl DxmApp {
    fn on_exit_cleanup(&mut self) {
        self.watcher_stop.store(true, Ordering::Relaxed);
        self.auto_close_flag.store(false, Ordering::Relaxed);
        self.tray.shutdown();
        self.overlay.shutdown();
        self.discord_rpc.shutdown();
        self.save_layout(true);
        if DEMO {
            return;
        }
        if self.snapshot_dirty && self.cookie.is_some() {
            cache::save(&self.snapshot());
        }
        if self.settings.auto_close_roblox {
            close_tray_roblox_processes();
        }
        if let Some(staged) = self.app_staged_patch.take() {
            launch_quiet_apply_on_exit(&staged);
        }
    }
}

impl Drop for DxmApp {
    fn drop(&mut self) {
        self.watcher_stop.store(true, Ordering::Relaxed);
        self.auto_close_flag.store(false, Ordering::Relaxed);
        self.tray.shutdown();
        self.overlay.shutdown();
        self.discord_rpc.shutdown();
    }
}

