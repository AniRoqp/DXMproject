<div align="center">
  <img src="assets/logo.png" alt="RustBlox Logo" width="96" height="96" />
  <h1>RustBlox</h1>
  <p><strong>A fast, lightweight, open-source Roblox launcher written in Rust.</strong></p>
  <p><sub>Windows Legacy (v0.2.0) · Linux preview in development</sub></p>

  <p>
    <a href="https://github.com/gothssmy-design/rustblox/releases/latest">
      <img src="https://img.shields.io/github/v/release/gothssmy-design/rustblox?style=flat-square&color=16a34a" alt="Latest Release" />
    </a>
    <a href="https://github.com/gothssmy-design/rustblox/releases">
      <img src="https://img.shields.io/github/downloads/gothssmy-design/rustblox/total?style=flat-square&color=2563eb" alt="Downloads" />
    </a>
    <a href="https://github.com/gothssmy-design/rustblox/blob/main/LICENSE">
      <img src="https://img.shields.io/github/license/gothssmy-design/rustblox?style=flat-square&color=f59e0b" alt="License: GPL-3.0" />
    </a>
    <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11-0078D6?style=flat-square" alt="Windows 10 / 11" />
    <img src="https://img.shields.io/badge/Built%20with-Rust%20%2B%20egui-ea580c?style=flat-square" alt="Rust + egui" />
    <img src="https://img.shields.io/badge/Status-Windows%20Legacy-f59e0b?style=flat-square" alt="Status: Windows Legacy" />
    <img src="https://img.shields.io/badge/Linux-Experimental-2563eb?style=flat-square" alt="Linux: Experimental" />
  </p>

  <p>
    <a href="https://github.com/gothssmy-design/rustblox/releases/latest"><strong>Download Windows Legacy (v0.2.0, <code>rustblox.exe</code>)</strong></a>
    ·
    <a href="https://rustblox.org">rustblox.org</a>
    ·
    <a href="https://github.com/gothssmy-design/rustblox/issues">Report a Bug</a>
  </p>
</div>

---

> [!WARNING]
> ### ⚠️ RustBlox v0.2.0 for Windows is now Legacy and no longer updated
> **Linux preview development is underway.** Its launcher source now lives in [`linux/`](linux/), alongside—not in place of—the Windows application.
>
> The Linux preview is experimental and is not a standalone release: it requires a separately installed Rustbucket engine and a Roblox Android package containing x86_64 native libraries. The current Windows release (`v0.2.0`) remains available and unchanged.

---

## Project Status

| Platform | Status | Notes |
| --- | --- | --- |
| **Windows** | 🟡 **Legacy (v0.2.0)** | Available to download. No longer updated by the maintainers, but open to forks and pull requests. A new bootstrapper-style Windows launcher is planned. |
| **Linux** | 🟠 **Experimental preview** | Launcher source is in [`linux/`](linux/). Requires a separately installed Rustbucket engine and an x86_64 Android package; no standalone Linux release is provided yet. |
| **macOS** | ⚪ **Planned** | Not released yet. |

More info: [Home](https://rustblox.org) · [Windows Legacy](https://rustblox.org/windows.html) · [Linux preview setup](linux/README.md)

---

## Why RustBlox?

The official Roblox Desktop app boots the full 3D game-engine UI and crash handler just to browse games or check your friends list. **RustBlox** gives you a native `egui` launcher in a single portable **27.4 MB** executable and only starts `RobloxPlayerBeta.exe` when you click **Play**.

Measured side-by-side on Windows (`RustBlox v0.2.0` vs official `RobloxPlayerBeta.exe --app`):

| Metric | RustBlox | Official Roblox App (`--app`) |
| --- | --- | --- |
| **Disk Footprint** | **27.4 MB** (single `.exe`) | **358.8 MB** (install folder) |
| **Startup Time (warm)** | **~0.2 s** (`194–238 ms`) | **~2.6 s** (`2,625 ms`) |
| **Idle Working Set RAM** | **318 – 324 MB** | **1,076.8 MB** (`RobloxPlayerBeta` + `RobloxCrashHandler`) |
| **Idle Private RAM** | **343 – 348 MB** | **1,278.3 MB** |

*(When you click **Play**, Roblox still runs `RobloxPlayerBeta.exe` for the 3D game itself. Once you exit, RustBlox can automatically close lingering background Roblox processes so they don't sit idle in memory.)*

---

## Features

These features are in the **Windows Legacy v0.2.0** release:

- **Quick Login & Encrypted Sessions:** Never asks for or stores your password. Sign in with Roblox's official Quick Login code or QR approved on `roblox.com`. Active sessions (`session.dat`) and saved multi-account profiles (`accounts.dat`) are encrypted locally with **Windows DPAPI** and tied to your Windows user account.
- **Native Hardware-Accelerated UI:** Rendered directly in Rust via `eframe` + `egui` (`0.37`) — no WebView, Chromium, or Electron overhead — with smooth animations, hover WebM/VP8 game video previews, and a 3D avatar preview.
- **Game Discovery & Server Browser:** Browse Home, Charts, Search, Recent games, Favorites, Game Passes, and live public servers.
- **Friends & Social:** Manage friends, incoming friend requests, followers, following, and user profiles.
- **FastFlags & Target FPS:** Set FPS caps (`60`, `120`, `144`, `240`, `999`), choose renderers (`Auto`, `Direct3D 11`, `Vulkan`, `OpenGL`), lighting & texture presets, or import/export custom FastFlags JSON (`ClientAppSettings.json`).
- **Auto-Close Background Roblox:** Automatically closes lingering background/tray Roblox processes after leaving a game.
- **Smart Notifications:** Minimalist top-center popups, Silent mode toggle, and persistent show-once deduplication covering updates, background auto-kill alerts, and incoming friend requests.
- **Themes & Live Showcase:** Light/Dark modes, custom solid/wallpaper backgrounds, text contrast controls, and a live preview showcase for Home, Profile, and Login screens in Settings.
- **Built-In Self-Updater:** Check and install updates right inside Settings without uninstalling or reinstalling:
  - **Major/UI Updates:** Closes cleanly into an **Updating RustBlox** window with progress bar, swaps the `.exe`, and relaunches automatically.
  - **Small Bugfix Patches:** Applies in the background with no restart required.
  - Never installs automatically unless you click Update.

---

## Getting Started (Windows Legacy)

1. Make sure the official **Roblox Player** is installed once from [roblox.com](https://www.roblox.com).
2. Download the single `rustblox.exe` from [**Releases**](https://github.com/gothssmy-design/rustblox/releases/latest) or the [**Windows Legacy page**](https://rustblox.org/windows.html) (no installer or extra folders needed — put it on your Desktop or anywhere writable).
3. Run `rustblox.exe` and sign in using **Roblox Quick Login**.

> All settings, themes, FastFlags, and encrypted sessions are stored in `%LOCALAPPDATA%\rustblox`, so replacing or updating `rustblox.exe` keeps your data intact.

### Linux

Linux is an **experimental preview**, separate from the Windows Legacy application. See [Linux setup and build instructions](linux/README.md). It requires a compatible `rustbucket-engine` installed at `~/.local/bin/rustbucket-engine` and a Roblox Android package containing `lib/x86_64/libroblox.so`; the engine and Roblox client are not bundled here.

---

## FAQ

**Is RustBlox free?**
Yes, RustBlox is 100% free and open source under GPL-3.0.

**Is the Windows version still updated?**
No. `v0.2.0` is now **RustBlox Windows Legacy**. It stays available to download and use, but it won't get any more updates from us. You can fork it, commit changes, and send pull requests. A new **bootstrapper-style Windows launcher** is planned for the future.

**Is there a Linux or macOS version?**
The Linux launcher source is available as an **experimental preview** under [`linux/`](linux/), but it still requires a separately installed engine and x86_64 Roblox Android package. A **macOS version is planned**.

**Does it need anything installed?**
Windows 10 or Windows 11, plus the official Roblox Player installed once from `roblox.com`. RustBlox itself is a standalone `rustblox.exe` with no extra runtime or installer folders.

**Does it store my password or login anywhere?**
No. RustBlox never asks for or stores your password. Login uses Roblox Quick Login on `roblox.com`, and your local session cookie is encrypted on your PC with Windows DPAPI (and zero-wiped when you sign out).

**Is there a ban risk?**
RustBlox is a launcher, not an exploit, script executor, or memory injector — it launches the official `RobloxPlayerBeta.exe` client and configures `ClientAppSettings.json` FastFlags (similar to Bloxstrap). That said, because it is an unofficial third-party tool, zero risk can never be guaranteed if Roblox changes its policies or if you import risky custom FastFlags yourself.

---

## Building from Source

Requires [Rust](https://rustup.rs/) (`edition = "2024"`) on Windows:

```powershell
git clone https://github.com/gothssmy-design/rustblox.git
cd rustblox
cargo build --release
```

The standalone executable will be generated at `target\release\rustblox.exe`.

### Linux preview launcher

The separate Linux launcher project can be built from the repository root:

```sh
cargo build --release --manifest-path linux/Cargo.toml
cargo test --manifest-path linux/Cargo.toml
```

See [Linux setup](linux/README.md) for the engine and package requirements. These commands do not alter or replace the Windows application.

---

## License

Licensed under the [**GNU General Public License v3.0 (GPL-3.0)**](LICENSE).
