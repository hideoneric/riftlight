# Features

This table tracks implementation. **Built** means the app implements the
feature. **Partial** means the notes list gaps, including screens that only
have demo data. **Not built** marks planned work. The last table explains
what is out of scope.

The first recorded test with a real client and game was on 2026-11-25.
The fixes are on `main` and still need a full draft and game. See the
[verification notes](../HANDOFF.md#what-is-verified-and-what-is-not) for
the Windows demo checks and remaining live tests.

## Client automation

| Feature | Status | Data source | Notes |
| --- | --- | --- | --- |
| Auto-accept ready check | Built | LCU ready check | Off by default; delay 0 to 8 s; re-checks before accepting |
| Rune page import | Built | Build source, written with LCU perks endpoints | Overwrites a Riftlight page in place, else creates one; overwrites your selected page only if you allow it; never deletes a page |
| Item set import | Built | Build source, LCU item sets | Blocks: starting, core, boots, late, situational, consumables; the first block's title shows the skill order (first three levels and max order, with Aphelios and Udyr handled); only Riftlight's own set per champion is replaced |
| Summoner spell import | Built | Build source, LCU my-selection | Flash goes on the key you choose (D or F); spells the mode does not allow are skipped |
| Import on lock-in, or by button | Built | LCU champ select session | Lock-in imports the enabled parts and follows trades. A build you clicked for the pick stays its import. "Import now" requests all three parts, even for a hovered champion. |
| ARAM and URF builds | Built | Blitz.gg ARAM and URF queues | Picked from the queue id or map |
| Arena-specific build import | Not built | No Arena build queue in `rl-blitz` | Champ select shows the Arena build from Blitz.gg `arena_champion`, but Riftlight does not write it to the client. |

## Champion select

| Feature | Status | Data source | Notes |
| --- | --- | --- | --- |
| Build panel | Built | Blitz.gg by default, local stats or overrides | Hovering a champion opens Builds except during your ban turn. Runes, items and spells have separate import switches. Skill order is a recommendation. |
| Build variants, keystones and spell pairs | Built | Blitz.gg | Click a variant, keystone or spell pair to update the displayed build and import it. The import uses the enabled parts, or all three if none are enabled. The clicked build stays the pick's import on lock-in. |
| Teammate names and ranks | Built | LCU summoner and ranked endpoints | Cards distinguish loading, unranked and ranked players. Hidden players and failed lookups have no rank label. |
| Player cards: mastery, recent record, most played | Built | LCU match history and masteries per player, Riot API masteries as a fallback | Mastery shows "0" without masteries for the champion. ARAM and ARAM Mayhem cards show mastery only. |
| Bans and picks tier lists with champion popups | Built | Role tier list and Blitz.gg win rate changes | Clicking a ban suggestion, tier list row or favorite during your turn hovers the ban; the header's "Ban X" button confirms it. Turn off "1-Click Champion Picks" to hover a pick before locking it in. |
| Ban and pick suggestions with weights | Built | Tier list, Blitz.gg counters and damage, your masteries and recent games | Seven presets, locks, counter balance, mastery floor |
| Favorite bans and picks | Built | Recorded from completed actions while Riftlight runs | Right click removes one |
| Team damage bars, send to lobby chat | Built | Blitz.gg damage split per champion, LCU chat | Message is sent only on click |
| Ban and Lock in buttons | Built | LCU champ select actions | The header shows the action for a hovered champion during your turn, whether you hovered it in the client or in Riftlight. Riftlight sends it only on click. |
| Focus Riftlight on champ select | Built | Gameflow phase | Off by default |
| ARAM and ARAM Mayhem bench, trades, champion choice | Built | LCU session, ARAM Mayhem champion cards, Blitz.gg win rates | Swaps and trades only on click |
| Synergy lists | Built | Blitz.gg `champion_synergies_stats_unlimited` | With Blitz.gg as the build source, draft suggestions show a list for each eligible ally with a champion and role outside your ban turn. |
| Arena suggestions and build | Built | Blitz.gg `arena_champions`, `arena_trios` and `arena_champion`; saved favorites | Needs Blitz.gg as the build source. Crowd favorites, best champions, best 3v3 teams, the teammate's best duo partners and the pick's items and skill order. These are general tiers, not offers. |
| Matchup, one-trick and pro builds in champ select | Built | Blitz.gg `champion_builds_tags` (`match_up_champion_id`, `is_otp`), `pro_match_ids` | In draft with Blitz.gg as the build source, the Builds tab lists builds against the matchup from the header dropdown, one-trick builds and pro builds under the pick's own variants. Pro imports take the stat shards from the recommended build. |

## Champions and tier list

| Feature | Status | Data source | Notes |
| --- | --- | --- | --- |
| Tier list per role in champ select | Built | Blitz.gg `champion_postmatch_stats` (Emerald+, world) or local stats | Tiers 1 to 5 become S to D. |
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
| ARAM Mayhem and Arena champion tabs | Built | Blitz.gg mode endpoints and CommunityDragon icons | Both show augment stats. Arena also has item stats and skill order. |
| League Classic champion tab | Partial | Blitz.gg Classic builds | The build shows mastery initials. The separate mastery calculator below uses icons. |
| Ability videos | Not built | None | The Abilities tab shows Data Dragon icons, descriptions and ability stats. |

## League Classic, augments and articles

| Feature | Status | Data source | Notes |
| --- | --- | --- | --- |
| League Classic champion grid | Built | CommunityDragon champion summary | Clicking a champion opens its League Classic build tab |
| League Classic items with hover cards | Built | Data Dragon items on map 453 | Cost, stats, description and components |
| League Classic mastery calculator | Built | Blitz.gg static JSON, CommunityDragon icons | Left click adds, right click removes; row and 30 point limits; no share link |
| League Classic rune page calculator | Built | Blitz.gg static JSON, CommunityDragon icons | Click a rune to fill the next slot, click a slot to empty it; totals per stat; no share link |
| ARAM Mayhem and Arena augment tier lists | Built | Blitz.gg static JSON and data API, CommunityDragon icons | Search by name, description or champion; rarity filter |
| ARAM Mayhem update | Partial | Blitz.gg static JSON for this and the previous patch | Shows new and removed augments, headliners, Superstar Rank, missions and rewards. Section buttons filter the list without following the scroll. There is no buff or nerf comparison. |
| Articles (list, News, Guides, detail) | Partial | Riot's League news pages | The feed supplies news. Guides and embedded builds appear only in demo mode. The contents list does not jump to headings. Video links have no thumbnails. |

## Profile and match history

| Feature | Status | Data source | Notes |
| --- | --- | --- | --- |
| Your profile, ranks, recent matches | Built | LCU summoner, ranked stats and up to 20 recent games | Overview, Champion Pool and LP History tabs. If a full game request fails, the profile keeps the history entry. While the client is closed, the page shows the last account's saved profile (`last_profile.json`). |
| Match cards grouped by session | Built | Same games | Clicking a card opens Match Details |
| Post-game summary | Built | LCU end-of-game stats | Live Game shows the result and the match details scoreboard from the end-of-game stats, then the full match details (summary card, scoreboard and tabs) once the game appears in history. The engine reloads the history every 10 seconds, up to 12 times, until the game is listed. Try `RIFTLIGHT_PAGE=post_game` in demo mode. |
| Arena God Challenge card | Built | LCU challenges (challenge 602002) | Only for the logged-in player |
| Summoner search by Riot ID | Partial | Riot API with your key | Requests ranks and up to 20 matches on the selected platform. Only the latest search updates the profile. Rank and match errors appear alongside the available data. Search does not request masteries. |
| LP history | Built | Recorded by Riftlight (`lp_history.json`) | Starts empty and grows as Riftlight sees ranked changes; games get an LP change only when two snapshots are one game apart |
| Match details scoreboard, stats, timeline, graphs | Built | LCU game and timeline (yourself), Riot match-v5 and timeline (looked-up players), player ranks per game | LCU timelines have no per-frame damage, so the damage graphs need Riot API data |
| Performance analysis (farming, combat, deaths) | Built | Blitz.gg `postmatch_stats` averages per champion, role and rank group | Scores and win probability change per death are estimates; Blitz.gg gives averages only, no percentiles |
| Win probability graph, MVP and badges | Built | Estimates from the timeline and the scoreboard | Formulas in `rl_engine::match_analysis` |
| Arena and ARAM Mayhem match details | Built | Match data, Blitz.gg augment lists and CommunityDragon icons | Overview and Stats only. Known augments show names, descriptions and icons. Missing entries fall back to the augment ID. |
| Share the match summary card | Built on Windows and macOS | Riftlight's own window | Arena and ARAM Mayhem; copies the card as an image to the clipboard. Checked on Windows only. |

## Live game and overlay

| Feature | Status | Data source | Notes |
| --- | --- | --- | --- |
| Live Game player cards and team damage | Built | LCU roster, ranks, mastery and history, optional Riot API fallback and Blitz.gg damage stats | Summoner's Rift, ARAM and Arena layouts. Cards show rank, mastery, premades and recent results on the champion. |
| Live Game build panel | Partial | Champion and role build request | Changing the opponent does not fetch matchup builds. Changing the build tier reloads the selected build. |
| Live Game banner | Built | LCU gameflow phase | "Return to game" opens Live Game from other pages during a game. |
| Arena item and augment tiers in Live Game | Built | Blitz.gg `arena_champion` for your champion, augment names and icons from the Arena augment list | Your champion only; the champion menu shows a note for other players. ARAM Mayhem live games show no augment tiers. |
| Loading screen overlay | Partial | Live Game roster, LCU gameflow phase, Live Client Data API game clock | Shows only until the game starts, and never in Arena, whose loading screen has other places for its cards. Cards lie on League's own cards, in the same order. Lane matchup win rates show "--". Click to hide the overlay. |
| Objective timers (dragon, baron, herald, voidgrubs, Atakhan, inhibitors) | Built | Live Client Data API events and game clock | Durations checked against patch 26.1 notes and the League wiki |
| Objective alerts | Built | Same as objective timers | For 5 s, from 1 minute before a spawn. The size, the duration and up to 5 reminder times can be changed. |
| Jungle camp timers | Partial | Manual | Click when a camp dies. Both sides share one timer per camp type. |
| Jungle pathing | Partial | Settings only | You can select a mode, but no overlay draws a route. |
| Benchmarking overlay and its settings panel | Built | Live Client Data API, creep score read from the screen, Data Dragon item costs, Blitz.gg postmatch averages | CSM, GPM, KP, KDA and LVL against the target tier, as numbers from the first second. The API rounds CS down to tens, so CSM uses the number in the game's HUD when it can be read. macOS needs the Screen Recording permission for that. Not yet checked in a live game. |
| Item value difference | Built | Live Client Data API items, Data Dragon item costs, League's key bindings, the screen | One diamond per scoreboard row and one for the whole teams above the kill score. Compares item cost, since the API has no gold for other players. Shown while the scoreboard is open. A scoreboard opened with the toggle key is found on the screen, which on macOS needs the Screen Recording permission. Needs a check in a live game. |
| Skill order and trinket reminders | Built | Live Client Data API, build of the current champion | The skill marker sits above the level-up button so the button stays clickable |
| Ultimate timers | Partial | Ally ultimate orbs read from the screen, Data Dragon base cooldowns | Seconds left over each ally's orb, measured from the speed of its sweep. Right after a cast it shows the base cooldown with a "~". Not shown with the portraits on the left edge. macOS needs the Screen Recording permission. Needs a check in a live game. |
| ARAM health relic timers | Partial | Game clock | First spawns only; pickups are not in the API |
| Augment and Arena item offer overlays | Built | Card titles read from the screen, Blitz.gg tiers | Windows needs text recognition for the game's language. macOS needs the Screen Recording permission and is untested. |
| Overlay windows | Partial | gpui pop-ups, Windows window flags and the macOS window level | Use Borderless or Windowed mode. Clicks go through to the game, except on controls and the settings panel. The Windows and macOS visibility and click fixes need a live retest. |

## App

| Feature | Status | Data source | Notes |
| --- | --- | --- | --- |
| Settings dialog (App, League settings, Overlays, Account) | Built | Settings file and system keychain | Switches and menus save immediately. Text inputs save on Enter or loss of focus. Demo changes are temporary. |
| Accounts on this computer | Built | LCU current summoner, kept in `seen_accounts` | Tiles in League settings, list with Forget in Account; Blitz accounts and payments have no equivalent |
| Per-overlay switches and Customize options | Built | Settings file | The main overlay switch controls all widgets. Individual widgets also depend on game mode, player state and available data. |
| Language picker | Built | Data Dragon locales | Changes champion, item, rune and spell text; the UI itself stays English |
| Changelog | Partial | Static list in the app | Lists Riftlight releases without an unread indicator. |
| Feedback and bug report | Built | Browser only | Opens a prefilled GitHub issue; nothing is sent by the app |
| Support page | Built | None | Links to feedback and the project page |

## Out of scope

| Feature | Why |
| --- | --- |
| Automatic enemy summoner spell cooldowns | The game exposes them only in memory. Reading game memory breaks Riot's third-party rules |
| Enemy ultimate timers | Same: memory only. Teammates' orbs are on the screen |
| Automatic jungle camp kill detection | Same: memory only. Camp timers are manual instead |
| Anything that plays for you (auto-dodge, scripted inputs) | Gameplay automation breaks Riot's rules |
| Clip recording and highlights | Screen recording, not League data; outside this project |
| Other games (TFT, Valorant and so on) | Riftlight covers League of Legends only |
| Accounts, paid subscription, ads | Riftlight has no backend and no accounts |
