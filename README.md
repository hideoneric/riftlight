# Riftlight

Riftlight is a desktop companion for League of Legends, written in Rust with
the [gpui](https://gpui.rs) UI framework. It implements the feature set of the
Blitz.gg League app: it imports runes, items and summoner spells in champion
select, shows builds and tier lists, your profile and match history, a live
scoreboard and objective timers.

Riftlight is an independent project. It is not affiliated with or endorsed by
Blitz.gg or Riot Games. It uses its own name and logo. Its colors and the
look of its icons follow blitz.gg, by the project owner's choice; the icons
are Riftlight's own drawings, and Riot's position, rank, mode and objective
art loads at runtime from CommunityDragon.

> [!WARNING]
> Riftlight is early work. Nothing has been tested against a real League
> client or a running game yet. The screenshots below come from demo mode,
> which fills the app with invented data. See [HANDOFF.md](HANDOFF.md) for
> what is verified and what is not.

## Screenshots

All screenshots are from demo mode (`RIFTLIGHT_DEMO=1`). Player names, ranks
and numbers are invented. Champion art and champion, item, rune and spell
icons come from Riot's Data Dragon.

Profile: ranks, champion performance and recent matches.

![Profile page with ranked card, champion performance and match cards](docs/images/home.png)

Champion select: build variants, runes, items and skill order with
auto-import toggles, and both teams.

![Champion select build panel](docs/images/champ_select.png)

Tier list: champions by tier, role, win rate, pick rate and counters.

![Ranked tier list](docs/images/champions.png)

Champion page: stats, build variants, runes, items and skill order.

![Champion build page for Ahri mid](docs/images/champion_detail.png)

Live game: player cards for both teams, team damage and your build.

![Live game player cards and build panel](docs/images/live_game.png)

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
| In-game overlays (timers, benchmarks, loading screen, item difference, augments) | Partial: Wayland cannot keep them on top |
| Enemy spell and ultimate timers, automatic camp detection | Out of scope: needs game memory |

[docs/FEATURES.md](docs/FEATURES.md) has the full list, with the data source
for each feature and the reasons for what is out of scope.

## Requirements

- Rust 1.88 or newer (edition 2024). Install it with
  [rustup](https://rustup.rs).
- A C compiler. `rusqlite` (bundled SQLite) and `aws-lc-rs` (TLS) build C
  code.
- Linux: a Vulkan driver, the Wayland and X11 client libraries, xkbcommon and
  fontconfig. On Arch Linux:

  ```sh
  sudo pacman -S --needed base-devel vulkan-icd-loader vulkan-radeon \
      wayland libxkbcommon libxkbcommon-x11 libxcb fontconfig freetype2
  ```

  Use `vulkan-intel` or the NVIDIA driver instead of `vulkan-radeon` for
  other GPUs. Other distributions have the same libraries under their own
  package names.
- The Inter font is optional. Without it gpui falls back to a system font.

Riftlight has only been built and run on Arch Linux so far. gpui also
supports macOS and Windows, but nobody has built Riftlight there.

## Build and run

```sh
cargo build --release
cargo run --release            # the app is the default workspace member
cargo run -p riftlight         # debug build
```

Development checks, all of which pass without network or a League client:

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

Tests that hit the real blitz.gg data API and Data Dragon are ignored by
default. Run them by hand with `cargo test -p rl-blitz -- --ignored --nocapture`.

Logging uses `tracing`. Set `RUST_LOG`, for example
`RUST_LOG=debug,naga=warn,blade_graphics=warn cargo run -p riftlight`.

## Demo mode

Demo mode shows every page with invented data, without a League client, a game
or a Riot API key. The engine does not start, so the app talks to nothing but
Data Dragon (for icons, cached after the first run). Settings changes are not
saved.

```sh
RIFTLIGHT_DEMO=1 cargo run -p riftlight
RIFTLIGHT_DEMO=1 RIFTLIGHT_PAGE=live_game cargo run -p riftlight
```

| Variable | Effect |
| --- | --- |
| `RIFTLIGHT_DEMO=1` | Demo mode |
| `RIFTLIGHT_PAGE=<page>` | Start page: `home`, `champ_select`, `champions`, `champion_detail`, `live_game`, `search`, `settings`, or `overlay` (Live Game plus the overlay window) |
| `RIFTLIGHT_WINDOW_TITLE=<title>` | Main window title; the overlay window becomes "<title> Overlay" |

`RIFTLIGHT_PAGE` and `RIFTLIGHT_WINDOW_TITLE` also work outside demo mode.
There, `overlay` only opens the Live Game page; the overlay window follows the
setting.

## Riot API key

Riftlight needs your own Riot API key only for Summoner Search and for the
local statistics crawler. Everything else works without one: client
automation, your own profile and match history (from the League client), live
game data, and builds and tier lists from Blitz.gg.

To get a key:

1. Sign in at <https://developer.riotgames.com> with your Riot account.
2. Copy the development key from the dashboard. It expires every 24 hours.
3. For a key that does not expire, apply for a personal API key on the same
   site. Riot reviews each application.

Then paste the key in Settings, Riot API, and pick your region. You can also
set `RIOT_API_KEY` in the environment; it wins over the saved key and is never
written to disk. The settings file is created with mode `0600` because it may
hold the key.

With a development key, Riot allows 20 requests per second and 100 per two
minutes. A summoner search makes about 15 requests. The crawler stays inside
the limit by itself and needs many hours for a full ladder.

## Where builds come from

Settings, Data, Build source picks one of three sources. A build override file
always wins over all of them.

- Blitz.gg (default). Riftlight reads the same public JSON endpoints the
  blitz.gg champion pages load (`data.v2.iesdev.com`). This is not an official
  or documented API, and it may change or break at any time. When it fails,
  Riftlight falls back to local statistics and says why in the build label.
  Responses are cached in memory for 2 hours, requests identify themselves as
  `Riftlight/<version>`, and nothing from Blitz.gg is stored on disk or
  redistributed. The base URL is editable in Settings.
- Local statistics. The crawler downloads ranked solo matches of Master,
  Grandmaster and Challenger players on your platform with your API key and
  aggregates them in a local SQLite database. Turn it on in Settings, Data.
- Overrides only.

A build override is a JSON file named after the Data Dragon champion id, in
`~/.config/riftlight/builds/` on Linux (`Ahri.json`, `MonkeyKing.json`). Every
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

## Files

On Linux:

- `~/.config/riftlight/settings.toml`: settings
- `~/.config/riftlight/builds/`: build overrides
- `~/.local/share/riftlight/stats.sqlite`: local statistics
- `~/.cache/riftlight/`: Data Dragon data and images

## Linux and Wine

Riftlight is a native Linux app. It finds a League client running under Wine
by its process command line (`/proc/<pid>/cmdline`), or by the `lockfile` in
`$WINEPREFIX`, `~/Games/league-of-legends` (Lutris),
`$XDG_DATA_HOME/leagueoflegends` or `~/.wine`. The Live Client Data API on
port 2999 works the same way under Wine.

Riot's Vanguard anti-cheat has been required for League since 2024 and does
not run under Wine, so for most people the game no longer starts on Linux.
On Linux you can still use the parts that do not need the client: builds,
tier lists, summoner search and demo mode.

The overlay window asks to stay on top, which works on X11, macOS and
Windows. Wayland gives clients no way to stay on top or choose their position,
and tiling compositors tile the overlay like any window. The overlay uses the
app id `riftlight-overlay`, so you can add a compositor rule for it (floating,
position, size).

## Project docs

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): crates, contracts, threading,
  settings, palette
- [docs/DATA_SOURCES.md](docs/DATA_SOURCES.md): every endpoint, auth, rate
  limits, caching, failure behavior
- [docs/FEATURES.md](docs/FEATURES.md): Blitz feature to Riftlight status
- [docs/UI_REFERENCE.md](docs/UI_REFERENCE.md): layout spec for the views
- [AGENTS.md](AGENTS.md): guide for coding agents and contributors
- [HANDOFF.md](HANDOFF.md): current state, known bugs, next steps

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
API, Data Dragon, the Riot API with your own key, and the public blitz.gg
data endpoints.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in the work by you, as defined in the Apache-2.0
license, shall be dual licensed as above, without any additional terms or
conditions.
