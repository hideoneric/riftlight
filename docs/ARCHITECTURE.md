# Architecture

Riftlight is a desktop League of Legends companion written in Rust with
[gpui](https://gpui.rs). It covers the feature set of the Blitz.gg League app
(auto-import of runes, items and summoner spells, champion select scouting,
profile and match history, champion builds and tier lists, live game data and
objective timers). It is a clean-room implementation. Blitz is closed source and
nothing here is copied from it, including its name, branding, artwork, or
backend.

Riftlight is not endorsed by Riot Games and does not reflect the views or
opinions of Riot Games or anyone officially involved in producing or managing
Riot Games properties. Riot Games and League of Legends are trademarks or
registered trademarks of Riot Games, Inc.

## Data sources

Riftlight only uses interfaces that Riot documents or tolerates for third-party
tools. It never reads game memory, injects into the game, or automates gameplay.

| Source | Where | Auth | Used for |
| --- | --- | --- | --- |
| League Client (LCU) REST + WebSocket | `https://127.0.0.1:<port>` | Basic `riot:<token>` from the client process args or `lockfile` | Summoner, ranked, match history, champ select, ready check, rune pages, item sets, summoner spells, end of game stats |
| Live Client Data API | `https://127.0.0.1:2999/liveclientdata/*` | None | In-game scoreboard, events, active player data |
| Data Dragon | `https://ddragon.leagueoflegends.com` | None | Champions, items, runes, summoner spells, images |
| Riot Web API | `https://<platform or region>.api.riotgames.com` | `X-Riot-Token` (user supplied key) | Summoner search, match-v5 crawling for build and tier list statistics, spectator |

Blitz computes builds from its own server-side match database. Riftlight
computes them locally: the `rl-stats` crawler pulls ranked solo queue matches
from the apex ladder of the user's region with the user's own Riot API key and
aggregates them in SQLite. With no key and no crawled data, the app still
works (client automation, profile, match history, live game) and uses user
build overrides when present.

Things Blitz shows that Riftlight deliberately does not do, because the only way
to get the data is reading game memory: enemy summoner spell cooldowns detected
automatically, teammate ultimate cooldowns, and jungle camp kill detection.
Camp timers are manual (click to start).

## Workspace layout

```
crates/
  lcu/          rl-lcu          League Client discovery, REST client, WebSocket events, typed models
  ddragon/      rl-ddragon      Data Dragon static data and image cache
  riot-api/     rl-riot-api     Riot Web API client with rate limiting and typed DTOs
  live-client/  rl-live-client  Live Client Data API poller and objective timer logic
  stats/        rl-stats        SQLite match store, aggregation, builds, tier lists, crawler
  engine/       rl-engine       Settings, automation state machines, background runtime, event bus
  app/          riftlight       gpui binary: windows, views, theme
vendor/xattr/   patched transitive dependency (see vendor/xattr/PATCHED.md)
```

Dependency direction (no cycles, UI depends on everything, nothing depends on UI):

```
riftlight (app) ──> rl-engine ──> rl-lcu
                         │  ──> rl-ddragon
                         │  ──> rl-live-client
                         └─────> rl-stats ──> rl-riot-api
                                        └──> rl-ddragon
```

Library crates never depend on gpui. All game, network and data logic must be
testable without a window.

## Threading model

gpui owns the main thread and has its own executor. Network code uses tokio.
`rl-engine` starts a multi-threaded tokio runtime on dedicated threads and
exposes an `EngineHandle`:

- `commands: async_channel::Sender<Command>` from UI to engine.
- `events: async_channel::Receiver<EngineEvent>` from engine to UI.

The app spawns one gpui task (`cx.spawn`) that awaits `events.recv()` and
applies each event to an `Entity<AppState>`, then calls `cx.notify()`.
`async_channel` is runtime agnostic, so it works from both sides. UI code never
calls `block_on` and never touches tokio directly.

## Crate contracts

These signatures are the public interfaces other crates rely on. Implementations
may add items, but must not change these without updating every caller and this
document.

### rl-lcu

- `Credentials { port: u16, token: String, pid: Option<u32> }`
- `parse_lockfile(contents: &str) -> Result<Credentials>`: format
  `name:pid:port:password:protocol`.
- `parse_process_args(args: &[String]) -> Option<Credentials>`: reads
  `--app-port=` and `--remoting-auth-token=` (values may be quoted).
- `discover() -> Option<Credentials>`: scans processes named
  `LeagueClientUx`/`LeagueClientUx.exe` (works for Wine on Linux, because the
  Windows command line shows up in `/proc/<pid>/cmdline`), then falls back to
  lockfiles in `--install-directory`, default install paths, and common Wine
  prefixes.
- `LcuClient::new(creds) -> Result<LcuClient>`: reqwest client with basic
  auth. TLS: the client uses a self-signed Riot certificate, so certificate
  verification is disabled only for this client, and the client refuses any
  host other than `127.0.0.1`.
- Generic: `get<T>`, `get_opt<T>` (404 → `None`), `post<B,T>`, `put<B,T>`,
  `patch<B>`, `delete`.
- Typed helpers (all `async`): `current_summoner`, `gameflow_phase`,
  `gameflow_session`, `champ_select_session`, `accept_ready_check`,
  `perk_pages`, `current_perk_page`, `create_perk_page`, `delete_perk_page`,
  `set_current_perk_page`, `perk_inventory` (page count limits),
  `item_sets(summoner_id)`, `put_item_sets(summoner_id, sets)`,
  `set_summoner_spells(spell1, spell2)`, `ranked_stats(puuid)`,
  `current_ranked_stats`, `match_history(puuid, beg, end)`,
  `eog_stats_block`, `summoner_by_puuid`, `summoner_by_id`, `lobby`.
- `LcuEvents::connect(creds) -> Result<impl Stream<Item = LcuEvent>>`: WSS to
  `wss://127.0.0.1:<port>/`, sends `[5, "OnJsonApiEvent"]`, parses
  `[8, "OnJsonApiEvent", {uri, eventType, data}]` into
  `LcuEvent { uri: String, kind: EventKind(Create|Update|Delete), data: serde_json::Value }`.
- `models` module: serde structs for every payload above, `camelCase`,
  `#[serde(default)]` on fields the client may omit. Unknown fields ignored.
- `GameflowPhase` enum: `None, Lobby, Matchmaking, CheckedIntoTournament,
  ReadyCheck, ChampSelect, GameStart, FailedToLaunch, InProgress, Reconnect,
  WaitingForStats, PreEndOfGame, EndOfGame, TerminatedInError`, plus
  `Unknown(String)` for forward compatibility.

### rl-ddragon

- `DataDragon::new(cache_dir: PathBuf, locale: String)`.
- `versions()`, `latest_version()`.
- `load(version) -> Result<StaticData>`: fetches and caches
  `champion.json`, `item.json`, `runesReforged.json`, `summoner.json` under
  `cache_dir/<version>/<locale>/`. On network failure it loads the newest
  cached version.
- `StaticData`: `version`, `champions` (by numeric key and by string id),
  `items` (by id), `rune_trees`, `runes` (by perk id, includes the stat shards
  5001–5013 which `runesReforged.json` does not contain), `summoner_spells`
  (by numeric key).
- `champion_detail(version, id) -> Result<ChampionDetail>` (spells, passive,
  tips, lore) from `champion/<Id>.json`.
- `ImageCache::ensure(kind, name) -> Result<PathBuf>`: downloads once, returns
  the local path. Kinds: champion square, item, spell, passive, profile icon,
  rune (path from `runesReforged.json`, served from `/cdn/img/`).
- `patch_of(version: &str) -> String`: `"14.23.1"` → `"14.23"`.

### rl-riot-api

- `Platform` (NA1, EUW1, EUN1, KR, JP1, BR1, LA1, LA2, OC1, TR1, RU, PH2, SG2,
  TH2, TW2, VN2, ME1) and `Region` (Americas, Europe, Asia, Sea) with
  `Platform::region()` per Riot's routing table.
- `RiotApi::new(key, platform)`. Every request goes through a rate limiter
  that parses `X-App-Rate-Limit`, `X-Method-Rate-Limit` and their `-Count`
  headers, and honors `Retry-After` on 429. Defaults before the first response
  are the development key limits (20/1s, 100/120s).
- Endpoints: `account_by_riot_id`, `account_by_puuid`, `summoner_by_puuid`,
  `league_entries_by_puuid`, `apex_league(queue, tier)`,
  `league_entries(queue, tier, division, page)`, `match_ids_by_puuid(puuid,
  MatchQuery{queue, start, count, start_time})`, `match_by_id`,
  `timeline_by_id`, `active_game_by_puuid`, `top_masteries_by_puuid`.
- `dto` module: match-v5 `MatchDto`, `InfoDto`, `ParticipantDto` (including
  `perks`, `item0..6`, `summoner1Id/2Id`, `teamPosition`), `TimelineDto` with
  `ITEM_PURCHASED`, `ITEM_UNDO`, `ITEM_SOLD`, `SKILL_LEVEL_UP` events.

### rl-live-client

- `LiveClient::new()`; `all_game_data() -> Result<Option<AllGameData>>`
  (`None` when no game is running: connection refused or 404).
- `models`: `AllGameData { active_player, all_players, events, game_data }`.
- `timers` module, pure logic and fully unit tested:
  `ObjectiveTracker::update(&AllGameData) -> Vec<ObjectiveTimer>` for dragon,
  elder, baron, herald, voidgrubs, Atakhan and the six inhibitors, plus
  `CampTimer` for manual camp timers. All spawn and respawn durations live in
  one table with a comment naming the patch they were verified against.

### rl-stats

- `StatsDb::open(path)`, schema migrations, WAL mode.
- `ingest_match(&MatchDto, Option<&TimelineDto>)`, idempotent by match id.
- Aggregation per `(patch, champion_id, role)`: games, wins, bans, pick rate,
  rune pages, summoner spell pairs, starting items, core item paths (first
  three completed non-boots items in purchase order), boots, situational
  items, skill max order and first-levels order, matchups by opposing
  champion in the same role.
- `best_build(champion_id, role, patch) -> Option<Build>`, `tier_list(role,
  patch) -> Vec<TierEntry>`, `matchups(champion_id, role, patch)`.
- `Build` holds `RunePage { primary_style, sub_style, perks: [i64; 9] }` with
  the three stat shards last, `spells: [i64; 2]`, `starting_items`,
  `core_items`, `boots`, `situational_items`, `skill_order: Vec<Skill>`
  (Q/W/E/R per level 1–18), `skill_max: [Skill; 3]`, `games`, `win_rate`.
- `Overrides`: user JSON builds in `<config>/builds/<ChampionId>.json` that
  win over computed builds.
- `Crawler`: resumable background crawl (apex ladder seeds → match ids →
  matches and timelines → ingest), filtered to queue 420 and the current
  patch, with progress reporting and cancellation.

### rl-engine

- `Settings` (TOML at `<config_dir>/settings.toml`, written atomically):
  auto-accept, accept delay, auto-import runes / items / spells, flash key
  (D or F), rune page name prefix, region/platform, Riot API key (or the
  `RIOT_API_KEY` env var), locale, overlay toggles, crawler toggle.
- Pure planners, unit tested: `my_pick(session)` (locked pick, else hover
  or pick intent), `resolve_role` (assigned position, else the champion's
  most played role in stats), `plan_import(&PlanInput) -> ImportPlan` where
  `PlanInput` carries the champion, role, map, game mode, build, settings,
  static data and the client's current rune pages and inventory, flash key
  ordering, item set merging (only Riftlight sets for that champion are
  replaced), and rune page replacement: reuse an existing Riftlight page;
  else create one if a slot is free; else replace the selected editable
  page only when the user allowed it in settings; else report "no free
  page". Repeated champ select updates are deduplicated.
- `Engine::start(settings, paths) -> Result<EngineHandle>`. The crate
  re-exports the library crates (`rl_engine::lcu`, `ddragon`, `riot_api`,
  `live_client`, `stats`) so the app depends on `rl-engine` only.
- `EngineEvent`: connection state, summoner, ranked, gameflow phase, champ
  select view model (both teams, bans, timer, my champion and position),
  import result, match history, end of game summary, live game snapshot,
  objective timers, static data ready, crawler progress, summoner lookup
  result, notifications.
- `Command`: refresh, import now, update settings, lookup summoner by Riot ID,
  load champion build, start/stop crawler, start/reset camp timer, open
  overlay.

### riftlight (app)

- Sidebar navigation: Home (profile, ranks, recent matches), Champion Select
  (live), Champions (tier list, champion detail with build, runes, skills,
  matchups), Live Game (scoreboard, gold diff, objective timers), Summoner
  Search, Settings.
- Optional always-on-top overlay window with objective and camp timers.
- One `AppState` entity fed by the engine event bridge. Views read from it and
  send `Command`s.

## Color palette

`crates/app/src/theme.rs` must use these values. They follow the default dark
theme of blitz.gg (hue 222, eleven gray shades plus a red-pink primary),
converted from the site's CSS variables to hex. Only colors are matched;
Riftlight keeps its own name, logo, and icons. Font: Inter (fall back to the
system UI font).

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

`directories::ProjectDirs::from("gg", "riftlight", "Riftlight")`:

- config: `settings.toml`, `builds/`
- data: `stats.sqlite`
- cache: `ddragon/`, `images/`

## Testing

- `cargo test --workspace` must pass with no network and no League client.
- Parsers and planners use JSON fixtures under each crate's `tests/fixtures/`.
- Network code is tested against small local HTTP servers where practical.
