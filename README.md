<div align="center">
  <img src="assets/logo.png" alt="DXMproject logo" width="112" height="112" />
  <h1>DXMproject</h1>
  <p><strong>A light Roblox launcher for Windows, written in Rust.</strong></p>
  <p>English · <a href="README.th.md">ภาษาไทย</a></p>
  <p><a href="https://github.com/AniRoqp/DXMproject/releases/latest"><strong>Download DXMproject.exe</strong></a></p>
  <p><sub>Modified version of <a href="https://github.com/gothssmy-design/rustblox">RustBlox</a> by gothssmy-design · GPL-3.0</sub></p>
</div>

![Home page with the last game, friends and recent games](docs/home.webp)

DXMproject is one `.exe` with no installer and no WebView. Browse games, friends and your avatar, pick the server closest to you, and start the official Roblox client when you press **Play**. While nothing changes on screen it uses 0% CPU.

The pictures here come from the demo build: the account and its friends are made up, the games are Roblox's public charts.

## Get started

1. Install the official [Roblox Player](https://www.roblox.com) once.
2. [Download `DXMproject.exe`](https://github.com/AniRoqp/DXMproject/releases/latest) and put it in a folder you can write to.
3. Open it and sign in with **Quick Login**: type the code it shows, or scan the QR, on a device where you are already signed in to Roblox. DXMproject never asks for your password.

Windows may show a SmartScreen warning because the file is not code-signed. You can [build it yourself](#build-it-yourself) instead.

## Guide

### Dress up

![Avatar page with four accessories worn together](docs/avatar.webp)

Open **Avatar**, choose a category and click an item to put it on. Click it again to take it off.

- **Several at once.** With *Wear several of the same kind together* on, hats, hair and other accessories add up, to Roblox's limit of 10. Layered clothing goes to 5, and **Wearing** lets you change which layer is on top.
- **Any skin colour.** **Body & Skin** colours the whole body or one part, from Roblox's palette or a hex code.
- **Body shape.** Height, width, head, build and proportion sliders, in the same tab.
- **Mistakes are cheap.** Undo and redo sit under the figure. Turn *Save every change to Roblox right away* off to try things first and save once.
- **Outfits.** **Save outfit** stores what you wear. The **Outfits** tab puts it back on.

Colours, clothes and body are sent to Roblox in one request, so an avatar can no longer end up half changed.

![Skin colours and body shape](docs/colours.webp)

### Join a server near you

![Servers tab with the distance to each Roblox city and a list of servers](docs/servers.webp)

Open a game and choose **Servers**.

- **Your distance to Roblox** is measured from your PC to Roblox's own machines in each city. **Show all** lists all 22.
- **Join nearest server** looks for an open server in the closest city and joins it.
- **The list** shows your distance, the city, players, and the server's own FPS and ping. Sort it, hide full servers, copy a server's ID or join it directly.

No program can make a given server answer faster. What lowers ping is joining one that is close, and that is what this does. To make **Play** always do it, turn on *Play always joins the nearest server* in **Settings → Servers**.

Finding a server's city needs you to be signed in: DXMproject asks Roblox the question its own client asks before joining.

### Numbers on top of the game

![Overlay with FPS, CPU, GPU, RAM and ping above a window](docs/overlay.webp)

Turn on **Settings → Overlay**, choose the numbers and a corner. `Ctrl+Shift+O` hides it during a game. It shows only while Roblox is in front, and clicks go through it. FPS comes from the frame counters Windows keeps for every program; the game's memory is never read.

![Overlay settings](docs/overlay-settings.webp)

### Make it yours

![Customise mode](docs/customise.webp)

Click your picture at the top right, then **Customise**.

- Drag the dots to reorder the home page and the menu. The eye hides a part.
- **Text** adds your own card. `{name}`, `{friends}`, `{online}`, `{robux}`, `{time}` and `{date}` turn into the real thing.
- **Links** adds buttons that open a web page, or a game by its place ID.
- **Picture** adds an image from the web or from your PC.
- **Copy** and **Paste** share a layout as text. **Back to normal** resets it.

The same home page afterwards:

![Home page with a greeting and link buttons](docs/home-custom.webp)

**Settings → Look** has six styles, light and dark mode, your own wallpaper, colours and corner roundness.

![Light mode](docs/light.webp)

### Compare Robux prices

![Robux packs ranked by price](docs/robux.webp)

**Robux** ranks the packs Roblox's shop offers you by price per Robux, in the currency you choose. Buying happens on roblox.com; DXMproject never sees a card and never pays.

![Premium price by country](docs/premium.webp)

Roblox does not publish pack prices for other countries, so the second table compares Premium from each country's App Store page, with the date it was read. A store charges the price of the country the account belongs to.

Exchange rates: [Rates By Exchange Rate API](https://www.exchangerate-api.com).

### Updates

DXMproject looks for a new release every 10 minutes while it runs and shows a notification. **Update now** downloads it, checks it against GitHub's SHA-256, replaces the program and opens it again. Nothing is installed until you click. Switch it off in **Settings → Updates**.

### Also there

- `Ctrl+K` searches games from any page.
- Friends, requests, followers, profiles, favourites and game passes.
- FastFlags and an FPS cap, with JSON import and export.
- RAM and CPU limits for the launcher, behind the chip button.
- Tray, start with Windows, Discord Rich Presence, and closing leftover Roblox processes. Each has its own switch.

## Privacy and safety

- The Roblox session is encrypted with Windows DPAPI for your Windows account and stays in `%LOCALAPPDATA%\DXMproject`. The first run copies an existing RustBlox profile; the original stays where it is.
- DXMproject talks to Roblox, GitHub (updates), Apple's App Store pages and the exchange rate service (Robux page), your local Discord app, and any web pictures you add yourself.
- It starts the official client and writes `ClientAppSettings.json`. It is not an exploit, script executor or injector. It is still an unofficial tool, so nobody can promise zero risk, above all with FastFlags you import.

## Known limits

- Made for Windows 10 and 11, 64-bit.
- This version was tested with a made-up account and a stand-in game window. Saving avatars and outfits, joining servers and looking up their cities follow Roblox's web interfaces, but have not been tried on a live account yet. Please [open an issue](https://github.com/AniRoqp/DXMproject/issues) if something is off.
- [`linux/`](linux/) holds a separate, experimental launcher that needs an engine and a Roblox Android package that are not included. See [its README](linux/README.md).

## Build it yourself

Needs [Rust](https://rustup.rs/) on Windows:

```powershell
cargo build --release
```

The result is `target\release\DXMproject.exe`.

| Command | What it does |
| --- | --- |
| `cargo test` | Runs the unit tests |
| `cargo build --release --features demo` | Made-up account with public charts, for screenshots. Uses no session and leaves the registry and Roblox alone |
| `python tools/make_assets.py` | Rebuilds the logo, the `.ico` and the icon atlas |

To publish a version, raise `version` in `Cargo.toml`, commit, and push a tag with the same number. [The release workflow](.github/workflows/release.yml) tests it, builds it and publishes the `.exe`, and running copies find it within 10 minutes:

```powershell
git tag v1.0.1
git push origin main v1.0.1
```

A fork that publishes its own builds changes `RELEASES_REPO` in `src/updater.rs`.

## License

[GPL-3.0](LICENSE), the same as RustBlox. The original work is copyright gothssmy-design and contributors; this repository contains modified versions of their files.

The data centre numbers in `src/servers.rs` come from [RoSeal](https://github.com/RoSeal-Extension/Data), GPL-3.0. The bundled fonts, [Inter](https://github.com/rsms/inter) and [Noto Sans Thai](https://github.com/notofonts/thai), are under the SIL Open Font License 1.1.

DXMproject is not affiliated with Roblox Corporation. Game pictures belong to their creators.
