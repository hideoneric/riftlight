# Agent guide

This file is for coding agents and human contributors. Read it before you
change code. Then read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) (crate
contracts, settings, palette, policies) and [HANDOFF.md](HANDOFF.md) (current
state, known bugs). For UI work also read
[docs/UI_REFERENCE.md](docs/UI_REFERENCE.md).

Riftlight is a League of Legends companion app for the desktop, written in
Rust (edition 2024, Rust 1.95+) with gpui 0.2.2. It imports runes, items and
summoner spells in champion select and shows builds, tier lists, profiles,
match history and live game data.

Platforms (owner's rule, 2026-11-25): Riftlight is built for and used on
Windows and macOS. Linux is only for debugging and rough testing, because
League does not run there. Write all code for all three platforms, never for
Linux only. Prefer cross-platform APIs (gpui's credentials API, for example).
Where platform code is needed, write the Windows and macOS paths, and check
them against gpui's backends (`src/platform/windows/`, `src/platform/mac/`).
Fixes that only help Linux players (compositor rules, Wine) are not worth
making. Check that the workspace still builds and tests for Windows (see
"Commands"). macOS cannot be checked from Linux, so say so when you touch
macOS code.

## Hard rules

- Never read game memory, inject into the game, or automate gameplay. Only use
  the sources in [docs/DATA_SOURCES.md](docs/DATA_SOURCES.md).
- Never commit an API key. Keys come from Settings or `RIOT_API_KEY`. Keep
  `ApiKey`'s redacted `Debug`, and never log a key or the LCU token.
- Never commit screenshots of Blitz, Blitz data, or anything copied from
  blitz.gg responses. Test fixtures are synthetic. The Blitz reference
  screenshots live outside the repo and stay there.
- Keep Riftlight's own name and logo. The color palette and the look of the
  icons follow the reference screenshots (owner's choice, 2026-11-24): UI
  icons are our own SVGs drawn to match the reference shapes, never files
  taken from Blitz, and never Blitz's logo or bolt.
- No `unwrap()` or `expect()` on external data (network, files, the League
  client, the game). Tests may use them.
- Do not commit unless the owner asks. Commit with the repository's
  configured Git identity and add no agent attribution (no
  `Co-Authored-By` or "Generated with" lines).
- Keep changes simple. No speculative abstractions, no new dependencies
  without a reason.

## Repo map

```
Cargo.toml              workspace, shared dependency versions, xattr patch
crates/lcu/             rl-lcu: League client discovery, REST, WebSocket, models
crates/ddragon/         rl-ddragon: Data Dragon static data and image cache
crates/riot-api/        rl-riot-api: Riot Web API, rate limiter, routing, DTOs
crates/live-client/     rl-live-client: Live Client Data API, objective timers
crates/stats/           rl-stats: SQLite store, aggregation, tier lists, crawler, overrides
crates/blitz/           rl-blitz: blitz.gg data API client and build decoder
crates/engine/          rl-engine: settings, build sources, import planner, runtime actor
crates/bench/           rl-bench: speed and resource benchmarks, run by hand
crates/app/             riftlight: gpui binary
  src/main.rs           startup, env vars, window
  src/state.rs          AppState entity, Commands, EngineBridge
  src/app_view.rs       root view: title bar, nav row and menus, page, toasts
  src/views/            one file per page, plus build_widget, match_row, overlay
  src/components.rs     shared UI pieces; components/text_input.rs
  src/theme.rs          colors, sizes, type scale (tested against the docs)
  src/demo/             demo mode fixtures and stand-in backend
  src/format.rs         number, percent and platform formatting
  src/overlay.rs        overlay window open and close
  src/overlay/mouse.rs  lets clicks on the overlays through to the game
  src/game_focus.rs     hides the overlays while the game is not in front
  src/offer_reader.rs   reads the offered augments and items from the screen
  src/cs_reader.rs      reads the player's creep score from the screen
  src/ult_reader.rs     reads the allies' ultimate cooldowns from the screen
  src/scoreboard.rs     knows when League's scoreboard is open
  src/sized_image.rs    images decoded at the size they are drawn
  src/window_image.rs   copies a part of the app's window for the Share button
  assets/icons/         Riftlight's own SVG icons
  assets/fonts/         Inter 4.1 (OFL), embedded
vendor/xattr/           patched gpui dependency (see below)
vendor/gpui/            gpui 0.2.2 with a Windows idle CPU fix, wheel scrolling and a text cache fix (see below)
docs/                   ARCHITECTURE, UI_REFERENCE, FEATURES, DATA_SOURCES, images/
installer/riftlight.iss Inno Setup script for the Windows installer
scripts/ci-timings.sh   median job and wall times of recent Actions runs (needs gh)
.github/workflows/      ci.yml; release.yml (installer on main, release on v* tags);
                        macos-build.yml (run by hand or by release.yml)
```

Each crate has `src/lib.rs` (or `main.rs`) with a module doc that explains it.
Tests live in `crates/<name>/tests/`, fixtures in `tests/fixtures/`.

## Crate responsibilities and dependency rules

- `rl-lcu`, `rl-ddragon`, `rl-riot-api`, `rl-live-client` and `rl-blitz` are
  leaf crates. They depend on no other Riftlight crate. `rl-blitz` takes Data
  Dragon data as plain `StaticRefs` instead of depending on `rl-ddragon`.
- `rl-stats` depends on `rl-riot-api` (DTOs, crawler) and `rl-ddragon` (item
  classification).
- `rl-engine` depends on all library crates and re-exports them
  (`rl_engine::lcu`, `ddragon`, `riot_api`, `live_client`, `stats`, `blitz`).
- `riftlight` depends only on `rl-engine`. Reach the other crates through the
  re-exports.
- No library crate depends on gpui. Game, network and data logic must be
  testable without a window.
- Pure decision logic goes in pure functions with tests: `planner.rs`,
  `builds.rs`, `rl-live-client::timers`, `rl-blitz::decode`. The runtime only
  wires them up.

## Threading model

- gpui owns the main thread. The engine runs a tokio runtime on its own thread
  (`Engine::start`). They talk over two `async_channel`s: `Command` from UI to
  engine and `EngineEvent` from engine to UI.
- In the engine, one actor (`Actor` in `runtime.rs`) owns all state. Helper
  tasks never touch it; they send an `Internal` message back. Blocking work
  (SQLite, process scan, file reads) goes in `spawn_blocking`.
- In the app, `EngineBridge` applies events to the `AppState` entity. Views
  read `AppState` in `render` and send commands. Never call `block_on`, never
  use tokio, and never do I/O in the UI. The only UI timer is the one-second
  ticker in `AppState`, apart from the loops that run during a game:
  `offer_reader.rs`, `cs_reader.rs`, `ult_reader.rs`, `scoreboard.rs`,
  `overlay/mouse.rs`, and on macOS `game_focus.rs`.
- Demo mode replaces the engine with `demo::start_backend`, which speaks the
  same channels.

## Commands

```sh
cargo build --workspace
cargo test --workspace                       # no network, no League client needed
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all                              # or: rustfmt <file> --edition 2024
cargo run -p riftlight                       # the app
RIFTLIGHT_DEMO=1 cargo run -p riftlight      # demo mode
cargo test -p rl-blitz -- --ignored --nocapture   # live blitz.gg checks, by hand only
cargo build --release -p rl-bench -p riftlight     # then, from target/release:
rl-bench discover [runs]                     # cost of one League Client scan
rl-bench app [seconds] [--demo] [--page <p>] # app CPU, RSS and private memory over a window
ZED_MEASUREMENTS=1 cargo run -p riftlight    # prints every frame's duration

# Windows build and tests from Linux (README, "Developing on Linux")
cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu -- -D warnings
CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine WINEPREFIX=/tmp/<you>/wine \
  cargo test --workspace --target x86_64-pc-windows-gnu
```

Run the benchmarks before and after a change that may affect speed, on
the same machine, one at a time.

Use `-p <crate>` to check one crate. Before you finish, the crates you touched
must pass build, test and clippy with `-D warnings`, and the files you changed
must be formatted.

CI (`.github/workflows/ci.yml`) runs on every pull request and every push
to `main`: `cargo fmt --all --check`; build and test, and clippy with
`-D warnings`, on Linux and Windows; `cargo doc` with `-D warnings` on
Linux; and `cargo check` on the `rust-version` from Cargo.toml. CI builds
without optimization or debug info. When a dependency update needs a newer
Rust, raise `rust-version` (here, in Cargo.toml and in README.md).

## Demo mode and screenshots

`RIFTLIGHT_DEMO=1` starts the app without the engine and fills every page with
invented data from `crates/app/src/demo/` (`mod.rs` plus one file per area).
`RIFTLIGHT_WINDOW_TITLE` sets the window title. Other variables pick what the
window shows, since nothing can be clicked in a scripted run:

- `RIFTLIGHT_PAGE`: the start page or dialog. `StartPage::from_env` in
  `demo/mod.rs` lists every name, for example `home`, `search`,
  `champ_select`, `live_game`, `post_game`, `champion_build_ranked`,
  `tier_list_arena`, `match_detail_graphs`, `settings_league`, `overlays`, and
  `overlay_scene_<widget>` (the in-game overlay over a stand-in game screen,
  in a second window titled "<title> Scene"), and `onboarding` (the
  first-run setup dialog).
- `RIFTLIGHT_DEMO_STATE`: a state that needs a click, such as an open menu
  (`menu-champions`, `menu-game-switcher`, `profiles`), a champ select stage
  (`bans`, `picks`, `builds`, `lock-in`, `aram-pick`, `arena-hover`, ...),
  or a match detail view (`combat`, `graph-gold`, `rank-menu`, ...). Each
  area reads it in its own demo file. `in-game` puts the client in a game
  on any start page, which shows the "Live Game" banner; without it only
  the live game and overlay pages (or no `RIFTLIGHT_PAGE`) are in game.
  `offline` closes the client, so `home` shows the last account's saved
  profile.
  `setup-champ-select`, `setup-in-game` and `setup-search` open the setup
  dialog on a later step, `update` shows the title bar's update
  button, and `update-downloading` shows it mid-download.
- `RIFTLIGHT_DEMO_SCROLL=<px>`: shows a page or the settings dialog as if
  scrolled down by that many pixels.
- `RIFTLIGHT_DEMO_MATCH`: the game a `match_detail*` page opens, and the
  game `post_game` shows as match details (see `demo/profile.rs`).
- `RIFTLIGHT_DEMO_PARTS`: `loading`, `error` or `empty` states of the
  champion page (see `demo/champion.rs`).

Screenshot recipe. Run the app under X11 (Xwayland) so ImageMagick can grab
the window, with a unique title so parallel agents do not capture each other's
windows:

```sh
mkdir -p /tmp/rl-shots
WAYLAND_DISPLAY= RIFTLIGHT_WINDOW_TITLE=rl-shot-$$ RIFTLIGHT_DEMO=1 \
  RIFTLIGHT_PAGE=home timeout 20 cargo run -q -p riftlight &
sleep 8
import -window rl-shot-$$ /tmp/rl-shots/home.png
```

Then look at the image. On the owner's machine the compositor is niri, which
tiles the window to its own size. For a fixed 1600x1000 shot, float that one
window by id first (never act on the focused window, which may be the user's):

```sh
id=$(niri msg -j windows | jq -r '.[] | select(.title == "rl-shot-'$$'") | .id')
niri msg action toggle-window-floating --id "$id"
niri msg action set-window-width --id "$id" 1600
niri msg action set-window-height --id "$id" 1000
```

Do not use `pkill -f target/debug/riftlight`; it kills other agents' windows.
Kill your own process id instead. There is no `xdotool` on the owner's
machine, so clicks cannot be scripted.

Screenshots that go into the repo (`docs/images/`) must come from demo mode
and show only Riftlight's UI. Check each image before adding it.

## Conventions

- Errors: each library crate has an `error.rs` with a `thiserror` enum and a
  `Result` alias. The engine turns every failure into an
  `EngineEvent::Notification` (toast) or a log line and keeps running.
  Messages for users are plain sentences ("Could not write the rune page:
  ..."), not debug output.
- Logging: `tracing`. `warn` for failures the user may care about, `debug`
  for expected noise (client not running, game not loaded), `trace` for
  every request. The default filter is
  `info,naga=warn,blade_graphics=warn`; override with `RUST_LOG`.
- Serde: be tolerant of what external sources send. Use
  `#[serde(rename_all = "camelCase")]` and `#[serde(default)]` on fields that
  may be missing, ignore unknown fields, and add an `Unknown(String)`
  variant to enums that the source may extend (see `GameflowPhase`). Every
  `Settings` field has a default, so old settings files keep loading.
- Tests: `cargo test --workspace` must pass with no network and no League
  client. Test network code against a small local HTTP server (see
  `crates/blitz/tests/common/mod.rs`, `crates/ddragon/tests/common/mod.rs`).
  Mark tests that need the real network `#[ignore = "..."]` and say what they
  hit.
- Fixtures: synthetic only. Invent names, PUUIDs and numbers. Data Dragon
  fixtures may be trimmed copies of Riot's public static data. Never commit
  real Blitz responses or real player data.
- Docs: public items get doc comments. When you change a contract in
  ARCHITECTURE.md (signature, event, command, setting), update the file in the
  same change. New endpoints also go in DATA_SOURCES.md.
- Prose (docs, comments, commit messages): plain words, short sentences,
  sentence-case headings, no em dashes.

## How to add an LCU endpoint

1. Add the payload struct to `crates/lcu/src/models.rs` with
   `rename_all = "camelCase"` and `#[serde(default)]` on optional fields.
2. Add a typed helper to `LcuClient` in `crates/lcu/src/client.rs` on top of
   `get`, `get_opt` (404 gives `None`), `post`, `put`, `patch` or `delete`.
3. Check the path and payload against the LCU schema (for example the
   community mirror at <https://www.mingweisamuel.com/lcu-schema/>). Nothing
   can be tested against a real client in CI.
4. Add a synthetic fixture to `crates/lcu/tests/fixtures/` and a parse test to
   `crates/lcu/tests/models.rs`.
5. If the engine should react to changes of the resource, add its URI to the
   `uri` module and `uri::WATCHED` in `crates/engine/src/runtime.rs` and
   handle it in `Actor::handle_lcu_event`.
6. Document it in ARCHITECTURE.md (rl-lcu helpers) and DATA_SOURCES.md.

## How to add an engine command and event

1. Add the variant to `Command` or `EngineEvent` in
   `crates/engine/src/events.rs`, with a doc comment. Payloads must be
   `Clone + Debug`; wrap large, frequent ones in `Arc` or `Box`.
2. Handle the command in `Actor::handle_command` (`runtime.rs`). If it needs
   I/O, spawn a task that sends its result back as an `Internal` message or
   sends the event directly through `Events`. Answer on failure too, so the
   UI never waits forever.
3. Apply the event in `AppState::apply` (`crates/app/src/state.rs`). Both
   matches are exhaustive, so the compiler lists what you missed.
4. Handle the command in the demo backend in `crates/app/src/demo/mod.rs` (also
   exhaustive), and add demo data if a page shows the event.
5. Update the `Command` and `EngineEvent` lists in ARCHITECTURE.md.

If the answer can arrive out of order (requests run in parallel), make sure
the app can tell which request it answers. `ChampionState::answers_selection`
and `lookup_answer` in `state.rs` show the two patterns in use.

## How to add a view

1. Create `crates/app/src/views/<name>.rs` with a struct that has
   `new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self`, observes the
   state, and implements `Render`. Follow the rules at the top of
   `views/mod.rs` (reading state, commands, images, element ids, timers).
2. In `views/mod.rs`: add `pub mod <name>;`, a `Page` variant (with a `Copy`
   sub-route if the page has tabs), and the entity in `Pages` (field, `new`,
   `view`). Read the sub-route with `state.route(..)`, not `state.page` (see
   rule 9 at the top of `views/mod.rs`). If it belongs in the nav row, add it
   to `NAV` in `app_view.rs`, as an entry or as a row of an entry's menu.
3. If it needs icons: an original SVG in `crates/app/assets/icons/`, a
   constant in `assets::icons` and an entry in `FILES` in `assets.rs`.
4. Add the page to `StartPage::from_env` in `demo/mod.rs`, give it demo data, and
   take a screenshot with the recipe above.
5. Use `theme` constants and `components` for everything visual. Add a
   component to `components.rs` only when two pages need it.

## How to add a setting

1. Add the field to `Settings` in `crates/engine/src/settings.rs` with a doc
   comment and a value in `impl Default`. The struct has `#[serde(default)]`,
   so old files still load. Add a helper method if the raw value needs
   cleaning (see `page_prefix`, `blitz_url`, `accept_delay`).
2. If changing it must change engine behavior right away, handle that in
   `Actor::update_settings` (`runtime.rs`).
3. Add a round-trip or old-file test to `crates/engine/tests/settings.rs`.
4. Add the control to the right section of `crates/app/src/views/settings/`
   and change it through `AppState::update_settings`.
5. Add it to the settings table in ARCHITECTURE.md.

## gpui 0.2.2 notes

Read the real source in
`~/.cargo/registry/src/index.crates.io-*/gpui-0.2.2/` (`src/` and `examples/`)
instead of guessing the API. These quirks are handled in this code base:

- `truncate()` clips text without drawing an ellipsis. Use
  `components::truncate_chars`, or widen or wrap the element.
- There is no text shadow and no letter spacing, so the overlay's text
  outline (`theme::OVERLAY_TEXT_SHADOW`) is not applied.
- There is no text input widget. `components/text_input.rs` is adapted from
  `examples/input.rs`; `text_input::bind_keys` must run once at startup. Its
  height is fixed at 36px.
- Wayland ignores `TitlebarOptions::title`. `main.rs` calls
  `window.set_window_title` as well.
- `WindowKind::PopUp` does not keep a window above the game. On Windows it
  only sets `WS_EX_TOOLWINDOW`, and `overlay::keep_on_top` adds
  `WS_EX_TOPMOST` and `WS_EX_NOACTIVATE`. On macOS it uses window level
  101, but League's borderless window is at 1000, so `keep_on_top` raises
  the level above the game's.
- gpui's app does not start under Wine, and debug builds load shaders from
  the gpui source folder, so the Windows build is checked with tests only.
- Updating an entity during `render` notifies its observers and re-renders.
  Pages that need to request data while rendering wrap the update in
  `cx.defer` (see `ensure_tier_lists` in `champions.rs`).
- Scrolling, hover and click handlers need a stateful element: give it an
  `.id(...)`. Ids must be unique within a page.
- Menus and dropdowns render with `deferred(...)` so they paint above later
  siblings, and call `.occlude()` so clicks do not reach what is under them.
  Inside a page use `components::page_popup(...)`: gpui paints deferred
  elements even when their parent is not painted, and `page_popup` draws
  nothing while the page is laid out hidden.
- `svg().path(..)` loads through the `AssetSource` passed to
  `Application::with_assets` (`assets.rs`). `img(path)` loads files from disk
  (Data Dragon images in the cache).
- Inter's `tnum` feature also widens the hyphen. Apply tabular figures only
  to number cells with `components::tabular`, never to whole windows.
- Inter (four weights, OFL) is embedded from `assets/fonts/` and registered
  at startup by `assets::load_fonts`. Without it Windows fell back to Segoe
  UI, which has no medium weight and spaces text differently.
- The GPU crates log every shader at info level; the default log filter sets
  `naga` and `blade_graphics` to `warn`.
- `AppState` image helpers run inside `render`, which only has `&self`, so
  the set of requested images is a `RefCell`.
- `img(path)` decodes a file at its full size and keeps the pixels in RAM
  and in a GPU texture, however small it is drawn. Draw files with
  `sized_image::sized_img(path)` instead; it decodes PNG and JPEG files at
  the size gpui lays the element out at, so the GPU draws them pixel for
  pixel. An image decoded even one pixel larger or smaller than it is
  drawn looks blurred, because the GPU resamples it at a ratio near 1.

## The xattr patch

gpui 0.2.2 depends on `xattr` 0.2.3 (through `gpui_http_client` and
`zed-async-tar`), which uses `libc::ENOATTR`. Current `libc` releases removed
that constant on Linux, so the crate no longer builds. `vendor/xattr/` is
xattr 0.2.3 with one change in `src/sys/mod.rs`: it uses `libc::ENODATA` on
Linux and Android, which `ENOATTR` always aliased there. The root
`Cargo.toml` applies it with `[patch.crates-io]`. Remove both once gpui
depends on a fixed xattr release. Details: `vendor/xattr/PATCHED.md`.

## The gpui patch

On Windows, gpui 0.2.2 redraws every window on every vblank, which kept an
idle window at about 1% of a core. `vendor/gpui/` is gpui 0.2.2 (without
its examples and tests) where windows ask the vsync thread for frames and
the thread sleeps otherwise. It also makes wheel scrolling work like a
browser in every scroll area (`src/elements/div.rs`): steps ease out,
inner lists and the page never scroll together, and quick steps stay on
one area. Its text layout cache keeps shaped lines beyond the previous
frame, so a page that comes back is not shaped again. Centered lines leave
the space at a wrap point out of their width. `DispatchEventResult` is
public, so the overlays can call `Window::dispatch_event`. Each change is
marked "Riftlight patch". The
compiler warns twice about `f32` fallback in `vendor/gpui/src/taffy.rs`;
that is upstream code, left as it is. Details and how to update:
`vendor/gpui/PATCHED.md`.

## UI rules

- Colors: only the tokens in `crates/app/src/theme.rs`, which equal the
  palette in ARCHITECTURE.md and the extra tokens in UI_REFERENCE.md.
  Tests in `theme.rs` parse both docs, so a table row in either file that
  pairs a backticked token name with a `#hex` value must name a real theme
  token.
- Layout: follow docs/UI_REFERENCE.md for sizes, order and states. Every page
  starts with a `PageHeader` or its own header row; the top bar has no page
  title.
- Every page needs a loading state (skeletons at final sizes), an empty state
  and an error state where a request can fail. Build skeletons from
  `components::skeleton`, or wrap a whole skeleton body in
  `components::delayed`: both stay invisible for 150 ms, so a cached answer
  does not flash gray blocks. They also tell the root view that the page is
  still loading: a new page stays hidden, with the old one on screen, until it
  shows no skeletons and no images are on their way (at most 100 ms, then it
  shows with its skeletons). Build a skeleton only when it is drawn: one
  built and then dropped still counts, and keeps the page waiting. A tab
  switch within a page waits the same way, so a view's `render` runs twice
  while it waits; skip tab-change resets when
  `components::drawing_hidden()` is true. The root view keeps the decoded
  images of the last four pages, so going back draws them at once.
- Icons: our own SVGs in `assets/icons/`, drawn to match the reference
  screenshots. Riot art (position icons, ranked crests, mode icons,
  objectives, the League emblem) loads at runtime from Data Dragon or
  CommunityDragon (`game_art.rs`) and is never committed; the drawn SVG is
  the fallback until the file is on disk.
- Never commit Blitz screenshots or Blitz data, including into
  `docs/images/`.
