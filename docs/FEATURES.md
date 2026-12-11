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
| Arena builds and augments | Not built | None | `rl-blitz` has no Arena queue; the Arena champ select layout has no live data |

## Champion select

| Blitz feature | Riftlight status | Data source | Notes |
| --- | --- | --- | --- |
| Build panel (runes, spells, items, skill order) | Built | Blitz.gg (default), local stats, or your overrides | Per-part auto-import toggles next to each section |
| Build variants (playstyles) | Built | Blitz.gg | Best, Win Rate and Common order; clicking a variant shows and imports it |
| Teammate names and ranks | Built | LCU summoner and ranked endpoints | Enemies stay hidden until the client reveals them; cards show "Unranked" and a loading placeholder apart |
| Player cards: mastery, recent record, most played | Built | LCU match history per player, Riot API masteries (needs a key) | Mastery shows "0" without masteries for the champion |
| Bans and picks tier lists with champion popups | Built | Tier list of the chosen role; WR change from Blitz.gg | Click bans or picks through the LCU |
| Ban and pick suggestions with weights | Built | Tier list, Blitz.gg counters and damage, your masteries and recent games | Seven presets, locks, counter balance, mastery floor |
| Favorite bans and picks | Built | Recorded from completed actions while Riftlight runs | Right click removes one |
| Team damage bars, send to lobby chat | Built | Blitz.gg damage split per champion, LCU chat | Message is sent only on click |
| Lock in button | Built | LCU champ select actions | Shows while your turn runs and a champion is hovered |
| Focus Riftlight on champ select | Built | Gameflow phase | Off by default |
| ARAM and ARAM Mayhem bench, trades, champion choice | Built | LCU session, pickable champions, Blitz.gg win rates | Swaps and trades only on click |
| Synergy lists | Built | Blitz.gg `champion_synergies_stats_unlimited` | One list per ally with a champion and a role, outside the ban turn of draft queues; uses ranked solo data; needs Blitz.gg as the build source |
| Arena suggestions and build | Partial | None yet | Layout built and shown in demo mode; live Arena shows an empty state |
| Matchup, one-trick and pro builds | Not built | None | Premium on Blitz.gg; no source wired in |

## Champions and tier list

| Blitz feature | Riftlight status | Data source | Notes |
| --- | --- | --- | --- |
| Tier list per role | Built | Blitz.gg `champion_postmatch_stats` (Emerald+, world), else local stats | The older ranked tier list inside the Champions page; tiers 1 to 5 become S to D |
| Tier List menu (Ranked Solo Duo, ARAM Mayhem, League Classic, ARAM, URF, Arena, Arena 3v3) | Built | Blitz.gg stats tables (see DATA_SOURCES.md) | S to D blocks with role and search filters; rank and region filters where the API takes them. URF is empty while the mode is out of rotation. League Classic tiles use the normal champion art |
| Champion stats tables (Ranked, Mastery, ARAM, URF, Arena, Arena 3v3, Synergies) | Built | Blitz.gg stats tables | Sortable columns, tier badges, micro bars, patch win rate change, mastery trend. No local stats fallback for these tables |
| Rank and region filters | Built | Blitz.gg `tier` and `region` parameters | Shared by the stats and tier list pages; Arena, Arena 3v3 and ARAM Mayhem take no region |
| Champion page | Built | Blitz.gg data API; Data Dragon for abilities | Tabs: Build, ARAM Mayhem, Classic, ARAM, URF (greyed out without data), Arena, Pro Builds, One Tricks, Counters, Synergies, Abilities; needs Blitz.gg as the build source |
| Build card extras | Built | Blitz.gg `champion_builds_tags` | Variant sort, keystone options with win rates, spell pairs, skill order sample, one-trick builds, pro builds, matchup filter |
| Counters (strong and weak against) | Built | Blitz.gg `champion_matchups_stats` | Percentage points, win rate, games; "Laning Only" uses lane win rate |
| Synergies | Built | Blitz.gg `champion_synergies_stats_unlimited` | Per ally role, with name search |
| Damage breakdown, item performance, item builder | Built | Blitz.gg `champion_postmatch_stats`, `champion_item_stats`, build paths | Item builder steps through core paths, then items after the core |
| Key insights, similar champions | Built | Blitz.gg champion insights; Data Dragon class tags | Similar champions share the Data Dragon tags (Blitz.gg's own list is not used) |
| Pro builds and one-tricks | Built | Blitz.gg `pro_match_ids`, `otp_players` | Player pictures are initials or the champion portrait |
| ARAM Mayhem, Arena, League Classic | Built | Blitz.gg mode endpoints, CommunityDragon augment icons | Mastery and League Classic rune icons are drawn, not downloaded |
| Ability videos | Not built | None | The Abilities tab shows text from Data Dragon only |

## League Classic, augments and articles

| Blitz feature | Riftlight status | Data source | Notes |
| --- | --- | --- | --- |
| League Classic champion grid | Built | CommunityDragon champion summary | Clicking a champion opens its League Classic build tab |
| League Classic items with hover cards | Built | Data Dragon items on map 453 | Cost, stats, description and components |
| League Classic mastery calculator | Built | Blitz.gg static JSON, CommunityDragon icons | Left click adds, right click removes; row and 30 point limits; no share link |
| League Classic rune page calculator | Built | Blitz.gg static JSON, CommunityDragon icons | Click a rune to fill the next slot, click a slot to empty it; totals per stat; no share link |
| ARAM Mayhem and Arena augment tier lists | Built | Blitz.gg static JSON and data API, CommunityDragon icons | Search by name, description or champion; rarity filter |
| ARAM Mayhem update | Built | Blitz.gg static JSON for this and the previous patch | New and removed augments, headliners, Superstar Rank, band missions and rewards. No buff or nerf list, because no source compares augment numbers |
| Articles (list, News, Guides, detail) | Partial | Riot's League news pages | Real articles come from Riot, with the source and a link. Riot has no champion guides, so Guides is empty outside demo mode. Embedded build blocks appear only in demo guides. Table of contents entries do not scroll |

## Profile and match history

| Blitz feature | Riftlight status | Data source | Notes |
| --- | --- | --- | --- |
| Your profile, ranks, recent matches | Built | LCU summoner, ranked stats, last 20 games (each loaded in full) | Overview, Champion Pool and LP History tabs; champion performance, queues, recently played with and ARAM Mayhem cards come from those 20 games |
| Match cards grouped by session | Built | Same games | Clicking a card opens Match Details |
| End of game summary | Built | LCU end of game stats | Never seen with real data; demo mode does not include it |
| Summoner search (any player) | Built | Riot API with your key | Same profile layout as your own, with 10 matches; no masteries |
| LP history | Built | Recorded by Riftlight (`lp_history.json`) | Starts empty and grows as Riftlight sees ranked changes; games get an LP change only when two snapshots are one game apart |
| Match details scoreboard, stats, timeline, graphs | Built | LCU game and timeline (yourself), Riot match-v5 and timeline (looked-up players), player ranks per game | LCU timelines have no per-frame damage, so the damage graphs need Riot API data |
| Performance analysis (farming, combat, deaths) | Built | Blitz.gg `postmatch_stats` averages per champion, role and rank group | Scores and win probability change per death are estimates; Blitz.gg gives averages only, no percentiles |
| Win probability graph, MVP and badges | Built | Estimates from the timeline and the scoreboard | Formulas in `rl_engine::match_analysis` |
| Arena and ARAM Mayhem match details | Partial | Same as above | Augments show as placeholders with their ids; no augment names or icons yet |

## Live game and overlay

| Blitz feature | Riftlight status | Data source | Notes |
| --- | --- | --- | --- |
| Live Game page: team damage, player cards (rank, W/L, mastery, champion win rate and KDA, premades), build panel | Built | LCU gameflow session, ranked stats, mastery, match history; Riot API fallback (spectator-v5, league-v4, champion-mastery-v4); Blitz.gg damage and builds | Summoner's Rift, ARAM and Arena layouts |
| "Live Game" banner with a Return to game button on other pages during a game | Built | LCU gameflow phase | |
| Arena item and augment tiers | Partial | None yet | Layout and demo data only; no public source for Arena tiers was found |
| Loading screen overlay | Built | Same as the Live Game page | Lane matchup win rates show "--" until a source is wired; "Click to Hide" instead of a Space hotkey |
| Objective timers (dragon, baron, herald, voidgrubs, Atakhan, inhibitors) | Built | Live Client Data API events and game clock | Durations checked against patch 26.1 notes and the League wiki |
| Objective alerts | Built | Same as objective timers | 90 s before a spawn |
| Jungle camp timers | Partial | Manual | You click when a camp dies. Automatic detection is out of scope (below) |
| Benchmarking overlay and its settings panel | Built | Live Client Data API, Blitz.gg postmatch averages | CSM, GPM, KP, KDA and LVL against the target tier |
| Item value difference | Built | Live Client Data API item prices | Shown while dead, since a held Tab key cannot be detected |
| Skill order and trinket reminders | Built | Live Client Data API, build of the current champion | The skill marker sits above the level-up button so the button stays clickable |
| Ultimate timers | Partial | Live Client Data API levels | Shows ally ultimate ranks; cooldowns need game memory |
| ARAM health relic timers | Partial | Game clock | First spawns only; pickups are not in the API |
| Augment tier overlay (Arena, ARAM Mayhem) | Partial | None yet | Offers are not in the API; demo data only |
| Overlay windows | Partial | Same as above | One small window per widget, kept on top (`WS_EX_TOPMOST` on Windows). The game must run Borderless or Windowed. gpui has no click-through windows |

## App

| Blitz feature | Riftlight status | Data source | Notes |
| --- | --- | --- | --- |
| Settings dialog (App, League settings, Overlays, Account) | Built | Settings file | Every setting saves at once |
| Accounts on this computer | Built | LCU current summoner, kept in `seen_accounts` | Tiles in League settings, list with Forget in Account; Blitz accounts and payments have no equivalent |
| Per-overlay switches and Customize options | Built | Settings file | Objective notifications and minimap timers drive the overlay window; the other switches wait for their overlays |
| Language picker | Built | Data Dragon locales | Changes champion, item, rune and spell text; the UI itself stays English |
| Changelog | Built | Static list in the app | Riftlight's own releases |
| Feedback and bug report | Built | Browser only | Opens a prefilled GitHub issue; nothing is sent by the app |
| Support page | Built | None | Links to feedback and the project page |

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
