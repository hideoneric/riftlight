# Architecture

Riftlight is a desktop League of Legends companion written in Rust with
[gpui](https://gpui.rs). It covers the feature set of the Blitz.gg League app:
auto-import of runes, items and summoner spells, champion select scouting,
profile and match history, champion builds and tier lists, live game data and
objective timers. It is a clean-room implementation. Blitz is closed source and
nothing here is copied from it, including its name, branding, artwork, or
backend.

Riftlight is not endorsed by Riot Games and does not reflect the views or
opinions of Riot Games or anyone officially involved in producing or managing
Riot Games properties. Riot Games and League of Legends are trademarks or
registered trademarks of Riot Games, Inc.

This file is the contract between crates. When you change a signature, event,
command or setting listed here, update every caller and this file in the same
change. [DATA_SOURCES.md](DATA_SOURCES.md) lists every endpoint in detail and
[FEATURES.md](FEATURES.md) maps Blitz features to Riftlight.

## Data sources

Riftlight only uses interfaces that Riot documents or tolerates for third-party
tools, plus the public data endpoints of the blitz.gg website. It never reads
game memory, injects into the game, or automates gameplay.

| Source | Where | Auth | Used for |
| --- | --- | --- | --- |
| League Client (LCU) REST + WebSocket | `https://127.0.0.1:<port>` | Basic `riot:<token>` from the client process args or `lockfile` | Summoner, ranked, match history, champ select, ready check, rune pages, item sets, summoner spells, end of game stats |
| Live Client Data API | `https://127.0.0.1:2999/liveclientdata/allgamedata` | None | In-game scoreboard, events, active player data |
| Data Dragon | `https://ddragon.leagueoflegends.com` | None | Champions, items, runes, summoner spells, images |
| Riot Web API | `https://<platform or region>.api.riotgames.com` | `X-Riot-Token` (user supplied key) | Summoner search, match-v5 crawling for local build and tier list statistics |
| Blitz.gg website data API | `https://data.v2.iesdev.com/api/v1/query_objects/prod/lol` (editable in Settings) | None | Champion builds, tier lists, champion stats and strong / weak matchups (default build source) |

Builds have three sources, chosen with the `build_source` setting. A user
build override in `<config>/builds/` always wins over all of them.

- Blitz.gg (default): the same public, undocumented JSON endpoints the
  blitz.gg champion pages call. It is not an official API and may change
  without notice, so every Blitz.gg failure falls back to local statistics.
  `rl-blitz` caches each response in memory for 2 hours and identifies itself
  as `Riftlight/<version>`. No Blitz.gg data is stored on disk or in the repo.
- Local statistics: the `rl-stats` crawler pulls ranked solo queue matches
  from the apex ladder of the user's platform with the user's own Riot API
  key and aggregates them in SQLite.
- Overrides only.

With no network, no key and no crawled data, the app still works (client
automation, profile, match history, live game) and uses user build overrides
when present.

Blitz shows some things that Riftlight deliberately leaves out, because the
only way to get the data is reading game memory: enemy summoner spell
cooldowns detected automatically, teammate ultimate cooldowns, and jungle camp
kill detection. Camp timers are manual (click to start).

## Workspace layout

```
crates/
  lcu/          rl-lcu          League Client discovery, REST client, WebSocket events, typed models
  ddragon/      rl-ddragon      Data Dragon static data and image cache
  riot-api/     rl-riot-api     Riot Web API client with rate limiting and typed DTOs
  live-client/  rl-live-client  Live Client Data API client and objective timer logic
  stats/        rl-stats        SQLite match store, aggregation, builds, tier lists, crawler
  blitz/        rl-blitz        Client and decoder for the builds and stats blitz.gg shows publicly
  engine/       rl-engine       Settings, import planner, build sources, background runtime, event bus
  app/          riftlight       gpui binary: windows, views, theme, demo mode
vendor/xattr/   patched transitive dependency of gpui (see vendor/xattr/PATCHED.md)
docs/           this file, UI_REFERENCE.md, FEATURES.md, DATA_SOURCES.md, images/
```

Dependency direction. There are no cycles, the app depends only on
`rl-engine`, and nothing depends on the app:

```
riftlight (app) -> rl-engine
rl-engine       -> rl-lcu, rl-ddragon, rl-riot-api, rl-live-client, rl-stats, rl-blitz
rl-stats        -> rl-riot-api, rl-ddragon
rl-lcu, rl-ddragon, rl-riot-api, rl-live-client, rl-blitz -> no Riftlight crate
```

`rl-blitz` takes its Data Dragon inputs as plain data (`StaticRefs`). The
engine builds them from `rl-ddragon` with `builds::static_refs`.

Library crates never depend on gpui. All game, network and data logic must be
testable without a window.

## Threading model

gpui owns the main thread and has its own executor. Network code uses tokio.

- `Engine::start` spawns one OS thread (`riftlight-engine`) that runs a
  multi-threaded tokio runtime with two workers (`riftlight-worker`).
- On that runtime one actor task owns all engine state. Helper tasks (the
  LCU connector, the live poller, build lookups, imports, Riot API lookups,
  the crawler, image downloads) never touch that state. They send results
  to the actor over an internal `mpsc` channel, and the actor turns them
  into `EngineEvent`s. SQLite and the process scan run in
  `spawn_blocking`.
- `EngineHandle` holds `commands: async_channel::Sender<Command>` (UI to
  engine) and `events: async_channel::Receiver<EngineEvent>` (engine to UI).
  `async_channel` works from any executor.
- The app spawns one gpui task (`EngineBridge::spawn`) that awaits
  `events.recv()`, drains up to 64 queued events, applies them to the
  `Entity<AppState>` in one update and lets gpui re-render. A second gpui
  task ticks once a second for countdowns and toast expiry.
- UI code never calls `block_on`, never touches tokio and never reads files
  during render.
- `EngineHandle::shutdown` sends `Command::Shutdown` and joins the thread
  (about one second at most). The app calls it on quit.

In demo mode (`RIFTLIGHT_DEMO=1`) the engine does not start. `demo.rs`
starts a stand-in backend on its own thread (`riftlight-demo`, a
current-thread tokio runtime) that speaks the same `Command` and
`EngineEvent` channels.

## Crate contracts

These signatures are the public interfaces other crates rely on.
Implementations may add items, but must not change these without updating
every caller and this document.

### rl-lcu

- `Credentials { port: u16, token: String, pid: Option<u32> }`. `Debug`
  hides the token.
- `parse_lockfile(contents: &str) -> Result<Credentials>`: format
  `name:pid:port:password:protocol`.
- `parse_process_args(args: &[String]) -> Option<Credentials>`: reads
  `--app-port=` and `--remoting-auth-token=` (values may be quoted).
- `discover() -> Option<Credentials>`: blocking. Scans processes named
  `LeagueClientUx`/`LeagueClientUx.exe` (works for Wine on Linux, because the
  Windows command line shows up in `/proc/<pid>/cmdline`), then falls back to
  lockfiles in `--install-directory`, default install paths, and common Wine
  prefixes (`$WINEPREFIX`, `~/Games/league-of-legends`,
  `$XDG_DATA_HOME/leagueoflegends`, `~/.wine`).
- `LcuClient::new(creds) -> Result<LcuClient>`: reqwest client with basic
  auth, 3 s connect and 15 s request timeouts. The client serves a
  certificate signed by Riot's own root, so certificate verification is off
  for this client only. It only talks to `127.0.0.1`, ignores proxies and
  never follows redirects.
- Generic: `get<T>`, `get_opt<T>` (404 gives `None`), `post<B,T>`,
  `put<B,T>`, `patch<B>`, `delete`. `LcuError::is_not_found()` tells a 404
  apart.
- Typed helpers (all `async`): `current_summoner`, `summoner_by_puuid`,
  `summoner_by_id`, `gameflow_phase`, `gameflow_session`,
  `champ_select_session`, `set_summoner_spells(spell1, spell2)`,
  `ready_check`, `accept_ready_check`, `perk_pages`, `current_perk_page`,
  `create_perk_page`, `update_perk_page` (PUT a full page in place),
  `delete_perk_page`, `set_current_perk_page`, `perk_inventory` (page count
  limits), `item_sets(summoner_id)`, `put_item_sets(summoner_id, sets)`,
  `current_ranked_stats`, `ranked_stats(puuid)`,
  `match_history(puuid, beg, end)`, `current_match_history(beg, end)`,
  `eog_stats_block`, `lobby`.
- `LcuEvents::connect(creds) -> Result<impl Stream<Item = LcuEvent>>`: WSS to
  `wss://127.0.0.1:<port>/`, sends `[5, "OnJsonApiEvent"]`, parses
  `[8, "OnJsonApiEvent", {uri, eventType, data}]` into
  `LcuEvent { uri: String, kind: EventKind(Create|Update|Delete), data: serde_json::Value }`.
  The stream ends when the socket closes; reconnecting is the caller's job.
- `models` module: serde structs for every payload above, `camelCase`,
  `#[serde(default)]` on fields the client may omit. Unknown fields are
  ignored.
- `GameflowPhase` enum: `None, Lobby, Matchmaking, CheckedIntoTournament,
  ReadyCheck, ChampSelect, GameStart, FailedToLaunch, InProgress, Reconnect,
  WaitingForStats, PreEndOfGame, EndOfGame, TerminatedInError`, plus
  `Unknown(String)` for forward compatibility.

### rl-ddragon

- `DataDragon::new(cache_dir: PathBuf, locale: String) -> Result<DataDragon>`.
- `versions()`, `latest_version()`. Both fall back to the cached
  `versions.json` and then to the cached version folders when offline.
- `load(version) -> Result<StaticData>`: fetches and caches
  `champion.json`, `item.json`, `runesReforged.json`, `summoner.json` under
  `cache_dir/<version>/<locale>/`. On failure it loads the newest fully
  cached version for the locale instead.
- `StaticData`: `version`, champions (by numeric key and by string id, plus
  `champion_by_name_fuzzy`), items (by id, `item_is_boots`), rune trees,
  runes (by perk id, including the stat shards that `runesReforged.json`
  does not contain) and summoner spells (by numeric key).
- `STAT_SHARDS` and `STAT_SHARD_ROWS`: the shard ids and which of the three
  shard rows (offense, flex, defense) each may sit in.
- `champion_detail(version, id) -> Result<ChampionDetail>` (spells, passive,
  tips, lore) from `champion/<Id>.json`.
- `image_cache(images_dir, version) -> ImageCache`.
  `ImageCache::ensure(kind, name) -> Result<PathBuf>` downloads once and
  returns the local path; `cached(kind, name)` never downloads. `ImageKind`:
  `ChampionSquare`, `Item`, `Spell`, `Passive`, `ProfileIcon`, `Rune` (path
  from `runesReforged.json`, served from `/cdn/img/`). Names with `..`,
  absolute paths or backslashes are rejected.
- `patch_of(version: &str) -> String`: `"14.23.1"` becomes `"14.23"`.

### rl-riot-api

- `Platform` (NA1, EUW1, EUN1, KR, JP1, BR1, LA1, LA2, OC1, TR1, RU, PH2, SG2,
  TH2, TW2, VN2, ME1) and `Region` (Americas, Europe, Asia, Sea) with
  `Platform::region()` per Riot's routing table. `Platform::account_region()`
  maps Sea to Asia, because account-v1 has no Sea host.
- `RiotApi::new(key, platform) -> Result<RiotApi>`, plus `with_base_url`,
  `with_max_retries` and `with_backoff` for tests. Every request goes through
  a `RateLimiter` that parses `X-App-Rate-Limit`, `X-Method-Rate-Limit` and
  their `-Count` headers, and honors `Retry-After` on 429. Defaults before
  the first response are the development key limits (20/1 s, 100/120 s).
  429 and 5xx responses are retried up to `DEFAULT_MAX_RETRIES` (3) times.
  401, 403 and 404 become `Error::Unauthorized`, `Error::Forbidden` and
  `Error::NotFound`.
- Endpoints: `account_by_riot_id`, `account_by_puuid`, `summoner_by_puuid`,
  `league_entries_by_puuid`, `apex_league(queue, tier)`,
  `league_entries(queue, tier, division, page)`,
  `match_ids_by_puuid(puuid, MatchQuery { queue, start, count, start_time, .. })`,
  `match_by_id`, `timeline_by_id`, `active_game_by_puuid`,
  `top_masteries_by_puuid(puuid, count)`. `account_by_puuid`,
  `league_entries` and `active_game_by_puuid` have no caller yet.
- `dto` module: match-v5 `MatchDto`, `InfoDto`, `ParticipantDto` (including
  `perks`, `item0..6`, `summoner1Id/2Id`, `teamPosition`), `TimelineDto` with
  `ITEM_PURCHASED`, `ITEM_UNDO`, `ITEM_SOLD`, `SKILL_LEVEL_UP` events.

### rl-live-client

- `LiveClient::new() -> Result<LiveClient>` and `with_base_url(url)`, which
  rejects any host other than `127.0.0.1`. Certificate checks are off for
  this client only; 2 s connect and 5 s request timeouts.
- `all_game_data() -> Result<Option<AllGameData>>`: `None` when no game is
  running or it is still loading (connection refused, 404, 503, or a JSON
  body with `errorCode`).
- `models`: `AllGameData { active_player, all_players, events, game_data }`.
- `timers` module, pure logic and fully unit tested:
  `ObjectiveTracker::update(&AllGameData) -> Vec<ObjectiveTimer>` for dragon,
  elder, baron, herald, voidgrubs, Atakhan and the six inhibitors, and
  `CampTimer::start(kind, game_time)` for manual camp timers (`CampKind`:
  Blue, Red, Gromp, Wolves, Raptors, Krugs, Scuttle). All spawn and respawn
  durations live in one table whose comment names the sources (patch 26.1
  notes and the League wiki).

### rl-stats

- `StatsDb::open(path)`, `open_in_memory()`, schema migrations, WAL mode.
  `StatsConfig { min_build_games, min_tier_games }`.
- `ingest_match(&MatchDto, Option<&TimelineDto>) -> IngestOutcome`,
  idempotent by match id. A later call with a timeline adds it to a match
  stored without one (`IngestOutcome::TimelineAdded`).
- `has_match`, `match_state(match_id) -> Option<(patch, has_timeline)>`,
  `match_count(patch)`, `latest_patch()`.
- Aggregation per `(patch, champion_id, role)`: games, wins, bans, pick rate,
  rune pages, summoner spell pairs, starting items, core item paths (first
  three completed non-boots items in purchase order), boots, situational
  items, skill max order and first-levels order, matchups by opposing
  champion in the same role.
- `champion_stats(champion_id, role, patch)`, `aggregate(champion_id, role,
  patch)`, `best_build(champion_id, role, patch) -> Option<Build>`,
  `tier_list(role, patch) -> Vec<TierEntry>`, `matchups(champion_id, role,
  patch)`.
- `Build` holds `RunePage { primary_style, sub_style, perks: [i64; 9] }` with
  the three stat shards last, `spells: [i64; 2]`, `starting_items`,
  `core_items`, `boots`, `situational_items`, `skill_order: Vec<Skill>`
  (Q/W/E/R per level 1 to 18), `skill_max: [Skill; 3]`, `games`, `win_rate`.
- `Overrides`: user JSON builds in `<config>/builds/<ChampionId>.json`
  (camelCase `Build` fields, all optional) that win over every other source.
  A file that does not parse is skipped with a warning.
- `Crawler::new(api, db, CrawlerConfig).run(&cancel, &progress)`: resumable
  crawl (apex ladder seeds, then match ids per player, then matches and
  timelines, then ingest), filtered to queue 420. Matches from other patches
  than `CrawlerConfig::patch` are stored without a timeline; a later run on
  their patch adds it. Each player is walked at most once per
  `recrawl_after_secs` (12 hours). Progress goes out on a `watch` channel as
  `CrawlProgress`; cancellation uses a `CancellationToken`.

### rl-blitz

- `BlitzClient::new()`, `with_base_url(url)`, `with_options(url, ttl)`.
  10 s timeouts. Cheap to clone; clones share one connection pool and the
  2 hour cache. Concurrent requests for the same key share one fetch. A
  failed stats request is reused for `STATS_ERROR_BACKOFF` (2 minutes); a
  failed build request is retried by the next call.
- `build(champion, role, queue, refs)`, `aram_build(champion, refs)`,
  `build_variants(BuildKey, refs) -> Vec<BlitzBuild>` (every playstyle
  variant, in the website's "Best" order), `raw_builds(key)`,
  `champion_stats(queue)`, `champion_role_stats(champion, queue)`,
  `most_popular_role(champion)`.
- `BuildKey::new(champion_id, Option<Role>, Queue, BuildTier)`. `Queue` is
  `RankedSolo`, `Aram` or `Urf`; `Queue::from_riot_queue_id` maps normals
  (400, 430, 490) and flex (440) to ranked solo data. `BuildTier` is
  `Standard` (Platinum+) or `Pro` (Master+). `Role` has its own enum; the
  engine converts with `builds::blitz_role` and `builds::stats_role`.
- `StaticRefs { rune_rows, boot_ids, item_gold, exclusive_groups }`: the
  Data Dragon data the decoder needs. Rune rows map each perk id to its
  tree and row (row 0 is the keystone row). `exclusive_item_groups` builds
  the groups of items that cannot be owned together from item descriptions
  and recipes.
- `BlitzBuild`: rune page (`perk_ids` in LCU order: keystone, primary rows
  1 to 3, two secondary runes by row, offense / flex / defense shards),
  summoner spells, starting items (cheapest first), core, late and
  situational items (never two items from one exclusive group), boots, skill
  order, `skill_max_order`, `name_tags`, games, win rate, patch and rank
  floor. Decoded rune pages are validated against the rune rows. The rules
  are in the `decode` module docs.
- `ChampionRoleStats`: games, win, pick and ban rate, tier 1 to 5, role
  share, `is_most_popular_role` and `strong_against` / `weak_against`
  champion ids, per champion and role (Emerald+ for ranked, region WORLD).
- Every error is an `Error` value; callers treat it as "no Blitz.gg data".

### rl-engine

- `Settings` (TOML at `<config>/settings.toml`, written atomically with mode
  `0600` on Unix). Every field has a serde default, so older files load and
  unknown keys are ignored:

  | Field | Default | Meaning |
  | --- | --- | --- |
  | `auto_accept` | false | Accept ready checks |
  | `accept_delay_ms` | 2000 | Wait before accepting, capped at 8000 |
  | `auto_import_runes` | true | Import the rune page on lock-in |
  | `auto_import_items` | true | Import the item set on lock-in |
  | `auto_import_spells` | true | Set summoner spells on lock-in |
  | `flash_key` | F | `D` or `F` |
  | `rune_page_prefix` | "Riftlight" | Name prefix of Riftlight's pages and sets; blank means the default |
  | `replace_selected_page_when_full` | false | Overwrite the selected editable page when no slot is free |
  | `platform` | NA1 | Riot platform for search and the crawler |
  | `riot_api_key` | none | Riot API key; `RIOT_API_KEY` in the environment wins and is never saved |
  | `locale` | "en_US" | Data Dragon locale |
  | `overlay.enabled` / `.objective_timers` / `.camp_timers` | false / true / true | Overlay window and its sections |
  | `crawler_enabled` | false | Crawl at startup when a key is set |
  | `build_source` | Blitz | `Blitz`, `LocalStats` or `OverridesOnly` |
  | `blitz_base_url` | the default endpoint | Blank means the default |
  | `blitz_build_tier` | Standard | `Standard` (Platinum+) or `Pro` (Master+) |

  `ApiKey`'s `Debug` prints `<redacted>`.
- `builds` module: `SourcedBuild { build, late_items, origin, label, patch,
  name_tags, fallback }` is the build view model for champ select and the
  Champions page. `BuildOrigin` is `Override`, `Blitz` or `LocalStats`.
  `SourcedBuild::from_blitz`, `from_local` and `from_override` convert;
  `static_refs` builds `StaticRefs` from `StaticData`;
  `blitz_queue(queue_id, map_id)` picks the Blitz.gg queue for a champ select
  (Arena and other unknown queues get none); `source_order` and
  `first_build` implement the fallback order (override, then Blitz.gg, then
  local stats); `blitz_tier_list` turns Blitz.gg stats into `TierEntry` rows
  (tiers 1 to 5 become S, A, B, C, D) and `Counters`.
- `planner` module, pure and unit tested:
  - `champion_choice(session, player)`: a completed pick action means
    locked. The champion comes from the player's `championId`, which follows
    champ select trades; the action's champion is used only while
    `championId` is still 0. Without a completed pick it is the hover, then
    `championPickIntent`.
  - `my_pick(session) -> Option<MyPick>`, `resolve_role(assigned,
    games_by_role)`, `order_spells` (Flash on the configured key),
    `team_bans`.
  - `validate_rune_page(page, static_data)`: two different trees, nine
    non-zero perks, one stat shard per row of `STAT_SHARD_ROWS` (checked
    with or without static data) and, with static data, four primary and two
    secondary runes from the right trees.
  - `plan_import(&PlanInput) -> ImportPlan`. `PlanInput` carries the
    champion, role, map, game mode, build, late items, settings, the parts to
    import, static data and the client's rune pages and inventory. Item set
    blocks: Starting items, Core build, Boots (when not in the core), Late
    items, Situational, Consumables. `merge_item_sets` only replaces
    Riftlight's own set for that champion (uid `riftlight-<id>`).
  - Rune page slot (`choose_page_slot`): reuse an editable Riftlight page;
    else create one if a slot is free; else overwrite the selected editable
    page only when `replace_selected_page_when_full` is on; else report "no
    free page". `ImportPlan::page_to_replace` names the page to overwrite.
  - `ImportDeduper` skips repeated champ select updates for the same
    champion, role, map, parts, settings and build.
- Import (runtime): a replaced page is overwritten in place with
  `update_perk_page`. A 404 (the page was deleted meanwhile) creates a new
  page instead. Riftlight never deletes a rune page, so a write the client
  rejects leaves the old page as it was. The page is then selected if it
  was not already.
- `Engine::start(settings, paths) -> Result<EngineHandle>`. The crate
  re-exports the library crates (`rl_engine::blitz`, `lcu`, `ddragon`,
  `riot_api`, `live_client`, `stats`) so the app depends on `rl-engine`
  only. `Paths::from_project_dirs()` and `Paths::under(root)` give the file
  locations.
- LCU handling: the connector looks for the client every 2 s
  (`RETRY_INTERVAL`), then subscribes to the WebSocket and forwards only
  the resources in `uri::WATCHED` (gameflow phase and session, champ select
  session, ready check, end of game stats, current summoner, current ranked
  stats). After connecting, and on `Command::Refresh`, the engine fetches
  each of them once and handles the result like an event.
- Live polling: every second while the gameflow says a game runs or the last
  poll returned data, every 5 s while no League Client is connected (to
  notice a game after a client crash), and not at all otherwise.
- Build flow. Champ select: when the local champion is known, the engine
  takes the override if one exists; else, with the Blitz.gg source, it
  fetches the first valid variant for the champion, the assigned role (or
  Blitz.gg's most popular role in blind and custom games) and the queue
  from `blitz_queue`; else local stats. A Blitz.gg variant whose rune page
  fails `validate_rune_page` is dropped. The view model carries the source
  label and the reason a preferred source was skipped. Champions page:
  Blitz.gg stats, roles, variants and strong / weak matchups with the
  Blitz.gg source, local aggregate and matchups otherwise or as fallback.
  Tier lists: Blitz.gg stats with that source, local stats otherwise or
  when Blitz.gg fails; a failure always answers with an empty list and a
  note. The engine keeps one `BlitzClient` per base URL. A settings or data
  change bumps a generation counter, and build results from an older
  generation are dropped.
- `Command` (UI to engine):
  - `Refresh`: fetch summoner, ranked stats, gameflow and champ select
    again, reload match history and build overrides.
  - `ImportNow`: import the build for the current pick, even when it is
    only hovered or auto-import is off.
  - `UpdateSettings(Box<Settings>)`: replace and save the settings.
  - `LookupSummoner { riot_id }`: Riot API lookup of `Name#TAG`.
  - `LoadChampionBuild { champion_id, role }`: Champions page data;
    `role: None` uses the most popular or most played role.
  - `LoadTierList { role }`.
  - `StartCrawler`, `StopCrawler`.
  - `StartCampTimer(CampKind)`, `ResetCampTimer(CampKind)`.
  - `SetOverlay(bool)`: saved in settings.
  - `FetchImage { kind, name }`: download a Data Dragon image.
  - `Shutdown`.
- `EngineEvent` (engine to UI):
  - `Connection(ConnectionState)`: `Disconnected` or `Connected { port }`.
  - `Summoner(Summoner)`, `Ranked(RankedStats)`,
    `GameflowPhase(GameflowPhase)`.
  - `ChampSelect(Option<Box<ChampSelectView>>)`: both teams
    (`ChampSelectMember` with champion, lock state, position, name, PUUID,
    solo rank, spells, local flag), bans, phase and timer, queue id, my pick,
    role and `SourcedBuild`. `None` when champ select ends.
  - `ImportResult(ImportReport)`: which parts were written and the problems.
  - `MatchHistory(MatchHistory)`: the last 20 games from the LCU.
  - `EndOfGame(Box<EogStatsBlock>)`.
  - `LiveGame(Option<LiveGameSnapshot>)`: game data, objective timers and
    camp timers; `None` when the game ends.
  - `StaticDataReady(Arc<StaticData>)`,
    `ImageReady { kind, name, path }`.
  - `CrawlerProgress(CrawlProgress)`.
  - `SummonerLookup(Result<Box<SummonerProfile>, String>)`: account,
    summoner, league entries, up to 10 matches, top 10 masteries. The answer
    does not say which Riot ID it belongs to.
  - `ChampionBuild(Box<ChampionBuildView>)`: champion, role, patch, build,
    Blitz.gg variants and roles, Blitz.gg stats or error, local aggregate
    and matchups, Data Dragon detail.
  - `TierList { role, patch, entries, source, counters, note }`.
  - `Settings(Box<Settings>)`: at start and after every change.
  - `Notification(Notification)`: Info, Warning or Error text for a toast.

### riftlight (app)

- Sidebar navigation: Home (profile, ranks, champion performance, recent
  matches, end of game summary), Champion Select (build and ban suggestion
  tabs), Champions (tier list, champion page with build, counters and
  abilities tabs), Live Game (scoreboard and players tabs, objective and camp
  timers, events), Summoner Search, Settings. The top bar search finds
  champions by name and players by Riot ID (Ctrl K).
- Optional always-on-top overlay window (300x380, app id
  `riftlight-overlay`) with objective and camp timers. It opens when
  `overlay.enabled` is on and a game runs.
- One `AppState` entity fed by the engine bridge. Views read it and send
  `Command`s through `Commands` or the `AppState` helpers
  (`open_champion`, `lookup_summoner`, `load_tier_list`, `update_settings`,
  `notify_user`). Champion page answers that do not match the current
  selection are dropped. Summoner lookups are sent one at a time, and an
  answer is shown only if it matches the current search and platform.
- `AppState::image` and its helpers return a cached path or request the
  download once; the view re-renders on `ImageReady`.
- Environment variables (read in `main.rs` and `demo.rs`):
  `RIFTLIGHT_DEMO=1` (demo mode), `RIFTLIGHT_PAGE=<page>` (start page: `home`,
  `champ_select`, `champions`, `champion_detail`, `live_game`, `search`,
  `settings`, `overlay`), `RIFTLIGHT_WINDOW_TITLE=<title>` (main window
  title; the overlay becomes "<title> Overlay"), `RUST_LOG` (log filter,
  default `info,naga=warn,blade_graphics=warn`).

## Color palette

`crates/app/src/theme.rs` must use these values (a test in `theme.rs` parses
this table). They follow the default dark theme of blitz.gg (hue 222, eleven
gray shades plus a red-pink primary), converted from the site's CSS variables
to hex. Only colors are matched; Riftlight keeps its own name, logo, and
icons. Font: Inter (fall back to the system UI font).

| Token | Hex | Use |
| --- | --- | --- |
| `shade0` | `#F3F4F6` | Primary text |
| `shade1` | `#AFB1B6` | Secondary text |
| `shade2` | `#94979E` | Labels, inactive nav items |
| `shade3` | `#787C87` | Hints, disabled text |
| `shade4` | `#53575F` | Strong borders, scrollbars |
| `shade5` | `#2E3138` | Hover, selected rows, input borders |
| `shade6` | `#1D1F26` | Raised cards, inputs, table headers |
| `shade7` | `#16181D` | Cards and panels |
| `shade8` | `#15181E` | Sidebar background |
| `shade9` | `#0E1015` | Window background |
| `shade10` | `#07090E` | Deepest wells, overlay background |
| `nav_bar` | `#101318` | Top bar |
| `primary` | `#F5003D` | Buttons, active nav marker, focus |
| `primary_hover` | `#DE4A5E` | Primary hover |
| `win` | `#30D9D3` | Victories, positive deltas |
| `loss` | `#E44E4E` | Defeats, negative deltas |
| `turq` | `#00F0E5` | Highlights |
| `yellow` | `#FCD600` | Gold values, warnings |
| `blue` | `#00B0FF` | Blue side, info |
| `red` | `#FF3900` | Red side, errors |
| `ap` | `#7E88F7` | Magic damage |
| `ad` | `#FF5757` | Physical damage |

Rank tier colors (fill / text): Iron `#817678` / `#A29294`, Bronze `#9F6347` /
`#B97452`, Silver `#80989D` / `#A2C1C7`, Gold `#CD8837` / `#F1A64E`, Platinum
`#1C91B6` / `#14C0F5`, Emerald `#519847` / `#56D744`, Diamond `#8141EB` /
`#9556FF`, Master `#9D48E0` / `#A952E5`, Grandmaster `#D94444` / `#EF4F4F`,
Challenger `#F4C874` / `#F4C874`.

Tier list badges: tier 1 (S) `#F4AF25`, tier 2 (A) `#30D9D3`, tier 3 (B)
`#9DD5D7`, tier 4 (C) `#C0D4D8`, tier 5 (D) `#585C65`, no tier `#34363D`.

Rune tree colors: Precision `#D9B66F`, Domination `#D94444`, Sorcery
`#7F89F7`, Resolve `#A1D486`, Inspiration `#49ABBA`.

## Paths

`directories::ProjectDirs::from("gg", "riftlight", "Riftlight")`. On Linux:

- config, `~/.config/riftlight`: `settings.toml`, `builds/`
- data, `~/.local/share/riftlight`: `stats.sqlite`
- cache, `~/.cache/riftlight`: `ddragon/`, `images/`

Without a home directory the app uses `./riftlight-data/{config,data,cache}`
and shows a warning.

## Testing

- `cargo test --workspace` must pass with no network and no League client.
- Parsers and planners use JSON fixtures under each crate's `tests/fixtures/`.
  The LCU, Live Client, Riot API, stats and Blitz fixtures are synthetic; the
  Data Dragon fixtures are trimmed copies of Riot's public static data.
- Network code is tested against small local HTTP servers.
- Tests that need the real network are `#[ignore]`d: `rl-blitz`
  `tests/live.rs` and `rl-engine` `tests/blitz.rs`
  (`cargo test -p rl-blitz -- --ignored`).
