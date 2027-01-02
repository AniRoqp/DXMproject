<div align="center">
  <img src="assets/logo.png" alt="DXMproject logo" width="112" height="112" />
  <h1>DXMproject</h1>
  <p><strong>A light Roblox launcher for Windows, written in Rust.</strong></p>
  <p>English · <a href="README.th.md">ภาษาไทย</a></p>
  <p><a href="https://github.com/AniRoqp/DXMproject/releases/latest"><strong>Download DXMproject.exe</strong></a></p>
  <p><sub>By AniRoqp · <a href="LICENSE">License</a> · <a href="NOTICE">Credits</a></sub></p>
</div>

![Home page with the last game, friends and recent games](docs/home.webp)

DXMproject is one `.exe` with no installer and no WebView. Browse games, friends and the avatar shop, dress up, pick the server closest to you, and start the official Roblox client when you press **Play**. While nothing changes on screen it uses 0% CPU.

The pictures here come from the demo build: the account and its friends are made up, the games are Roblox's public charts.

## Get started

1. Install the official [Roblox Player](https://www.roblox.com) once.
2. [Download `DXMproject.exe`](https://github.com/AniRoqp/DXMproject/releases/latest) and put it in a folder you can write to.
3. Open it and sign in with **Quick Login**: type the code it shows, or scan the QR, on a device where you are already signed in to Roblox. DXMproject never asks for your password.

Windows may show a SmartScreen warning because the file is not code-signed. You can [check that it is the real one](#check-your-copy) first.

## Guide

### Find your way

![The menu behind your picture](docs/menu.webp)

- **The bar at the top** has the five pages used most: Home, Charts, Friends, Avatar and Shop.
- **The bell** opens alerts, and **your Robux** open the price comparison.
- **Your picture** holds the rest: other accounts, your profile, Studio, Settings, performance and limits, Customise, and light or dark mode.
- **Home** shows every row Roblox's own home page has for you, such as *Recommended For You*, and the charts below them. Rest the mouse on a game to see its video.

You can put any page back in the bar with **Customise**.

![Home page further down, with favourites and recommended rows](docs/home-rows.webp)

### Shop

![Shop with recommended items, whole avatars and your avatar beside them](docs/shop.webp)

**Shop** works like the Marketplace in Roblox's own app. Your avatar stands beside the shelves the whole time.

- **Click something to try it on.** Hats, hair and other accessories go on your avatar right away. For clothes and bodies Roblox draws the avatar again, which takes a few seconds. Click once more to take it off.
- **Explore avatars** has whole avatars that somebody put together, with the price of everything on them.
- **Find things** by department, with suggestions while you type, or by pasting an item's link. The filters cover order, price, maker, limited items and what isn't for sale.
- **Details** shows the description, favourites and similar items.
- **Undo, redo, adjust and empty** sit below the avatar.
- **Checkout** adds up everything you try on. **Buy** opens [DXMproject's own Roblox game](shop-game), where Roblox shows up to 16 of them in one window and asks you to confirm. The prices are the same, and DXMproject gets a share. The button only shows once that game is public.
- The arrow beside an item opens its page on roblox.com instead. DXMproject gets nothing from that.

DXMproject never spends Robux by itself.

![Checkout with the price of everything that is tried on](docs/shop-checkout.webp)

### Dress up

![Avatar page with 13 accessories worn together](docs/avatar.webp)

Open **Avatar**, choose a category and click an item to put it on. Click it again to take it off.

- **As many as you like.** With *Wear more than one of each kind* on, hats, hair and other accessories add up without end. Roblox itself keeps 10 accessories and 5 layers of clothing, so that is what other players see: the ones you put on first. The rest is drawn in DXMproject only, and **Wearing** marks it *only you see it*. Layers can change places there too.
- **Any skin colour.** **Body & Skin** colours the whole body or one part, from Roblox's palette or a hex code.
- **Body shape.** Height, width, head, build and proportion, in the same tab. Drag a slider or type the number.
- **Mistakes are cheap.** Undo and redo sit under the figure. Turn *Save to Roblox after every change* off to try things first and save once.
- **Outfits.** **Save outfit** stores what you wear. The **Outfits** tab puts it back on.

Colours, clothes and body are sent to Roblox in one request, so an avatar can no longer end up half changed.

#### Adjust an accessory

![A hat with coloured handles on the avatar, and sliders for X, Y and Z](docs/adjust.webp)

Press **Adjust** next to something in **Wearing**, or on what you try on in the shop. Drag the coloured handles on the avatar, drag a slider, or click its number and type. The item moves while you drag.

| | X | Y | Z | Roblox allows |
| --- | --- | --- | --- | --- |
| **Move** | left, right | down, up | front, back | 0.25 studs each way |
| **Rotate** | tip front, back | turn right, left | lean right, left | 30° each way, 15° for X on the chest and back |
| **Scale** | width | height | depth | 80% to 120% |

*Keep its shape* sizes an item evenly; turn it off to stretch it along one axis. **Reset** puts it back to how it was made.

These are Roblox's own limits, so others see the same as you. Roblox adjusts hats and accessories for the face, neck, shoulders, chest and back. Hair, waist accessories and layered clothing stay as they were made.

![Skin colours and body shape](docs/colours.webp)

### Join a server near you

![Servers tab with the distance to each Roblox city and a list of servers](docs/servers.webp)

Open a game and choose **Servers**.

- **Your distance to Roblox** is measured from your PC to Roblox's own machines in each city. **Show all** lists all 22.
- **Join nearest server** looks for an open server in the closest city and joins it.
- **The list** shows your distance, the city, players, and the server's own FPS and ping. Sort it, hide full servers, copy a server's ID or join it directly.

No program can make a given server answer faster. What lowers ping is joining one that is close, and that is what this does. To make **Play** always do it, turn on *Play always joins the nearest server* in **Settings → Servers**.

Finding a server's city needs you to be signed in: DXMproject asks Roblox the question its own client asks before joining.

### Build in Roblox Studio

![Studio page with experiences to edit and recent place files](docs/studio.webp)

**Studio** opens Roblox Studio and what you work on in it. If Studio is missing, the page offers Roblox's own installer.

- **Your experiences** lists what you, and the groups you can edit for, have made. Click one to open it in Studio. Right-click for its page, Creator Hub or its place ID.
- **Files on this PC** are the `.rbxl` and `.rbxlx` files Studio opened last. Choose another with **Open a file**, or drop it on the page.
- The page of a game you can edit has an **Edit in Studio** button, and the tray icon can open Studio too.
- **Settings → Studio** can show the overlay on top of Studio (CPU, GPU and RAM), use your FastFlags there, and tell Discord that you are building. The first two start switched off.

Studio signs in by itself. If it was last used with another account, the page says so, because it can only open what its own account may edit.

### Numbers on top of the game

![Overlay with FPS, CPU, GPU, RAM and ping above a window](docs/overlay.webp)

Turn on **Settings → Overlay**, choose the numbers and a corner. `Ctrl+Shift+O` hides it during a game. It shows only while Roblox is in front, and clicks go through it. FPS comes from the frame counters Windows keeps for every program; the game's memory is never read.

![Overlay settings](docs/overlay-settings.webp)

### Make it yours

![Customise mode](docs/customise.webp)

Click your picture at the top right, then **Customise**.

- Drag the dots to reorder the home page and the menu. The eye hides a part. A page that is not in the bar moves behind your picture.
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
- RAM and CPU limits for the launcher, under **Performance and limits** behind your picture.
- Tray, start with Windows, Discord Rich Presence, and closing leftover Roblox processes. Each has its own switch.

## Privacy and safety

- The Roblox session is encrypted with Windows DPAPI for your Windows account and stays in `%LOCALAPPDATA%\DXMproject`.
- DXMproject talks to Roblox, GitHub (updates), Apple's App Store pages and the exchange rate service (Robux page), your local Discord app, and any web pictures you add yourself.
- It starts the official client and writes `ClientAppSettings.json`. It is not an exploit, script executor or injector. It is still an unofficial tool, so nobody can promise zero risk, above all with FastFlags you import.

## Known limits

- Made for Windows 10 and 11, 64-bit.
- This version was tested with a made-up account and a stand-in game window. Saving avatars and outfits, whole avatars and favourites in the shop, joining servers and looking up their cities follow Roblox's web interfaces, but have not been tried on a live account yet. Neither has buying through the shop game with real Robux, nor the list of your own experiences; opening Studio, a file and a public place was tried with the real Studio. Please [open an issue](https://github.com/AniRoqp/DXMproject/issues) if something is off.

## Check your copy

The only real downloads are on [this page](https://github.com/AniRoqp/DXMproject/releases). GitHub builds them from this repository and signs a record of it, so a changed copy from somewhere else can't pass. With [GitHub CLI](https://cli.github.com):

```powershell
gh attestation verify DXMproject.exe --repo AniRoqp/DXMproject
```

This works for 1.2.0 and later.

## Build it yourself

For your own use, unchanged. Needs [Rust](https://rustup.rs/) on Windows:

```powershell
cargo build --release
```

The result is `target\release\DXMproject.exe`.

| Command | What it does |
| --- | --- |
| `cargo test` | Runs the unit tests |
| `cargo build --release --features demo` | Made-up account with public charts, for screenshots. Uses no session and leaves the registry and Roblox alone |
| `python tools/make_assets.py` | Rebuilds the logo, the `.ico` and the icon atlas |
| `python shop-game/make_place.py "DXMproject Shop.rbxlx"` | Makes the [shop game](shop-game) that **Buy** opens |

To publish a version, raise `version` in `Cargo.toml`, commit, and push a tag with the same number. [The release workflow](.github/workflows/release.yml) tests it, builds it and publishes the `.exe`, and running copies find it within 10 minutes:

```powershell
git tag v1.2.0
git push origin main v1.2.0
```

## License

Copyright © 2027 AniRoqp. The source is here to be read, not to be taken. [PolyForm Strict 1.0.0](LICENSE) sets the terms:

| You may | You may not |
| --- | --- |
| Use DXMproject for free, for anything noncommercial | Use it commercially |
| Read the source and build it for yourself | Change it, or make something new out of it |
| Share a link to this page | Upload the program or its source anywhere else |
| | Remove the credit, or use the name or logo for another program |

Want to do something from the right-hand side? [Ask first](https://github.com/AniRoqp/DXMproject/issues). Copies that break these terms get a takedown notice.

[NOTICE](NOTICE) has the credits and what these terms don't cover: [libraries](THIRD-PARTY.txt), [fonts](assets/fonts/OFL.txt), and the name and logo. [Version 1.0.0](docs/version-1.0.0.md) stays under GPL-3.0.

DXMproject is not affiliated with Roblox Corporation. Game pictures belong to their creators.
