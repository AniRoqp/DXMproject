// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Opens the window with the best renderer that works on this PC, and writes down every crash.
//!
//! Old drivers, virtual machines and remote desktops each break some of the ways to draw. So they
//! are tried one after another, and only when none works is there a message box.

use std::any::Any;
use std::env;
use std::panic::{self, AssertUnwindSafe};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Once};
use std::time::Duration;

use eframe::egui::{self, Ui};
use eframe::egui_wgpu::WgpuSetup;
use eframe::wgpu::{Adapter, Backend, Backends, DeviceType, Dx12Compiler, Surface};
use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

use crate::auth::{data_dir, log};
// ---- The renderers ----

#[derive(Debug, PartialEq)]
struct Renderer {
    /// For the log and the message box.
    label: &'static str,
    /// What to write after `--renderer` or into `DXM_RENDERER` to have it tried first.
    names: &'static [&'static str],
    apis: Backends,
    /// Whether it may draw with the CPU.
    software: bool,
    /// The old shader compiler works where the files of the newer one are missing.
    old_compiler: bool,
}

/// In the order they are tried. Without a graphics card DirectX would quietly fall back to slow
/// software drawing, so at first it may not, and OpenGL gets its chance before that.
static RENDERERS: [Renderer; 4] = [
    Renderer {
        label: "DirectX 12 (Hardware)",
        names: &["dx12", "wgpu-dx12"],
        apis: Backends::DX12,
        software: false,
        old_compiler: false,
    },
    Renderer {
        label: "OpenGL (WGPU)",
        names: &["gl", "opengl"],
        apis: Backends::GL,
        software: true,
        old_compiler: false,
    },
    Renderer {
        label: "DirectX 12 Safe / Software (WARP)",
        names: &["warp", "software", "dx12-warp", "safe"],
        apis: Backends::DX12,
        software: true,
        old_compiler: true,
    },
    Renderer {
        label: "WGPU Auto (Vulkan / DX12 / GL)",
        names: &["vulkan", "wgpu", "auto"],
        apis: Backends::PRIMARY.union(Backends::GL),
        software: true,
        old_compiler: false,
    },
];

/// The renderer the user asks for. The command line counts more than the variable, even when it
/// makes no sense.
fn wanted(args: &[String], variable: Option<&str>) -> Option<&'static Renderer> {
    let joined = args.iter().find_map(|a| a.strip_prefix("--renderer="));
    let apart = || args.windows(2).find(|pair| pair[0] == "--renderer").map(|pair| pair[1].as_str());
    let name = joined.or_else(apart).or(variable)?.trim().to_lowercase();
    RENDERERS.iter().find(|r| r.names.contains(&name.as_str()))
}

fn in_order(first: Option<&'static Renderer>) -> impl Iterator<Item = &'static Renderer> {
    first.into_iter().chain(RENDERERS.iter().filter(move |r| Some(*r) != first))
}

// ---- The graphics card ----

// The best first.
const KINDS: [DeviceType; 5] =
    [DeviceType::DiscreteGpu, DeviceType::IntegratedGpu, DeviceType::VirtualGpu, DeviceType::Other, DeviceType::Cpu];
const APIS: [Backend; 3] = [Backend::Dx12, Backend::Vulkan, Backend::Gl];

struct Card {
    name: String,
    api: Backend,
    kind: DeviceType,
    /// Whether it can draw to our window.
    fits: bool,
}

impl Card {
    /// The smaller, the better. What kind of card it is always counts more than the API.
    fn place(&self) -> (usize, usize) {
        let in_list = |found: Option<usize>| found.unwrap_or(usize::MAX);
        (in_list(KINDS.iter().position(|k| *k == self.kind)), in_list(APIS.iter().position(|a| *a == self.api)))
    }
}

/// The first of the best cards that can be used.
fn best(cards: &[Card], software: bool) -> Result<usize, String> {
    let usable = |c: &Card| c.fits && (software || c.kind != DeviceType::Cpu);
    let best = cards.iter().enumerate().filter(|(_, c)| usable(c)).min_by_key(|(_, c)| c.place());
    best.map(|(i, _)| i).ok_or_else(|| {
        let seen: Vec<String> = cards
            .iter()
            .map(|c| {
                let fits = if c.fits { "can draw to the window" } else { "cannot draw to the window" };
                format!("{} ({:?}, {:?}, {fits})", c.name, c.api, c.kind)
            })
            .collect();
        if seen.is_empty() { "no graphics card found".into() } else { format!("no usable graphics card among {}", seen.join("; ")) }
    })
}

fn choose_card(adapters: &[Adapter], window: Option<&Surface<'_>>, software: bool) -> Result<Adapter, String> {
    let cards: Vec<Card> = adapters
        .iter()
        .map(|a| {
            let info = a.get_info();
            let fits = window.is_none_or(|w| a.is_surface_supported(w));
            Card { name: info.name, api: info.backend, kind: info.device_type, fits }
        })
        .collect();
    best(&cards, software).map(|i| adapters[i].clone())
}

impl Renderer {
    /// The caller's options with everything about drawing set for this renderer.
    fn options(&self, base: &eframe::NativeOptions) -> eframe::NativeOptions {
        let mut options = base.clone();
        if let WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
            let software = self.software;
            setup.instance_descriptor.backends = self.apis;
            setup.native_adapter_selector = Some(Arc::new(move |adapters, window| choose_card(adapters, window, software)));
            if self.old_compiler {
                setup.instance_descriptor.backend_options.dx12.shader_compiler = Dx12Compiler::Fxc;
            }
        }
        options
    }
}

// ---- The window ----

/// The icon in the title bar and the taskbar. Without it Windows shows its own.
pub fn with_logo(window: egui::ViewportBuilder) -> egui::ViewportBuilder {
    match eframe::icon_data::from_png_bytes(include_bytes!("../assets/logo.png")) {
        Ok(logo) => window.with_icon(logo),
        Err(_) => window,
    }
}

/// Opens the window and returns when it is closed. Messages about it call it by its title. `new_app`
/// runs once for every try, and what an earlier app started has to have ended with it.
///
/// A crash later on is handled the same way: the app starts again with the next renderer.
pub fn open_window<A: eframe::App + 'static>(
    window: eframe::NativeOptions,
    args: &[String],
    mut new_app: impl FnMut(&eframe::CreationContext<'_>) -> A,
) -> eframe::Result<()> {
    let name = window.viewport.title.as_deref().unwrap_or_default();
    let variable = env::var("DXM_RENDERER").ok();
    let (mut failures, mut last_error, mut ever_ran) = (Vec::new(), None, false);
    for renderer in in_order(wanted(args, variable.as_deref())) {
        let ran = Arc::new(AtomicBool::new(false));
        let watch = |cc: &eframe::CreationContext<'_>| {
            let watched: Box<dyn eframe::App> = Box::new(Watched { app: new_app(cc), ran: ran.clone() });
            Ok(watched)
        };
        let options = renderer.options(&window);
        let ended = panic::catch_unwind(AssertUnwindSafe(|| eframe::run_native(name, options, Box::new(watch))));
        let ran = ran.load(Ordering::Relaxed);
        let reason = match ended {
            Ok(Ok(())) if ran => return Ok(()),
            // Some drivers close the window at once.
            Ok(Ok(())) => "ended before the first frame".to_owned(),
            Ok(Err(e)) => {
                let text = one_line(&e.to_string());
                last_error = Some(e);
                text
            }
            Err(panic) => format!("panicked: {}", panic_text(&*panic)),
        };
        ever_ran |= ran;
        failures.push(format!("{}: {reason}", renderer.label));
        log(&format!("[startup] {}: {reason}", renderer.label));
    }
    let list = failures.join("\n");
    let (title, text) = last_words(name, &list, ever_ran, &data_dir().join("log.txt").to_string_lossy());
    show_error(&title, &text);
    Err(last_error.unwrap_or_else(|| eframe::Error::AppCreation(list.into())))
}

/// Passes everything on to the app and notes that it got to run. `logic` counts as well: an app
/// that starts in the tray may never draw anything.
struct Watched<A> {
    app: A,
    ran: Arc<AtomicBool>,
}

impl<A: eframe::App> eframe::App for Watched<A> {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.app.logic(ctx, frame);
        self.ran.store(true, Ordering::Relaxed);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.app.ui(ui, frame);
        self.ran.store(true, Ordering::Relaxed);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.app.save(storage);
    }

    fn on_exit(&mut self) {
        self.app.on_exit();
    }

    fn auto_save_interval(&self) -> Duration {
        self.app.auto_save_interval()
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        self.app.clear_color(visuals)
    }

    fn persist_egui_memory(&self) -> bool {
        self.app.persist_egui_memory()
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        self.app.raw_input_hook(ctx, input);
    }
}

// ---- When nothing works ----

/// Title and text of the last message. An app that ran before it failed has no graphics problem, or
/// at least not only that.
fn last_words(name: &str, tried: &str, ever_ran: bool, log_path: &str) -> (String, String) {
    let (title, what, advice) = if ever_ran {
        (
            "Stopped",
            "kept running into an error and had to stop, also after starting again.",
            "You can open it again. If this comes back, the log file says where it went wrong.",
        )
    } else {
        (
            "Unable to Start",
            "could not find a way to draw its window on this PC.",
            "Installing the newest driver for the graphics card usually helps.",
        )
    };
    let text = format!("{name} {what}\n\nTried:\n{tried}\n\n{advice}\n\nLog file: {log_path}");
    (format!("{name} — {title}"), text)
}

/// Waits until the box is closed. Windows draws it, so it works without any renderer.
fn show_error(title: &str, text: &str) {
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().filter(|c| *c != 0).chain([0]).collect() };
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide(title).as_ptr(), MB_OK | MB_ICONERROR) };
}

// ---- The crash log ----

/// From now on every panic in any thread leaves a line in the log.
pub fn write_down_crashes() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let before = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            let place = info.location().map_or("unknown".to_owned(), ToString::to_string);
            log(&format!("[panic] {place}: {}", panic_text(info.payload())));
            before(info);
        }));
    });
}

fn panic_text(payload: &(dyn Any + Send)) -> String {
    let text = payload.downcast_ref::<&str>().copied();
    let text = text.or_else(|| payload.downcast_ref::<String>().map(String::as_str));
    one_line(text.unwrap_or("a panic without a text"))
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const DX12: &Renderer = &RENDERERS[0];
    const OPENGL: &Renderer = &RENDERERS[1];
    const WARP: &Renderer = &RENDERERS[2];
    const ALL: &Renderer = &RENDERERS[3];

    #[test]
    fn a_renderer_can_be_asked_for() {
        for (args, variable, expected) in [
            ("--renderer=opengl", None, Some(OPENGL)),
            ("--renderer warp", None, Some(WARP)),
            ("", Some("opengl"), Some(OPENGL)),
            ("--tray --renderer=Vulkan", Some("dx12"), Some(ALL)),
            ("--renderer=nonsense", Some("dx12"), None),
            ("--renderer", Some("gl"), Some(OPENGL)),
            ("--renderer=dx12 --renderer gl", None, Some(DX12)),
            ("--renderer gl --renderer=dx12", None, Some(DX12)),
            ("--RENDERER=gl", None, None),
            ("", None, None),
        ] {
            let args: Vec<String> = format!("dxmproject.exe {args}").split_whitespace().map(Into::into).collect();
            assert_eq!(wanted(&args, variable), expected, "{args:?} {variable:?}");
        }
        assert_eq!(wanted(&["--renderer= SAFE ".into()], None), Some(WARP));
    }

    #[test]
    fn every_name_belongs_to_one_renderer() {
        let names: Vec<&str> = RENDERERS.iter().flat_map(|r| r.names).copied().collect();
        for name in &names {
            assert_eq!(names.iter().filter(|n| *n == name).count(), 1, "{name}");
        }
    }

    #[test]
    fn the_wish_comes_first_and_everything_else_once() {
        let order = |first| in_order(first).collect::<Vec<_>>();
        assert_eq!(order(None), [DX12, OPENGL, WARP, ALL]);
        assert_eq!(order(Some(DX12)), [DX12, OPENGL, WARP, ALL]);
        assert_eq!(order(Some(OPENGL)), [OPENGL, DX12, WARP, ALL]);
        assert_eq!(order(Some(WARP)), [WARP, DX12, OPENGL, ALL]);
        assert_eq!(order(Some(ALL)), [ALL, DX12, OPENGL, WARP]);
    }

    #[test]
    fn real_cards_win_over_software_and_kinds_over_apis() {
        use {Backend::*, DeviceType::*};
        // All there are, from the best to the worst.
        let all: Vec<Card> = [DiscreteGpu, IntegratedGpu, VirtualGpu, Other, Cpu]
            .into_iter()
            .flat_map(|kind| [Dx12, Vulkan, Gl, Noop].map(|api| Card { name: String::new(), api, kind, fits: true }))
            .collect();
        assert!(all.windows(2).all(|pair| pair[0].place() < pair[1].place()));
        for from in 0..all.len() {
            let real = from < 16;
            assert_eq!(best(&all[from..], true), Ok(0));
            assert_eq!(best(&all[from..], false).is_ok(), real, "the processor only draws when it may");
        }
    }

    #[test]
    fn the_first_of_equal_cards_that_fits_is_used() {
        use {Backend::*, DeviceType::*};
        let card = |name: &str, api, kind, fits| Card { name: name.into(), api, kind, fits };
        let cards = [
            card("Basic Render", Dx12, Cpu, true),
            card("Big", Dx12, DiscreteGpu, false),
            card("Small", Dx12, IntegratedGpu, true),
            card("Small again", Dx12, IntegratedGpu, true),
        ];
        assert_eq!(best(&cards, false), Ok(2));
        assert_eq!(best(&cards[..1], true), Ok(0));
        assert_eq!(
            best(&cards[..2], false).unwrap_err(),
            "no usable graphics card among Basic Render (Dx12, Cpu, can draw to the window); \
             Big (Dx12, DiscreteGpu, cannot draw to the window)"
        );
        assert_eq!(best(&[], true).unwrap_err(), "no graphics card found");
    }

    #[test]
    fn only_the_drawing_options_change() {
        let base = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_title("Hi"),
            centered: true,
            ..Default::default()
        };
        let options = WARP.options(&base);
        assert_eq!((options.viewport.title, options.centered, options.run_and_return), (Some("Hi".into()), true, true));
        let WgpuSetup::CreateNew(setup) = options.wgpu_options.wgpu_setup else { panic!("another setup") };
        assert_eq!(setup.instance_descriptor.backends, Backends::DX12);
        assert!(matches!(setup.instance_descriptor.backend_options.dx12.shader_compiler, Dx12Compiler::Fxc));
        assert!(setup.native_adapter_selector.is_some());
    }

    #[test]
    fn the_last_message_depends_on_how_far_it_got() {
        let (title, text) = last_words("DXMproject", "OpenGL: no", false, r"C:\log.txt");
        assert_eq!(title, "DXMproject — Unable to Start");
        assert!(text.contains("driver") && text.contains("OpenGL: no") && text.contains(r"C:\log.txt"));
        let (title, text) = last_words("DXMproject", "OpenGL: no", true, r"C:\log.txt");
        assert_eq!(title, "DXMproject — Stopped");
        assert!(!text.contains("driver") && text.contains("OpenGL: no") && text.contains(r"C:\log.txt"));
    }

    #[test]
    fn panics_become_one_line() {
        assert_eq!(panic_text(&"left\n  right"), "left right");
        assert_eq!(panic_text(&"gone".to_owned()), "gone");
        assert_eq!(panic_text(&7), "a panic without a text");
    }
}
