# Handoff

Status as of 2026-12-12 on `main` at `efc44ad`.

**The next step is a full draft and game on Windows or macOS.** The owner
reported 14 problems during the first recorded run on 2026-11-25.
[PR #2](https://github.com/hideoneric/blitzgg-rust/pull/2) merged the fixes
on 2026-12-11. The Windows checks below cover parts of the UI, but a full
game with the fixes is still unverified.

## Other changes on main

- [PR #12](https://github.com/hideoneric/blitzgg-rust/pull/12) added a
  "Return to game" banner on other pages during a game.
- [PR #13](https://github.com/hideoneric/blitzgg-rust/pull/13) fixed Windows
  title bar controls, embedded Inter and fixed tooltip wrapping. Hovering a
  champion opens Builds except during your ban turn. A cancelled draft
  returns you to the previous page. Bans and lock-ins now use one LCU
  `PATCH` with `completed: true`.
- [PR #15](https://github.com/hideoneric/blitzgg-rust/pull/15) added ally
  synergies in draft and separate loading, unranked, ranked and unknown
  states for player cards.
- [PR #14](https://github.com/hideoneric/blitzgg-rust/pull/14) added CI and
  fixed the demo region and import report. Demo players use EUW and
  "Import now" reports the current pick and build.

## First test run (2026-11-25)

The following fixes are on `main` through PR #2.

- Names and champion portraits in champ select, the live game and the post
  game page open the player's profile (when the Riot ID is known) or the
  champion page.
- Wheel scrolling animates over 140 ms instead of jumping three lines, and
  a page change keeps the scroll offset per page in the back and forward
  history.
- In champ select, clicking a keystone or spell pair updates the build
  and triggers an import.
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
- Your profile stops loading if the match history request fails.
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
- In the first run the overlay appeared only after tabbing out, even in
  Borderless mode. On Windows, `overlay::keep_on_top` now sets
  `WS_EX_TOPMOST` and `WS_EX_NOACTIVATE` and raises the widgets on each
  live update. Check visibility and keyboard focus in Borderless and
  Windowed modes.
- The Live Game page shows a post-game summary when the client sends the
  results. The Match Details button appears once the game enters history.

## Checks

All six [CI](.github/workflows/ci.yml) jobs passed on PR #14. CI checks
formatting, builds and tests the workspace on Linux and Windows, runs
Clippy on both platforms and builds the Rust docs on Linux. Clippy and
rustdoc treat warnings as errors. CI also checks the minimum Rust version
of 1.95. The [Intel Mac build](.github/workflows/macos-build.yml) runs
separately on demand or on a `v*` tag.

The Windows app ran natively with MSVC builds. Wine runs the Windows tests
on Linux, but its DirectWrite implementation cannot run the gpui app.
[AGENTS.md](AGENTS.md) lists the commands and demo states.

## Performance history

These measurements predate the change that renders a new page out of view
while its data and images load. Repeat them before drawing conclusions
about the current build.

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

## What is verified and what is not

| Area | Evidence | Still to check |
| --- | --- | --- |
| League client (LCU) | First live run on 2026-11-25, schema checks against 16.21, synthetic payloads and a fake event stream. Tests cover the ban and lock-in request body and the import planner. | Repeat the draft and imports with the merged fixes. The rune page write has no end-to-end test. |
| Live Client Data API | Synthetic game events and a local HTTP server cover parsing and timers. Timer durations come from the patch 26.1 notes and the League wiki. | Compare events, timers and overlay visibility against a running game. |
| Windows UI | PRs #2, #12 and #13 exercised navigation to Tier List and Articles, Back, Return to game, scrolling, title bar controls and tooltip wrapping in demo mode. PR #15 checked the rank placeholders. | Test the other page controls, side buttons, Ctrl+K and Credential Manager. Check the same flows and Keychain on macOS. |
| Data Dragon | The live CDN check passed on 16.23.1. Demo mode loads real images. | Locales other than `en_US`. |
| Riot Web API and crawler | Local servers and synthetic data cover routing, rate limits, retries, match ingestion and missing timelines. | Search, rate limits and a short crawl with a real key. |
| Blitz.gg | The 16.23 checks matched Ahri mid and Jinx bot on the website. PR #15 reported 50 rows in a live synergy query. | Repeat the build comparison after changes to exclusive items, starting item order and keystone fallback. |
| Engine | Unit tests cover the planner, build sources, settings, connector and polling. Windows benchmarks ran the engine with League open and with League closed. | Exercise the full flow through the post-game summary. |

## Implementation notes

[The feature table](docs/FEATURES.md) lists what works on each page.
[The architecture guide](docs/ARCHITECTURE.md) describes the crate contracts.
The app uses `Page` for navigation and `Modal` for dialogs. The UI review
compared the demo against 130 reference screenshots. Demo fixtures live in
`crates/app/src/demo/`.

- `RIFTLIGHT_DEMO=1` with `RIFTLIGHT_PAGE=post_game` opens the summary
  with synthetic end-of-game stats. Use `RIFTLIGHT_DEMO_STATE=in-game`
  on another page to check the return banner.
- The League client supplies the live roster. With a Riot API key,
  `rl-engine` can also call `active_game_by_puuid` for a missing roster
  and request ranks and masteries. Summoner search requests ranks and up
  to 20 games. It does not request masteries.
- The champion page already calls `arena_champion` for item and augment
  statistics. Match Details requests the mode's augment list and uses it
  to resolve IDs to names, descriptions and icons. Unknown IDs fall back
  to `Augment <id>`.

## Review results

### Champion selection and imports

- After a champ select trade, Riftlight kept importing for the champion the
  player traded away, because `champion_choice` read the completed pick
  action and not `myTeam[].championId`. Fixed in `planner.rs`: a completed
  pick still means "locked", but the champion now comes from `championId`
  when it is above 0. Test: `traded_champion_wins_over_completed_pick_action`.
- Replacing a rune page deleted the old page before creating the new one, so
  a failed POST lost the page, which could be the user's own selected page.
  Local validation also let through stat shards the client rejects (5002,
  5003, or a shard in the wrong row). The planner now reuses an editable
  Riftlight page or creates one in a free slot. When the list is full it
  can replace the selected editable page only with the user's permission.
  The engine updates a page in place with `PUT /lol-perks/v1/pages/{id}`.
  If that page disappeared and the client returns 404, it tries to create
  a new page. It never deletes a page. `validate_rune_page` checks perks
  6 to 8 against `STAT_SHARD_ROWS` with or without static data.

### Match crawler

- The crawler skipped every stored match before checking whether it had a
  timeline. When Data Dragon fell back to an older cached version, current
  patch matches were stored without timelines and never got them, so they
  counted for win rates and runes but never for items or skill orders. Fixed:
  `crawl_match` skips a stored match only when it already has a timeline or
  is from another patch; otherwise it fetches it again and
  `ingest_match` adds the timeline. Test:
  `timelines_are_added_once_the_patch_is_current`.

### Out-of-order responses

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

### Engine and data

- `EngineEvent::ChampionBuild` identifies the champion and role but leaves
  out the request ID and build tier. Live Game can show an old build after
  the player switches between Platinum+ and Master+. The champion page's
  separate `ChampionPart` requests already include the rank filter.
- `EngineEvent::SummonerLookup` carries no request id either, which is why
  the app serializes lookups.
- If a rank or match list request fails, summoner search logs the error
  and shows empty data. Failed individual matches disappear from the list.
- Each camp type shares one timer across both sides of the map.
- Champ select requests default variants only. The matchup selector changes
  suggestions, but it does not request matchup builds. The Live Game
  opponent selector also leaves the build request unchanged.
- Clicking a ban suggestion during your turn confirms the ban immediately.
  The UI has no separate click to preview a ban. The "1-Click Champion
  Picks" setting applies to picks.
- The engine leaves `ChampSelectView::arena`, `LiveRoster::arena` and
  `LiveRoster::augments` empty. The Live Client API does not expose the
  offers on screen. The loading overlay also lacks lane matchup win rates.
- If Blitz.gg fails, champ select can use local builds after a crawl.
  Champion page tabs and the main stats and tier list tables have no
  equivalent local fallback.

### UI

- Check long names and item or rune text for clipping. Some views use
  `truncate_chars`. Rich tooltips now wrap in a fixed-width box.
- Each overlay widget intercepts clicks inside its bounds. gpui 0.2.2
  lacks text shadows for the overlay outline.
- `TextInput` has a fixed 36px height.
- The champion page's Classic tab shows mastery initials. The separate
  League Classic calculator already loads icons from CommunityDragon.
- Missing content includes the Previous Build group, analysis percentiles,
  the Arena God Challenge for looked-up players, ability videos, article
  video thumbnails and the changelog unread dot. The news feed has no
  guides. The ultimate widget shows ranks only.
- The ARAM Mayhem section buttons filter the page. They do not stay pinned
  or follow the scroll. Article contents lists do not jump to headings.

## Next steps

1. Repeat the client test on Windows or macOS. Check discovery,
   WebSocket updates, ready checks, bans, pick hovers, lock-in, a trade
   and a cancelled draft. Test each import, including rune page overwrite
   and a full page list. Verify match history and the post-game summary.
2. In a game, compare the live roster, objective timers and overlay with
   the game. Check focus and visibility in Borderless and Windowed modes.
3. Test summoner search on two platforms, rate limiting and a short crawl
   with a Riot API key. Limit the crawl with `CrawlerConfig::max_players`.
4. Run `cargo test -p rl-blitz -- --ignored --nocapture` and compare the
   builds with the website.
5. Check tabs, sorting, menus, hovers, Show More and search across pages.
   Repeat the release benchmarks with `rl-bench` on the same machine and
   measure frame time and memory while switching pages.
6. Add request IDs to `Command::LoadChampionBuild` and
   `Command::LookupSummoner` and their answers. Remove lookup serialization
   and report partial search failures.
7. Add matchup, one-trick and pro builds to champ select using
   `page_builds` with `BuildFilter` and `pro_matches`. Reuse the champion
   page's Arena stats in champ select and Live Game where applicable.
8. Track camps per side and allow a configurable `TextInput` height.

## Decisions already made

- The app is called Riftlight and does not use Blitz's name, logo or
  artwork. The colors follow the blitz.gg default dark theme, and the icons
  are our own SVGs drawn to match the reference shapes, both at the owner's
  request. Riot's position, rank, mode and objective art loads at runtime
  from CommunityDragon and is never committed.
- Builds come from Blitz.gg's public data API by default. The API is
  undocumented and may change. The client uses `Riftlight/<version>` as its
  user agent and caches build responses in memory for two hours. Keep
  Blitz.gg data out of the repo.
- Riftlight never reads game memory. Enemy summoner spell cooldowns, teammate
  ult timers and automatic camp detection are out of scope. Camp timers are
  manual.
- Rune pages are overwritten in place and never deleted.
- The [xattr patch](vendor/xattr/PATCHED.md) fixes the Linux build with
  current `libc`. The [gpui patch](vendor/gpui/PATCHED.md) lets the Windows
  vsync thread sleep while no window needs a frame.
- The reference screenshots of Blitz are in
  `/home/pepe/Pictures/blitz-gg-screenshots/`, outside the repo, and must
  stay out of it.
- The project is dual licensed MIT OR Apache-2.0, copyright "Riftlight
  contributors".
- Pushing to `origin` waits for the owner's go-ahead.
