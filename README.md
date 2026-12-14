<div align="center">

<img src="docs/images/readme/hero.svg" width="100%" alt="Riftlight. A native League of Legends companion. Builds, tier lists, profiles and live games, written in Rust.">

<br>

<a href="https://www.rust-lang.org"><img src="https://img.shields.io/badge/Rust-1.95%2B%20%C2%B7%202024-D5A038?style=flat-square&logo=rust&logoColor=white&labelColor=16181D" alt="Rust 1.95 or newer, edition 2024"></a>
<a href="https://gpui.rs"><img src="https://img.shields.io/badge/UI-gpui%200.2.2-F5003D?style=flat-square&labelColor=16181D" alt="gpui 0.2.2"></a>
<img src="https://img.shields.io/badge/platform-Windows%20%C2%B7%20macOS-30D9D3?style=flat-square&labelColor=16181D" alt="Windows and macOS">
<a href="#license"><img src="https://img.shields.io/badge/license-MIT%20or%20Apache--2.0-7E88F7?style=flat-square&labelColor=16181D" alt="MIT or Apache-2.0"></a>

<p>
<a href="#a-quick-tour"><b>Tour</b></a> ·
<a href="#act-i-champion-select"><b>Champion select</b></a> ·
<a href="#act-ii-in-game"><b>In game</b></a> ·
<a href="#act-iii-after-the-game"><b>After the game</b></a> ·
<a href="#act-iv-under-the-hood"><b>Under the hood</b></a> ·
<a href="#get-started"><b>Get started</b></a>
</p>

</div>

Riftlight is a desktop companion for League of Legends, written in Rust with
the [gpui](https://gpui.rs) UI framework. It imports runes, items and
summoner spells in champion select. It shows builds, tier lists, your
profile and match history, live player cards and objective timers.

Riftlight is an independent project, not affiliated with or endorsed by
Blitz.gg or Riot Games. It has its own name and logo. Its colors and the look
of its icons follow blitz.gg, by the project owner's choice. The icons are
Riftlight's own drawings, and Riot's position, rank, mode and objective art
loads at runtime from CommunityDragon.

> [!WARNING]
> Riftlight is in early development. The fixes from the first live test
> still need a full draft and game on Windows or macOS. The screenshots
> below use demo players and statistics. See the
> [verification notes](HANDOFF.md#what-is-verified-and-what-is-not).

## A quick tour

<div align="center">
<img src="docs/images/readme/tour.webp" width="100%" alt="Animated tour of ten Riftlight pages: profile, match details, champion select, champion builds, counters, tier lists, champion stats, live game, Arena augments and overlays">
<br>
<sub>Ten pages in 26 seconds. Demo mode supplies the players and statistics. Champion, item, rune and spell art comes from Riot's Data Dragon.</sub>
</div>

<br>

## Act I: Champion select

<img src="docs/images/readme/act-1.svg" width="100%" alt="Act I, champion select. An animation shows the rune page, item set and summoner spells importing one after another after lock-in.">

Choose whether Riftlight imports your rune page, item set and summoner
spells when you lock in. "Import now" requests all three through the League
client's local API, even when you're hovering a champion.

- Click a build variant, keystone or spell pair to import your selection.
  These clicks use the enabled import switches. If all three are off, a
  click requests all three parts. The build you click stays your import
  when you lock in.
- In draft with Blitz.gg builds, also pick from builds against your lane
  opponent, one-trick builds and pro builds.
- Review win rates, items and skill order. Choose D or F for Flash.
- See team ranks, draft synergies and ban and pick suggestions.
  Clicking a ban suggestion during your turn only hovers the champion;
  click "Ban" in the header to confirm. Turn off "1-Click Champion Picks"
  to preview picks before locking in.
- Ready check auto-accept is off by default. You can set a delay of 0 to
  8 seconds.

<table>
<tr>
<td width="50%"><img src="docs/images/readme/champ_select.webp" alt="Champion select with build variants, rune page, items and ability order"></td>
<td width="50%"><img src="docs/images/readme/champion_detail.webp" alt="Champion build page for Ahri mid"></td>
</tr>
<tr>
<td align="center"><sub>Champion select: variants, runes, items and skill order</sub></td>
<td align="center"><sub>Champion page: the full build per role and mode</sub></td>
</tr>
</table>

Before you queue, the research pages answer the usual questions: who is
strong this patch, what beats your pick, and which augments to take.

<table>
<tr>
<td width="50%"><img src="docs/images/readme/tier_list.webp" alt="Ranked tier list with S, A and B rows"></td>
<td width="50%"><img src="docs/images/readme/champion_counters.webp" alt="Counters for Ahri mid"></td>
</tr>
<tr>
<td align="center"><sub>Tier lists for every role and mode</sub></td>
<td align="center"><sub>Counters: who you beat and who beats you</sub></td>
</tr>
<tr>
<td width="50%"><img src="docs/images/readme/champion_stats.webp" alt="Sortable champion stats table"></td>
<td width="50%"><img src="docs/images/readme/augments_arena.webp" alt="Arena augment tier list"></td>
</tr>
<tr>
<td align="center"><sub>Champion stats you can sort by any column</sub></td>
<td align="center"><sub>Augment tier lists for Arena and ARAM Mayhem</sub></td>
</tr>
</table>

## Act II: In game

<img src="docs/images/readme/act-2.svg" width="100%" alt="Act II, in game. An animation shows dragon, baron and voidgrub timers counting down and a gold lead bar moving.">

The League client supplies the roster. Once the game loads, Riftlight
reads events and player stats through Riot's Live Client Data API on
`localhost:2999`. It never reads game memory.

- Player cards show rank, mastery and recent results on each champion.
  The team damage bars use historical champion statistics.
- "Return to game" takes you back to Live Game from other pages.
- Timers cover dragon, baron, herald, voidgrubs, Atakhan and inhibitors.
  Click to start a jungle camp timer. Both sides share one timer per camp type.
- Overlays show objective alerts, performance benchmarks, skill order and
  item value differences. Augment and Arena item offers use demo data only.

<table>
<tr>
<td width="50%"><img src="docs/images/readme/live_game.webp" alt="Live game player cards for both teams"></td>
<td width="50%"><img src="docs/images/readme/overlays.webp" alt="Overlay settings with timer, benchmark and jungle pathing overlays"></td>
</tr>
<tr>
<td align="center"><sub>Live game: both teams and their damage split</sub></td>
<td align="center"><sub>Overlays you can switch on one by one</sub></td>
</tr>
</table>

## Act III: After the game

<img src="docs/images/readme/act-3.svg" width="100%" alt="Act III, after the game. An animation draws an LP history line, lights up ten match results and shows plus 96 LP.">

- Live Game shows the post-game summary when the client sends the results.
  The Match Details button appears once the game enters your history.
- Your profile shows ranks, LP history, recent matches and your champion pool.
- Match Details includes performance analysis, a scoreboard and stats.
  Timeline data powers the graphs and estimated win probability. Arena and
  ARAM Mayhem have Overview and Stats only, with details for known augments.
- Search by Riot ID on your selected platform with your own Riot API key.

<table>
<tr>
<td width="50%"><img src="docs/images/readme/home.webp" alt="Profile with ranked card, LP history, champion performance and match cards"></td>
<td width="50%"><img src="docs/images/readme/match_detail.webp" alt="Match detail with a farming analysis chart and the scoreboard"></td>
</tr>
<tr>
<td align="center"><sub>Profile: ranks, LP history and recent matches</sub></td>
<td align="center"><sub>Match details: analysis against your rank</sub></td>
</tr>
</table>

## Act IV: Under the hood

<img src="docs/images/readme/act-4.svg" width="100%" alt="Act IV, under the hood. An animated terminal runs cargo test, cargo clippy and the demo.">

<img src="docs/images/readme/architecture.svg" width="100%" alt="Architecture: League client, Live Client Data, Data Dragon, Riot Web API and Blitz.gg feed five leaf crates. They feed the rl-engine actor on a tokio thread. The engine and the gpui app talk over a Command channel and an EngineEvent channel.">

The engine runs a tokio runtime on its own thread. One actor owns all engine
state, and helper tasks send their results back to it as messages. The gpui
app owns the main thread and never does I/O. The two sides talk over two
`async_channel`s: `Command` goes from the UI to the engine, `EngineEvent` comes
back.

| Crate | What it does |
| --- | --- |
| `rl-lcu` | Finds the League client, talks to its REST API and WebSocket |
| `rl-live-client` | Live Client Data API and objective timers |
| `rl-ddragon` | Data Dragon static data and the image cache |
| `rl-riot-api` | Riot Web API with a rate limiter and regional routing |
| `rl-blitz` | blitz.gg data API client and build decoder |
| `rl-stats` | SQLite store, aggregation, tier lists and the match crawler |
| `rl-engine` | Settings, build sources, the import planner and the actor |
| `rl-bench` | Measures client discovery time, app CPU use and memory |
| `riftlight` | The gpui app, its pages, the overlay and demo mode |

No library crate depends on gpui, so game, network and data logic is tested
without a window. `cargo test --workspace` needs no network and no League
client. [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) has the full contracts.

## Features

| Feature | Status |
| --- | --- |
| Lock-in imports and optional ready check auto-accept | Implemented. A full client retest is pending. |
| Champion select | Builds, ban and pick suggestions, ally synergies, player cards and ARAM trades. Arena suggestions and builds have demo data only. |
| Builds | Blitz.gg, local statistics or overrides. Matchup, one-trick and pro builds are on the champion page only. |
| Champion pages, stats and tier lists | Includes counters, synergies, Arena item and augment statistics, and ARAM Mayhem augment tiers. |
| League Classic and articles | Mastery and rune calculators work. Articles use Riot's news feed. Guides appear only in demo mode. |
| Profile and match history | Ranks, LP history, champion pool, post-game summary and match details. |
| Summoner search | Requires a Riot API key. The profile shows rank and match errors alongside the data that loaded. |
| Live Game | Player cards, team damage and builds. Arena item tiers appear only in demo mode. |
| Overlays | Use Borderless or Windowed mode. Lane win rates and jungle routes are missing. Offer overlays are demo only. |
| Enemy spell cooldowns, ultimate cooldowns and automatic camp detection | Out of scope. Riftlight does not read game memory. |

[docs/FEATURES.md](docs/FEATURES.md) has the full list, with the data source
for each feature and the reasons for what is out of scope.

## Get started

### Install on Windows

Download `Riftlight-<version>-setup.exe` from the
[latest release](https://github.com/hideoneric/blitzgg-rust/releases/latest)
and run it. The installer needs no admin rights: it installs for your user
only, into `%LOCALAPPDATA%\Programs\Riftlight`, and adds a Start menu entry.
The installer is not code signed yet, so Windows SmartScreen may warn
before it starts; click "More info", then "Run anyway".

On the first start a short setup dialog asks for your region and which
imports and overlays to turn on. Every step can be skipped and changed later
in Settings. When a newer release is out, an "Update to <version>" button
appears in the title bar (turn this off in Settings, App, "Check for
updates"). It opens the release page, and running the new installer updates
Riftlight in place. Uninstall from Windows Settings, Apps;
your settings and cache stay in `%APPDATA%\riftlight` and
`%LOCALAPPDATA%\riftlight`.

### Run from source

You can try demo mode without League installed. Clone the repository first.

```sh
git clone https://github.com/hideoneric/blitzgg-rust riftlight
cd riftlight
```

In PowerShell, start a separate process to keep demo mode local to this run.

```powershell
powershell -NoProfile -Command '$env:RIFTLIGHT_DEMO = 1; cargo run --release'
```

In a POSIX shell, set the variable for just this command.

```sh
RIFTLIGHT_DEMO=1 cargo run --release
```

<details>
<summary><b>Requirements</b></summary>

<br>

- Rust 1.95 or newer (edition 2024). Install it with
  [rustup](https://rustup.rs).
- Windows: the MSVC toolchain (Visual Studio Build Tools with the "Desktop
  development with C++" workload) and the Windows 10 or 11 SDK. Release
  builds of gpui compile their shaders with the SDK's `fxc.exe`; set
  `GPUI_FXC_PATH` if gpui cannot find it.
- macOS: Xcode or the Xcode command line tools.
- Linux (development): a C compiler, a Vulkan driver, the Wayland and X11
  client libraries, xkbcommon and fontconfig. On Arch Linux:

  ```sh
  sudo pacman -S --needed base-devel vulkan-icd-loader vulkan-radeon \
      wayland libxkbcommon libxkbcommon-x11 libxcb fontconfig freetype2
  ```

- Riftlight embeds the Inter font, so it does not need to be installed.

Riftlight runs on Windows and macOS. Linux is only for debugging and rough
testing: League does not run there, so on Linux Riftlight is useful in demo
mode and for the parts that need no client (builds, tier lists, search).

CI builds and tests Riftlight on Ubuntu and Windows. From Linux, the
Windows build is checked with the `x86_64-pc-windows-gnu` target, and the
tests pass as Windows binaries under Wine (see "Developing on Linux"). The app itself
does not start under Wine, because Wine's DirectWrite lacks functions gpui
needs.

</details>

<details>
<summary><b>Build, run and test</b></summary>

<br>

```sh
cargo build --release
cargo run --release            # the app is the default workspace member
cargo run -p riftlight         # debug build
```

Development checks. All of them pass without network or a League client:

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

Tests that hit the real blitz.gg data API and Data Dragon are ignored by
default. Run them by hand with
`cargo test -p rl-blitz -- --ignored --nocapture`.

Logging uses `tracing`. Set `RUST_LOG`, for example
`RUST_LOG=debug,naga=warn,blade_graphics=warn cargo run -p riftlight`.
Release builds on Windows open no console, so send their logs to a file. In
`cmd`, from the install folder:
`set RUST_LOG=debug&& riftlight.exe > riftlight.log 2>&1`.

</details>

<details>
<summary><b>Demo mode</b></summary>

<br>

Demo mode uses synthetic players, matches and statistics. It needs no
League client, game or Riot API key. It still downloads game data and art
from Data Dragon and CommunityDragon, plus League Classic data from the
Blitz.gg CDN. Settings changes last only for the session.

```sh
RIFTLIGHT_DEMO=1 cargo run -p riftlight
RIFTLIGHT_DEMO=1 RIFTLIGHT_PAGE=live_game cargo run -p riftlight
RIFTLIGHT_DEMO=1 RIFTLIGHT_PAGE=post_game cargo run -p riftlight
```

| Variable | Effect |
| --- | --- |
| `RIFTLIGHT_DEMO=1` | Demo mode |
| `RIFTLIGHT_PAGE=<page>` | Start page, such as `home`, `match_detail`, `champ_select`, `live_game`, `post_game`, `overlays` or `settings`. [The demo module](crates/app/src/demo/mod.rs) lists all names in `StartPage::parse`. |
| `RIFTLIGHT_DEMO_STATE=in-game` | Show the return banner on another page, such as `home`. |
| `RIFTLIGHT_PAGE=onboarding` | The first-run setup dialog. `RIFTLIGHT_DEMO_STATE=setup-champ-select`, `setup-in-game` or `setup-search` opens it on a later step. |
| `RIFTLIGHT_DEMO_STATE=update` | Show the "Update to" button in the title bar. |
| `RIFTLIGHT_WINDOW_TITLE=<title>` | Sets the main window title. Each overlay window uses `<title> Overlay <Widget>`. |

`RIFTLIGHT_PAGE` and `RIFTLIGHT_WINDOW_TITLE` also work outside demo mode.

</details>

<details>
<summary><b>Riot API key</b></summary>

<br>

Summoner search and the local statistics crawler require your Riot API
key. A key also enables mastery lookups in champion select and backup
requests for the live roster, ranks and masteries. You can use imports,
your own profile and match history, timers and Blitz.gg builds without one.

To get a key:

1. Sign in at <https://developer.riotgames.com> with your Riot account.
2. Copy the development key from the dashboard. It expires every 24 hours.
3. For a key that does not expire, apply for a personal API key on the same
   site. Riot reviews each application.

Open **App Settings**, find **Riot API**, paste the key and choose your
region. Riftlight uses Credential Manager on Windows under
`riftlight://riot-api-key` and Keychain on macOS.
A key found in the settings file from an older version moves there at the
next start. When no keychain is available, the key stays in the settings
file in your user profile, and Settings says so. You can also set
`RIOT_API_KEY` in the environment. It wins over the saved key and is never
written to disk.

Riftlight starts with limits of 20 requests per second and 100 per two
minutes, then follows Riot's rate limit headers. A search requests the
account, profile, ranks and match list, then up to 20 individual matches.

</details>

<details>
<summary><b>Where builds come from</b></summary>

<br>

Under **League of Legends**, open **Settings** and find **Build Source**.
A champion's override file takes priority for imports.

- Blitz.gg (default). Riftlight reads the same public JSON endpoints the
  blitz.gg champion pages load (`data.v2.iesdev.com`). This is not an official
  or documented API, and it may change at any time. If a build request
  fails in champion select, Riftlight can use local statistics. The main
  stats and tier list tables require Blitz.gg data. Riftlight caches build
  responses in memory for two hours and sends `Riftlight/<version>` as its
  user agent. You can change the base URL in Settings.
- Local statistics. The crawler downloads ranked solo matches of Master,
  Grandmaster and Challenger players on your platform with your API key and
  aggregates them in a local SQLite database. In **App Settings**, find
  **Riot API** and turn on **Crawl ranked matches** or click **Start Now**.
- Overrides only.

A build override is a JSON file named after the Data Dragon champion id, in
the `builds` folder next to the settings file (see "Files on disk"), for
example `Ahri.json` or `MonkeyKing.json`. Every
field is optional. Riftlight checks the rune page before importing it.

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
  "skillMax": ["Q", "E", "W"]
}
```

</details>

<details>
<summary><b>Files on disk</b></summary>

<br>

| Contents | Windows path |
| --- | --- |
| Settings | `%APPDATA%\riftlight\Riftlight\config\settings.toml` |
| LP history | `%APPDATA%\riftlight\Riftlight\config\lp_history.json` |
| Build overrides | `%APPDATA%\riftlight\Riftlight\config\builds\` |
| Local statistics | `%APPDATA%\riftlight\Riftlight\data\stats.sqlite` |
| Game data and images | `%LOCALAPPDATA%\riftlight\Riftlight\cache\` |

On macOS the same files are in
`~/Library/Application Support/gg.riftlight.Riftlight/` and
`~/Library/Caches/gg.riftlight.Riftlight/`. On Linux they are in
`~/.config/riftlight`, `~/.local/share/riftlight` and `~/.cache/riftlight`.

</details>

<details>
<summary><b>Overlay</b></summary>

<br>

Set League to Borderless or Windowed and turn on **Enable overlays** in
**App Settings**. Under **League of Legends**, open **Overlays** to choose
widgets. Each widget has its own window and intercepts clicks inside it.

On Windows, Riftlight requests that widgets stay above the game without
taking keyboard focus. On macOS, widgets use the pop-up window level.
The Windows fix still needs verification over a running game.

</details>

<details>
<summary><b>macOS build</b></summary>

<br>

`.github/workflows/macos-build.yml` builds `Riftlight.app` for Intel Macs
(macOS 10.15 or newer) on GitHub. Open Actions, select "macOS build" and
click "Run workflow", then download the zip under the run's Artifacts. A
release tag also builds it and attaches the zip to the release (see
"Releases").

The app has only an ad-hoc signature, not an Apple Developer ID. On the
first start macOS refuses to open it. Open System Settings, Privacy &
Security, and click "Open Anyway", or run
`xattr -dr com.apple.quarantine /Applications/Riftlight.app` once. Each new
build has a new signature, so macOS may ask again before Riftlight reads the
API key from the Keychain.

</details>

<details>
<summary><b>Releases</b></summary>

<br>

`.github/workflows/release.yml` builds the Windows installer from
[`installer/riftlight.iss`](installer/riftlight.iss) with Inno Setup.

- Every push to `main` (a merged pull request) builds the installer and
  keeps it as the "Riftlight-windows" artifact of the run, to test before a
  release. Nothing is published.
- To publish a release, raise `version` under `[workspace.package]` in
  `Cargo.toml`, merge that to `main`, then push a matching tag:

  ```sh
  git tag v0.2.0
  git push origin v0.2.0
  ```

  The workflow checks that the tag equals the Cargo.toml version, builds the
  Windows installer and the macOS zip, and creates a GitHub release with
  both files and notes generated from the merged pull requests. Running
  apps see the new version at their next start.

To build the installer locally on Windows, install Inno Setup 6
(`winget install JRSoftware.InnoSetup`), then run:

```powershell
cargo build --release -p riftlight
& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" /DAppVersion=0.1.0 installer\riftlight.iss
```

The setup file lands in `dist\`. A machine-wide Inno Setup install lives in
`${env:ProgramFiles(x86)}\Inno Setup 6` instead.

</details>

<details>
<summary><b>Developing on Linux</b></summary>

<br>

The app runs on Linux in demo mode (`RIFTLIGHT_DEMO=1`). To check that the
workspace still builds and passes its tests on Windows, add the GNU Windows
target and the MinGW compiler, then run the tests under Wine:

```sh
rustup target add x86_64-pc-windows-gnu
sudo pacman -S --needed mingw-w64-gcc wine
cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu -- -D warnings
CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine \
  cargo test --workspace --target x86_64-pc-windows-gnu
```

Wine needs its prefix in a folder you own; set `WINEPREFIX` if the default
does not work. Only tests run under Wine, not the app.

</details>

## Project docs

| Document | Contents |
| --- | --- |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Crates, contracts, threading, settings, palette |
| [docs/DATA_SOURCES.md](docs/DATA_SOURCES.md) | Every endpoint, auth, rate limits, caching, failure behavior |
| [docs/FEATURES.md](docs/FEATURES.md) | Each Blitz feature and its Riftlight status |
| [docs/UI_REFERENCE.md](docs/UI_REFERENCE.md) | Layout spec for the views |
| [AGENTS.md](AGENTS.md) | Guide for coding agents and contributors |
| [HANDOFF.md](HANDOFF.md) | Current state, known bugs, next steps |

## Legal

Riftlight isn't endorsed by Riot Games and doesn't reflect the views or
opinions of Riot Games or anyone officially involved in producing or managing
Riot Games properties. Riot Games, and all associated properties are
trademarks or registered trademarks of Riot Games, Inc.

Blitz.gg and its name belong to their owners. Riftlight does not use
Blitz's name in its branding, and it does not include any Blitz code, assets
or data.

Riftlight does not read game memory, inject into the game or automate
gameplay. It uses the League client's local API, the Live Client Data API,
Data Dragon, CommunityDragon, Riot's news pages, the Riot API with your
own key and public Blitz.gg endpoints.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in the work by you, as defined in the Apache-2.0
license, shall be dual licensed as above, without any additional terms or
conditions.
