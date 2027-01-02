<h1 align="center">
  <img src="docs/images/readme/hero.svg" width="100%" alt="Riftlight, a League of Legends companion">
</h1>

<p align="center">
  Import runes, items and spells at lock-in. Track objectives in game and review each match.
</p>

<p align="center">
  <a href="https://github.com/hideoneric/riftlight/releases/latest"><strong>Download for Windows and macOS</strong></a> &emsp;
  <a href="#get-started">Setup</a>&nbsp;&nbsp;·&nbsp;&nbsp;<a href="#features">Features</a>&nbsp;&nbsp;·&nbsp;&nbsp;<a href="#build-from-source">Build&nbsp;from&nbsp;source</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: no-preference)" srcset="docs/images/readme/tour.webp">
    <img src="docs/images/readme/champ_select.webp" width="100%" alt="Riftlight in demo mode with build choices, runes, items and skill order in champion select">
  </picture>
</p>

<p align="center">
  <sub>The <a href="docs/images/readme/tour.webp">26-second tour</a> and screenshots use demo players and statistics. <a href="#demo-mode">Try demo mode without League</a>.</sub>
</p>

## Get started

Riftlight is a native desktop app that runs alongside the League client.
You can use builds, imports, timers and your own match history
**without a Riot API key**.

> [!WARNING]
> Riftlight is in early development. The fixes from the first live test
> still need a full draft and game on Windows or macOS.
> [See what we tested](HANDOFF.md#what-is-verified-and-what-is-not).

Choose your file on the [latest release page](https://github.com/hideoneric/riftlight/releases/latest).

- **Windows 10 or later, x64.** Run `Riftlight-<version>-setup.exe`.
  It adds a Start menu shortcut and installs for your account without
  admin rights. SmartScreen may warn because the installer is unsigned.
- **Intel Mac, macOS 10.15 or later.** Unzip `Riftlight-macos-intel.zip`
  and move `Riftlight.app` to Applications. The app has an ad hoc signature.
  If macOS blocks it, verify the download came from this repository before
  choosing **Open Anyway** in **System Settings**, **Privacy & Security**.
  If that button does not appear, run
  `xattr -dr com.apple.quarantine /Applications/Riftlight.app` once.

Open Riftlight and sign in to League. Choose your region in the setup
dialog. By default, Riftlight imports runes, items and summoner spells
at lock-in. Ready check auto-accept and overlays are off. You can skip
setup and change these choices later in Settings.

<details>
<summary>Updates and uninstalling</summary>

Riftlight checks GitHub at startup. When a new version is available,
an update button appears in the title bar. Click it and Riftlight
downloads the new version, checks it against the checksum GitHub
publishes, closes, installs it and starts again. To disable the check,
turn off **Check for updates** in **App Settings**.

On Windows the update runs the installer in place. If the update is
cancelled or fails, Riftlight starts again on the old version. A copy that
the installer did not put in place opens the release page instead. You
can also run a downloaded installer yourself. The default install folder
is `%LOCALAPPDATA%\Programs\Riftlight`. Removing Riftlight in Windows
Settings under **Apps** leaves your settings and cache on disk.

On macOS the update replaces the app bundle where it is, or reopens the
old one if that fails. A new build has a new signature, so Keychain may
ask again before sharing your Riot API key, and the Screen Recording
permission must be given again (see the notes on overlays below).

</details>

### Demo mode

Run the installed app with `RIFTLIGHT_DEMO=1` to explore it without a
League client or an API key. Demo mode uses invented matches and discards
settings changes when you exit. It still downloads game data and art from
Data Dragon, CommunityDragon and the Blitz.gg CDN.

<details>
<summary>Start the demo on Windows or macOS</summary>

On Windows, run this in PowerShell with the default install location.

```powershell
powershell.exe -NoProfile -Command '$env:RIFTLIGHT_DEMO = 1; & $env:LOCALAPPDATA\Programs\Riftlight\riftlight.exe'
```

On macOS, run this in Terminal after moving the app to Applications.

```sh
RIFTLIGHT_DEMO=1 /Applications/Riftlight.app/Contents/MacOS/riftlight
```

Both commands set demo mode for one launch. Open Riftlight normally to
reconnect to League.

</details>

## Features

Before you queue, filter the ranked tier list by role, rank and region.
Open a champion page to compare builds, lane counters and ally synergies.
Arena and ARAM Mayhem also have augment tier lists.

### Champion select

![Lock-in imports your enabled runes, items and summoner spells](docs/images/readme/act-1.svg)

Hover a champion to compare keystones, spell pairs and skill orders.
In draft, the Blitz.gg source also lets you choose a build for your
lane matchup or see what one-tricks and pros played.

- **Lock in** to import the parts you enabled. The first item block lists
  the skill order when available. Choose D or F for Flash in Riftlight's
  League settings.
- **Click a build, keystone or spell pair** to import it now and keep it for
  lock-in. If all three import switches are off, a click requests all three
  parts. Otherwise it uses the enabled parts.
- **Import now** requests all three parts, even while you hover a champion.

<details>
<summary>Draft suggestions, trades and rune page safety</summary>

Check team ranks, ally synergies and ban suggestions. Clicking a ban
suggestion during your turn hovers the champion. Confirm with **Ban** in
the header. Turn off **1-Click Champion Picks** to preview a pick before
locking in. In ARAM you can swap with the bench or request a trade.

Riftlight reuses its own rune page or creates one in a free slot. If
neither is possible, it skips runes unless you turn on **Replace a
page when full**. That setting lets it overwrite the selected editable
page. Riftlight never deletes rune pages.

In League settings you can also turn on **Auto accept** and set a ready
check delay of 0 to 8 seconds.

</details>

<details>
<summary>Draft and champion screenshots</summary>

| Champion select | Champion build |
| --- | --- |
| ![Build variants and team cards during draft](docs/images/readme/champ_select.webp) | ![Ahri mid with items and runes](docs/images/readme/champion_detail.webp) |
| **Ranked tier list** | **Lane matchups** |
| ![Champions grouped by tier and role](docs/images/readme/tier_list.webp) | ![Strong and weak matchups for Ahri](docs/images/readme/champion_counters.webp) |
| **Champion stats** | **Arena augments** |
| ![Sortable win, pick and ban rates](docs/images/readme/champion_stats.webp) | ![Arena augments grouped by tier](docs/images/readme/augments_arena.webp) |

</details>

### In game

![Example timers for Dragon, Baron and an inhibitor](docs/images/readme/act-2.svg)

**Live Game** shows both teams, player ranks, mastery and recent results on
each champion. Team damage estimates use historical champion statistics.
Choose **Return to game** on another page to get back to the roster.

- Riot's Live Client Data API supplies the game clock and events for
  objective timers. Click a jungle camp when it dies to start its timer.
  Both sides of the map share one timer per camp type.
- For overlays, set League to **Borderless** or **Windowed**. Turn on
  **Enable overlays** in **App Settings**, then open **Overlays** under
  **League of Legends**. Choose objective alerts, skill reminders or
  performance benchmarks. Clicks on a widget go through to the game, except
  on its buttons, the timer panel's camp rows and header, and the overlay
  settings panel.
- In Arena, Blitz.gg supplies item and augment tiers for your champion.
  Arena builds are for reference only.
- When ARAM Mayhem or Arena offers you three augments or items, Riftlight
  reads their names from the screen and shows their tiers under the cards.
  Windows needs the language pack of your game's language. macOS needs the
  Screen Recording permission: allow Riftlight in **System Settings**,
  **Privacy & Security**, and restart it. After an update, remove Riftlight
  from that list and add it again, because macOS ties the permission to the
  old build.
- The CSM benchmark reads your creep score from the top right corner of the
  screen, because the game's API counts it in tens. On macOS it does so only
  when Riftlight has the Screen Recording permission.

<details>
<summary>Live Game and overlay screenshots</summary>

| Live Game | Overlay settings |
| --- | --- |
| ![Player cards and team damage estimates](docs/images/readme/live_game.webp) | ![Individual switches for timers, benchmarks and item comparisons](docs/images/readme/overlays.webp) |

</details>

### After the game

![Example LP history with eight wins, two losses and a gain of 96 LP](docs/images/readme/act-3.svg)

**Live Game** shows the summary when the client sends the results.
Once the match appears in your history, the same page shows its full
match details, so you can compare your farming, combat and deaths with
players at your rank.

Your profile shows your champion pool and LP history. Riftlight starts
recording LP when it first sees your rank. It uses the match timeline to
plot graphs and estimate win probability. Arena and ARAM Mayhem have
**Overview** and **Stats** only.

<details>
<summary>Profile and match analysis screenshots</summary>

| Profile | Match Details |
| --- | --- |
| ![Ranks, LP history and recent matches](docs/images/readme/home.webp) | ![Farming compared with the rank average and the scoreboard](docs/images/readme/match_detail.webp) |

</details>

See the [full feature list](docs/FEATURES.md) for mode support, data
sources and known limitations.

## Settings

<details>
<summary>Search for other players with a Riot API key</summary>

1. Sign in to the [Riot Developer Portal](https://developer.riotgames.com)
   and copy your development key. It expires after 24 hours. You can apply
   for a personal key for longer use.
2. Open **App Settings**, find **Riot API**, select your region and paste
   the key.
3. Search for a Riot ID such as `Name#TAG`. Riftlight requests the player's
   profile, ranks and up to 20 recent games.

The same key enables the local match crawler and backup requests for
champion select mastery, live rosters, ranks and masteries.
Riftlight starts at 20 requests per second and 100 per two minutes,
then follows the limits in Riot's response headers.

Riftlight stores keys in Windows Credential Manager under
`riftlight://riot-api-key` or in macOS Keychain. It moves keys from older
settings files at startup. If the keychain is unavailable, Riftlight keeps
the key in `settings.toml` and shows a warning. A key set through the
`RIOT_API_KEY` environment variable takes priority and Riftlight never
writes it to disk.

</details>

<details>
<summary>Choose a build source or save your own build</summary>

Under **League of Legends**, open **Settings** and find **Build Source**.

- **Blitz.gg** is the default. Riftlight reads the public, undocumented
  endpoints that supply the Blitz.gg champion pages. They can change without
  notice. Riftlight caches responses in memory for two hours. If a build
  request fails in champion select, Riftlight can use local stats. The
  main stats and tier list pages still need Blitz.gg.
- **Local Stats** uses ranked solo matches from Master, Grandmaster and
  Challenger players on your platform. With a Riot API key, go to **App
  Settings**, find **Riot API** and click **Start Now**. Turn on **Crawl
  ranked matches** to run the crawler at startup.
- **Overrides** uses only your saved builds. A saved build takes priority
  over both other sources for imports.

Choose **Open Build Folder** under **Saved builds**. Save one JSON file
per champion using the Data Dragon ID as the filename, such as `Ahri.json`
or `MonkeyKing.json`. Top-level fields are optional. Riftlight validates
runes before it writes a page.

```json
{
  "runes": {
    "primaryStyle": 8100,
    "subStyle": 8200,
    "perks": [8112, 8143, 8140, 8135, 8226, 8210, 5008, 5008, 5011]
  },
  "spells": [4, 14],
  "startingItems": [1056, 2003, 2003],
  "coreItems": [6655, 4645, 3089],
  "boots": 3020,
  "situationalItems": [3135, 3157, 3102],
  "skillOrder": ["Q", "W", "E"],
  "skillMax": ["Q", "E", "W"]
}
```

</details>

<details>
<summary>Find settings, saved builds and cached data</summary>

| Contents | Windows path |
| --- | --- |
| Settings | `%APPDATA%\riftlight\Riftlight\config\settings.toml` |
| LP history | `%APPDATA%\riftlight\Riftlight\config\lp_history.json` |
| Build overrides | `%APPDATA%\riftlight\Riftlight\config\builds\` |
| Local statistics | `%APPDATA%\riftlight\Riftlight\data\stats.sqlite` |
| Your last profile | `%APPDATA%\riftlight\Riftlight\data\last_profile.json` |
| Game data and images | `%LOCALAPPDATA%\riftlight\Riftlight\cache\` |

On macOS, look in `~/Library/Application Support/gg.riftlight.Riftlight/`
and `~/Library/Caches/gg.riftlight.Riftlight/`. On Linux, look in
`~/.config/riftlight`, `~/.local/share/riftlight` and `~/.cache/riftlight`.

</details>

## Build from source

![Run the app with cargo run --release](docs/images/readme/act-4.svg)

Install [Rust 1.95 or newer](https://rustup.rs) and Git. The workspace uses
Rust 2024 and [gpui](https://gpui.rs) 0.2.2. Riftlight embeds Inter.

- **Windows** requires the MSVC toolchain, the Visual Studio **Desktop
  development with C++** workload and a Windows 10 or 11 SDK. If gpui
  cannot find the shader compiler, set `GPUI_FXC_PATH` to the SDK's `fxc.exe`.
- **macOS** requires Xcode or the Xcode Command Line Tools.
- **Linux** is for development and demo mode. League does not run there.
  See **Developing on Linux** below for packages and Windows checks.

```sh
git clone https://github.com/hideoneric/riftlight
cd riftlight
cargo run --release
```

<details>
<summary>Run demo mode from source and choose a start page</summary>

After cloning the repository, run this in PowerShell.

```powershell
powershell.exe -NoProfile -Command '$env:RIFTLIGHT_DEMO = 1; cargo run --release'
```

In a POSIX shell, set the variables for one command.

```sh
RIFTLIGHT_DEMO=1 cargo run --release
RIFTLIGHT_DEMO=1 RIFTLIGHT_PAGE=live_game cargo run --release
RIFTLIGHT_DEMO=1 RIFTLIGHT_PAGE=post_game cargo run --release
```

| Variable | Effect |
| --- | --- |
| `RIFTLIGHT_PAGE` | Start on `home`, `match_detail`, `champ_select`, `live_game`, `post_game`, `overlays`, `settings` or `onboarding`. [StartPage::parse](crates/app/src/demo/mod.rs) lists all options. |
| `RIFTLIGHT_DEMO_STATE` | Use `in-game` for the return banner, `update` for the update button or `update-downloading` for its download state. On `onboarding`, try `setup-champ-select`, `setup-in-game` or `setup-search`. |
| `RIFTLIGHT_WINDOW_TITLE` | Set the main window title. Each overlay window adds `Overlay` and its widget name. |

`RIFTLIGHT_PAGE` and `RIFTLIGHT_WINDOW_TITLE` also work outside demo mode.
The [contributor guide](AGENTS.md#demo-mode-and-screenshots) lists more
demo states.

</details>

<details>
<summary>Build, test and collect logs</summary>

```sh
cargo build --workspace
cargo run -p riftlight
```

[CI](.github/workflows/ci.yml) builds and tests the workspace on Windows
and Linux. The default tests need no network or League client.

```sh
cargo fmt --all --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

To run the optional live checks against Blitz.gg and Data Dragon, use
`cargo test -p rl-blitz -- --ignored --nocapture`.

Riftlight uses `tracing`. In a POSIX shell, try
`RUST_LOG=debug,naga=warn,blade_graphics=warn cargo run -p riftlight`.
Windows release builds open no console. To save logs, open Command Prompt
in the install folder and run the following command.

```bat
set RUST_LOG=debug&& riftlight.exe > riftlight.log 2>&1
```

</details>

<details>
<summary>Developing on Linux</summary>

Install a C compiler, a Vulkan driver, Wayland and X11 client libraries,
xkbcommon and fontconfig. On Arch Linux with an AMD GPU, run the following
command. For a different GPU, substitute its Vulkan driver.

```sh
sudo pacman -S --needed base-devel vulkan-icd-loader vulkan-radeon \
    wayland libxkbcommon libxkbcommon-x11 libxcb fontconfig freetype2
```

Use demo mode for the app. To check the Windows build from Arch Linux,
install MinGW and run the Windows tests under Wine.

```sh
rustup target add x86_64-pc-windows-gnu
sudo pacman -S --needed mingw-w64-gcc wine
cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu -- -D warnings
CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine \
  cargo test --workspace --target x86_64-pc-windows-gnu
```

Set `WINEPREFIX` to a folder you own if the default prefix fails.
Wine can run the tests. Its DirectWrite implementation lacks functions
gpui needs to start the Windows app.

</details>

<details>
<summary>Package Windows and macOS releases</summary>

Each push to `main` runs the [release workflow](.github/workflows/release.yml).
It saves the Windows installer as the `Riftlight-windows` artifact.
For a separate Intel Mac build, run [macOS build](.github/workflows/macos-build.yml)
in GitHub Actions and download the zip from the run's artifacts.

To publish a release, update `version` under `[workspace.package]` in
[Cargo.toml](Cargo.toml), merge to `main` and push a matching tag.
For example, for version `0.2.0` run these commands on the release commit.

```sh
git tag v0.2.0
git push origin v0.2.0
```

The workflow checks the version, builds both packages and publishes them
with release notes on GitHub.

To build the [Windows installer](installer/riftlight.iss) locally, install
Inno Setup 6 and run the build in PowerShell.

```powershell
winget install JRSoftware.InnoSetup
cargo build --release --locked -p riftlight
$version = (cargo pkgid -p riftlight) -replace '^.*[#@]', ''
& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" "/DAppVersion=$version" installer\riftlight.iss
```

The installer lands in `dist\`. A machine-wide Inno Setup installation
uses `${env:ProgramFiles(x86)}\Inno Setup 6`.

</details>

## Architecture

The [gpui app](crates/app) runs on the main thread. It sends a `Command`
to the [engine](crates/engine) over one channel and receives `EngineEvent`
messages over another. A single Tokio actor owns the engine state. Helper
tasks handle network requests, file access and local storage.

![The League client, live game, Data Dragon, Riot Web API, Blitz.gg and local stats supply the engine. The app sends commands and receives events.](docs/images/readme/architecture.svg)

<details>
<summary>Explore the Rust workspace</summary>

| Crate | Responsibility |
| --- | --- |
| [`rl-lcu`](crates/lcu) | League client discovery, REST requests and WebSocket events |
| [`rl-live-client`](crates/live-client) | Live Client Data API and objective timers |
| [`rl-ddragon`](crates/ddragon) | Static game data and image cache |
| [`rl-riot-api`](crates/riot-api) | Riot Web API, rate limits and regional routing |
| [`rl-blitz`](crates/blitz) | Public Blitz.gg endpoints and build decoding |
| [`rl-stats`](crates/stats) | SQLite storage, match crawler, build statistics and tier lists |
| [`rl-engine`](crates/engine) | Settings, build sources, imports and background tasks |
| [`riftlight`](crates/app) | Desktop app, overlays and demo mode |
| [`rl-bench`](crates/bench) | Client discovery, CPU and memory benchmarks |

</details>

## Project docs

- [Feature status](docs/FEATURES.md) and [live test results](HANDOFF.md#what-is-verified-and-what-is-not)
- [Data sources](docs/DATA_SOURCES.md), including permissions, caching and rate limits
- [Architecture](docs/ARCHITECTURE.md) and [UI reference](docs/UI_REFERENCE.md)
- [Contributor guide](AGENTS.md) and [known issues](HANDOFF.md#known-bugs-and-limitations)

## Legal

Riftlight is an independent project. It uses its own name, logo and icons.
It has no affiliation with Blitz.gg and includes no Blitz code, assets or
data. Riftlight never reads game memory, injects into the game or automates
gameplay.

Riftlight isn't endorsed by Riot Games and doesn't reflect the views or
opinions of Riot Games or anyone officially involved in producing or managing
Riot Games properties. Riot Games, and all associated properties are
trademarks or registered trademarks of Riot Games, Inc.

## License

You can use Riftlight under either the [MIT license](LICENSE-MIT) or the
[Apache License, Version 2.0](LICENSE-APACHE).

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in the work by you, as defined in the Apache-2.0
license, shall be dual licensed as above, without any additional terms or
conditions.
