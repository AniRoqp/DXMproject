use eframe::egui;
use std::fs;
use std::io::{self, BufRead, BufReader, Cursor, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;

enum ImportMessage {
    Progress(String),
    Finished(Result<String, String>),
}

const UPTODOWN_DOWNLOAD_PAGE: &str =
    "https://www.apkmirror.com/apk/roblox-corporation/roblox/roblox-2-750-2046-release/";

#[derive(Clone, Copy, PartialEq, Eq)]
enum PerfMode {
    Throughput,
    Latency,
    Balanced,
}

impl PerfMode {
    fn label(self) -> &'static str {
        match self {
            Self::Throughput => "Throughput",
            Self::Latency => "Latency",
            Self::Balanced => "Balanced",
        }
    }

    fn env_val(self) -> &'static str {
        match self {
            Self::Throughput => "throughput",
            Self::Latency => "latency",
            Self::Balanced => "balanced",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PresentMode {
    Immediate,
    Mailbox,
}

impl PresentMode {
    fn label(self) -> &'static str {
        match self {
            Self::Immediate => "Immediate",
            Self::Mailbox => "Mailbox",
        }
    }

    fn env_val(self) -> &'static str {
        match self {
            Self::Immediate => "off",
            Self::Mailbox => "auto",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VisualPreset {
    Default,
    CrispCompetitive,
    UltraLight,
}

impl VisualPreset {
    fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::CrispCompetitive => "Crisp Competitive",
            Self::UltraLight => "Ultra Light",
        }
    }

    fn config_value(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::CrispCompetitive => "crisp_competitive",
            Self::UltraLight => "ultra_light",
        }
    }

    fn flags(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Default => &[],
            Self::CrispCompetitive => &[
                ("DFIntTextureQualityOverride", "3"),
                ("FFlagDisablePostFx", "True"),
                ("FIntRenderShadowIntensity", "0"),
                ("DFIntCSGLevelOfDetailSwitchingDistance", "250"),
            ],
            Self::UltraLight => &[
                ("DFIntTextureQualityOverride", "2"),
                ("FFlagDisablePostFx", "True"),
                ("FIntRenderShadowIntensity", "0"),
                ("DFIntCSGLevelOfDetailSwitchingDistance", "150"),
                ("FIntDebugForceMSAASamples", "0"),
                ("FIntTerrainArraySliceSize", "8"),
            ],
        }
    }

    fn all_flag_keys() -> &'static [&'static str] {
        &[
            "DFIntTextureQualityOverride",
            "FFlagDisablePostFx",
            "FIntRenderShadowIntensity",
            "DFIntCSGLevelOfDetailSwitchingDistance",
            "FIntDebugForceMSAASamples",
            "FIntTerrainArraySliceSize",
        ]
    }
}

#[derive(Clone, Copy)]
struct LauncherSettings {
    perf: PerfMode,
    present: PresentMode,
    visual_preset: VisualPreset,
    fps: u32,
    performance_hud: bool,
    debug_console: bool,
    shader_cache_boost: bool,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            perf: PerfMode::Throughput,
            present: PresentMode::Immediate,
            visual_preset: VisualPreset::Default,
            fps: 120,
            performance_hud: false,
            debug_console: false,
            shader_cache_boost: true,
        }
    }
}

struct RustbloxLauncher {
    perf: PerfMode,
    present: PresentMode,
    visual_preset: VisualPreset,
    fps: u32,
    fps_input: String,
    fps_input_valid: bool,
    performance_hud: bool,
    debug_console: bool,
    shader_cache_boost: bool,
    viewport_initialized: bool,
    engine_logs: Arc<Mutex<Vec<String>>>,
    status: String,
    importing: bool,
    import_rx: Option<Receiver<ImportMessage>>,
    logo_tex: Option<egui::TextureHandle>,
}

impl RustbloxLauncher {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let (settings, status) = match Self::load_settings() {
            Ok(settings) => (settings, String::new()),
            Err(error) => (
                LauncherSettings::default(),
                format!("Could not load settings: {error}"),
            ),
        };
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = egui::Color32::from_rgb(11, 12, 14);
        visuals.window_fill = egui::Color32::from_rgb(11, 12, 14);
        visuals.widgets.noninteractive.bg_fill = egui::Color32::from_rgb(18, 20, 24);
        visuals.widgets.noninteractive.bg_stroke =
            egui::Stroke::new(1.0, egui::Color32::from_rgb(29, 31, 36));
        visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(22, 24, 29);
        visuals.widgets.inactive.bg_stroke =
            egui::Stroke::new(1.0, egui::Color32::from_rgb(34, 37, 44));
        visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(30, 33, 40);
        visuals.widgets.active.bg_fill = egui::Color32::from_rgb(217, 35, 46);
        visuals.selection.bg_fill = egui::Color32::from_rgb(217, 35, 46);
        cc.egui_ctx.set_visuals(visuals);

        let logo_tex = image::load_from_memory(include_bytes!("../assets/logo.png"))
            .ok()
            .map(|img| {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let color_image = egui::ColorImage::from_rgba_unmultiplied(size, &rgba);
                cc.egui_ctx
                    .load_texture("logo", color_image, egui::TextureOptions::LINEAR)
            });

        Self {
            perf: settings.perf,
            present: settings.present,
            visual_preset: settings.visual_preset,
            fps: settings.fps,
            fps_input: settings.fps.to_string(),
            fps_input_valid: true,
            performance_hud: settings.performance_hud,
            debug_console: settings.debug_console,
            shader_cache_boost: settings.shader_cache_boost,
            viewport_initialized: false,
            engine_logs: Arc::new(Mutex::new(Vec::new())),
            status,
            importing: false,
            import_rx: None,
            logo_tex,
        }
    }

    fn settings_path() -> Result<PathBuf, String> {
        let home = std::env::var("HOME").map_err(|error| error.to_string())?;
        Ok(PathBuf::from(home).join(".local/share/rustblox/launcher.cfg"))
    }

    fn load_settings() -> Result<LauncherSettings, String> {
        let path = Self::settings_path()?;
        let contents = match fs::read_to_string(&path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(LauncherSettings::default());
            }
            Err(error) => return Err(format!("{}: {error}", path.display())),
        };

        let mut settings = LauncherSettings::default();
        for (index, line) in contents.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                return Err(format!(
                    "{}:{}: expected key=value",
                    path.display(),
                    index + 1
                ));
            };
            let value = value.trim();
            match key.trim() {
                "perf" => {
                    settings.perf = match value {
                        "throughput" => PerfMode::Throughput,
                        "latency" => PerfMode::Latency,
                        "balanced" => PerfMode::Balanced,
                        _ => {
                            return Err(format!(
                                "{}:{}: invalid performance mode",
                                path.display(),
                                index + 1
                            ))
                        }
                    };
                }
                "present" => {
                    settings.present = match value {
                        "off" => PresentMode::Immediate,
                        "auto" => PresentMode::Mailbox,
                        _ => {
                            return Err(format!(
                                "{}:{}: invalid presentation mode",
                                path.display(),
                                index + 1
                            ))
                        }
                    };
                }
                "visual_preset" => {
                    settings.visual_preset = match value {
                        "default" => VisualPreset::Default,
                        "crisp_competitive" => VisualPreset::CrispCompetitive,
                        "ultra_light" => VisualPreset::UltraLight,
                        _ => {
                            return Err(format!(
                                "{}:{}: invalid visual preset",
                                path.display(),
                                index + 1
                            ))
                        }
                    };
                }
                "fps" => {
                    settings.fps = value
                        .parse()
                        .ok()
                        .filter(|fps: &u32| *fps > 0 && *fps <= i32::MAX as u32)
                        .ok_or_else(|| {
                            format!(
                                "{}:{}: FPS must be between 1 and {}",
                                path.display(),
                                index + 1,
                                i32::MAX
                            )
                        })?;
                }
                "hud" => {
                    settings.performance_hud = match value {
                        "on" => true,
                        "off" => false,
                        _ => {
                            return Err(format!(
                                "{}:{}: invalid HUD setting",
                                path.display(),
                                index + 1
                            ))
                        }
                    };
                }
                "debug_console" => {
                    settings.debug_console = match value {
                        "on" => true,
                        "off" => false,
                        _ => {
                            return Err(format!(
                                "{}:{}: invalid debug console setting",
                                path.display(),
                                index + 1
                            ))
                        }
                    };
                }
                "shader_cache_boost" => {
                    settings.shader_cache_boost = match value {
                        "on" => true,
                        "off" => false,
                        _ => {
                            return Err(format!(
                                "{}:{}: invalid shader cache boost setting",
                                path.display(),
                                index + 1
                            ))
                        }
                    };
                }
                _ => {
                    return Err(format!(
                        "{}:{}: unknown setting {key}",
                        path.display(),
                        index + 1
                    ))
                }
            }
        }
        settings.debug_console = false;
        Ok(settings)
    }

    fn save_settings(&self) -> Result<(), String> {
        let path = Self::settings_path()?;
        let parent = path
            .parent()
            .ok_or_else(|| "settings path has no parent".to_string())?;
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
        let contents = format!(
            "perf={}\npresent={}\nvisual_preset={}\nfps={}\nhud={}\ndebug_console={}\nshader_cache_boost={}\n",
            self.perf.env_val(),
            self.present.env_val(),
            self.visual_preset.config_value(),
            self.fps,
            if self.performance_hud { "on" } else { "off" },
            if self.debug_console { "on" } else { "off" },
            if self.shader_cache_boost { "on" } else { "off" }
        );
        fs::write(&path, contents).map_err(|error| format!("{}: {error}", path.display()))
    }

    fn persist_settings(&mut self) {
        if let Err(error) = self.save_settings() {
            self.status = format!("Could not save settings: {error}");
        }
    }

    fn write_flag_overrides(&self) -> Result<(), String> {
        let home = std::env::var("HOME").map_err(|error| error.to_string())?;
        let path = PathBuf::from(home).join(".local/share/cordial/profiles/default/flags.json");
        let parent = path
            .parent()
            .ok_or_else(|| "flags path has no parent".to_string())?;
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
        let current = match fs::read_to_string(&path) {
            Ok(current) => current,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => "{}".to_string(),
            Err(error) => return Err(format!("{}: {error}", path.display())),
        };
        let updated =
            merge_flag_json(&current, self.fps, self.performance_hud, self.visual_preset)?;
        fs::write(&path, updated).map_err(|error| format!("{}: {error}", path.display()))
    }

    fn runtime_paths() -> (PathBuf, PathBuf) {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        let managed = PathBuf::from(&home).join(".local/share/rustblox/runtime");
        let managed_apk = managed.join("base.apk");
        let managed_lib = managed.join("lib/x86_64");
        if managed_apk.exists() && managed_lib.join("libroblox.so").exists() {
            return (managed_apk, managed_lib);
        }

        let fallback = PathBuf::from(&home).join("Downloads/roblox-cordial");
        (fallback.join("base.apk"), fallback.join("lib/x86_64"))
    }

    fn engine_bin() -> PathBuf {
        if let Ok(home) = std::env::var("HOME") {
            let installed = PathBuf::from(home).join(".local/bin/rustbucket-engine");
            if installed.exists() {
                return installed;
            }
        }
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../cordial-fork/target/release/rustblox")
    }

    fn is_ready() -> bool {
        let (apk, lib) = Self::runtime_paths();
        apk.exists() && lib.join("libroblox.so").exists()
    }

    fn start_import(&mut self, ctx: &egui::Context) {
        if let Some(file) = rfd::FileDialog::new()
            .add_filter("Android Package", &["apk", "apkm", "xapk", "zip"])
            .pick_file()
        {
            self.importing = true;
            self.status = "Extracting x86_64 runtime...".into();
            let (tx, rx) = mpsc::channel();
            self.import_rx = Some(rx);
            let ctx = ctx.clone();
            thread::spawn(move || {
                let res = extract_apk(&file);
                let _ = tx.send(ImportMessage::Finished(res));
                ctx.request_repaint();
            });
        }
    }

    fn start_download_latest(&mut self, ctx: &egui::Context) {
        self.importing = true;
        self.status = "Downloading Roblox x86_64... 0 MB".into();
        let (tx, rx) = mpsc::channel();
        self.import_rx = Some(rx);
        let ctx = ctx.clone();
        thread::spawn(move || {
            let result = download_latest_and_extract(&tx, &ctx);
            let _ = tx.send(ImportMessage::Finished(result));
            ctx.request_repaint();
        });
    }

    fn launch(&mut self, ctx: &egui::Context) {
        let (apk, lib) = Self::runtime_paths();
        if !apk.exists() || !lib.join("libroblox.so").exists() {
            self.status = "Import an x86_64 Roblox APK first.".into();
            return;
        }
        if let Err(error) = self.write_flag_overrides() {
            self.status = format!("Could not update flags.json: {error}");
            return;
        }
        let bin = Self::engine_bin();

        let mut command = Command::new(&bin);
        command
            .env("CORDIAL_PERFORMANCE", self.perf.env_val())
            .env("CORDIAL_PRESENT_MODE", self.present.env_val());
        if self.performance_hud {
            command
                .env("MANGOHUD", "1")
                .env("MANGOHUD_CONFIG", "preset=1,position=top-left,font_size=18");
        } else {
            command.env_remove("MANGOHUD").env_remove("MANGOHUD_CONFIG");
        }
        if self.shader_cache_boost {
            command
                .env("MESA_SHADER_CACHE_MAX_SIZE", "2G")
                .env("MESA_SHADER_CACHE_DISABLE", "false")
                .env("RADV_PERFTEST", "sam,nggc")
                .env("__GL_SHADER_DISK_CACHE", "1")
                .env("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP", "1");
        } else {
            command
                .env_remove("MESA_SHADER_CACHE_MAX_SIZE")
                .env_remove("MESA_SHADER_CACHE_DISABLE")
                .env_remove("RADV_PERFTEST")
                .env_remove("__GL_SHADER_DISK_CACHE")
                .env_remove("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP");
        }
        if self.debug_console {
            command.env("RUST_LOG", "info,vulkan=info,flags=info,engine=warn");
        } else {
            command.env_remove("RUST_LOG");
        }

        match command
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .arg("--lib-dir")
            .arg(&lib)
            .arg("--apk")
            .arg(&apk)
            .arg("--game-activity")
            .arg("--run")
            .arg("0")
            .spawn()
        {
            Ok(mut child) => {
                let logs = Arc::clone(&self.engine_logs);
                let stdout_reader = child.stdout.take().map(|stdout| {
                    let logs = Arc::clone(&logs);
                    let ctx = ctx.clone();
                    thread::spawn(move || read_engine_stream(stdout, "stdout", logs, ctx))
                });
                let stderr_reader = child.stderr.take().map(|stderr| {
                    let logs = Arc::clone(&logs);
                    let ctx = ctx.clone();
                    thread::spawn(move || read_engine_stream(stderr, "stderr", logs, ctx))
                });
                if stdout_reader.is_none() || stderr_reader.is_none() {
                    push_engine_log(&logs, ctx, "engine output pipe unavailable".into());
                }

                let ctx = ctx.clone();
                thread::spawn(move || {
                    let result = child.wait();
                    for reader in [stdout_reader, stderr_reader].into_iter().flatten() {
                        if reader.join().is_err() {
                            push_engine_log(&logs, &ctx, "engine output reader panicked".into());
                        }
                    }
                    match result {
                        Ok(status) => {
                            push_engine_log(&logs, &ctx, format!("engine process exited: {status}"))
                        }
                        Err(error) => push_engine_log(
                            &logs,
                            &ctx,
                            format!("failed waiting for engine process: {error}"),
                        ),
                    }
                });
                self.status = "Running Rustbucket engine...".into();
            }
            Err(e) => self.status = format!("Failed to start {}: {e}", bin.display()),
        }
    }
}

fn read_engine_stream<R: Read + Send + 'static>(
    stream: R,
    name: &'static str,
    logs: Arc<Mutex<Vec<String>>>,
    ctx: egui::Context,
) {
    for line in BufReader::new(stream).lines() {
        match line {
            Ok(line) => push_engine_log(&logs, &ctx, format!("[{name}] {line}")),
            Err(error) => {
                push_engine_log(&logs, &ctx, format!("{name} read failed: {error}"));
                break;
            }
        }
    }
}

fn push_engine_log(logs: &Arc<Mutex<Vec<String>>>, ctx: &egui::Context, line: String) {
    let mut lines = match logs.lock() {
        Ok(lines) => lines,
        Err(poisoned) => {
            let mut lines = poisoned.into_inner();
            lines.push("log buffer lock was poisoned".into());
            lines
        }
    };
    lines.push(line);
    if lines.len() > 500 {
        let excess = lines.len() - 500;
        lines.drain(0..excess);
    }
    drop(lines);
    ctx.request_repaint();
}

fn merge_flag_json(
    contents: &str,
    fps: u32,
    performance_hud: bool,
    visual_preset: VisualPreset,
) -> Result<String, String> {
    let mut updates = vec![
        ("DFIntTaskSchedulerTargetFps", fps.to_string()),
        (
            "FFlagDebugDisplayFPS",
            format!("\"{}\"", if performance_hud { "True" } else { "False" }),
        ),
    ];
    updates.extend(
        visual_preset
            .flags()
            .iter()
            .map(|(key, value)| (*key, format!("\"{value}\""))),
    );
    let remove_keys: Vec<_> = VisualPreset::all_flag_keys()
        .iter()
        .copied()
        .filter(|key| {
            !visual_preset
                .flags()
                .iter()
                .any(|(active, _)| active == key)
        })
        .collect();
    let bytes = contents.as_bytes();
    let mut pos = skip_json_whitespace(bytes, 0);
    if bytes.get(pos) != Some(&b'{') {
        return Err("flags.json must contain a JSON object".into());
    }
    pos += 1;

    let mut found = vec![false; updates.len()];
    let mut entries = Vec::new();
    let mut expecting_entry = false;
    loop {
        pos = skip_json_whitespace(bytes, pos);
        if bytes.get(pos) == Some(&b'}') {
            if expecting_entry {
                return Err("flags.json has a trailing comma".into());
            }
            pos += 1;
            break;
        }

        let key_start = pos;
        let key_end = json_string_end(bytes, key_start)?;
        pos = skip_json_whitespace(bytes, key_end);
        if bytes.get(pos) != Some(&b':') {
            return Err("flags.json object entry is missing ':'".into());
        }
        pos = skip_json_whitespace(bytes, pos + 1);
        let value_start = pos;
        let value_end = json_value_end(bytes, value_start)?;

        let key = &contents[key_start..key_end];
        let mut removed = remove_keys.iter().any(|name| key == format!("\"{name}\""));
        let mut output_value = contents[value_start..value_end].to_string();
        for (index, (name, value)) in updates.iter().enumerate() {
            if key == format!("\"{name}\"") {
                found[index] = true;
                output_value.clone_from(value);
                removed = false;
            }
        }
        if !removed {
            entries.push(format!("{key}:{output_value}"));
        }
        pos = skip_json_whitespace(bytes, value_end);
        match bytes.get(pos) {
            Some(b',') => {
                pos += 1;
                expecting_entry = true;
            }
            Some(b'}') => {
                pos += 1;
                break;
            }
            _ => return Err("flags.json object entry must end with ',' or '}'".into()),
        }
    }

    if skip_json_whitespace(bytes, pos) != bytes.len() {
        return Err("flags.json has trailing content".into());
    }

    entries.extend(
        updates
            .iter()
            .enumerate()
            .filter(|(index, _)| !found[*index])
            .map(|(_, (name, value))| format!("\"{name}\":{value}")),
    );
    Ok(format!("{{{}}}", entries.join(",")))
}

fn skip_json_whitespace(bytes: &[u8], mut pos: usize) -> usize {
    while bytes.get(pos).is_some_and(u8::is_ascii_whitespace) {
        pos += 1;
    }
    pos
}

fn json_string_end(bytes: &[u8], start: usize) -> Result<usize, String> {
    if bytes.get(start) != Some(&b'"') {
        return Err("flags.json object key must be a string".into());
    }
    let mut pos = start + 1;
    while let Some(byte) = bytes.get(pos) {
        match byte {
            b'"' => return Ok(pos + 1),
            b'\\' => pos += 2,
            _ => pos += 1,
        }
    }
    Err("flags.json contains an unterminated string".into())
}

fn json_value_end(bytes: &[u8], start: usize) -> Result<usize, String> {
    match bytes.get(start) {
        Some(b'"') => return json_string_end(bytes, start),
        Some(b'{') | Some(b'[') => {
            let mut closers = vec![if bytes[start] == b'{' { b'}' } else { b']' }];
            let mut pos = start + 1;
            while let Some(byte) = bytes.get(pos) {
                match byte {
                    b'"' => pos = json_string_end(bytes, pos)?,
                    b'{' => {
                        closers.push(b'}');
                        pos += 1;
                    }
                    b'[' => {
                        closers.push(b']');
                        pos += 1;
                    }
                    b'}' | b']' => {
                        if closers.pop() != Some(*byte) {
                            return Err("flags.json has mismatched JSON delimiters".into());
                        }
                        pos += 1;
                        if closers.is_empty() {
                            return Ok(pos);
                        }
                    }
                    _ => pos += 1,
                }
            }
            return Err("flags.json has an unterminated object or array".into());
        }
        _ => {}
    }

    let mut pos = start;
    while let Some(byte) = bytes.get(pos) {
        if matches!(byte, b',' | b'}') || byte.is_ascii_whitespace() {
            break;
        }
        pos += 1;
    }
    if pos == start {
        Err("flags.json has an empty value".into())
    } else {
        Ok(pos)
    }
}

fn extract_apk(apk_src: &Path) -> Result<String, String> {
    let home = std::env::var("HOME").map_err(|e| e.to_string())?;
    let base_dir = PathBuf::from(home).join(".local/share/rustblox/runtime");
    let lib_dir = base_dir.join("lib/x86_64");
    fs::create_dir_all(&lib_dir).map_err(|e| format!("{}: {e}", lib_dir.display()))?;

    let extension = apk_src
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let found = match extension.as_str() {
        "apk" => extract_split_apk_set(apk_src, &base_dir, &lib_dir)?,
        "apkm" | "xapk" | "zip" => extract_bundle_archive(apk_src, &base_dir, &lib_dir)?,
        _ => {
            return Err(format!(
                "Unsupported Android package format: {}",
                apk_src.display()
            ))
        }
    };

    if found {
        Ok("Runtime imported cleanly.".into())
    } else {
        Err("No lib/x86_64/libroblox.so found in APK.".into())
    }
}

fn download_latest_and_extract(
    tx: &Sender<ImportMessage>,
    ctx: &egui::Context,
) -> Result<String, String> {
    let archive_path = Path::new("/tmp/rustblox-latest.xapk");
    const USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(30))
        .timeout_read(std::time::Duration::from_secs(60))
        .build();
    let _ = tx.send(ImportMessage::Progress(
        "Finding the latest Roblox Universal XAPK...".into(),
    ));
    ctx.request_repaint();
    let page = agent
        .get(UPTODOWN_DOWNLOAD_PAGE)
        .set("User-Agent", USER_AGENT)
        .call()
        .map_err(|error| {
            format!(
                "Could not load Uptodown's download page: {error}. Use the Manual download link and then click Import APK."
            )
        })?
        .into_string()
        .map_err(|error| format!("Could not read Uptodown's download page: {error}"))?;
    let data_url = extract_uptodown_data_url(&page).map_err(|error| {
        format!(
            "{error}. Uptodown may have changed its page; use the Manual download link and then click Import APK."
        )
    })?;
    let download_url = format!("https://dw.uptodown.com/dwn/{data_url}");
    let response = agent
        .get(&download_url)
        .set("User-Agent", USER_AGENT)
        .set("Referer", UPTODOWN_DOWNLOAD_PAGE)
        .call()
        .map_err(|error| {
            format!(
                "Could not start the Uptodown download: {error}. Use the Manual download link and then click Import APK."
            )
        })?;

    stream_download(response, archive_path, tx, ctx)?;
    let _ = tx.send(ImportMessage::Progress(
        "Download complete. Extracting Roblox Universal XAPK...".into(),
    ));
    ctx.request_repaint();
    extract_apk(archive_path).map_err(|error| {
        format!(
            "Downloaded package could not be imported: {error}. Use the Manual download link and choose an x86_64 package."
        )
    })
}

fn extract_uptodown_data_url(html: &str) -> Result<String, String> {
    let mut offset = 0;
    while let Some(start_offset) = html[offset..].find('<') {
        let start = offset + start_offset;
        let Some(end_offset) = html[start..].find('>') else {
            break;
        };
        let end = start + end_offset + 1;
        let tag = &html[start..end];
        if html_attribute(tag, "id") == Some("detail-download-button") {
            return html_attribute(tag, "data-url")
                .map(|value| value.replace("&amp;", "&"))
                .ok_or_else(|| "Uptodown's download button has no data-url attribute".into());
        }
        offset = end;
    }
    Err("Could not find Uptodown's detail-download-button".into())
}

fn html_attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let bytes = tag.as_bytes();
    let mut offset = 0;
    while let Some(relative_start) = tag[offset..].find(name) {
        let start = offset + relative_start;
        let before_is_boundary =
            start == 0 || bytes[start - 1].is_ascii_whitespace() || bytes[start - 1] == b'<';
        let mut value_start = start + name.len();
        let after_name_is_boundary = bytes
            .get(value_start)
            .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b'=');
        if !before_is_boundary || !after_name_is_boundary {
            offset = start + name.len();
            continue;
        }
        while bytes.get(value_start).is_some_and(u8::is_ascii_whitespace) {
            value_start += 1;
        }
        if bytes.get(value_start) != Some(&b'=') {
            offset = value_start;
            continue;
        }
        value_start += 1;
        while bytes.get(value_start).is_some_and(u8::is_ascii_whitespace) {
            value_start += 1;
        }
        let quote = *bytes.get(value_start)?;
        if quote == b'\'' || quote == b'"' {
            let value_start = value_start + 1;
            let relative_end = tag[value_start..].find(quote as char)?;
            return Some(&tag[value_start..value_start + relative_end]);
        }
        let value_start = value_start;
        let value_end = tag[value_start..]
            .find(char::is_whitespace)
            .map(|relative_end| value_start + relative_end)
            .unwrap_or_else(|| tag.len().saturating_sub(1));
        return Some(&tag[value_start..value_end]);
    }
    None
}

fn stream_download(
    response: ureq::Response,
    archive_path: &Path,
    tx: &Sender<ImportMessage>,
    ctx: &egui::Context,
) -> Result<(), String> {
    let mut output = fs::File::create(archive_path)
        .map_err(|error| format!("Could not create {}: {error}", archive_path.display()))?;
    let mut reader = response.into_reader();
    let mut buffer = [0u8; 64 * 1024];
    let mut downloaded = 0u64;
    let mut last_reported_mb = 0u64;
    loop {
        let bytes_read = reader
            .read(&mut buffer)
            .map_err(|error| format!("download interrupted: {error}"))?;
        if bytes_read == 0 {
            break;
        }
        output
            .write_all(&buffer[..bytes_read])
            .map_err(|error| format!("could not save download: {error}"))?;
        downloaded += bytes_read as u64;
        let downloaded_mb = downloaded / 1_000_000;
        if downloaded_mb > last_reported_mb {
            let _ = tx.send(ImportMessage::Progress(format!(
                "Downloading Roblox Universal XAPK... {downloaded_mb} MB"
            )));
            ctx.request_repaint();
            last_reported_mb = downloaded_mb;
        }
    }
    output
        .flush()
        .map_err(|error| format!("Could not finish saving download: {error}"))?;
    Ok(())
}

fn extract_split_apk_set(apk_src: &Path, base_dir: &Path, lib_dir: &Path) -> Result<bool, String> {
    let sibling_base = apk_src
        .parent()
        .map(|parent| parent.join("base.apk"))
        .filter(|path| path.is_file());
    let base_source = sibling_base.as_deref().unwrap_or(apk_src);
    let runtime_apk = base_dir.join("base.apk");
    fs::copy(base_source, &runtime_apk)
        .map_err(|error| format!("{}: {error}", runtime_apk.display()))?;

    if extract_apk_libraries(base_source, lib_dir)? {
        return Ok(true);
    }

    let parent = apk_src.parent().unwrap_or_else(|| Path::new("."));
    let siblings =
        fs::read_dir(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    let mut found_roblox = false;
    for sibling in siblings {
        let sibling = sibling.map_err(|error| format!("{}: {error}", parent.display()))?;
        let path = sibling.path();
        if path == base_source || !has_apk_extension(&path) {
            continue;
        }
        found_roblox |= extract_apk_libraries(&path, lib_dir)?;
    }
    Ok(found_roblox)
}

fn extract_bundle_archive(
    archive_path: &Path,
    base_dir: &Path,
    lib_dir: &Path,
) -> Result<bool, String> {
    let file = fs::File::open(archive_path)
        .map_err(|error| format!("{}: {error}", archive_path.display()))?;
    let mut bundle = zip::ZipArchive::new(file)
        .map_err(|error| format!("{}: {error}", archive_path.display()))?;
    let mut base_is_explicit = false;
    let mut largest_candidate_size = 0;
    let mut has_base_candidate = false;
    let mut found_roblox = false;

    for index in 0..bundle.len() {
        let mut entry = bundle
            .by_index(index)
            .map_err(|error| format!("{}: {error}", archive_path.display()))?;
        let entry_name = entry.name().to_string();
        if entry.is_dir() || !has_apk_extension(Path::new(&entry_name)) {
            continue;
        }

        let mut apk_bytes = Vec::new();
        entry
            .read_to_end(&mut apk_bytes)
            .map_err(|error| format!("{} ({entry_name}): {error}", archive_path.display()))?;
        let mut nested = zip::ZipArchive::new(Cursor::new(&apk_bytes))
            .map_err(|error| format!("{} ({entry_name}): {error}", archive_path.display()))?;
        found_roblox |= extract_x86_64_libraries(&mut nested, lib_dir)?;

        let filename = entry_name.rsplit('/').next().unwrap_or(&entry_name);
        if filename.eq_ignore_ascii_case("base.apk") {
            if !base_is_explicit {
                let runtime_apk = base_dir.join("base.apk");
                fs::write(&runtime_apk, apk_bytes)
                    .map_err(|error| format!("{}: {error}", runtime_apk.display()))?;
                base_is_explicit = true;
                has_base_candidate = true;
            }
        } else if !base_is_explicit
            && !entry_name.to_ascii_lowercase().contains("split_config")
            && apk_bytes.len() > largest_candidate_size
        {
            largest_candidate_size = apk_bytes.len();
            let runtime_apk = base_dir.join("base.apk");
            fs::write(&runtime_apk, apk_bytes)
                .map_err(|error| format!("{}: {error}", runtime_apk.display()))?;
            has_base_candidate = true;
        }
    }

    if !has_base_candidate {
        return Err(format!("No base APK found in {}", archive_path.display()));
    }
    Ok(found_roblox)
}

fn has_apk_extension(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("apk"))
}

fn extract_apk_libraries(apk_path: &Path, lib_dir: &Path) -> Result<bool, String> {
    let file =
        fs::File::open(apk_path).map_err(|error| format!("{}: {error}", apk_path.display()))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|error| format!("{}: {error}", apk_path.display()))?;
    extract_x86_64_libraries(&mut archive, lib_dir)
}

fn extract_x86_64_libraries<R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    lib_dir: &Path,
) -> Result<bool, String> {
    let mut found_roblox = false;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
        let name = entry.name().to_string();
        if !name.starts_with("lib/x86_64/") || !name.ends_with(".so") {
            continue;
        }
        let Some(filename) = Path::new(&name).file_name() else {
            continue;
        };
        let output = lib_dir.join(filename);
        let mut file =
            fs::File::create(&output).map_err(|error| format!("{}: {error}", output.display()))?;
        io::copy(&mut entry, &mut file)
            .map_err(|error| format!("{}: {error}", output.display()))?;
        found_roblox |= filename == "libroblox.so";
    }
    Ok(found_roblox)
}

impl eframe::App for RustbloxLauncher {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.viewport_initialized {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                if self.debug_console { 840.0 } else { 510.0 },
                540.0,
            )));
            self.viewport_initialized = true;
        }

        let mut worker_finished = false;
        if let Some(rx) = self.import_rx.as_ref() {
            loop {
                match rx.try_recv() {
                    Ok(ImportMessage::Progress(status)) => self.status = status,
                    Ok(ImportMessage::Finished(result)) => {
                        self.importing = false;
                        self.status = result.unwrap_or_else(|error| error);
                        worker_finished = true;
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        self.importing = false;
                        self.status = "Package worker stopped unexpectedly.".into();
                        worker_finished = true;
                        break;
                    }
                }
            }
        }
        if worker_finished {
            self.import_rx = None;
        }

        let ready = Self::is_ready();
        if self.debug_console {
            let log_snapshot = match self.engine_logs.lock() {
                Ok(lines) => lines.clone(),
                Err(poisoned) => {
                    let mut lines = poisoned.into_inner().clone();
                    lines.push("log buffer lock was poisoned".into());
                    lines
                }
            };
            egui::SidePanel::right("engine_logs")
                .exact_width(410.0)
                .resizable(false)
                .frame(
                    egui::Frame::NONE
                        .fill(egui::Color32::from_rgb(13, 14, 18))
                        .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(28, 30, 36)))
                        .inner_margin(12.0),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Engine Logs")
                                .size(14.0)
                                .strong()
                                .color(egui::Color32::from_rgb(230, 232, 238)),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Clear").clicked() {
                                match self.engine_logs.lock() {
                                    Ok(mut lines) => lines.clear(),
                                    Err(poisoned) => {
                                        let mut lines = poisoned.into_inner();
                                        lines.clear();
                                        lines.push("log buffer lock was poisoned".into());
                                    }
                                }
                            }
                            if ui.small_button("Copy").clicked() {
                                ctx.copy_text(log_snapshot.join("\n"));
                            }
                        });
                    });
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            if log_snapshot.is_empty() {
                                ui.label(
                                    egui::RichText::new("Waiting for engine output...")
                                        .color(egui::Color32::from_rgb(130, 134, 144)),
                                );
                            }
                            for line in &log_snapshot {
                                let lower = line.to_ascii_lowercase();
                                let color = if ["error", "sigsegv", "failed"]
                                    .iter()
                                    .any(|needle| lower.contains(needle))
                                {
                                    egui::Color32::from_rgb(242, 72, 84)
                                } else if lower.contains("warn") {
                                    egui::Color32::from_rgb(255, 176, 64)
                                } else {
                                    egui::Color32::from_rgb(210, 214, 222)
                                };
                                ui.monospace(egui::RichText::new(line).color(color));
                            }
                        });
                });
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(11, 12, 14))
                    .inner_margin(24.0),
            )
            .show(ctx, |ui| {
                let available_width = ui.available_width();
                let content_width = available_width.min(470.0);
                let content_height = ui.available_height();
                let horizontal_padding = (available_width - content_width) * 0.5;
                ui.horizontal(|ui| {
                    ui.add_space(horizontal_padding);
                    ui.allocate_ui_with_layout(
                        egui::vec2(content_width, content_height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.horizontal(|ui| {
                                if let Some(tex) = &self.logo_tex {
                                    ui.add(
                                        egui::Image::new(tex)
                                            .fit_to_exact_size(egui::vec2(38.0, 38.0)),
                                    );
                                    ui.add_space(10.0);
                                }
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new("DXMproject")
                                            .size(20.0)
                                            .strong()
                                            .color(egui::Color32::from_rgb(244, 244, 246)),
                                    );
                                    ui.label(
                                        egui::RichText::new("Rustbucket Runtime · Linux x86_64")
                                            .size(12.0)
                                            .color(egui::Color32::from_rgb(130, 134, 144)),
                                    );
                                });
                            });

                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                for (name, current, setter) in [
                                    ("Performance HUD", self.performance_hud, 0u8),
                                    ("Debug Console", self.debug_console, 1u8),
                                ] {
                                    ui.label(
                                        egui::RichText::new(name)
                                            .size(11.5)
                                            .color(egui::Color32::from_rgb(140, 144, 154)),
                                    );
                                    for (enabled, label) in [(false, "Off"), (true, "On")] {
                                        let selected = current == enabled;
                                        let button = egui::Button::new(
                                            egui::RichText::new(label).size(10.5).color(
                                                if selected {
                                                    egui::Color32::WHITE
                                                } else {
                                                    egui::Color32::from_rgb(175, 180, 190)
                                                },
                                            ),
                                        )
                                        .fill(if selected {
                                            egui::Color32::from_rgb(217, 35, 46)
                                        } else {
                                            egui::Color32::from_rgb(22, 24, 29)
                                        })
                                        .corner_radius(7.0)
                                        .min_size(egui::vec2(34.0, 27.0));
                                        if ui.add(button).clicked() && current != enabled {
                                            if setter == 0 {
                                                self.performance_hud = enabled;
                                            } else {
                                                self.debug_console = enabled;
                                                ctx.send_viewport_cmd(
                                                    egui::ViewportCommand::InnerSize(egui::vec2(
                                                        if enabled { 840.0 } else { 510.0 },
                                                        540.0,
                                                    )),
                                                );
                                            }
                                            self.persist_settings();
                                        }
                                    }
                                    if setter == 0 {
                                        ui.add_space(8.0);
                                    }
                                }
                            });

                            ui.add_space(10.0);
                            egui::Frame::NONE
                                .fill(egui::Color32::from_rgb(16, 18, 22))
                                .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(28, 30, 36)))
                                .corner_radius(12.0)
                                .inner_margin(16.0)
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new("Engine Profile")
                                            .size(12.0)
                                            .color(egui::Color32::from_rgb(140, 144, 154)),
                                    );
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        for mode in [
                                            PerfMode::Throughput,
                                            PerfMode::Latency,
                                            PerfMode::Balanced,
                                        ] {
                                            let selected = self.perf == mode;
                                            let btn = egui::Button::new(
                                                egui::RichText::new(mode.label()).size(12.5).color(
                                                    if selected {
                                                        egui::Color32::WHITE
                                                    } else {
                                                        egui::Color32::from_rgb(175, 180, 190)
                                                    },
                                                ),
                                            )
                                            .fill(if selected {
                                                egui::Color32::from_rgb(217, 35, 46)
                                            } else {
                                                egui::Color32::from_rgb(22, 24, 29)
                                            })
                                            .corner_radius(8.0)
                                            .min_size(egui::vec2(114.0, 32.0));
                                            if ui.add(btn).clicked() {
                                                if self.perf != mode {
                                                    self.perf = mode;
                                                    self.persist_settings();
                                                }
                                            }
                                        }
                                    });
                                    ui.add_space(12.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new("Shader Cache Boost")
                                                .size(12.0)
                                                .color(egui::Color32::from_rgb(140, 144, 154)),
                                        );
                                        for (enabled, label) in [(false, "Off"), (true, "On")] {
                                            let selected = self.shader_cache_boost == enabled;
                                            let button = egui::Button::new(
                                                egui::RichText::new(label).size(11.5).color(
                                                    if selected {
                                                        egui::Color32::WHITE
                                                    } else {
                                                        egui::Color32::from_rgb(175, 180, 190)
                                                    },
                                                ),
                                            )
                                            .fill(if selected {
                                                egui::Color32::from_rgb(217, 35, 46)
                                            } else {
                                                egui::Color32::from_rgb(22, 24, 29)
                                            })
                                            .corner_radius(7.0)
                                            .min_size(egui::vec2(42.0, 28.0));
                                            if ui.add(button).clicked()
                                                && self.shader_cache_boost != enabled
                                            {
                                                self.shader_cache_boost = enabled;
                                                self.persist_settings();
                                            }
                                        }
                                    });
                                    ui.add_space(16.0);
                                    ui.label(
                                        egui::RichText::new("Visual Preset")
                                            .size(12.0)
                                            .color(egui::Color32::from_rgb(140, 144, 154)),
                                    );
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        for (preset, width) in [
                                            (VisualPreset::Default, 82.0),
                                            (VisualPreset::CrispCompetitive, 146.0),
                                            (VisualPreset::UltraLight, 104.0),
                                        ] {
                                            let selected = self.visual_preset == preset;
                                            let button = egui::Button::new(
                                                egui::RichText::new(preset.label())
                                                    .size(11.5)
                                                    .color(if selected {
                                                        egui::Color32::WHITE
                                                    } else {
                                                        egui::Color32::from_rgb(175, 180, 190)
                                                    }),
                                            )
                                            .fill(if selected {
                                                egui::Color32::from_rgb(217, 35, 46)
                                            } else {
                                                egui::Color32::from_rgb(22, 24, 29)
                                            })
                                            .corner_radius(7.0)
                                            .min_size(egui::vec2(width, 30.0));
                                            if ui.add(button).clicked()
                                                && self.visual_preset != preset
                                            {
                                                self.visual_preset = preset;
                                                self.persist_settings();
                                            }
                                        }
                                    });
                                    ui.add_space(16.0);
                                    ui.label(
                                        egui::RichText::new("Vulkan Presentation")
                                            .size(12.0)
                                            .color(egui::Color32::from_rgb(140, 144, 154)),
                                    );
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        for mode in [PresentMode::Immediate, PresentMode::Mailbox] {
                                            let selected = self.present == mode;
                                            let btn = egui::Button::new(
                                                egui::RichText::new(mode.label()).size(12.5).color(
                                                    if selected {
                                                        egui::Color32::WHITE
                                                    } else {
                                                        egui::Color32::from_rgb(175, 180, 190)
                                                    },
                                                ),
                                            )
                                            .fill(if selected {
                                                egui::Color32::from_rgb(217, 35, 46)
                                            } else {
                                                egui::Color32::from_rgb(22, 24, 29)
                                            })
                                            .corner_radius(8.0)
                                            .min_size(egui::vec2(175.0, 32.0));
                                            if ui.add(btn).clicked() {
                                                if self.present != mode {
                                                    self.present = mode;
                                                    self.persist_settings();
                                                }
                                            }
                                        }
                                    });
                                    ui.add_space(16.0);
                                    ui.label(
                                        egui::RichText::new("FPS Limit")
                                            .size(12.0)
                                            .color(egui::Color32::from_rgb(140, 144, 154)),
                                    );
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        for (label, value, width) in [
                                            ("60", 60, 44.0),
                                            ("120", 120, 48.0),
                                            ("240", 240, 48.0),
                                            ("Unlimited", 999, 78.0),
                                        ] {
                                            let selected = self.fps == value;
                                            let btn = egui::Button::new(
                                                egui::RichText::new(label).size(12.0).color(
                                                    if selected {
                                                        egui::Color32::WHITE
                                                    } else {
                                                        egui::Color32::from_rgb(175, 180, 190)
                                                    },
                                                ),
                                            )
                                            .fill(if selected {
                                                egui::Color32::from_rgb(217, 35, 46)
                                            } else {
                                                egui::Color32::from_rgb(22, 24, 29)
                                            })
                                            .corner_radius(8.0)
                                            .min_size(egui::vec2(width, 32.0));
                                            if ui.add(btn).clicked() && self.fps != value {
                                                self.fps = value;
                                                self.fps_input = value.to_string();
                                                self.fps_input_valid = true;
                                                self.persist_settings();
                                            }
                                        }
                                        let response = ui.add_sized(
                                            egui::vec2(74.0, 32.0),
                                            egui::TextEdit::singleline(&mut self.fps_input)
                                                .hint_text("Custom"),
                                        );
                                        if response.changed() {
                                            match self.fps_input.trim().parse::<u32>() {
                                                Ok(value)
                                                    if value > 0 && value <= i32::MAX as u32 =>
                                                {
                                                    self.fps_input_valid = true;
                                                    if self.fps != value {
                                                        self.fps = value;
                                                        self.persist_settings();
                                                    }
                                                }
                                                _ => self.fps_input_valid = false,
                                            }
                                        }
                                    });
                                    if !self.fps_input_valid {
                                        ui.label(
                                            egui::RichText::new(
                                                "Enter a number from 1 to 2147483647",
                                            )
                                            .size(10.0)
                                            .color(egui::Color32::from_rgb(230, 126, 34)),
                                        );
                                    }
                                });

                            ui.add_space(12.0);
                            egui::Frame::NONE
                                .fill(egui::Color32::from_rgb(16, 18, 22))
                                .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(28, 30, 36)))
                                .corner_radius(12.0)
                                .inner_margin(16.0)
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.label(
                                                egui::RichText::new("Client Package")
                                                    .size(13.0)
                                                    .strong()
                                                    .color(egui::Color32::from_rgb(230, 232, 238)),
                                            );
                                            ui.label(
                                                egui::RichText::new(if ready {
                                                    "Android x86_64 · 120Hz Vulkan"
                                                } else {
                                                    "Import or download Roblox x86_64"
                                                })
                                                .size(11.5)
                                                .color(egui::Color32::from_rgb(130, 134, 144)),
                                            );
                                            ui.hyperlink_to(
                                                egui::RichText::new("Manual download")
                                                    .size(10.5)
                                                    .color(egui::Color32::from_rgb(217, 35, 46)),
                                                UPTODOWN_DOWNLOAD_PAGE,
                                            );
                                        });
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                let import_btn = egui::Button::new(
                                                    egui::RichText::new(if self.importing {
                                                        "Importing..."
                                                    } else {
                                                        "Import APK"
                                                    })
                                                    .size(12.0)
                                                    .color(egui::Color32::from_rgb(230, 232, 238)),
                                                )
                                                .fill(egui::Color32::from_rgb(26, 29, 35))
                                                .stroke(egui::Stroke::new(
                                                    1.0,
                                                    egui::Color32::from_rgb(44, 48, 58),
                                                ))
                                                .corner_radius(8.0)
                                                .min_size(egui::vec2(96.0, 32.0));
                                                if ui
                                                    .add_enabled(!self.importing, import_btn)
                                                    .clicked()
                                                {
                                                    self.start_import(ctx);
                                                }

                                                let download_btn = egui::Button::new(
                                                    egui::RichText::new("Download Latest")
                                                        .size(12.0)
                                                        .color(egui::Color32::WHITE),
                                                )
                                                .fill(egui::Color32::from_rgb(190, 30, 42))
                                                .stroke(egui::Stroke::new(
                                                    1.0,
                                                    egui::Color32::from_rgb(217, 35, 46),
                                                ))
                                                .corner_radius(8.0)
                                                .min_size(egui::vec2(124.0, 32.0));
                                                if ui
                                                    .add_enabled(!self.importing, download_btn)
                                                    .clicked()
                                                {
                                                    self.start_download_latest(ctx);
                                                }
                                            },
                                        );
                                    });
                                });

                            ui.add_space(20.0);
                            let launch_enabled = ready && !self.importing && self.fps_input_valid;
                            let launch_size = egui::vec2(ui.available_width(), 42.0);
                            let (launch_rect, launch_response) =
                                ui.allocate_exact_size(launch_size, egui::Sense::click());
                            let launch_fill = if !launch_enabled {
                                egui::Color32::from_rgb(92, 28, 35)
                            } else if launch_response.hovered() {
                                egui::Color32::from_rgb(235, 45, 56)
                            } else {
                                egui::Color32::from_rgb(217, 35, 46)
                            };
                            ui.painter().rect_filled(launch_rect, 10.0, launch_fill);
                            ui.painter().text(
                                launch_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "Launch Roblox",
                                egui::FontId::proportional(14.5),
                                egui::Color32::WHITE,
                            );
                            if launch_enabled && launch_response.clicked() {
                                self.launch(ctx);
                            }

                            if !self.status.is_empty() {
                                ui.add_space(10.0);
                                ui.centered_and_justified(|ui| {
                                    ui.label(
                                        egui::RichText::new(&self.status)
                                            .size(11.5)
                                            .color(egui::Color32::from_rgb(145, 150, 160)),
                                    );
                                });
                            }
                        },
                    );
                });
            });
    }
}

struct ProcessMetrics {
    cpu_ticks: u64,
    ticks_per_second: u64,
    process_age: std::time::Duration,
    resident_kib: u64,
    peak_resident_kib: u64,
    threads: u64,
}

fn read_process_metrics() -> Result<ProcessMetrics, String> {
    let stat = fs::read_to_string("/proc/self/stat").map_err(|error| error.to_string())?;
    let fields = stat
        .rsplit_once(") ")
        .ok_or_else(|| "Could not parse /proc/self/stat process name".to_string())?
        .1
        .split_whitespace()
        .collect::<Vec<_>>();
    let parse_tick_field = |index: usize, name: &str| -> Result<u64, String> {
        fields
            .get(index)
            .ok_or_else(|| format!("Missing {name} in /proc/self/stat"))?
            .parse()
            .map_err(|error| format!("Invalid {name} in /proc/self/stat: {error}"))
    };
    let user_ticks = parse_tick_field(11, "user CPU ticks")?;
    let system_ticks = parse_tick_field(12, "system CPU ticks")?;
    let start_ticks = parse_tick_field(19, "process start time")?;

    let auxv = fs::read("/proc/self/auxv").map_err(|error| error.to_string())?;
    let word_size = std::mem::size_of::<usize>();
    let mut ticks_per_second = None;
    for entry in auxv.chunks_exact(word_size * 2) {
        let kind = usize::from_ne_bytes(
            entry[..word_size]
                .try_into()
                .map_err(|_| "Could not parse /proc/self/auxv".to_string())?,
        );
        if kind == 17 {
            ticks_per_second = Some(usize::from_ne_bytes(
                entry[word_size..]
                    .try_into()
                    .map_err(|_| "Could not parse /proc/self/auxv".to_string())?,
            ) as u64);
            break;
        }
    }
    let ticks_per_second = ticks_per_second
        .filter(|ticks| *ticks > 0)
        .ok_or_else(|| "Could not determine process clock tick rate".to_string())?;

    let uptime = fs::read_to_string("/proc/uptime")
        .map_err(|error| error.to_string())?
        .split_whitespace()
        .next()
        .ok_or_else(|| "Could not parse /proc/uptime".to_string())?
        .parse::<f64>()
        .map_err(|error| format!("Invalid uptime value: {error}"))?;
    let process_start = start_ticks as f64 / ticks_per_second as f64;
    let process_age = std::time::Duration::from_secs_f64((uptime - process_start).max(0.0));

    let status = fs::read_to_string("/proc/self/status").map_err(|error| error.to_string())?;
    let parse_status_value = |name: &str| -> Result<u64, String> {
        let prefix = format!("{name}:");
        status
            .lines()
            .find_map(|line| line.strip_prefix(&prefix))
            .and_then(|value| value.split_whitespace().next())
            .ok_or_else(|| format!("Missing {name} in /proc/self/status"))?
            .parse()
            .map_err(|error| format!("Invalid {name} in /proc/self/status: {error}"))
    };

    Ok(ProcessMetrics {
        cpu_ticks: user_ticks + system_ticks,
        ticks_per_second,
        process_age,
        resident_kib: parse_status_value("VmRSS")?,
        peak_resident_kib: parse_status_value("VmHWM")?,
        threads: parse_status_value("Threads")?,
    })
}

fn run_speed_test() -> Result<(), String> {
    let initial_metrics = read_process_metrics()?;
    let test_duration = std::time::Duration::from_millis(750);
    let benchmark_start = std::time::Instant::now();
    let mut iterations = 0u64;
    let mut state = 0x9e37_79b9_7f4a_7c15u64;

    while benchmark_start.elapsed() < test_duration {
        for value in 0..65_536u64 {
            state = state
                .wrapping_add(value)
                .rotate_left(13)
                .wrapping_mul(0xbf58_476d_1ce4_e5b9);
            state ^= state >> 17;
        }
        iterations += 65_536;
        std::hint::black_box(state);
    }

    let elapsed = benchmark_start.elapsed();
    let final_metrics = read_process_metrics()?;
    let cpu_ticks = final_metrics
        .cpu_ticks
        .saturating_sub(initial_metrics.cpu_ticks);
    let cpu_seconds = cpu_ticks as f64 / initial_metrics.ticks_per_second as f64;
    let cpu_percent = cpu_seconds / elapsed.as_secs_f64() * 100.0;
    let throughput = iterations as f64 / elapsed.as_secs_f64() / 1_000_000.0;
    let startup_ms = initial_metrics.process_age.as_secs_f64() * 1_000.0;
    let startup_resolution_ms = 1_000.0 / initial_metrics.ticks_per_second as f64;

    println!("DXMproject CLI speed test");
    if startup_ms < startup_resolution_ms {
        println!("Process startup to CLI: <{startup_resolution_ms:.0} ms (kernel tick resolution)");
    } else {
        println!("Process startup to CLI: {startup_ms:.1} ms");
    }
    println!(
        "CPU microbenchmark: {throughput:.2} million iterations/s ({:.0} ms)",
        elapsed.as_secs_f64() * 1_000.0
    );
    println!("CPU use during test: {cpu_percent:.1}% of one logical core");
    println!(
        "Memory: {:.1} MiB current RSS, {:.1} MiB peak RSS; {} threads",
        final_metrics.resident_kib as f64 / 1024.0,
        final_metrics.peak_resident_kib as f64 / 1024.0,
        final_metrics.threads
    );
    println!("This measures the CLI process, not Roblox FPS or GPU performance.");
    Ok(())
}

fn main() -> eframe::Result<()> {
    if std::env::args().any(|argument| argument == "--speed-test") {
        if let Err(error) = run_speed_test() {
            eprintln!("DXMproject speed test failed: {error}");
            std::process::exit(1);
        }
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([510.0, 540.0])
            .with_resizable(true)
            .with_title("DXMproject"),
        ..Default::default()
    };
    eframe::run_native(
        "DXMproject",
        options,
        Box::new(|cc| Ok(Box::new(RustbloxLauncher::new(cc)))),
    )
}

#[cfg(test)]
mod tests {
    use super::{extract_uptodown_data_url, merge_flag_json, VisualPreset};

    #[test]
    fn uptodown_data_url_is_read_from_download_button() {
        let html = r#"<button class='action' data-url="roblox/download?x=1&amp;y=2" id="detail-download-button">Download</button>"#;
        assert_eq!(
            extract_uptodown_data_url(html).unwrap(),
            "roblox/download?x=1&y=2"
        );
    }

    #[test]
    fn flag_merge_updates_launcher_keys_and_preserves_other_values() {
        let input = r#"{"Other":{"keep":[1,true,"},"]},"DFIntTaskSchedulerTargetFps":120,"FFlagDebugDisplayFPS":"False"}"#;
        let merged = merge_flag_json(input, 165, true, VisualPreset::Default).unwrap();
        assert_eq!(
            merged,
            r#"{"Other":{"keep":[1,true,"},"]},"DFIntTaskSchedulerTargetFps":165,"FFlagDebugDisplayFPS":"True"}"#
        );
    }

    #[test]
    fn visual_presets_replace_their_flags_and_default_removes_them() {
        let input =
            r#"{"Other":"keep","DFIntTextureQualityOverride":"9","FIntDebugForceMSAASamples":"4"}"#;
        let crisp = merge_flag_json(input, 120, false, VisualPreset::CrispCompetitive).unwrap();
        assert!(crisp.contains(r#""DFIntTextureQualityOverride":"3""#));
        assert!(crisp.contains(r#""FFlagDisablePostFx":"True""#));
        assert!(crisp.contains(r#""FIntRenderShadowIntensity":"0""#));
        assert!(crisp.contains(r#""DFIntCSGLevelOfDetailSwitchingDistance":"250""#));
        assert!(!crisp.contains("FIntDebugForceMSAASamples"));
        assert!(crisp.contains(r#""Other":"keep""#));

        let ultra = merge_flag_json(&crisp, 120, false, VisualPreset::UltraLight).unwrap();
        assert!(ultra.contains(r#""DFIntTextureQualityOverride":"2""#));
        assert!(ultra.contains(r#""DFIntCSGLevelOfDetailSwitchingDistance":"150""#));
        assert!(ultra.contains(r#""FIntDebugForceMSAASamples":"0""#));
        assert!(ultra.contains(r#""FIntTerrainArraySliceSize":"8""#));

        let default = merge_flag_json(&ultra, 120, false, VisualPreset::Default).unwrap();
        for key in VisualPreset::all_flag_keys() {
            assert!(!default.contains(key));
        }
        assert!(default.contains(r#""DFIntTaskSchedulerTargetFps":120"#));
        assert!(default.contains(r#""FFlagDebugDisplayFPS":"False""#));
        assert!(default.contains(r#""Other":"keep""#));
    }
}
