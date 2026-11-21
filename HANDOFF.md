# Handoff

Status as of 2026-11-21.

Every step of the previous plan is done: the four unfinished views, the
integration, wiring `rl-blitz` into the engine, the `rl-blitz` gaps, the
layout pass against UI_REFERENCE.md, a review of three areas, and the docs.
The workspace builds, all tests pass, and clippy is clean.

The most important fact for the next person: **nothing has been tested
against a real League client, a running game, or a real Riot API key.** All
client and game code is checked only with synthetic fixtures, local test
servers and the LCU schema. The UI has only been seen in demo mode.

All work since commit `abf2a21` is uncommitted in the working tree. Committing
and pushing to `origin` (github.com/hideoneric/blitzgg-rust, private) wait for
the owner.

## Checks

Results at the end of this pass:

- `cargo build --workspace`: passes.
- `cargo test --workspace`: 325 passed, 0 failed, 4 ignored (the live
  network tests). Per crate: `riftlight` 50, `rl-blitz` 43, `rl-ddragon` 21,
  `rl-engine` 72, `rl-lcu` 37, `rl-live-client` 34, `rl-riot-api` 36,
  `rl-stats` 32.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo fmt --all --check`: clean.
- Demo mode renders every page. Fresh screenshots of Home, Champion Select,
  Champions, the champion page and Live Game are in `docs/images/`.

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
| UI | Every page rendered in demo mode and was compared with the reference screenshots over several rounds. | Clicks: there is no `xdotool` on this machine, so tab switches, sorting, Show More, dropdown menus, the champ select tab switch and the search box were never clicked in a running app. Some states were captured by temporary code changes that were then removed. Empty and error states of Live Game ("Waiting for a game") and champ select ("no pick", "not in champion select") were not captured. |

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
| `riftlight` | All six pages and the overlay follow UI_REFERENCE.md. Demo mode exists. Shared helpers are deduplicated (`format.rs`, `components::rank_emblem`, `build_widget`, `match_row`). |

## State per feature

[docs/FEATURES.md](docs/FEATURES.md) has the full table. In short:

- Built, unverified with a real client: auto-import of runes, items and
  spells; auto-accept; champ select view; Home profile and match history; end
  of game summary; live scoreboard; objective timers.
- Built and visible in demo mode: tier list, champion pages, summoner search,
  settings, overlay, manual camp timers.
- Partial: ban suggestions (the Ban button only shows a hint), loading screen
  player cards (current game stats only), overlay on Wayland.
- Not built: LP history, match detail gauges and benchmarks, Arena, pro and
  one-trick builds, teammate win rates in champ select.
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
- The main window opens at 1280x800; UI_REFERENCE.md targets 1600x1000.
- The overlay is 300x380, so Krugs and Scuttle need scrolling; about 440px
  would fit every camp. Its camp rows are 30px instead of 40px. The text
  outline cannot be drawn (no text shadow in gpui 0.2.2).
- Wayland cannot keep the overlay on top or position it.
- There are no objective icons; objectives use letter badges.
- `TextInput` has a fixed 36px height; the champ select ban search should be
  48px.
- The tier list "All" view lists a champion once per role, so a name can
  appear several times in one tier, told apart only by the small role glyph.
- The LP History tabs show an empty state; there is no LP data source.
- Champ select leaves out keystone variant chips, per-spell and skill-order
  win rates, the sort pills, and one-trick and pro build lists (no data).
- The Champions page leaves out the region and matchup filters, "Laning
  only", damage breakdown, item performance, guides and similar champions
  (no data). There is no copy-link button, because Riftlight has no page
  links.

Demo mode:

- Demo mode sends no end-of-game data, so the end of game summary on Home is
  never shown.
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
10. UI polish: open at 1600x1000, make the overlay about 440px tall, add
    objective icons, add a height option to `TextInput`, add an end of game
    event and correct labels in demo mode.
11. Add CI that runs build, test, clippy and fmt. There is none yet.
12. Remove the unused `anyhow` workspace dependency.

## Decisions already made

- The app is called Riftlight and does not use Blitz's name, logo, icons or
  artwork. The colors follow the blitz.gg default dark theme, at the owner's
  request.
- Builds come from blitz.gg's public data API by default. The API is
  undocumented and may change. The crate identifies itself honestly, caches
  each request for 2 hours, and keeps none of Blitz's data in the repo.
- Riftlight never reads game memory. Enemy summoner spell cooldowns, teammate
  ult timers and automatic camp detection are out of scope. Camp timers are
  manual.
- Rune pages are overwritten in place and never deleted.
- `vendor/xattr` patches a gpui transitive dependency so it builds with
  current `libc`. See `vendor/xattr/PATCHED.md`.
- The reference screenshots of Blitz are in `/tmp/blitz-ref/`, outside the
  repo, and must stay out of it.
- The project is dual licensed MIT OR Apache-2.0, copyright "Riftlight
  contributors".
- Pushing to `origin` waits for the owner's go-ahead.
