# Architecture

Riftlight is a desktop League of Legends companion written in Rust with
[gpui](https://gpui.rs). It imports runes, items and summoner spells, scouts
champion select, and shows profiles and match history, champion builds and
tier lists, live game data and objective timers. Riftlight is not affiliated
with Blitz.gg and contains none of its code, name, branding or artwork.
Blitz.gg is one of its data sources (see below).

Riftlight is not endorsed by Riot Games and does not reflect the views or
opinions of Riot Games or anyone officially involved in producing or managing
Riot Games properties. Riot Games and League of Legends are trademarks or
registered trademarks of Riot Games, Inc.

This file is the contract between crates. When you change a signature, event,
command or setting listed here, update every caller and this file in the same
change. [DATA_SOURCES.md](DATA_SOURCES.md) lists every endpoint in detail and
[FEATURES.md](FEATURES.md) lists each feature and its status.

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
| Blitz.gg website data API | `https://data.v2.iesdev.com/api/v1/query_objects/prod/lol` (editable in Settings) | None | Champion builds, tier lists, champion stats and strong / weak matchups (default build source), augment tiers |
| CommunityDragon, Blitz.gg static JSON and CDN | `raw.communitydragon.org`, `utils.iesdev.com`, `blitz-cdn-plain.blitz.gg` | None | League Classic champions, masteries and runes; augment names and icons; the ARAM Mayhem update |
| Riot's League site | `https://www.leagueoflegends.com/<locale>/news/` | None | Articles |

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
cooldowns detected automatically, and jungle camp kill detection. Camp timers
are manual (click to start). Teammate ultimate cooldowns are read from the
orbs on the screen instead (`ult_reader.rs`).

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
  task ticks once a second to expire toasts; it notifies only when a toast
  goes away. Nothing counts down from the wall clock: live game times come
  from the engine's snapshot every second.
- Every event notifies the state's observers except two. `CrawlerProgress`,
  which only the settings dialog shows, emits `CrawlerUpdated` instead, so
  the page and the overlay windows do not redraw while the crawler runs.
  `LiveGame`, which arrives every second during a game and only the overlay
  shows, emits `LiveUpdated` instead. The overlay views redraw on it and the
  root view re-syncs the overlay windows; the page redraws only when a
  snapshot appears or goes away.
- The root view draws the page area (`PageHost` in `app_view.rs`: the
  scroll container and the current page) as a cached view. Frames that only
  change the title bar, nav row, menus, dialogs or toasts reuse the page's
  last layout and paint. The champion stats table builds only the rows near
  the window and puts spacers of the same height in place of the others.
  During wheel scrolling, gpui can move the previous frame's content and
  hitboxes without repeating layout. The table calls
  `Window::limit_scroll_replay` with the bounds of the rows it built so
  gpui requests a new layout before a spacer comes into view.
- Each page draws its images through its own gpui image cache
  (`PageCaches` in `PageHost`: a retain-all `PageImageCache` and a
  `sized_image::ScopeHandle`), and each overlay window through one of its
  own (`retain_all`). gpui's default cache keeps every decoded image for
  the life of the app. `PageHost` keeps the caches of the last four pages,
  or fewer when the off-screen ones hold more than 48 MB of decoded
  pixels, so going back to a page draws its images at once; older caches
  are dropped, with their images in RAM and on the GPU. Menus and tooltips
  still use the default cache.
- Switching pages: `PageSwitch` (in `app_view.rs`) lays out the next page
  hidden in the same frame as the old one and shows it in the first frame
  whose layout builds no loading placeholders, or after 100 ms with them.
  Hovering a nav entry or a menu row sets `AppState::prefetch`, and
  `PageSwitch` lays that page out hidden ahead of the click, so its images
  are decoded and its text shaped before it is opened.
- Views draw image files with `sized_image::sized_img(path)`, which decodes
  PNG and JPEG files at the size the element is laid out at, in device
  pixels, instead of at full size. The element records its bounds in
  prepaint, starts the decode there (a page that loads hidden is never
  painted) and picks the decoded size in paint; until a new size is ready
  it draws the last one. An image with no decoded size yet counts as
  loading for the hidden next page. A `sized_image::scope` next to each
  page or overlay cache frees them with the page or overlay window. On the Live Game page this cut private memory
  from about 142 MB to 110 MB.
- UI code never calls `block_on`, never touches tokio and never reads files
  during render.
- `EngineHandle::shutdown` sends `Command::Shutdown` and joins the thread
  (about one second at most). The app calls it on quit.

In demo mode (`RIFTLIGHT_DEMO=1`) the engine does not start. `demo/mod.rs`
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
- `discover() -> Option<Credentials>`: blocking. Scans processes (not
  their threads, which makes the scan about four times cheaper) named
  `LeagueClientUx`/`LeagueClientUx.exe` (works for Wine on Linux, because the
  Windows command line shows up in `/proc/<pid>/cmdline`), then falls back to
  lockfiles in `--install-directory`, default install paths, and common Wine
  prefixes (`$WINEPREFIX`, `~/Games/league-of-legends`,
  `$XDG_DATA_HOME/leagueoflegends`, `~/.wine`). On Windows it reads
  process names from a Toolhelp snapshot, which opens no process, and then
  opens only `LeagueClientUx.exe` to read its command line. It never opens
  the game or any other process. Elsewhere it reads every process's command
  line.
- `ProcessScanner::new()`, `scan(&mut self) -> Option<Credentials>`:
  blocking, for repeated scans (the engine keeps one). On Windows it lists
  process ids and takes a Toolhelp snapshot of names only when an id it has
  not seen appears. When one is `LeagueClientUx.exe` it reads that
  process's command line, as `discover` does; otherwise it reads the
  default lockfile paths. This costs well under 1 ms instead of about
  14 ms per scan. Its name cache is rebuilt every `RESCAN_EVERY` (30)
  scans in case Windows reused a process id. Elsewhere `scan` runs
  `discover`.
- `LcuClient::new(creds) -> Result<LcuClient>`: reqwest client with basic
  auth, 3 s connect and 15 s request timeouts. The client serves a
  certificate signed by Riot's own root, so certificate verification is off
  for this client only. It only talks to `127.0.0.1`, ignores proxies and
  never follows redirects. `install_dir()` is League's folder, when known.
- Generic: `get<T>`, `get_opt<T>` (404 gives `None`), `post<B,T>`,
  `put<B,T>`, `patch<B>`, `delete`. `LcuError::is_not_found()` tells a 404
  apart.
- Typed helpers (all `async`): `current_summoner`, `summoner_by_puuid`,
  `summoner_by_id`, `region_locale`, `gameflow_phase`, `gameflow_session`,
  `champ_select_session`, `set_summoner_spells(spell1, spell2)`,
  `ready_check`, `accept_ready_check`, `perk_pages`, `current_perk_page`,
  `create_perk_page`, `update_perk_page` (PUT a full page in place),
  `delete_perk_page`, `set_current_perk_page`, `perk_inventory` (page count
  limits), `item_sets(summoner_id)`, `put_item_sets(summoner_id, sets)`,
  `current_ranked_stats`, `ranked_stats(puuid)`,
  `match_history(puuid, beg, end)`, `current_match_history(beg, end)`,
  `game(game_id)` (one game with every player),
  `game_timeline(game_id)` (frames and events), `eog_stats_block`,
  `lobby`, `champion_masteries(summoner_id)`, `challenges` (the logged-in
  player's, by challenge id). Champ select actions, each sent only after
  a user click:
  `set_champ_select_action(action_id, champion_id, completed)`,
  `bench_swap(champion_id)`,
  `request_trade(trade_id)`, `chat_conversations`,
  `send_chat_message(conversation_id, body)`.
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
- `GameflowGameData::players() -> (Vec<GameflowPlayer>, Vec<GameflowPlayer>)`:
  both teams of the gameflow session (`puuid`, `summoner_id`,
  `champion_id`, `selected_position`, `team_participant_id` for premades).
  Entries that do not parse are skipped.
- `GameflowGameData::selections() -> Vec<GameflowPlayer>`: the picks of both
  teams (`puuid` and `champion_id` only), team 100 first, in the order of
  the game's own player list when the mode has no positions.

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
  `ChampionSquare`, `ChampionLoading` (unversioned
  `/cdn/img/champion/loading/<Id>_0.jpg`), `ChampionSplash` (unversioned
  `/cdn/img/champion/splash/<Id>_0.jpg`), `Item`, `Spell`, `Passive`, `ProfileIcon`, `Rune` (path
  from `runesReforged.json`, served from `/cdn/img/`), `CommunityDragon`
  (a path under CommunityDragon's `latest/game/`, used for augment icons;
  an ARAM Mayhem icon missing from the `kiwi` folder is fetched from the
  Arena `cherry` folder), `ClientAsset` (a path under CommunityDragon's
  `latest/plugins/`, the League client's UI files: position icons, ranked
  crests, game mode icons, objective icons, the League emblem). Names with
  `..`, absolute paths or backslashes are rejected.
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
  `top_masteries_by_puuid(puuid, count)`. Champion select and Live Game
  request masteries when the LCU has none. Summoner search requests ranks and matches.
  `account_by_puuid` and `league_entries` have no caller yet.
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
  `most_popular_role(champion)`, `champion_damage(queue) ->
  Arc<Vec<ChampionDamage>>` (games, win rate, previous patch win rate and
  `DamageShare` per champion and role, plus the `ALL` row; same cache and
  backoff as the stats).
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
- `meta_stats(MetaQuery) -> Arc<MetaStats>`: one stats table or tier list,
  cached for 2 hours per query. `MetaQuery::new(table, rank, region)` resets
  the filters the table does not take (`MetaTable::has_rank`,
  `has_region`). `MetaTable` is `Ranked`, `Aram`, `Urf`, `Mastery`,
  `Synergies { role, ally }`, `Arena`, `ArenaTrios`, `AramMayhem` or
  `Classic`. `RankFilter` (default `EmeraldPlus`) and `StatsRegion` (default
  `World`) hold the API values and labels. `MetaStats { patch, rows }`, where
  `rows` is `MetaRows::Champions` (`ChampionMeta`: role, tier, win, previous
  patch win, ban, pick and lane win rates, games), `Mastery`
  (`MasteryMeta`: win rate at mastery 1, 5, 20, 50 and 100), `Synergies`
  (`SynergyMeta`), `Arena` (`ArenaMeta`: tier, average placement, top 1, 2
  and 4 rates, pick rate, games, one or three champion ids) or `Tiers`
  (`TierMeta`: tier and optional role only).
- Champion page queries (`pages` module), all cached for 2 hours by URL:
  `page_stats(champion, queue, rank) -> Vec<PageStats>` (role stats plus
  lane win rate, previous patch and `DamageSplit` totals),
  `matchups(champion, role, rank) -> Vec<MatchupStats>` (`pp()` is the win
  rate minus the champion's), `synergies(champion, role, ally_role, rank)`,
  `otp_players(champion, role)`, `item_stats(champion, role, rank) ->
  Vec<ItemStat>` (`impact()` is win rate minus pre-buy win rate). `rank` is
  a `RankFilter`; `pro_matches(champion, Option<Role>)` (games over
  20 minutes, newest first), `arena_champion(champion)` (stats, augments,
  items and duo partners (`teammates`), each an `ArenaPick`, and the most
  played skill order),
  `mayhem_champion(champion)`, `augments(AugmentMode, patch)`,
  `champion_insights(champion)`, `classic_builds(champion)`,
  `classic_masteries(url)`, `classic_runes(url)`, and
  `page_builds(BuildKey, BuildFilter { otp, vs }, refs) -> Vec<PageBuild>`
  (each variant with `BuildOptions`: keystone options with their own rune
  pages, spell pairs, skill order sample, core paths, items after the core,
  `item_orders` (the most played component order per core item),
  and `RuneStats` (games and wins per primary rune, secondary rune and
  shard, and the variant's `total_games` for pick rates), plus the one-trick players for `otp`).
- `BuildTier::for_rank(RankFilter)`: the build pool for a rank filter.
  Builds only come as `Standard` (Platinum+) or `Pro` (Master+), so Master
  and above use `Pro` and every other rank `Standard`.
- `build_options(raw, refs, ranking)`: decodes the option lists of one raw
  build.
- `DEFAULT_PRO_URL` (`https://lol.v2.iesdev.com`) and `DEFAULT_STATIC_URL`
  (`https://utils.iesdev.com/static/json`); `with_single_host(url)` points
  all three hosts at one test server.
- `champion_benchmarks(queue, tier) -> Vec<Benchmark>` (`postmatch`
  module): per champion and role averages (CS, gold and XP per minute, KDA,
  kill participation) from the summed `postmatch_stats` column, for the
  benchmarking overlay. `damage_by_champion(&[ChampionDamage])` turns
  `champion_damage` rows into one `DamageShare` per champion (the `ALL`
  row, else the role rows weighted by games).
- `champion_benchmark(champion_id, queue, role, tier) -> Result<Option<ChampionBenchmark>>`:
  totals over every game of a champion in one role and rank group, from
  the `postmatch_stats` field of `champion_postmatch_stats`. Divided by
  the games they give the averages of the match details analysis. Only
  averages exist, no percentiles. Not cached.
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
  | `api_key_in_keychain` | false | The key lives in the system keychain (`crates/app/src/keychain.rs`); `save` leaves it out of the file. The app sets it after storing the key and reads the key back at startup |
  | `locale` | "en_US" | Data Dragon locale |
  | `overlay.enabled` | false | Show the in-game overlay windows |
  | `overlay.objective_timers` / `.camp_timers` | true / true | Objective notifications and minimap timers (the timer panel and the objective alert) |
  | `overlay.ultimate_timers` | true | Seconds left on the allies' ultimates, read from the screen |
  | `overlay.arena_items` | true | Tier boxes under Arena item offers |
  | `overlay.ui_scale_pct` | 100 | Overlay size, 50 to 200 |
  | `overlay.bg_transparency_pct` | 30 | Panel background transparency |
  | `overlay.hover_transparency_pct` | 0 | Background transparency of the panel under the pointer |
  | `overlay.hide_controls` | true | Show the benchmark box's lock and gear only under the pointer |
  | `crawler_enabled` | false | Crawl at startup when a key is set |
  | `build_source` | Blitz | `Blitz`, `LocalStats` or `OverridesOnly` |
  | `blitz_base_url` | the default endpoint | Blank means the default |
  | `blitz_build_tier` | Standard | `Standard` (Platinum+) or `Pro` (Master+) |
  | `overlays.*` | every overlay on | Per-overlay switches and options from the Overlays list (`OverlayOptions`): `objective_notifications` (`size`, `show_secs`, 5 by default, `reminders_secs`), `aram_health_timers`, `augment_stats`, `benchmarking` (`enabled`, `display_mode`, `division`, whose `blitz_tier()` is the `tier` of the benchmark targets, `always_visible`, `kda`, `cs_per_minute`, `gold_per_minute`, `kill_participation`, `champion_level`), `jungle_pathing`, `jungle_pathing_mode`, `item_value_difference`, `loading_screen`, `minimap_timers_always_visible`, `skill_order`, `skill_order_mode`, `trinket_reminder`. Objective notifications and minimap timers switch with `overlay.objective_timers` and `overlay.camp_timers` |
  | `seen_accounts` | empty | League accounts that logged in on this computer, newest first, at most 12 (`SeenAccount`: PUUID, Riot ID, icon, level, last login). The engine adds the logged-in account on every summoner change (`Settings::remember_account`, which skips saving when only the time changed); the Account tab can remove one |
  | `champ_select.focus_window` | false | Bring the window to the front when champ select starts |
  | `champ_select.favorite_bans` / `.favorite_picks` / `.favorite_arena` | empty | Champions banned or picked with Riftlight open, newest first, at most 12 |
  | `onboarding_done` | false | The first-run setup dialog was finished or skipped. A settings file without the key (written before the dialog existed) loads as true, so existing users do not see it |
  | `check_for_updates` | true | Ask GitHub for a newer release at startup (`rl_engine::update`); the title bar's Update button installs it |
  | `changelog_seen` | empty | Version whose changelog was opened last. The title bar's changelog button is blue until it is the running version |

  `ApiKey`'s `Debug` prints `<redacted>`.
- `champ_select` module: pure helpers for the page. `SelectMode::from_queue`,
  `my_action`, `completed_actions` and `add_favorite` (favorites are
  recorded from completed actions), `records_from_history`, `SelectMeta`,
  `synergy_allies` (the allies to fetch synergies for) and
  `synergy_entries` (Blitz.gg rows, best synergy tier first),
  `team_damage`, `damage_percents`, `damage_message`, and the suggestion
  score: `SuggestionWeights` (meta, counter, team fit and comfort always
  total 100; locked parts keep their value; seven presets), `pick_score`,
  `ban_score` and `rank_candidates`.
- `builds` module: `SourcedBuild { build, late_items, origin, label, patch,
  name_tags, fallback, options }` is the build view model for champ select
  and the Champions page. `options` holds a Blitz.gg variant's
  `BuildOptions` (keystone, spell pair and skill order samples) and is
  `None` for other sources. `BuildOrigin` is `Override`, `Blitz` or
  `LocalStats`. `SourcedBuild::from_page` (a Blitz.gg `PageBuild` with its
  options), `from_blitz`, `from_local` and `from_override` convert;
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
  - `player_visible(player)`: true when the player has a PUUID and a
    name. An empty name means the game hides the player, so the engine
    never looks them up and the view shows an anonymous card with no rank
    or stats. `visible_puuids(session)` lists the players the engine may
    look up (rank, recent games, masteries).
  - `validate_rune_page(page, static_data)`: two different trees, nine
    non-zero perks, one stat shard per row of `STAT_SHARD_ROWS` (checked
    with or without static data) and, with static data, four primary and two
    secondary runes from the right trees.
  - `plan_import(&PlanInput) -> ImportPlan`. `PlanInput` carries the
    champion, role, map, game mode, build, late items, settings, the parts to
    import, static data and the client's rune pages and inventory. Item set
    blocks: Starting items, Core build, Boots (when not in the core), Late
    items, Situational, Consumables. The first block's title ends with
    `skill_order_label`: the first three level-ups and the max order without
    R, such as `Starting items | Start Q W E, max Q > E > W`. The max order
    is left out until an ability reached five points in the build's order.
    Udyr's max order includes R. Aphelios' points name the stat they buy (Q is AD, W is AS, E
    is Lethality). `merge_item_sets` only replaces Riftlight's own set for
    that champion (uid `riftlight-<id>`).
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
- `profile` module: `ProfileView` (ranks, recent `MatchView`s with every
  player, LP snapshots, source, and for the logged-in player `ArenaGod`, the
  progress in Arena challenge 602002), `MatchView`, `PlayerStats`, `TeamStats`,
  `QueueRank` and `MatchDetailView` (a game with its timeline and the
  players' ranks). The logged-in player's games come from the LCU (match
  history, then `game(id)` per entry), a looked-up player's from match-v5.
  Both convert to the same view models. `ProfileView.lookup_errors` holds
  separate errors for ranks and the match list, plus each failed match ID
  and its error. Successful empty responses leave these fields empty.
- `lp_history` module: `LpSnapshot` and the store in
  `<config>/lp_history.json` (`Paths::lp_history_file`). No API reports LP
  history, so the engine saves a snapshot whenever a player's ranked
  standing differs from the last one (at most `MAX_SNAPSHOTS` per player
  and queue). `assign_lp_changes` gives a game its LP change when two
  snapshots are one game apart.
- `last_profile` module: the logged-in player's last `ProfileView` in
  `<data>/last_profile.json` (`Paths::last_profile_file`). The engine saves
  it whenever it sends a profile with games. At startup it sends the saved
  one as `Profile`, if it belongs to the newest entry of `seen_accounts`,
  so the app shows the last account while the client is closed. The saved
  games, ranks and challenge also stand in when the client fails to load
  its own. Forgetting the account deletes the file.
- `match_analysis` module, pure and unit tested: performance score and
  ranks (MVP), badges, win probability, team gold lead, farming and combat
  analysis against a Blitz.gg benchmark, play sessions, per-champion totals
  and recent teammates. Riot reports no score and no win probability, so
  these are estimates; the formulas are in the module docs and the UI
  labels them as estimates.
- `Engine::start(settings, paths) -> Result<EngineHandle>`. The crate
  re-exports the library crates (`rl_engine::blitz`, `lcu`, `ddragon`,
  `riot_api`, `live_client`, `stats`) so the app depends on `rl-engine`
  only. `Paths::from_project_dirs()` and `Paths::under(root)` give the file
  locations.
- LCU handling: the connector looks for the client every 2 s
  (`RETRY_INTERVAL`), then subscribes to the WebSocket and forwards only
  the resources in `uri::WATCHED` (gameflow phase and session, champ select
  session and ARAM Mayhem champion cards, ready check, end of game stats,
  current summoner, current ranked stats). After connecting, and on
  `Command::Refresh`, the engine fetches each of them once and handles the
  result like an event.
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
    again, reload match history and build overrides, and reload the live
    game roster.
  - `ImportNow`: import the build for the current pick, even when it is
    only hovered or auto-import is off.
  - `UpdateSettings(Box<Settings>)`: replace and save the settings.
  - `LookupSummoner { request_id, riot_id }` searches for `Name#TAG` on
    the current platform. Each search or retry gets a fresh `u64` ID.
  - `LoadMatch { platform, game_id, puuid }`: one game's details, the
    timeline and every player's rank. The LCU answers for the logged-in
    player, the Riot API for others.
  - `LoadBenchmark(BenchmarkKey)`: Blitz.gg averages for a champion, role,
    queue and rank group.
  - `LoadChampionBuild { request_id, champion_id, role }` requests a build
    for the champion page or Live Game. The two pages share a sequence of
    unique `u64` IDs. `role: None` uses the most popular or most played role.
  - `LoadChampionPart(PartRequest)`: one block of the champion page.
    `PartRequest { champion_id, role, rank, key: PartKey }`; `rank` is the
    page's `RankFilter` (stats, builds, matchups, synergies and item
    stats use it). `PartKey` is
    `Stats(Queue)`, `Builds { queue, filter }`, `ItemStats`, `Insights`,
    `Matchups`, `Synergies(Role)`, `OneTricks`, `ProMatches`, `Arena`,
    `Mayhem` or `Classic`. `normalized()` drops the role for parts without
    one and resets the rank for parts that are not ranked. Answered with an error unless the build source is Blitz.gg.
  - `LoadChampionDetail(champion_id)`: a champion's Data Dragon detail
    (spells, passive), for the ability icons on the champ select and live
    game build cards. `AppState::ability_icons` sends it once per champion.
  - `LoadTierList { role }`.
  - `LoadMetaStats(MetaQuery)`: one Blitz.gg stats table or tier list for
    the Champions stats and Tier List pages. Always answered.
  - `StartCrawler`, `StopCrawler`.
  - `StartCampTimer(CampKind)`, `ResetCampTimer(CampKind)`.
  - `SetOverlay(bool)`: saved in settings.
  - `ChampSelectAction { champion_id, complete }`: hover the champion in the
    local player's ban or pick action, and lock it when `complete` (only
    while the action is in progress; a ban is refused before the turn).
    Clicks on ban suggestions send `complete: false`; only the header's
    "Ban X" button sends a ban with `complete: true`.
  - `BenchSwap(champion_id)`: ARAM bench swap.
  - `RequestTrade(cell_id)`: ask a teammate to trade, when the trade is
    `AVAILABLE`.
  - `SendLobbyChat(String)`: post to the champ select chat room.
  - `ImportBuild { champion_id, build: Box<SourcedBuild> }`: import a
    build the user clicked (a variant, matchup, one-trick or pro build),
    with the enabled auto-import parts (all parts when none is enabled).
    The engine keeps it as the build of that champion and assigned role,
    so the import on lock-in and "Import now" use it, until another build
    is clicked or champ select ends. Ignored with a note when the pick is
    no longer `champion_id`.
  - `FetchImage { kind, name }`: download a Data Dragon image.
  - `LoadContent(ContentRequest)`: League Classic champions, masteries or
    runes, an augment tier list (`AugmentMode::AramMayhem` or `Arena`),
    the ARAM Mayhem update, the article list, one article by URL, a
    content image by URL, or a thumbnail of one (`Thumbnail { url, width,
    height }`: scaled down once on disk to cover that size; article cards
    ask for twice their drawn size), or the names on the offer cards
    (`CardNames(AugmentMode)`: augments, and for Arena items, in the
    language of the running League client).
  - `InstallUpdate(update::Download)`: download the release file into
    `<cache>/updates`, check its size and SHA-256, and start the installer
    (`update::download`, `update::install`). Answers with `UpdateProgress`.
  - `Shutdown`.
- `EngineEvent` (engine to UI):
  - `Connection(ConnectionState)`: `Disconnected` or `Connected { port }`.
  - `Summoner(Summoner)`, `Ranked(RankedStats)`,
    `GameflowPhase(GameflowPhase)`.
  - `ChampSelect(Option<Box<ChampSelectView>>)`: both teams
    (`ChampSelectMember` with champion, lock state, position, name, PUUID,
    solo rank as `MemberRank` (`Loading`, `Unranked`,
    `Ranked(RankView)`, or `Unknown` for hidden players and failed
    lookups), spells, local flag, mastery level, recent record on the
    champion and most played champions), bans, phase and timer, queue id,
    my pick, role and `SourcedBuild`, plus `my_variants`, `mode`
    (`SelectMode`: Classic, Aram, AramMayhem, Arena), `my_action`, ARAM
    `bench`, `pickable`, `rerolls_remaining` and `trades`, `meta`
    (`SelectMeta`: damage split and win rate change from Blitz.gg),
    `local_insight` (recent games and masteries), `synergies` (one
    `SynergyList` per ally with a champion and a role, from Blitz.gg, in
    draft queues with Blitz.gg as the build source), and `arena`
    (`ArenaData`: crowd favorites, best champions, the teammate's best
    partners, best 3v3 teams and the pick's item build, with
    `synergies_loading` and `build_loading`; filled by `rl_engine::arena`
    in Arena with Blitz.gg as the build source, `None` while the tables
    load). `None` when
    champ select ends. `received_at` changes only when the timer's phase or
    time left changes, so the countdown does not restart on other updates.
    A view equal to the last one sent is not sent again.
  - `ImportResult(ImportReport)`: which parts were written and the problems.
  - `Profile(Box<ProfileView>)`: the logged-in player's ranks, last 20
    games with every player, and LP history. Sent after the match history
    loads and when the ranked standing changes. At startup it is the saved
    profile of the last account, if there is one (see `last_profile`).
  - `EndOfGame(Box<EogStatsBlock>)`.
  - `GameLoading(bool)`: true while a game shows its loading screen, sent
    on a change. The `game_load` module decides it from the gameflow phase,
    the game id and the live data polls. Once a game has started it is
    never true again for that game, also when polls fail, after a reconnect
    or when the client restarts. A game that already ran when Riftlight
    started counts as loading only after three "no game yet" answers in a
    row or a game clock under 1 s, and no game counts as loading for more
    than 5 minutes.
  - `LiveGame(Option<LiveGameSnapshot>)`: game data, objective timers and
    camp timers; `None` when the game ends. A poll that returns the same
    data as the last one (a paused game) sends nothing, and neither do one
    or two polls in a row without data during a game.
  - `Hud(HudSettings)`: minimap size and corner, and whether the ally
    portraits are on the left, from the `[HUD]` section of League's
    `Config/game.cfg`. Read with every live snapshot and sent when it
    changed.
  - `ScoreboardKeys(ScoreboardKeys)`: the keys that open the scoreboard
    (`hold` and `toggle`, each a list of `KeyChord`), from League's
    `Config/input.ini`. Read and sent like `Hud`.
  - `LiveRoster(Option<Result<Arc<LiveRoster>, String>>)`: the players of
    the current game with rank, mastery, recent record on their champion and
    premade groups, plus Blitz.gg damage splits and benchmark targets. In
    Arena also the local champion's item tiers and skill order (`arena`)
    and best augments (`augments`, `AugmentTier` ids with tier and pick
    rate) from `arena_champion`. Loaded once per game id when the gameflow
    session reports a game; `None` when the game ends.
  - `StaticDataReady(Arc<StaticData>)`,
    `ImageReady { kind, name, path }`. When static data loads, the engine
    also sends `ImageReady` for every image already in the cache folder
    (`ImageCache::cached_files`), so pages draw them without asking first.
  - `CrawlerProgress(CrawlProgress)`.
  - `Content(ContentResponse)`: the answer to `LoadContent`, one variant per
    request kind, each holding `Result<Arc<T>, String>` (images and
    thumbnails hold `Option<PathBuf>`). See `rl_engine::content`.
  - `SummonerLookup { request_id, result }` echoes the ID on success and
    failure. The result is a boxed `ProfileView` with up to 20 matches or
    an error string if the search could not identify the player. Partial
    failures keep the profile and all successful matches. Only the latest
    search updates LP history.
  - `MatchDetail { game_id, result }`: answer to `LoadMatch`.
  - `Benchmark { key, result }`: answer to `LoadBenchmark`; `Ok(None)`
    when Blitz.gg has no games for the champion.
  - `ChampionBuild { request_id, view }` echoes the ID with a boxed
    `ChampionBuildView` containing the champion, role, patch, build,
    Blitz.gg variants and roles, Blitz.gg stats or error, local aggregate
    and matchups, Data Dragon detail.
  - `ChampionPart { request, result: Result<Arc<ChampionPart>, String> }`:
    the answer to `LoadChampionPart`, echoing the normalized request.
    `ChampionPart` has one variant per `PartKey` (see
    `rl_engine::champion_page`, which also has `item_builder_choices`).
  - `ChampionDetail { champion_id, detail: Option<Arc<ChampionDetail>> }`:
    the answer to `LoadChampionDetail`; `None` when Data Dragon failed.
  - `TierList { role, patch, entries, source, counters, note }`.
  - `MetaStats { query, result: Result<Arc<MetaStats>, String> }`: the
    answer to `LoadMetaStats`, keyed by the normalized query, so answers can
    arrive in any order.
  - `Settings(Box<Settings>)`: at start and after every change.
  - `UpdateAvailable(update::Release)`: GitHub has a release newer than
    this build (`version`, release page `url`, and `download`, the file for
    this platform with its SHA-256, when the release has one). Sent after
    the startup check, or when `check_for_updates` is turned back on. The
    decision is the pure `update::newer_release`; network errors and 404s
    send nothing.
  - `UpdateProgress(update::UpdateProgress)`: the answer to
    `InstallUpdate`: `Downloading(percent)`, then `Installing` (the app
    quits so the installer can replace it) or `Failed(message)`.
  - `Notification(Notification)`: Info, Warning or Error text for a toast.

### riftlight (app)

- Sidebar navigation: Home (profile, ranks, champion performance, recent
  matches, end of game summary), Champion Select (build and ban suggestion
  tabs), Champions (tier list, champion page with build, counters and
  abilities tabs), Live Game (team damage, player cards with rank,
  mastery and champion record, the build panel; Arena item tiers, skill
  order and augments), Summoner Search, Settings. The top bar search finds
  champions by name and players by Riot ID (Ctrl K).
- Settings open as a dialog (`Modal::Settings(SettingsTab)`, frame in
  `views/dialogs.rs`, tabs in `views/settings/`): App, League of Legends
  Settings, Overlays (with Customize per overlay) and Account. The title bar
  opens the language dialog (writes `locale`), the feedback dialog (opens a
  prefilled GitHub issue in the browser) and the changelog (a static list
  in `views/changelog.rs`). `Page::Support` links to both.
- First-run setup (`Modal::Onboarding`, `views/onboarding.rs`): opens at
  startup while `onboarding_done` is false. Four steps (account and
  region, champ select imports, overlay, Riot API key) change settings at
  once through `update_settings`; Finish, Skip and the close button set
  `onboarding_done`. Escape and the backdrop do not close it.
- Updates: `AppState.update` holds the `Release` from `UpdateAvailable`.
  The title bar then shows an "Update" button beside the logo. With a
  `download` for this platform, a click sends `InstallUpdate` and the
  button shows "Updating <n>%" until the engine answers `Installing`,
  when the app quits. On Windows the engine runs the Inno Setup installer
  with `/SILENT /RELAUNCH=1`, which updates the installed copy and starts
  it again, or starts the old copy when setup is cancelled or fails. On
  macOS a detached shell script waits for the app to exit, swaps the
  `.app` bundle for the one in the zip and opens it, or opens the old
  bundle when a step fails. Without a `download` (Linux, a Windows copy
  the installer did not put in place, or a release without a checksum)
  the button opens the release page. The button stays while a download
  runs, even if "Check for updates" is turned off.
- In-game overlay windows (app id `riftlight-overlay`), one small window
  per widget, placed like the reference screenshots: loading screen,
  benchmark box and its settings panel, objective alert, item difference
  per scoreboard row and of the whole teams, skill order, trinket reminder,
  ultimate timers, ARAM relic timers, augment and Arena item offer tiers,
  and the objective and camp timer panel.
  The ultimate timers and relic timers follow the minimap's size and corner
  (`EngineEvent::Hud`). The item differences lie on League's scoreboard and
  the loading screen cards on League's own cards (blue team on top, players
  in `LiveRoster` order), at any UI scale. The overlays use the primary
  screen.
  `overlay::sync` opens and closes them on every state change while
  `overlay.enabled` is on (`views/overlay_widgets.rs` decides what shows).
  They show only while the game window is in front: `game_focus.rs`
  watches the foreground window on Windows (`SetWinEventHook`) and the
  frontmost application on macOS, and closes the overlays while the player
  is tabbed out. Demo mode does not watch, so demo overlays always show.
  Clicks go through them to the game (`overlay/mouse.rs`). Widgets with
  controls (timer panel, loading screen, benchmark box, objective alert)
  take the mouse only while the pointer is over one, which a loop checks
  every 33 ms while such a widget is open. The settings panel takes every
  click. An element becomes a control with `overlay::mouse::control()` as a
  child, and its widget needs an entry in `mouse_mode`.
- Scoreboard (`scoreboard.rs`): the item difference sits on League's
  scoreboard, and no API reports when that is open. While a Summoner's Rift
  game is in front and the widget is on, the app reads the state of the
  scoreboard keys every 40 ms (`GetAsyncKeyState`; `CGEventSourceKeyState`
  on macOS). The hold key (Tab) shows the widget while it is down. After a
  press of the toggle key (O), which can also have gone to the chat, the app
  looks at the screen for the golden line under the scoreboard's header,
  every 120 ms for a second and then for as long as the line is there. The
  result is `OverlayUi::scoreboard_open`; a change emits `LiveUpdated`, so
  only the overlays update. On macOS the look at the screen needs the Screen
  Recording permission, which it does not ask for.
- Offer tiers (`offer_reader.rs`): no API reports the cards on screen, so
  while an ARAM Mayhem or Arena game is in front and the overlay is on, the
  app copies the strip with the three card titles from the screen every
  400 ms. When it looks like three cards, the system's text recognition
  reads it (`Windows.Media.Ocr`; Vision on macOS, which needs the Screen
  Recording permission). Riftlight asks for that at startup or when the
  overlay is turned on, not in game, and Settings, Overlays shows a row
  while it is missing. The titles are matched with
  `ContentRequest::CardNames`, the names in the game's language. The tier
  is the one on the player's champion, or, for an augment without one, the
  tier over all champions, marked "ALL CHAMPIONS". The card places are
  measured on 16:9. On a taller screen `frames` also gives the places for a
  game that scales with the width or starts below a MacBook's notch. The
  frame whose titles match best is used, and the tier boxes follow it
  (`Offers::frame`). Demo mode sets the
  offers itself.
- Creep score (`cs_reader.rs`): the Live Client Data API rounds CS down to
  a multiple of ten, so while the benchmark box shows CSM the app reads the
  exact number from the game's HUD every 500 ms, with the capture and text
  recognition of `offer_reader.rs`. `accept` and `creep_score` decide which
  readings count (DATA_SOURCES.md, "Screen"); without one the box uses the
  API's value. Demo mode does not read the screen.
- Profile page (`Page::Profile(ProfileTab)`: Overview, Champion Pool, LP
  History) shows the logged-in player or a looked-up player with one
  layout. Clicking a match card opens Match Details
  (`Page::MatchDetail(MatchTab)`: Overview, Stats, Timeline, Graphs, Win
  Probability; Arena and ARAM Mayhem have Overview and Stats only). The
  page requests the game with `LoadMatch` and the analysis benchmark with
  `LoadBenchmark`; answers for another game or key are dropped.
- One `AppState` entity fed by the engine bridge. Views read it and send
  `Command`s through `Commands` or the `AppState` helpers
  (`open_champion`, `lookup_summoner`, `load_tier_list`, `load_meta_stats`,
  `set_meta_filters`, `update_settings`, `notify_user`). `AppState.meta_stats`
  maps each `MetaQuery` to `MetaState` (`Loading`, `Ready` with the fetch
  time, or `Failed`); `meta_rank` and `meta_region` are the shared rank and
  region filters of the stats and tier list pages. `views/champion_stats.rs`
  (route `Page::ChampionStats`) and `views/tier_list.rs` (route
  `Page::TierList`) share filters, dropdowns and states from
  `views/stats_common.rs`. The champion page and Live Game each accept
  only their own pending build ID. The app keeps the last 16 champion
  builds it received: reopening one of them shows the kept build while the
  new request runs. Changing build tier, source or URL clears both builds
  and the kept ones and requests the selected champions again. A new
  search starts immediately. Looking up a player found before shows the
  last answer until the new one arrives; if the new search fails, the old
  profile stays and a toast says so. Changing platform restarts a pending
  search. Only the latest ID can update the profile and recent searches. Partial
  results offer Retry and distinguish unavailable data from an unranked
  player or an empty match history.
- `AppState::image` and its helpers return a cached path or request the
  download once; the view re-renders on `ImageReady`.
- `AppState::content` (`content.rs`) holds what the League Classic, augment
  and article pages loaded, one `Slot` (loading, ready or failed) per
  request. Pages call its helpers from `render`; each request is sent once,
  and a failed one again after Retry.
- `RIFTLIGHT_DEMO_STATE=item-tooltip` (demo mode only) pins the hover card of
  the first League Classic item, for screenshots.
- Environment variables (read in `main.rs` and the `demo/` files):
  `RIFTLIGHT_DEMO=1` (demo mode); `RIFTLIGHT_PAGE=<page>` (start page or
  dialog; `StartPage::from_env` in `demo/mod.rs` lists every name, such as
  `home`, `search`, `champ_select`, `live_game`, `champion_build_ranked`,
  `tier_list_arena`, `match_detail_graphs`, `settings_league`, `overlays`
  and `overlay_scene_<widget>`); `RIFTLIGHT_DEMO_MATCH` (demo game for the
  `match_detail*` pages and the `post_game` page: `victory`, `defeat`,
  `arena`, `aram_mayhem`);
  `RIFTLIGHT_DEMO_STATE` (demo only, comma-separated view states for
  screenshots: open nav menus `menu-<entry>` and `profiles` in
  `app_view.rs`, `combat`, `rank-menu`, `graph-gold` and others in
  `demo/profile.rs` (including `rank-error`, `match-list-error` and
  `match-error` on Search), `rank-menu` or `region-menu` on the stats and tier
  list pages, champ select stages in `demo/champ_select.rs`,
  `item-tooltip` on League Classic items, `missions` on the ARAM Mayhem
  update page); `RIFTLIGHT_DEMO_SCROLL=<px>` (demo only, shows a page or
  the settings dialog scrolled down); `RIFTLIGHT_DEMO_PARTS` (demo only,
  `loading`, `error` or `empty` champion page parts);
  `RIFTLIGHT_WINDOW_TITLE=<title>` (main window title; the overlay becomes
  "<title> Overlay" and the overlay scene "<title> Scene"); `RUST_LOG`
  (log filter, default `info,naga=warn,blade_graphics=warn`).

## Color palette

`crates/app/src/theme.rs` must use these values (a test in `theme.rs` parses
this table). They follow the default dark theme of blitz.gg (hue 222, eleven
gray shades plus a red-pink primary), converted from the site's CSS variables
to hex. Only colors are matched; Riftlight keeps its own name, logo, and
icons. Font: Inter (fall back to the system UI font).

| Token | Hex | Use |
| --- | --- | --- |
| `shade0` | `#EBECF0` | Primary text |
| `shade1` | `#AFB1B6` | Secondary text |
| `shade2` | `#999CA3` | Labels, inactive nav items |
| `shade3` | `#787C87` | Hints, disabled text |
| `shade4` | `#53575F` | Strong borders, scrollbars |
| `shade5` | `#2E3138` | Hover, selected rows, input borders |
| `shade6` | `#1D1F26` | Raised cards, inputs, table headers |
| `shade7` | `#16181D` | Wells inside cards |
| `shade8` | `#15181E` | Cards, panels, sidebar |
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

`directories::ProjectDirs::from("gg", "riftlight", "Riftlight")`. On Windows:

- config, `%APPDATA%\riftlight\Riftlight\config`: `settings.toml`,
  `lp_history.json`, `builds/`
- data, `%APPDATA%\riftlight\Riftlight\data`: `stats.sqlite`,
  `last_profile.json`
- cache, `%LOCALAPPDATA%\riftlight\Riftlight\cache`: `ddragon/`, `images/`

On Linux (development only) they are `~/.config/riftlight`,
`~/.local/share/riftlight` and `~/.cache/riftlight`.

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
