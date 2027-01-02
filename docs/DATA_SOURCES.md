# Data sources

This file lists every network endpoint Riftlight calls, how it authenticates,
how often it calls it, what it caches, and what happens when a call fails.
The code is the source of truth; the crate and function are named for each
source so you can check.

Riftlight never reads game memory, never injects into the game and never
automates gameplay. The only things it writes to the League client are rune
pages, item sets, summoner spells and the ready check accept, all through the
client's own local API.

## League Client (LCU)

Crate `rl-lcu`, used by `crates/engine/src/runtime.rs`.

Discovery (`rl_lcu::ProcessScanner`, every 2 s while disconnected; on
Windows it runs these steps only when a process named `LeagueClientUx.exe`
exists, otherwise it goes straight to the default lockfile paths):

1. Scan processes named `LeagueClientUx` or `LeagueClientUx.exe` and read
   `--app-port=` and `--remoting-auth-token=` from the command line. Under
   Wine the Windows command line shows up in `/proc/<pid>/cmdline`, so this
   works on Linux too. On Windows the names come from `EnumProcesses` and a
   Toolhelp snapshot, which open no process. Only `LeagueClientUx.exe` is
   opened, to read its command line and working directory. The game
   process is never opened.
2. Otherwise read the `lockfile` (`name:pid:port:password:protocol`) from
   the client's `--install-directory`, its working directory, the default
   Windows and macOS install paths, and the Wine prefixes `$WINEPREFIX`,
   `~/Games/league-of-legends`, `$XDG_DATA_HOME/leagueoflegends` and
   `~/.wine`.

Auth and transport:

- HTTP basic auth, user `riot`, password from the token. The token never
  appears in `Debug` output.
- `https://127.0.0.1:<port>`. The client's certificate is signed by Riot's
  own root, so certificate checks are off for this client only. The client
  refuses any other host, ignores proxies and never follows redirects.
- 3 s connect timeout, 15 s request timeout.
- No rate limit; it is a local API. The engine only calls it on events,
  on connect and on `Refresh`.

WebSocket: `wss://127.0.0.1:<port>/`, sends `[5, "OnJsonApiEvent"]` and keeps
only events for these resources (`rl_engine::uri::WATCHED`). On connect and on
`Command::Refresh` the engine GETs each of them once and treats the answer like
an event (404 counts as a delete).

| Resource | Used for |
| --- | --- |
| `/lol-gameflow/v1/gameflow-phase` | Phase changes, page auto-navigation, live polling mode |
| `/lol-gameflow/v1/session` | Map id and game mode for imports; the players of the current game for the Live Game page and the loading screen overlay (`teamOne`, `teamTwo`, and `playerChampionSelections` for their order) |
| `/lol-champ-select/v1/session` | Champ select view and auto-import |
| `/lol-lobby-team-builder/champ-select/v1/subset-champion-list` | The local player's ARAM Mayhem champion cards ("Pick a Champion"), an array of champion ids. Shown only while the session's `allowSubsetChampionPicks` is true |
| `/lol-matchmaking/v1/ready-check` | Auto-accept |
| `/lol-end-of-game/v1/eog-stats-block` | End of game summary on the Live Game page |
| `/lol-summoner/v1/current-summoner` | Logged-in player |
| `/lol-ranked/v1/current-ranked-stats` | Logged-in player's ranks |

`/riotclient/region-locale` gives the game's language, for the names on the
augment and Arena item cards.

REST calls the engine makes:

| Method and path | When | Failure |
| --- | --- | --- |
| `GET /lol-summoner/v1/current-summoner` | Item set import when the summoner id is not known yet | Import reports "Could not read the summoner for item sets" |
| `GET /lol-summoner/v2/summoners/puuid/{puuid}` | Live game, once per player without a Riot ID. Never in champ select, where an empty name means the game hides the player | Name stays unknown (logged at debug) |
| `GET /lol-ranked/v1/ranked-stats/{puuid}` | Live game, once per player per game | Riot API league entries, else no rank |
| `GET /lol-collections/v1/inventories/{summonerId}/champion-mastery` | Live game, once per player per game; champ select, once per visible player | Riot API top masteries, else no mastery |
| `GET /lol-match-history/v1/products/lol/{puuid}/matches?begIndex=0&endIndex=19` | Live game, once per player per game, for the record on the current champion | Card shows "--" |
| `GET /lol-ranked/v1/ranked-stats/{puuid}` | Champ select, once per visible player (one with a name and a PUUID); Match Details, once per player of the game | Rank stays unknown (logged at debug) |
| `GET /lol-match-history/v1/products/lol/current-summoner/matches?begIndex=0&endIndex=19` | Summoner change, Refresh, after a game | Warning toast; 404 is ignored |
| `GET /lol-challenges/v1/challenges/local-player` | With every load of the logged-in player's match history, for the Arena God Challenge card (challenge 602002) | The card is left out (logged at debug) |
| `GET /lol-match-history/v1/products/lol/{puuid}/matches?begIndex=0&endIndex=19` | Champ select, once per visible player (recent record per champion) | Stats stay "--" (logged at debug) |
| `PATCH /lol-champ-select/v1/session/actions/{id}` with `{"championId"}`, plus `"completed": true` to ban or lock in | User clicks a ban or pick suggestion, tier list row or favorite (a ban click only hovers), or the Ban or Lock in button | Warning toast |
| `POST /lol-champ-select/v1/session/bench/swap/{championId}` | User clicks a bench champion | Warning toast |
| `POST /lol-champ-select/v1/session/trades/{id}/request` | User clicks a teammate whose trade is `AVAILABLE` | Warning toast |
| `GET /lol-chat/v1/conversations`, `POST /lol-chat/v1/conversations/{id}/messages` with `{"body", "type": "chat"}` | User clicks a team damage bar (posts "Our team damage: 50% AD, 40% AP, 10% true") | Warning toast |
| `GET /lol-match-history/v1/games/{gameId}` | Profile, once per history entry (every player of the game); Match Details | Profile keeps the history entry's own data; Match Details shows an error with Retry |
| `GET /lol-match-history/v1/game-timelines/{gameId}` | Match Details (analysis, Timeline, Graphs, Win Probability) | Those parts show that no timeline is available |
| `GET /lol-matchmaking/v1/ready-check` | Re-check after the accept delay | No accept |
| `POST /lol-matchmaking/v1/ready-check/accept` | Auto-accept | Error toast |
| `PATCH /lol-champ-select/v1/session/my-selection` | Summoner spell import | Listed in the import report |
| `GET /lol-perks/v1/pages`, `GET /lol-perks/v1/inventory` | Rune import | No rune import if pages fail; inventory failure assumes a free slot |
| `PUT /lol-perks/v1/pages/{id}` | Overwrite a Riftlight page, or the selected page when allowed | 404 falls back to create; anything else leaves the old page untouched |
| `POST /lol-perks/v1/pages` | New rune page | Listed in the import report |
| `PUT /lol-perks/v1/currentpage` | Select the written page | Listed in the import report |
| `GET` and `PUT /lol-item-sets/v1/item-sets/{summonerId}/sets` | Item set import (merge, then write back) | Listed in the import report |

Champ select actions, trades, bench swaps and chat messages are sent only
after a click on that exact control. Riftlight never acts in champ select on
its own. The paths were checked against the community LCU schema mirror
(<https://www.mingweisamuel.com/lcu-schema/lcu/openapi.json>).

Riftlight never deletes rune pages or item sets. Item set merging replaces only
Riftlight's own set for that champion (uid `riftlight-<championId>`).

None of these calls has been made against a real League client yet. The paths
were checked against the LCU schema for client 16.21, and the payloads are
tested with synthetic fixtures.

## Live Client Data API

Crate `rl-live-client`.

- `GET https://127.0.0.1:2999/liveclientdata/allgamedata`. No auth.
- Same TLS rule as the LCU (Riot root, checks off, `127.0.0.1` only).
- 2 s connect timeout, 5 s request timeout.
- Polled every 1 s while the gameflow phase is `GameStart`, `InProgress` or
  `Reconnect`, or while the last poll returned data. Polled every 5 s while
  no League client is connected, so a game is still noticed after a client
  crash. Not polled otherwise.
- Connection refused, 404, 503 or a body with `errorCode` mean "no game
  yet" (`Ok(None)`). Other failures are logged as a warning, once per kind.
  The last data stays through one or two polls without data. After the third
  in a row, or the first once the client says the game is over, the engine
  sends `LiveGame(None)` and clears the camp timers.
- Objective timers come from the kill events in the `events` list and the
  game clock. Camp timers are manual.
- The overlay widgets read the same snapshot: CS, gold (current gold plus
  item costs), K / D / A, level and ability ranks of the active player,
  items, levels and death state of every player. An item's `price` is only
  the last step of its recipe, so GPM and the item value difference take the full
  cost from Data Dragon's `gold.total`. The API has no ability
  cooldowns, no ability ranks of other players, no augment or item offers
  and no relic pickups, so relic timers stop at the first spawn. The allies'
  ultimate cooldowns and the augment and Arena item offers come from the
  screen instead (see "Screen").
- `creepScore` is rounded down to a multiple of ten. Riot does this on
  purpose, so that tools cannot follow the enemy jungler by CS
  (<https://github.com/RiotGames/developer-relations/issues/416>). The
  benchmark box therefore reads the player's own exact CS from the screen
  (see "Screen"). Polling faster would not help. No rounding is reported for
  kills, deaths, assists, level or gold.

Tested only with synthetic fixtures. Not yet checked against a running game.

## Screen

`crates/app/src/offer_reader.rs`. While an ARAM Mayhem or Arena game is in
front and the augment or Arena item overlay is on, Riftlight copies the strip
of the primary screen that holds the three card titles, like a screenshot,
and reads it with the system's text recognition. The pixels stay in memory:
they are not saved or sent. It does not touch the game's process.

`crates/app/src/cs_reader.rs`. While the benchmark box shows CSM, Riftlight
copies the player's own creep score and the game clock from the top right
corner of the primary screen twice a second, and reads them the same way. A
reading counts only when the clock is the game's time, the number is at least
the API's value and less than ten above it, and two readings in a row agree.
A lower number than before must stay for six readings. Otherwise CSM uses the
API's rounded value. It reads no other player's CS. On macOS it uses the Screen
Recording permission when Riftlight has it and does not ask for it.

`crates/app/src/scoreboard.rs`. While a Summoner's Rift game is in front and
the item difference is on, a press of the scoreboard's toggle key makes
Riftlight copy a strip of 620x26 (on a 2000x1125 screen) around the line under
the scoreboard's header, to see whether the scoreboard is open. The same
rules hold: the pixels stay in memory.

`crates/app/src/ult_reader.rs`. While a Summoner's Rift or Howling Abyss game
is in front and the ultimate timers are on, Riftlight copies the strip of
340x26 (on a 2000x1125 screen, following the minimap's size and corner) with
the ultimate orbs over the four ally portraits twice a second. It measures how
much of each orb is blue and how fast that changes. Until the speed is known,
the timer uses the ultimate's base cooldown from Data Dragon. The same rules
hold: the pixels stay in memory. On macOS it uses the Screen Recording
permission when Riftlight has it and does not ask for it.

## Keyboard

`crates/app/src/scoreboard.rs`. In the same games Riftlight reads whether the
scoreboard keys and their modifiers are down, with `GetAsyncKeyState` on
Windows and `CGEventSourceKeyState` on macOS. It looks at no other keys,
installs no hook, keeps no record and sends no input.

## League's settings files

`<install folder>/Config/input.ini`, read only. `evtHoldShowScoreBoard` (Tab
by default) and `evtShowScoreBoard` (O) are the keys that open the scoreboard.
A value is a list of combinations such as `[Ctrl][Tab],[<Unbound>]`.

`<install folder>/Config/game.cfg`, read only. The `[HUD]` section gives the
minimap's size (`MinimapScale`), its corner (`FlipMiniMap`) and the side of
the ally portraits (`ShowTeamFramesOnLeft`). The minimap's frame is a square
of `(MinimapScale / 6 + 0.5) * 7 / 18` of the screen height; screenshots at
2.25 and 1.47 confirm it. The install folder comes from the client's command
line or the place of its lockfile.

## Data Dragon

Crate `rl-ddragon`. No auth, no API key, no documented rate limit.

| Request | Cached |
| --- | --- |
| `GET https://ddragon.leagueoflegends.com/api/versions.json` | At every start; the copy in the cache is the fallback |
| `GET /cdn/<version>/data/<locale>/champion.json`, `item.json`, `runesReforged.json`, `summoner.json` | Forever, under `~/.cache/riftlight/ddragon/<version>/<locale>/` |
| `GET /cdn/<version>/data/<locale>/champion/<Id>.json` | Forever, same folder (Champions page abilities) |
| `GET /cdn/<version>/img/{champion,item,spell,passive,profileicon}/<file>` | Forever, under `~/.cache/riftlight/images/<version>/` |
| `GET /cdn/img/<rune icon path>` | Forever, under `~/.cache/riftlight/images/` |
| `GET /cdn/img/champion/loading/<Id>_0.jpg` | Forever, under `~/.cache/riftlight/images/champion-loading/` (champ select and live game card art) |
| `GET /cdn/img/champion/splash/<Id>_0.jpg` | Forever, under `~/.cache/riftlight/images/champion-splash/` (art behind the live game build panel) |

- 10 s connect timeout, 60 s request timeout.
- Each image is downloaded once; concurrent requests for one file share a
  download. A cached JSON file that no longer parses is downloaded again.
- Offline, `load` falls back to the newest fully cached version for the
  locale. With no cache at all, static data fails to load: the app shows a
  warning, icons stay placeholders, and builds from Blitz.gg cannot be
  decoded (they need rune rows from Data Dragon).
- Stat shard icons are not in `runesReforged.json`; `rl_ddragon::STAT_SHARDS`
  adds them with their CDN paths.

A one-off check against the live CDN on version 16.23.1 passed.

The locale comes from `Settings::locale`, set in the language dialog (title
bar) or App settings. Changing it reloads static data in that locale; data
and images for other locales stay in the cache.

## Riot Web API

Crate `rl-riot-api`. Needs the user's own API key from
<https://developer.riotgames.com> (Settings, or the `RIOT_API_KEY`
environment variable). Sent as the `X-Riot-Token` header.

Routing: platform hosts (`na1`, `euw1`, ...) for summoner-v4, league-v4 and
champion-mastery-v4; regional hosts (`americas`, `europe`, `asia`, `sea`) for
match-v5; account-v1 uses the regional host, with `sea` mapped to `asia`.

| Endpoint | Used by |
| --- | --- |
| `GET /riot/account/v1/accounts/by-riot-id/{gameName}/{tagLine}` | Summoner search |
| `GET /lol/summoner/v4/summoners/by-puuid/{puuid}` | Summoner search |
| `GET /lol/league/v4/entries/by-puuid/{puuid}` | Summoner search; Match Details of a looked-up player, once per player of the game |
| `GET /lol/match/v5/matches/by-puuid/{puuid}/ids` | Summoner search (count 20), crawler (queue 420, count 20, `startTime`) |
| `GET /lol/match/v5/matches/{matchId}` | Summoner search (up to 20), Match Details of a looked-up player, crawler |
| `GET /lol/match/v5/matches/{matchId}/timeline` | Match Details of a looked-up player, crawler (current patch only) |
| `GET /lol/champion-mastery/v4/champion-masteries/by-puuid/{puuid}/top?count=50` | Live game fallback when the LCU has no mastery |
| `GET /lol/champion-mastery/v4/champion-masteries/by-puuid/{puuid}/top?count=200` | Champ select fallback when the LCU has no mastery and a key is set (mastery level on the card, comfort score) |
| `GET /lol/spectator/v5/active-games/by-summoner/{puuid}` | Live game player list when the LCU session has none (spectating) |
| `GET /lol/league/v4/{challenger,grandmaster,master}leagues/by-queue/RANKED_SOLO_5x5` | Crawler seeds |

`GET /lol/league/v4/entries/by-puuid/{puuid}` is also the live game rank
fallback when the LCU has no ranked stats for a player.

Implemented but not called yet: account-v1 by PUUID, league-v4 entries by
tier and division.

Rate limits:

- Every request waits in a client-side limiter that mirrors Riot's windows.
  It reads `X-App-Rate-Limit`, `X-Method-Rate-Limit` and the matching
  `-Count` headers from each response. Until the first response it assumes
  the development key limits, 20 requests per second and 100 per two
  minutes, per routing host.
- A 429 blocks the application or method scope (from
  `X-Rate-Limit-Type`) for `Retry-After` seconds (1 s when missing) and
  retries. 5xx responses retry with a backoff that starts at 500 ms and
  doubles. Both give up after 3 retries.
- 30 s request timeout.

A summoner search makes four requests plus one per match, up to 24
requests in total before retries. The crawler needs two requests
per new match (match and timeline) and runs one request at a time, so 100
requests per two minutes limit it to roughly 50 new matches per two minutes.
A full apex ladder crawl takes many hours.

Failures:

- 401 and 403 become `Unauthorized` and `Forbidden`. Development keys expire
  every 24 hours. The crawler stops. A search reports the failure.
- 404 on the account or summoner gives "No player named ..." or "... has no
  League of Legends profile on <platform>".
- Search reports rank and match list failures separately and counts failed
  individual matches. The profile keeps the data that loaded. Search does
  not request masteries.
- In the crawler, a single failed request is counted in
  `CrawlProgress::errors` and skipped. A bad key, a database error or no
  reachable ladder ends the run with an error toast.

What works without a key: everything except Summoner Search and the local
statistics crawler. Builds and tier lists come from Blitz.gg by default and
need no key.

Request handling has only been tested against local test servers. It has not
been run with a real key as part of this work.

## Blitz.gg website data API

Crate `rl-blitz`. The blitz.gg champion pages load their data from these
unauthenticated JSON endpoints. They are public but undocumented, not an
official API, and may change or disappear without notice.

Base URL: `https://data.v2.iesdev.com/api/v1/query_objects/prod/lol`
(`rl_blitz::DEFAULT_BASE_URL`, editable in Settings, Data).

| Request | Parameters | Used for |
| --- | --- | --- |
| `GET {base}/champion_builds_tags` | `champion_id`, `queue_id` (`RANKED_SOLO_5X5`, `HOWLING_ABYSS_ARAM` or `SUMMONERS_RIFT_URF`), and for ranked `build_tier` (`Standard` or `Pro`) and `individual_position` (`TOP`, `JUNGLE`, `MID`, `BOT`, `SUPPORT`) | Build variants for champ select, Live Game and the Champions page. `itemOrders` gives the most played component order of each core item, shown as the build order. `previous_patch_stats` gives the win rate change shown by the arrow in the build list. The crown button on the champion page asks for `Pro` instead of `Standard` |
| `GET {base}/champion_builds_tags` with `is_otp=true` or `match_up_champion_id` | as above | One-trick builds (rows carry the players) and builds against one opponent, on the champion page and in champ select (draft, with the pick's role and the build pool of the settings) |
| `GET {base}/champion_postmatch_stats` | `queue_id`, `tier=EMERALD+` (ranked only), `region=WORLD`, `columns=...`; the champion page adds `champion_id` and the columns `lane_win_rate`, `postmatch_damage` and `previous_patch_stats` | Tier list, champion stats, most popular role, strong and weak matchups, build ranking prior; champion page stat strip and damage breakdown. A second query per queue with the columns `postmatch_damage` and `previous_patch_stats` gives the champ select damage bars and the win rate change |
| same, `columns=champion_id,individual_position,games,postmatch_stats` | `tier` from `overlays.benchmarking.division` | Benchmark targets: sums of CS, gold, XP, kills, deaths, assists, kill participation and time played, divided by games |
| `GET {base}/champion_postmatch_stats` with `postmatch_stats` in `columns` | `champion_id`, `queue_id`, `individual_position` (when known), `tier` (rank group such as `EMERALD+` or `GOLD`, ranked only), `region=WORLD` | Match Details analysis: per-game averages of the champion (deaths, damage, minions, ability casts, gold, vision). Not cached; asked once per match and rank group |
| `GET {base}/champion_postmatch_stats` (stats tables) | `queue_id` (`RANKED_SOLO_5X5`, `HOWLING_ABYSS_ARAM` or `SUMMONERS_RIFT_URF`), `tier` (ranked only), `region`, `columns=champion_id,champion_role_tier_filtered,individual_position,patch,champion_role_pickrate,win_rate,champion_ban_rate,lane_win_rate,previous_patch_stats,is_most_popular_role,role_pct_games,games`, plus `mastery_stats` for the mastery table | Champion stats tables (Ranked, ARAM, URF, Mastery) and the Ranked, ARAM and URF tier lists |
| `GET {base}/champion_synergies_stats` | `queue_id=RANKED_SOLO_5X5`, `tier`, `region`, `individual_position` and `ally_individual_position` (for example `BOT` and `SUPPORT`) | Synergies table: duo tier, win rate, games |
| `GET {base}/arena_champions` | none (a `region` filter gives `invalid_filter_combination`) | Arena stats table and tier list: tier, average placement, top 1, 2 and 4 rates, pick rate, games. Arena champ select: crowd favorites (pick rate) and best champions (tier, then placement) |
| `GET {base}/arena_trios` | none | Arena 3v3 stats table and tier list; `champion_ids` is a string like `"1:83:427"`. Arena champ select: best 3v3 teams |
| `GET {base}/aram_mayhem_champions` | none | ARAM Mayhem tier list (tier only) |
| `GET {base}/champion_cms_tierlist` | `queue_id=CLASSIC_5x5` | League Classic tier list; ids are 60000 plus the champion key, with a tier per role and no patch |
| `GET {base}/champion_matchups_stats` | `champion_id`, `queue_id=RANKED_SOLO_5X5`, `tier` (the champion page's rank filter, `EMERALD+` by default), `region=WORLD`, `individual_position` | Counters tab and the matchup filter |
| `GET {base}/champion_synergies_stats_unlimited` | as above plus `ally_individual_position` | Synergies tab; champ select synergy lists (the ally's champion and role, with the local role as the ally role, `tier=EMERALD+`) |
| `GET {base}/otp_players` | `champion_id`, `individual_position` | One Tricks tab |
| `GET {base}/champion_item_stats` | `champion_id`, `individual_position`, `queue_id`, `tier` | Item performance table |
| `GET {base}/arena_champion` | `champion_id` | Arena tab; in Arena champ select the build of the local pick and the teammate's best partners (`teammates`); in an Arena game the local champion's item tiers, skill order and best augments |
| `GET {base}/aram_mayhem_champion` | `champion_id` | ARAM Mayhem augment tiers |
| `GET {base}/champion_cms_builds` | `champion_id=60000+id`, `queue_id=CLASSIC_5x5` | League Classic builds |
| `GET https://lol.v2.iesdev.com/lol/pro_match_ids` | `champion_id`, optional `role` | Pro builds on the champion page and in champ select (games under 20 minutes are dropped). Champ select imports take the stat shards from the pick's recommended build, because pro games list none |
| `GET https://utils.iesdev.com/static/json/lol/arena/<patch>/augments_en_us` and `.../lol/mayham/<patch>/augments_en_us` | none | Augment names, descriptions, rarity and icon file names |
| `GET https://utils.iesdev.com/static/json/nexus/lol/champion-insights` | none | Key insights, strengths and weaknesses |
| `GET https://blitz-cdn-plain.blitz.gg/blitz/lol/league-classic/masteries.json` and `runes.json` | `patch`, `lang=en_US` | League Classic mastery trees and rune stats |

- The champion page sends its rank filter as `tier` to the stats,
  matchups, synergies and item stats queries. Builds
  (`champion_builds_tags`) only exist for `build_tier` `Standard`
  (Platinum+) and `Pro` (Master+); other values return no builds. So the
  page asks for `Pro` when the filter is Master or above and `Standard`
  otherwise, and names the pool it shows.
- Stats table filters: `tier` is one of `IRON`, `BRONZE`, `SILVER`, `GOLD`,
  `PLATINUM`, `PLATINUM+`, `EMERALD`, `EMERALD+`, `DIAMOND`, `DIAMOND+`,
  `MASTER`, `MASTER+`, `GRANDMASTER` or `CHALLENGER` (`GOLD+` and
  `GRANDMASTER+` return no rows). `region` is `WORLD`, `NA`, `EUW`, `EUNE`,
  `KR`, `BR`, `LAN`, `LAS`, `OCE`, `RU`, `TR`, `JP`, `VN`, `TW` or `SG`.
  Ranked rows are role rows; Riftlight keeps a role when it has at least 10%
  of the champion's games (`role_pct_games`), as the website does. The API
  sends patches as `16.23`; Riftlight shows them as `26.23`, like the
  website. URF returns no rows while the mode is out of rotation.

- No auth. User agent `Riftlight/<version> (+League companion)`.
- 10 s connect and request timeouts.
- Responses are cached in memory for 2 hours (`CACHE_TTL`, the lifetime the
  website gives the same data). Concurrent requests for one key share one
  fetch. With a working API that is at most one build request per champion,
  role, queue and tier, plus one stats request per queue, every 2 hours.
- A failed stats request is reused for 2 minutes (`STATS_ERROR_BACKOFF`)
  before the next attempt. A failed build request is retried by the next
  call.
- Nothing from Blitz.gg is written to disk or committed to the repo. The test
  fixtures in `crates/blitz/tests/fixtures/` are synthetic.

Augment icons come from CommunityDragon
(`https://raw.communitydragon.org/latest/game/assets/ux/{cherry,kiwi}/augments/icons/<icon>`),
downloaded once into the image cache like Data Dragon images.

Riot's game art in the UI also comes from CommunityDragon, from the League
client's files under `https://raw.communitydragon.org/latest/plugins/`
(`ImageKind::ClientAsset`). The app requests every file once static data has
loaded (`crates/app/src/game_art.rs`) and shows its own drawn icons until a
file is on disk:

| Path under `latest/plugins/` | Use |
| --- | --- |
| `rcp-fe-lol-champ-select/global/default/svg/position-{top,jungle,middle,bottom,utility}.svg` | Role icons (tinted, dimmed part at 35%) |
| `rcp-fe-lol-static-assets/global/default/images/ranked-mini-crests/<tier>.svg` | Small rank crests (filters, player cards, tables) |
| `rcp-fe-lol-shared-components/global/default/<tier>.png` | Large rank crest (profile rank card) |
| `rcp-be-lol-game-data/global/default/content/src/leagueclient/gamemodeassets/{classic_sru,aram,gamemodex}/img/game-select-icon-active.png`, `.../cherry/img/icon-v2.png` | Game mode icons (stats and tier list headers, match header, profile queue rows) |
| `rcp-fe-lol-match-history/global/default/right_icons_grub.png` | Objective icons in the scoreboard (one sprite) |
| `rcp-fe-lol-store/global/default/storefront/addon/public/img/ric-lol-icon.svg` | League of Legends emblem (game switcher, dialogs, settings) |
| `rcp-be-lol-game-data/global/default/content/src/leagueclient/gamemodeassets/{classic_sru,aram}/img/parties-background.jpg`, `.../cherry/img/gameflow-background.jpg` | Map landscapes behind LP History and the champ select panel |
| `rcp-be-lol-game-data/global/default/assets/characters/<champion>/skins/base/images/<champion>_splash_centered_0.jpg` | Splash art with the champion in the middle (ARAM pick cards, Arena and ARAM Mayhem match details) |
| `rcp-fe-lol-jade/global/default/{masteries-background,req_bar_long_max,req_bar_long_disabled}.png` | League Classic mastery trees: painted panel and connectors |
| `rcp-fe-lol-jade/global/default/{runesbackground,runetargetred,runetargetyellow,runetargetblue,runetargetblack}.png` | League Classic rune board and its empty slots |
| `rcp-fe-lol-jade/global/default/old_sr_illustration.png` | Backdrop of the League Classic pages |

`<tier>` is `iron` to `challenger`, `<champion>` is Data Dragon's champion
id, both lowercase. The landscapes, splash arts and League Classic files are
requested by the pages that draw them, not at the start.

Failures: every error is an `rl_blitz::Error`. The engine treats it as "no
Blitz.gg data", falls back to local statistics, and shows a short reason in the
build label ("Blitz.gg is unavailable: no connection.") or the tier list note.
A decoded variant whose rune page fails validation is dropped.

Verification: the ignored live tests (`cargo test -p rl-blitz -- --ignored`)
matched the website for Ahri mid and Jinx bot on patch 16.23.
`live_meta_tables` loaded every stats table on patch 16.23 (Ranked 269 rows,
ARAM 173, URF 0, Mastery 381, Synergies 200, Arena 173, Arena 3v3 13, ARAM
Mayhem 173, League Classic 149). The [16.24 comparison](WINDOWS_VERIFICATION.md#live-blitz-comparison)
repeated the live checks after the decoder changes. All five tests passed,
but several default recommendations differed from the website.

A failed benchmark request shows an error with Retry in the Match Details
analysis. The rest of the page does not need Blitz.gg.

## Recorded and estimated data

No source reports these, so Riftlight records or computes them.

- LP history. The engine saves a snapshot of a player's ranked standing
  whenever it differs from the last one: the LCU's ranked stats for the
  logged-in player, league-v4 entries for a looked-up player. The file is
  `lp_history.json` next to the settings file and stays on the computer.
  A game gets an LP change only when two snapshots are one game apart.
- Last profile. The engine saves the logged-in player's profile as the LCU
  reported it, to show it while the client is closed. The file is
  `last_profile.json` in the data folder and stays on the computer.
- Performance score (MVP and the "Nth" pills), win probability, analysis
  scores and the gold value of missed CS. The formulas are in the
  `rl_engine::match_analysis` module docs. The UI labels them as
  estimates.

## Content pages: League Classic, augments, articles

Module `rl_engine::content` (`client.rs` fetches and caches, `parse.rs` and
`markup.rs` are pure). The app asks with `Command::LoadContent` and gets
`EngineEvent::Content`, on failure too.

| Request | Used for |
| --- | --- |
| `GET https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/champion-summary.json` | League Classic champions (ids 60001 and up are the champion key plus 60000) |
| `GET .../v1/champion-icons/<classic id>.png` (same CommunityDragon root) | League Classic portraits |
| `GET https://utils.iesdev.com/static/json/lol/riot/versions` | Current and previous patch for the files below (Blitz.gg static JSON) |
| `GET https://blitz-cdn-plain.blitz.gg/blitz/lol/league-classic/masteries.json?patch=<version>&lang=en` | League Classic mastery trees |
| `GET https://blitz-cdn-plain.blitz.gg/blitz/lol/league-classic/runes.json?patch=<version>&lang=en` | League Classic runes |
| `GET .../assets/loadouts/jademasteries/<id>_on.png` and `_off.png`, `.../assets/loadouts/jaderunes/<icon>.png` (CommunityDragon) | Mastery and rune icons |
| `GET .../rcp-be-lol-game-data/global/default/v1/jade-perks.json` (CommunityDragon) | Icon of each League Classic rune |
| `GET https://utils.iesdev.com/static/json/lol/mayham/<patch>/augments_en_us`, `arena/<patch>/augments_en_us` | Augment names, descriptions (stat icons as `%i:<name>%`, drawn as Riftlight's own icons for the common stats), rarity, icon file names. The offer overlays load the same file in the game's language (`augments_<locale>`), and Arena item names from Data Dragon's `item.json` |
| `GET {blitz base}/aram_mayhem_augments`, `GET {blitz base}/arena_augments` (Blitz.gg data API, base URL from Settings) | Augment tiers and top champions |
| `GET https://utils.iesdev.com/static/json/lol/mayham/<patch>/stages_en_us`, `missions_en_us`, `rewards_en_us` | ARAM Mayhem headliners, audition missions, Superstar Rank and band rewards |
| `GET .../assets/ux/kiwi/augments/icons/<file>`, falling back to `.../ux/cherry/augments/icons/<file>`, and `https://raw.communitydragon.org/latest/game/unknown/<hash>.png` | Augment, headliner and reward icons |
| `GET https://www.leagueoflegends.com/<locale>/news/` | Article list (the page data in the `__NEXT_DATA__` script) |
| `GET https://www.leagueoflegends.com/<locale>/news/<...>/` | One article (masthead and rich text blades) |
| `GET https://cmsassets.rgpub.io/...` | Article cover and banner images |
| `GET https://i.ytimg.com/vi/<video>/maxresdefault.jpg` | YouTube's thumbnail of a video in an article, when that article is opened |

League Classic items need no extra request: they are the Data Dragon items
with ids 770000 to 779999 that are available on map 453.

- No auth, user agent `Riftlight/<version>`, 10 s connect and 30 s request
  timeouts.
- Text responses are cached in memory: Blitz.gg and CommunityDragon data for
  2 hours, the news list for 15 minutes, articles for 1 hour. Failures are
  not cached.
- Images are downloaded once to `<images dir>/content/` under a hash of the
  URL. Only HTTPS URLs on `raw.communitydragon.org`, `cmsassets.rgpub.io`,
  `ddragon.leagueoflegends.com` and `i.ytimg.com` are fetched. A JPEG, PNG or WebP image wider
  than 2112 px (the page's maximum width at a display scale of two) is
  scaled down to that width once, on disk, because the UI decodes every
  image at full size. A thumbnail request (article cards) also writes a
  copy scaled down to cover the requested size, `<hash>-<w>x<h>.<ext>`
  next to the full image, once.
- Only article URLs on `https://www.leagueoflegends.com/` are opened. Every
  article page names Riot Games as the source and links to the original.
- Nothing from these sources is committed. The parser tests in
  `crates/engine/tests/content.rs` use synthetic inputs; the ignored live
  test `crates/engine/tests/content_live.rs` hits every source.

Failures: each request answers with an `Err(String)` message. The page shows
it with a Retry button. When the augment tier request fails, the augments
still show, without tiers. Riot's news feed has no champion guides, so the
Guides filter shows its empty state with real data.

## GitHub releases (update check)

Module `rl_engine::update`, called once by the runtime at startup and again
when `check_for_updates` is turned back on.

| Request | Used for |
| --- | --- |
| `GET https://api.github.com/repos/hideoneric/riftlight/releases/latest` | The newest published release (GitHub leaves out drafts and pre-releases) |
| `GET https://github.com/hideoneric/riftlight/releases/download/<tag>/<file>` | The installer, only after the user clicks Update. GitHub redirects to its file host |

- No auth, user agent `Riftlight/<version>`, `Accept:
  application/vnd.github+json`, 10 s connect and 20 s request timeouts.
  Unauthenticated calls share GitHub's limit of 60 per hour per IP address;
  one call per start stays far below it.
- Only `tag_name`, `html_url` and each asset's `name`,
  `browser_download_url`, `size` and `digest` are read. A tag that is not a
  plain `vX.Y.Z` version is ignored, and a release URL outside
  `https://github.com/` is replaced by the project's releases page.
- The file for this platform is `Riftlight-<version>-setup.exe` on Windows
  (only for a copy the installer put in place, with `unins000.exe` next
  to it) and `Riftlight-macos-intel.zip` on macOS (`-arm.zip` for an
  Apple Silicon build). It is offered only when its URL is
  on `https://github.com/` and it has a `sha256:` digest. The download goes
  to `<cache>/updates` (emptied first), with a 30 s read timeout, and is
  deleted unless its size and SHA-256 match.
- Nothing is cached and nothing is sent besides the request itself.
  Turning off Settings, App, "Check for updates" stops the call.

Failures: network errors and error statuses send no event and log at
`debug`. The API answers 404 while the repository is private or has no
release, so the check stays silent then.

## Links opened in the browser

Riftlight opens these with the system browser; the app itself sends no
request and no user data:

- Feedback dialog: `https://github.com/hideoneric/riftlight/issues/new`
  with `title`, `body` and `labels` query parameters filled from the form
  (and, when the switch is on, the app version, OS and CPU architecture).
  The user reviews and submits the issue on GitHub.
- Support page: the project page `https://github.com/hideoneric/riftlight`.
- Title bar "Update" button: the release page from the update
  check, always on `https://github.com/`.
- Setup dialog: `https://developer.riotgames.com`, where players get a
  Riot API key.
