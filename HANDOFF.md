# Handoff

Status as of 2026-11-25.

The UI was rebuilt to match the owner's 130 reference screenshots of the
Blitz.gg app (`/home/pepe/Pictures/blitz-gg-screenshots/`, outside the repo).
Every page in those screenshots now exists in Riftlight: profile with LP
history and champion pool, match details (overview, stats, timeline, graphs,
win probability, analysis), champion pages with every tab, champion stats
tables, tier lists, League Classic, augment tier lists, articles, champ
select, live game, the overlay widgets, and the settings and overlays
dialogs. Each page was compared with its reference at 1:1 pixels in demo
mode and fixed until the remaining differences were things that must not or
cannot be copied (see "Known bugs and limitations").

The most important fact for the next person: **most client and game code
has been tried only once, by the owner, on 2026-11-25.** That first run with
a real client and game found the 14 issues listed under "First test run".
Everything else is checked only with synthetic fixtures, local test servers
and the LCU schema.

## First test run (2026-11-25)

The owner's report and what changed (branch `fix-first-test-run-issues`):

- Names and champion portraits in champ select, the live game and the post
  game page open the player's profile (when the Riot ID is known) or the
  champion page.
- Wheel scrolling animates over 140 ms instead of jumping three lines, and
  a page change keeps the scroll offset per page in the back and forward
  history.
- Champ select: the keystone chips and spell rows of the build card are
  clickable and import the chosen rune page or spell pair.
- The nav row shows a green "Live Game", "Champ Select" or "Post Game" entry
  while one of those is going on, so the page can be reopened.
- The Riot API key moves to the system keychain (`keychain.rs`, setting
  `api_key_in_keychain`). The file keeps it only when no keychain works.
- Tier list and champion stats headers keep their height while loading, so the
  page no longer jumps when data arrives. Skeletons and image placeholders
  stay invisible for 150 ms and then fade in, so a cached answer (about 60 ms)
  no longer flashes gray blocks and initials. A new page renders hidden while
  the old one stays on screen, and switches once it shows no skeletons or
  loading images, or after two seconds (a thin accent bar shows the wait after
  150 ms). Tab switches within a page wait the same way.
- The own profile no longer loads forever when the match history request
  fails.
- Build rows and keystone chips show the secondary tree as a small badge on
  the keystone (`build_widget::keystone_icon`), and the live game build panel shows
  the full rune page.
- Rune tooltips, for every rune and not only the chosen ones, show the
  rune's icon and name, its full description (with the cooldown), and a
  box with its win rate, games and pick rate in the build (`RuneStats`,
  pick rate against `RuneStats::total_games`).
- The champion page rank menu lists every rank. Stats, matchups, synergies
  and item stats use it; builds use the nearest pool (Platinum+ or Master+).
- Mouse back and forward buttons move through the history.
- The root view holds keyboard focus, so Ctrl+K and other shortcuts work
  without clicking first.
- Overlay windows stay above the game on Windows. gpui gives Windows
  pop-ups no topmost flag, so `overlay::keep_on_top` sets `WS_EX_TOPMOST`
  and `WS_EX_NOACTIVATE` (a click on a widget leaves focus with the game),
  and raises the windows again on every live update, in case the game makes
  its own window topmost. The game must run Borderless or Windowed. In the
  owner's first run the widgets showed only after tabbing out of the game,
  in both Fullscreen and Borderless: the missing topmost flag.
- The end of game stats show a post game summary on the Live Game page,
  with a Match Details button once the game is in the history.

Riftlight is built for and used on Windows and macOS; Linux is only for
debugging and rough testing. Checked on Linux with screenshots in demo mode, `cargo clippy`
for `x86_64-pc-windows-gnu`, and the whole test suite as Windows binaries
under Wine (427 passed). The app does not start under Wine (Wine's
DirectWrite lacks functions gpui calls), so nothing has run on Windows
itself: the overlay on top of the game, the Credential Manager, the click
handlers, hover tooltips, mouse side buttons and the wheel animation.

## Checks

Results at the end of this pass:

- `cargo build --workspace`: passes.
- `cargo test --workspace`: 427 passed, 0 failed, 7 ignored (the live
  network tests). Per crate: `riftlight` 63, `rl-blitz` 63, `rl-ddragon` 21,
  `rl-engine` 134, `rl-lcu` 44, `rl-live-client` 34, `rl-riot-api` 36,
  `rl-stats` 32.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo fmt --all --check`: clean.
- Performance pass (2026-11-24), measured in demo mode on a debug build:
  title bar, nav and menu frames reuse the cached page (19 to 46 ms down to
  1 to 2.5 ms); the Champions stats table builds only visible rows (29 to
  36 ms down to 7 to 9 ms); idle CPU with no League client went from 3.7%
  to 1.0%; each page frees its decoded images when left (RSS after a ten
  page tour 216 MB down to about 167 MB); article cards and oversized
  article images use scaled copies on disk. Home still takes about 14 ms
  per state change (about 2,500 elements of layout).
- Speed and load pass (2026-12-08), measured on Windows 11 (Ryzen 9
  5950X, 180 Hz monitor) with `rl-bench` on release builds, warm cache:
  - League Client scan, run every 2 s while League is closed: 11.5 ms of
    CPU per scan before, 0.2 ms median and 0.8 ms average after
    (`ProcessScanner`).
  - The app with the real engine and League closed: 1.28% of one core
    before, 0.035% after (3 minute window). Demo mode on Home: about 0.8%
    before, 0.009% after. Most of the old idle load was gpui redrawing
    every window on every vblank; `vendor/gpui` patches that.
  - During a game the main window no longer redraws for every live
    snapshot (`LiveUpdated`). Demo Live Game with the overlay: 2.07% before,
    0.26% after.
  - Not measured on Linux or macOS. The scanner and gpui changes only
    affect Windows; the `LiveUpdated` change applies on every platform.
- Memory pass (2026-12-09), same machine, private memory (median of three
  runs, 14 s after start):
  - Images are decoded at the size they are drawn (`sized_image.rs`).
    gpui decoded each file at full size, and the GPU copy counts against
    the process too, so images cost about five times their pixel size: 53
    MB on Live Game, 27 MB on Home.
  - The decode size comes from the element's laid out bounds, not from a
    size the caller passes. A first version took the size from the caller,
    and images drawn even one pixel off that size (gpui rounds layout to
    whole device pixels) came out visibly blurred: the article banner, the
    champ select and loading screen cards, rune icons and the rank emblem.
    A logging pass over all 38 demo pages now finds every image drawn at
    exactly its decoded size, except files smaller than their box, which
    the GPU scales up as before.
  - With the real engine and League running: 143 MB before, 109 MB after.
    Demo Live Game 142 to 110 MB, champ select 140 to 111 MB, overlay 156
    to 125 MB, Home 125 to 114 MB. After four rounds through five pages:
    about 185 MB before, about 140 MB after.
  - What is left: an empty gpui window takes about 62 MB on this machine
    (the AMD driver alone runs 32 threads), and the Rust heap is about 30
    MB, mostly gpui's per-frame layout and element storage, which grows
    with the number of elements on the page (Home and match history).
    Building only the visible rows of long lists would shrink both.
- Demo mode renders every page and every reference state. Fresh screenshots
  of the profile, champ select, tier list, champion page and live game are
  in `docs/images/`. AGENTS.md lists the variables that pick a page, a
  clicked state or a scroll offset.

## What is verified and what is not

| Area | Verified | Not verified |
| --- | --- | --- |
| League client (LCU) | Endpoint paths and payloads checked against the LCU schema for client 16.21 (including the trade endpoints and `PUT /lol-perks/v1/pages/{id}`). Parsers tested with synthetic fixtures. Connector loop tested with a fake stream. | Discovery, TLS, WebSocket events, champ select view, auto-import (rune page overwrite, item sets, spells), ready check accept, match history, end of game stats. None of it has run against a real client. The rune page overwrite path has no test at all, because there is no mock LCU server. |
| Live Client Data API | Models and objective timers tested with synthetic fixtures; client tested against a local server. Timer durations checked against the patch 26.1 notes and the League wiki. | Parsing a real game's payload, timers in a real game, the poll modes. |
| Data Dragon | A one-off check against the live CDN on 16.23.1 passed. Stat shard icon paths checked with `curl -I` on 16.23. Demo mode loads and draws real Data Dragon data and images. | Locales other than `en_US`. |
| Riot Web API | Routing, rate limiter, retries and DTOs tested against local servers and synthetic fixtures. | Any request with a real key: search, the crawler, rate limit behavior against Riot's servers. |
| Blitz.gg data API | The ignored live tests matched the website for Ahri mid and Jinx bot on 16.23, and the decoder docs record matches for Lee Sin jungle and Thresh support. | The decoder changed afterwards (exclusive items, starting item order, keystone fallback). Those fixes have offline tests, but these notes do not record a live re-run. |
| Stats and crawler | Ingest, aggregation, tier lists and the crawler tested with synthetic matches and a fake API server, including the timeline re-fetch fix. | A real crawl. |
| Engine runtime | Planner, build sources, settings, connector and poll intervals have unit tests. | The actor end to end with real sources. The app was last started with the real engine (not demo mode) before the layout pass; it ran 12 seconds without a panic, disconnected. |
| UI | Every page and state in the reference screenshots rendered in demo mode and was compared with its reference at 1:1 pixels. States that need a click (open menus, hovers, tooltips, scrolled pages) are shown through demo-only variables. | Clicks: there is no `xdotool` on this machine, and `ydotool`/`wtype` would move the owner's real mouse, so tab switches, sorting, Show More, menus, hovers and the search box were never clicked in a running app. The demo states show how they look, not that the click handlers work. |

## State per crate

| Crate | State |
| --- | --- |
| `rl-lcu` | Done. New `update_perk_page` (PUT a full page). |
| `rl-ddragon` | Done. |
| `rl-riot-api` | Done. `account_by_puuid`, `league_entries` and `active_game_by_puuid` have no caller. |
| `rl-live-client` | Done. |
| `rl-stats` | Done. New `match_state`; the crawler now adds missing timelines (see the review). |
| `rl-blitz` | Done. The three known gaps are fixed: no two items from one exclusive group in late and situational items, starting items cheapest first, and a keystone fallback that fixes Ezreal's ARAM "AP" variant. |
| `rl-engine` | Done. Uses `rl-blitz` through `builds.rs`: build source setting, editable base URL, build tier, `StaticRefs` from Data Dragon, Blitz.gg for champ select, the Champions page and tier lists, local stats as fallback. Rune pages are overwritten in place and never deleted. |
| `riftlight` | Every page of the reference screenshots is built and follows UI_REFERENCE.md. Title bar and nav row with menus replace the old sidebar. Pages are routed through `Page` with `Copy` sub-routes plus a `Modal` layer for dialogs. Demo data lives in `src/demo/`, one file per area. |

## State per feature

[docs/FEATURES.md](docs/FEATURES.md) has the full table. In short:

- Built, unverified with a real client: auto-import of runes, items and
  spells; auto-accept; champ select view; Home profile and match history; end
  of game summary; live scoreboard; objective timers.
- Built and visible in demo mode: profile pages, match details, champion
  pages (builds, ARAM, Mayhem, Arena, Classic, pro builds, one tricks,
  counters, synergies, abilities), stats tables, tier lists, League Classic,
  augment tier lists, articles, settings and overlays dialogs, overlay
  widgets, manual camp timers.
- Partial: see FEATURES.md. Notably the overlay (no click-through), percentiles in match analysis, and Arena champ select data.
- Out of scope: everything that needs game memory, and gameplay automation.

## Review results

Three areas were reviewed. Every finding was checked, found real, and fixed
with a regression test.

Automation (`rl-engine`, `rl-lcu`):

- After a champ select trade, Riftlight kept importing for the champion the
  player traded away, because `champion_choice` read the completed pick
  action and not `myTeam[].championId`. Fixed in `planner.rs`: a completed
  pick still means "locked", but the champion now comes from `championId`
  when it is above 0. Test: `traded_champion_wins_over_completed_pick_action`.
- Replacing a rune page deleted the old page before creating the new one, so
  a failed POST lost the page, which could be the user's own selected page.
  Local validation also let through stat shards the client rejects (5002,
  5003, or a shard in the wrong row). Fixed: the import overwrites the page in
  place with `PUT /lol-perks/v1/pages/{id}`, creates a page only on 404,
  never deletes, and leaves the old page untouched on any other failure. Only
  editable Riftlight pages are reused. `validate_rune_page` checks perks 6 to
  8 against `STAT_SHARD_ROWS` with or without static data.
  `ImportPlan::page_to_delete` is now `page_to_replace`. The new import path
  has no test (no mock LCU server).

Data (`rl-stats`):

- The crawler skipped every stored match before checking whether it had a
  timeline. When Data Dragon fell back to an older cached version, current
  patch matches were stored without timelines and never got them, so they
  counted for win rates and runes but never for items or skill orders. Fixed:
  `crawl_match` skips a stored match only when it already has a timeline or
  is from another patch; otherwise it fetches it again and
  `ingest_match` adds the timeline. Test:
  `timelines_are_added_once_the_patch_is_current`.
- Not done: passing no patch filter when Data Dragon falls back. With the fix
  it is no longer needed to avoid losing data.

App (`riftlight`):

- A late `ChampionBuild` answer for an earlier selection overwrote the newer
  one, and the page then showed its loading skeleton forever. Fixed with
  `ChampionState::answers_selection`, which drops answers that do not match
  the current champion and requested role. Test:
  `late_build_for_an_earlier_selection_is_ignored`.
- A stale `SummonerLookup` answer replaced the newer search and was recorded
  under whatever region was current when it arrived. Fixed inside the app:
  `AppState` sends one lookup at a time, remembers what it sent, and shows an
  answer only if it matches the current search and region; otherwise it sends
  the wanted search. `LookupState::Found` holds the region the lookup used.
  Test: `lookup_answer_matches_the_wanted_search`. Trade-off: a search typed
  while another is loading starts only after the first answer.

## Known bugs and limitations

Engine and data:

- After a build tier change (Platinum+ or Master+), an out-of-order answer can
  still show the old tier's data. The fix needs a request id echoed in
  `EngineEvent::ChampionBuild`.
- `EngineEvent::SummonerLookup` carries no request id either, which is why
  the app serializes lookups.
- In a summoner search, failed league entries, masteries or matches look like
  "no data". The UI cannot tell them apart.
- Camp timers are per camp type, not per side (one Blue timer, not two).
- Champ select has no "your turn" flag, and the UI cannot tell a rank that
  has not loaded yet from an unranked player (`ChampSelectMember::rank` is
  `None` for both).
- The Ban button in champ select only shows a hint. There is no command to
  hover a ban in the client.
- Arena and other queues without Blitz.gg data get no Blitz.gg build.
- `crates/engine/tests/settings.rs` uses fixed folder names under the target
  directory, so two overlapping test runs can fail `round_trip`,
  `file_is_private` and `build_source_settings_round_trip`.
- The Blitz.gg API is undocumented and may change at any time. Every failure
  falls back to local statistics, which are empty until the user crawls with
  a Riot API key.
- `anyhow` is declared in the workspace dependencies but no crate uses it.

UI:

- gpui 0.2.2's `truncate()` draws no ellipsis. Labels were widened, wrapped
  or cut with `truncate_chars` where someone noticed; others may still clip.
- gpui has no click-through windows, so each overlay widget takes the
  clicks inside its bounds. The overlay text outline cannot be drawn (no text shadow in
  gpui 0.2.2).
- `TextInput` has a fixed 36px height.
- Not copied on purpose: Blitz's name, logo and art (splash panels,
  mastery tree art, parchment frames, the cat on the Builds tab), premium
  and ad elements, copy-link buttons (Riftlight has no web pages).
- Icon gaps after the 2026-11-24 icon round: the Arena mode icon has no
  CommunityDragon file, so the drawn SVG stays; Riot art loaded from disk
  cannot be tinted, so the objective alert keeps its drawn icon; medal
  glows cannot be drawn (no blur in gpui 0.2.2); the changelog unread dot
  is missing; a few small badge glyphs are guesses from blurry crops.
- No data source, so left out or shown empty: "Previous Build" and
  "Matchup Builds" groups, percentile rows in the analysis tooltip, the
  Arena God Challenge for looked-up players, ultimate cooldowns (the overlay
  shows R1 to R3), mastery artwork in League Classic (cells show codes),
  ability videos, video thumbnails in articles.
- The ARAM Mayhem update page's section buttons do not stay pinned or
  follow the scroll. Article table of contents entries do not scroll.
- The game switcher lists only League of Legends.

Demo mode:

- `RIFTLIGHT_PAGE=post_game` shows the post game summary with synthetic end
  of game stats.
- The Champions status line still says "Ranked solo statistics from Blitz.gg"
  for the synthetic data. The build label correctly says "Demo data
  (synthetic)".
- The search result from startup shows the settings region (NA) while the
  demo players are EUW.
- "Import now" returns a fixed success report.

## Next steps

In priority order:

1. Test with a real League client. This needs Windows or macOS: Vanguard
   keeps League from running under Wine. Check discovery and the WebSocket,
   the champ select view through a full draft (including a trade), each
   import part (watch the rune page overwrite and the "page full" case),
   auto-accept, match history and end of game stats. Fix what breaks.
2. Test in a real game: Live Client parsing, the scoreboard, objective
   timers, the overlay.
3. Test with a real Riot API key: a summoner search on two platforms and a
   short crawl (`CrawlerConfig::max_players`).
4. Re-run `cargo test -p rl-blitz -- --ignored --nocapture` and compare with
   the website.
5. Add request ids to `Command::LoadChampionBuild` and
   `Command::LookupSummoner` and echo them in the events. Then remove the
   lookup serialization in `AppState`.
6. Champ select: add a pick-turn flag, keep "rank not loaded" apart from
   "unranked", and consider a user-clicked ban hover through the LCU
   actions endpoint (only on a click, never automatic).
7. Report partial summoner search failures instead of showing empty data.
8. Track camp timers per side.
9. Give the settings tests unique temp folders.
10. Click through every page in a running app (tabs, sorting, menus,
    hovers, Show More, search) to check the handlers behind the demo
    states. Add a height option to `TextInput`.
11. Add CI that runs build, test, clippy and fmt. There is none yet.
12. Remove the unused `anyhow` workspace dependency.

## Decisions already made

- The app is called Riftlight and does not use Blitz's name, logo or
  artwork. The colors follow the blitz.gg default dark theme, and the icons
  are our own SVGs drawn to match the reference shapes, both at the owner's
  request. Riot's position, rank, mode and objective art loads at runtime
  from CommunityDragon and is never committed.
- Builds come from blitz.gg's public data API by default. The API is
  undocumented and may change. The crate identifies itself honestly, caches
  each request for 2 hours, and keeps none of Blitz's data in the repo.
- Riftlight never reads game memory. Enemy summoner spell cooldowns, teammate
  ult timers and automatic camp detection are out of scope. Camp timers are
  manual.
- Rune pages are overwritten in place and never deleted.
- `vendor/xattr` patches a gpui transitive dependency so it builds with
  current `libc`. See `vendor/xattr/PATCHED.md`.
- The reference screenshots of Blitz are in
  `/home/pepe/Pictures/blitz-gg-screenshots/`, outside the repo, and must
  stay out of it.
- The project is dual licensed MIT OR Apache-2.0, copyright "Riftlight
  contributors".
- Pushing to `origin` waits for the owner's go-ahead.
