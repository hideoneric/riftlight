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
the [gpui](https://gpui.rs) UI framework. It covers the feature set of the
Blitz.gg League app. It imports runes, items and summoner spells in champion
select, and shows builds, tier lists, your profile and match history, live
player cards and objective timers.

Riftlight is an independent project, not affiliated with or endorsed by
Blitz.gg or Riot Games. It has its own name and logo. Its colors and the look
of its icons follow blitz.gg, by the project owner's choice. The icons are
Riftlight's own drawings, and Riot's position, rank, mode and objective art
loads at runtime from CommunityDragon.

> [!WARNING]
> Riftlight is early work. It has been tried with a real League client and
> game only once, by the owner. Every image on this page comes from demo mode,
> which fills the app with invented players and numbers. See
> [HANDOFF.md](HANDOFF.md) for what is verified and what is not.

## A quick tour

<div align="center">
<img src="docs/images/readme/tour.webp" width="100%" alt="Animated tour of ten Riftlight pages: profile, match details, champion select, champion builds, counters, tier lists, champion stats, live game, Arena augments and overlays">
<br>
<sub>Ten pages in 26 seconds. All data is invented by demo mode. Champion, item, rune and spell art comes from Riot's Data Dragon.</sub>
</div>

<br>

## Act I: Champion select

<img src="docs/images/readme/act-1.svg" width="100%" alt="Act I, champion select. An animation shows the rune page, item set and summoner spells importing one after another after lock-in.">

When you lock in, Riftlight writes your rune page, item set and summoner
spells through the League client's local API. You choose which of the three
it touches, and an "Import now" button works on a hovered champion too.

- Build variants (AP, burst, poke and so on) with games played and win rate.
- Runes, starting items, build order, situational items and the ability max
  order, each with its own auto-import toggle.
- Flash goes on the key you pick, D or F.
- Ban and pick suggestions, both teams' player cards, and ARAM and Arena
  layouts.
- Auto-accept for the ready check, off by default, with a delay of 0 to 8
  seconds.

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

Once the game loads, Riftlight reads Riot's Live Client Data API on
`localhost:2999`. It never reads game memory and never touches the game
process.

- Player cards for all ten players, with rank, mastery and team damage split
  into AD, AP and true damage.
- A live scoreboard with items, CS, KDA and gold difference.
- Timers for dragon, baron, herald, voidgrubs, Atakhan and inhibitors. Jungle
  camps are manual: you click when a camp dies.
- Overlays for objective notifications, benchmarks, jungle pathing, skill
  order, item value difference and augments.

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

- Your profile: ranks for every queue, LP history, champion performance and
  your champion pool.
- Every match opens into a detail page with a performance analysis, the
  scoreboard, stats, a timeline, graphs and win probability.
- Summoner search finds any player by Riot ID (needs your own Riot API key).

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
| `riftlight` | The gpui app, its pages, the overlay and demo mode |

No library crate depends on gpui, so game, network and data logic is tested
without a window. `cargo test --workspace` needs no network and no League
client. [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) has the full contracts.

## Features

| Feature | Status |
| --- | --- |
| Auto-import of runes, item sets and summoner spells on lock-in | Built, not tested with a real client |
| Auto-accept ready check (optional, with delay) | Built, not tested with a real client |
| Champion select: builds, ban and pick suggestions, player cards, ARAM and Arena layouts | Built, ban button is a hint only |
| Builds from Blitz.gg, local statistics, or your own override files | Built |
| Tier lists, champion stats tables, champion pages (builds, ARAM, Arena, pro builds, one tricks, counters, synergies, abilities) | Built |
| League Classic, augment tier lists, articles | Built |
| Profile: ranks, matches, LP history, champion pool; match details with stats, timeline, graphs and analysis | Built, not tested with a real client |
| Summoner search by Riot ID | Built, needs your Riot API key |
| Live game scoreboard and player cards | Built, not tested with a running game |
| Objective timers, manual jungle camp timers | Built, not tested with a running game |
| In-game overlays (timers, benchmarks, loading screen, item difference, augments) | Built, not tested with a running game; the game must run Borderless or Windowed |
| Enemy spell and ultimate timers, automatic camp detection | Out of scope: needs game memory |

[docs/FEATURES.md](docs/FEATURES.md) has the full list, with the data source
for each feature and the reasons for what is out of scope.

## Get started

Try it without League installed. Demo mode fills every page with invented
data and starts no engine:

```sh
git clone https://github.com/hideoneric/blitzgg-rust riftlight
cd riftlight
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

</details>

<details>
<summary><b>Demo mode</b></summary>

<br>

Demo mode shows every page with invented data, without a League client, a game
or a Riot API key. The engine does not start, so the app talks to nothing but
Data Dragon and CommunityDragon (for art, cached after the first run).
Settings changes are not saved.

```sh
RIFTLIGHT_DEMO=1 cargo run -p riftlight
RIFTLIGHT_DEMO=1 RIFTLIGHT_PAGE=live_game cargo run -p riftlight
```

| Variable | Effect |
| --- | --- |
| `RIFTLIGHT_DEMO=1` | Demo mode |
| `RIFTLIGHT_PAGE=<page>` | Start page, for example `home`, `match_detail`, `champ_select`, `champion_detail`, `champion_counters`, `tier_list`, `champion_stats`, `augments_arena`, `live_game`, `overlays`, `settings` or `overlay`. `StartPage::parse` in `crates/app/src/demo/mod.rs` lists them all |
| `RIFTLIGHT_WINDOW_TITLE=<title>` | Main window title; the overlay window becomes "<title> Overlay" |

`RIFTLIGHT_PAGE` and `RIFTLIGHT_WINDOW_TITLE` also work outside demo mode.

</details>

<details>
<summary><b>Riot API key</b></summary>

<br>

Riftlight needs your own Riot API key only for Summoner Search and for the
local statistics crawler. Everything else works without one: client
automation, your own profile and match history (from the League client), live
game data, and builds and tier lists from Blitz.gg.

To get a key:

1. Sign in at <https://developer.riotgames.com> with your Riot account.
2. Copy the development key from the dashboard. It expires every 24 hours.
3. For a key that does not expire, apply for a personal API key on the same
   site. Riot reviews each application.

Then paste the key in Settings, Riot API, and pick your region. Riftlight
stores it in the system keychain: the Credential Manager on Windows (a
generic credential named `riftlight://riot-api-key`), the Keychain on macOS.
A key found in the settings file from an older version moves there at the
next start. When no keychain is available, the key stays in the settings
file in your user profile, and Settings says so. You can also set
`RIOT_API_KEY` in the environment. It wins over the saved key and is never
written to disk.

With a development key, Riot allows 20 requests per second and 100 per two
minutes. A summoner search makes about 15 requests. The crawler stays inside
the limit by itself and needs many hours for a full ladder.

</details>

<details>
<summary><b>Where builds come from</b></summary>

<br>

Settings, Data, Build source picks one of three sources. A build override file
always wins over all of them.

- Blitz.gg (default). Riftlight reads the same public JSON endpoints the
  blitz.gg champion pages load (`data.v2.iesdev.com`). This is not an official
  or documented API, and it may change or break at any time. When it fails,
  Riftlight falls back to local statistics and says why in the build label.
  Riftlight caches responses in memory for 2 hours, sends `Riftlight/<version>`
  as its user agent, and never stores or redistributes Blitz.gg data. The
  base URL is editable in Settings.
- Local statistics. The crawler downloads ranked solo matches of Master,
  Grandmaster and Challenger players on your platform with your API key and
  aggregates them in a local SQLite database. Turn it on in Settings, Data.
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

On Windows:

- `%APPDATA%\riftlight\Riftlight\config\settings.toml`: settings
- `%APPDATA%\riftlight\Riftlight\config\builds\`: build overrides
- `%APPDATA%\riftlight\Riftlight\data\stats.sqlite`: local statistics
- `%LOCALAPPDATA%\riftlight\Riftlight\cache\`: Data Dragon data and images

On macOS the same files are in
`~/Library/Application Support/gg.riftlight.Riftlight/` and
`~/Library/Caches/gg.riftlight.Riftlight/`. On Linux they are in
`~/.config/riftlight`, `~/.local/share/riftlight` and `~/.cache/riftlight`.

</details>

<details>
<summary><b>Overlay</b></summary>

<br>

Set League's window mode to Borderless or Windowed. No window can draw over
exclusive fullscreen. Each overlay widget is its own small window, kept
above the game (`WS_EX_TOPMOST` on Windows, the pop-up window level on
macOS). Clicking a widget does not take keyboard focus from the game. A
widget takes the clicks inside its own bounds, so the game under it is not
clickable there.

</details>

<details>
<summary><b>macOS build</b></summary>

<br>

`.github/workflows/macos-build.yml` builds `Riftlight.app` for Intel Macs
(macOS 10.15 or newer) on GitHub. Start it under Actions, "macOS build",
"Run workflow" (the workflow has to be on `main` for that button), or push a
`v*` tag. The zip is under the run's Artifacts.

The app has only an ad-hoc signature, not an Apple Developer ID. On the
first start macOS refuses to open it. Open System Settings, Privacy &
Security, and click "Open Anyway", or run
`xattr -dr com.apple.quarantine /Applications/Riftlight.app` once. Each new
build has a new signature, so macOS may ask again before Riftlight reads the
API key from the Keychain.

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
gameplay. It only uses the League client's local API, the Live Client Data
API, Data Dragon, CommunityDragon, the Riot API with your own key, and the
public blitz.gg data endpoints.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in the work by you, as defined in the Apache-2.0
license, shall be dual licensed as above, without any additional terms or
conditions.
