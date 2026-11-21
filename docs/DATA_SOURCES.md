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

Discovery (`rl_lcu::discover`, every 2 s while disconnected):

1. Scan processes named `LeagueClientUx` or `LeagueClientUx.exe` and read
   `--app-port=` and `--remoting-auth-token=` from the command line. Under
   Wine the Windows command line shows up in `/proc/<pid>/cmdline`, so this
   works on Linux too.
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
| `/lol-gameflow/v1/session` | Map id and game mode for imports |
| `/lol-champ-select/v1/session` | Champ select view and auto-import |
| `/lol-matchmaking/v1/ready-check` | Auto-accept |
| `/lol-end-of-game/v1/eog-stats-block` | End of game summary on Home |
| `/lol-summoner/v1/current-summoner` | Logged-in player |
| `/lol-ranked/v1/current-ranked-stats` | Logged-in player's ranks |

REST calls the engine makes:

| Method and path | When | Failure |
| --- | --- | --- |
| `GET /lol-summoner/v1/current-summoner` | Item set import when the summoner id is not known yet | Import reports "Could not read the summoner for item sets" |
| `GET /lol-summoner/v2/summoners/puuid/{puuid}` | Champ select, once per player without a Riot ID | Name stays unknown (logged at debug) |
| `GET /lol-ranked/v1/ranked-stats/{puuid}` | Champ select, once per player | Rank stays unknown (logged at debug) |
| `GET /lol-match-history/v1/products/lol/current-summoner/matches?begIndex=0&endIndex=19` | Summoner change, Refresh, after a game | Warning toast; 404 is ignored |
| `GET /lol-matchmaking/v1/ready-check` | Re-check after the accept delay | No accept |
| `POST /lol-matchmaking/v1/ready-check/accept` | Auto-accept | Error toast |
| `PATCH /lol-champ-select/v1/session/my-selection` | Summoner spell import | Listed in the import report |
| `GET /lol-perks/v1/pages`, `GET /lol-perks/v1/inventory` | Rune import | No rune import if pages fail; inventory failure assumes a free slot |
| `PUT /lol-perks/v1/pages/{id}` | Overwrite a Riftlight page, or the selected page when allowed | 404 falls back to create; anything else leaves the old page untouched |
| `POST /lol-perks/v1/pages` | New rune page | Listed in the import report |
| `PUT /lol-perks/v1/currentpage` | Select the written page | Listed in the import report |
| `GET` and `PUT /lol-item-sets/v1/item-sets/{summonerId}/sets` | Item set import (merge, then write back) | Listed in the import report |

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
  yet" (`Ok(None)`). Other failures are logged at debug and treated the
  same way. When data stops, the engine sends `LiveGame(None)` and clears the
  camp timers.
- Objective timers come from the kill events in the `events` list and the
  game clock. Camp timers are manual.

Tested only with synthetic fixtures. Not yet checked against a running game.

## Data Dragon

Crate `rl-ddragon`. No auth, no API key, no documented rate limit.

| Request | Cached |
| --- | --- |
| `GET https://ddragon.leagueoflegends.com/api/versions.json` | At every start; the copy in the cache is the fallback |
| `GET /cdn/<version>/data/<locale>/champion.json`, `item.json`, `runesReforged.json`, `summoner.json` | Forever, under `~/.cache/riftlight/ddragon/<version>/<locale>/` |
| `GET /cdn/<version>/data/<locale>/champion/<Id>.json` | Forever, same folder (Champions page abilities) |
| `GET /cdn/<version>/img/{champion,item,spell,passive,profileicon}/<file>` | Forever, under `~/.cache/riftlight/images/<version>/` |
| `GET /cdn/img/<rune icon path>` | Forever, under `~/.cache/riftlight/images/` |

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
| `GET /lol/league/v4/entries/by-puuid/{puuid}` | Summoner search |
| `GET /lol/match/v5/matches/by-puuid/{puuid}/ids` | Summoner search (count 10), crawler (queue 420, count 20, `startTime`) |
| `GET /lol/match/v5/matches/{matchId}` | Summoner search (up to 10), crawler |
| `GET /lol/match/v5/matches/{matchId}/timeline` | Crawler, current patch only |
| `GET /lol/champion-mastery/v4/champion-masteries/by-puuid/{puuid}/top?count=10` | Summoner search |
| `GET /lol/league/v4/{challenger,grandmaster,master}leagues/by-queue/RANKED_SOLO_5x5` | Crawler seeds |

Implemented but not called yet: account-v1 by PUUID, league-v4 entries by
tier and division, spectator-v5 active game by PUUID.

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

What that means in practice with a development key: a summoner search makes
about 15 requests, so it takes a few seconds. The crawler needs two requests
per new match (match and timeline) and runs one request at a time, so 100
requests per two minutes limit it to roughly 50 new matches per two minutes.
A full apex ladder crawl takes many hours.

Failures:

- 401 and 403 become `Unauthorized` and `Forbidden`. Development keys expire
  every 24 hours, which shows up this way. The crawler stops; a search shows
  the error text.
- 404 on the account or summoner gives "No player named ..." or "... has no
  League of Legends profile on <platform>".
- In a search, failures of league entries, masteries, the match id list or
  single matches are logged and leave that part empty. The UI cannot tell
  "failed" from "none".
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
| `GET {base}/champion_builds_tags` | `champion_id`, `queue_id` (`RANKED_SOLO_5X5`, `HOWLING_ABYSS_ARAM` or `SUMMONERS_RIFT_URF`), and for ranked `build_tier` (`Standard` or `Pro`) and `individual_position` (`TOP`, `JUNGLE`, `MID`, `BOT`, `SUPPORT`) | Build variants for champ select and the Champions page |
| `GET {base}/champion_postmatch_stats` | `queue_id`, `tier=EMERALD+` (ranked only), `region=WORLD`, `columns=...` | Tier list, champion stats, most popular role, strong and weak matchups, build ranking prior |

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

Failures: every error is an `rl_blitz::Error`. The engine treats it as "no
Blitz.gg data", falls back to local statistics, and shows a short reason in the
build label ("Blitz.gg is unavailable: no connection.") or the tier list note.
A decoded variant whose rune page fails validation is dropped.

Verification: the ignored live tests (`cargo test -p rl-blitz -- --ignored`)
matched the website for Ahri mid and Jinx bot on patch 16.23. The decoder was
changed after that run (exclusive items, starting item order, keystone
fallback) and the live tests were not re-run as part of this work.
