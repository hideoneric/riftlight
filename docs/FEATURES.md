# Features

This file maps the features of the Blitz.gg League app to Riftlight. The
status column uses four words:

- Built means the code exists and has unit tests or a demo-mode screenshot.
- Partial means part of the feature exists; the notes say what is missing.
- Not built means it is in scope, but nobody has written it yet.
- Out of scope means Riftlight will not do it; the table at the end says why.

Nothing has been tested against a real League client or a running game yet,
so every "Built" feature that talks to the client is unverified in practice.
See [HANDOFF.md](../HANDOFF.md) for what was verified and how.

## Client automation

| Blitz feature | Riftlight status | Data source | Notes |
| --- | --- | --- | --- |
| Auto-accept ready check | Built | LCU ready check | Off by default; delay 0 to 8 s; re-checks before accepting |
| Rune page import | Built | Build source, written with LCU perks endpoints | Overwrites a Riftlight page in place, else creates one; overwrites your selected page only if you allow it; never deletes a page |
| Item set import | Built | Build source, LCU item sets | Blocks: starting, core, boots, late, situational, consumables; only Riftlight's own set per champion is replaced |
| Summoner spell import | Built | Build source, LCU my-selection | Flash goes on the key you choose (D or F); spells the mode does not allow are skipped |
| Import on lock-in, or by button | Built | LCU champ select session | "Import now" also works on a hovered champion; follows champion trades |
| ARAM and URF builds | Built | Blitz.gg ARAM and URF queues | Picked from the queue id or map |
| Arena builds and augments | Not built | None | `rl-blitz` has no Arena queue; Arena champ selects get no Blitz.gg build |

## Champion select

| Blitz feature | Riftlight status | Data source | Notes |
| --- | --- | --- | --- |
| Build panel (runes, spells, items, skill order) | Built | Blitz.gg (default), local stats, or your overrides | Per-part auto-import toggles next to each section |
| Build variants (playstyles) | Partial | Blitz.gg | The Champions page lists every variant; champ select uses the first valid one |
| Teammate names and ranks | Built | LCU summoner and ranked endpoints | Enemies stay hidden until the client reveals them |
| Teammate win rates, recent games, one-trick tags | Not built | Would need Riot API calls per player | Champ select shows only names, ranks and spells |
| Ban suggestions | Partial | Tier list of the chosen role | The Ban button only shows a hint; there is no engine command to hover a ban |
| Matchup-specific builds | Not built | None | No source wired in |
| Pick-turn indicator | Not built | LCU session | The view model has no "your turn" flag yet |

## Champions and tier list

| Blitz feature | Riftlight status | Data source | Notes |
| --- | --- | --- | --- |
| Tier list per role | Built | Blitz.gg `champion_postmatch_stats` (Emerald+, world), else local stats | Ranked solo only; tiers 1 to 5 become S to D |
| Champion build page | Built | Blitz.gg builds and stats; Data Dragon for abilities | Build, Counters and Abilities tabs; Platinum+ or Master+ pool |
| Counters (strong and weak against) | Built | Blitz.gg champion ids, or local matchups | With Blitz.gg there are no per-matchup win rates |
| Damage breakdown, item performance, build guides | Not built | None | No source in the engine |
| Pro builds and one-tricks | Not built | None | No source wired in |

## Profile and match history

| Blitz feature | Riftlight status | Data source | Notes |
| --- | --- | --- | --- |
| Your profile, ranks, recent matches | Built | LCU summoner, ranked stats, last 20 games | Champion performance and champion pool come from those 20 games |
| End of game summary | Built | LCU end of game stats | Never seen with real data; demo mode does not include it |
| Summoner search (any player) | Built | Riot API with your key | Ranks, 10 matches, top 10 masteries, recently played with |
| LP history | Not built | None | Neither the LCU nor the Riot API has LP history; Riftlight would have to record it over time |
| Match detail gauges, benchmarks, badges | Not built | None | No source in the engine |

## Live game and overlay

| Blitz feature | Riftlight status | Data source | Notes |
| --- | --- | --- | --- |
| Live scoreboard (items, CS, KDA, gold difference) | Built | Live Client Data API | Gold is item value, since the API reports no player gold for others |
| Loading screen player cards | Partial | Live Client Data API, Data Dragon | Shows current-game stats and class tags; no historical win rates |
| Objective timers (dragon, baron, herald, voidgrubs, Atakhan, inhibitors) | Built | Live Client Data API events and game clock | Durations checked against patch 26.1 notes and the League wiki |
| Jungle camp timers | Partial | Manual | You click when a camp dies. Automatic detection is out of scope (below) |
| In-game overlay window | Partial | Same as above | One window with objective and camp timers. Wayland cannot keep it on top or place it |
| Build, skill order and trinket reminders in game | Not built | None | Only timers are in the overlay |
| CS and gold benchmarks | Not built | None | No benchmark data |

## Out of scope

| Blitz feature | Why |
| --- | --- |
| Automatic enemy summoner spell cooldowns | The game exposes them only in memory. Reading game memory breaks Riot's third-party rules |
| Teammate and enemy ultimate timers | Same: memory only |
| Automatic jungle camp kill detection | Same: memory only. Camp timers are manual instead |
| Anything that plays for you (auto-dodge, scripted inputs) | Gameplay automation breaks Riot's rules |
| Clip recording and highlights | Screen recording, not League data; outside this project |
| Other games (TFT, Valorant and so on) | Riftlight covers League of Legends only |
| Blitz accounts, Pro subscription, ads | Riftlight has no backend and no accounts |
| Blitz name, logo, icons, artwork | Riftlight keeps its own identity; only the color palette follows blitz.gg, by the owner's choice |
