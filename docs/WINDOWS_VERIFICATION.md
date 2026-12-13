# Windows verification, 2026-12-12

[Issue #10](https://github.com/hideoneric/blitzgg-rust/issues/10) remains open.
This run used Windows 11, native x64 MSVC and the app at
[`545ea46`](https://github.com/hideoneric/blitzgg-rust/commit/545ea464fdd8c95dc2d73be80373553f90a44a67).
League was closed and no Riot API key was available. No game, queue or
real client write took place.

Earlier evidence came from the November 25 client run and Windows demo
checks in PRs [#2](https://github.com/hideoneric/blitzgg-rust/pull/2),
[#12](https://github.com/hideoneric/blitzgg-rust/pull/12) and
[#13](https://github.com/hideoneric/blitzgg-rust/pull/13). Those PRs covered
some navigation, scrolling, the return banner, window controls and tooltip
wrapping. The results below are new.

## Windows clicks

Run this in PowerShell, changing the start page and optional state for
each case. The checks used a separate desktop, targeted Win32 messages
and window captures. They covered every main page type, with selected
controls on each.

```powershell
$env:RIFTLIGHT_DEMO = '1'
$env:RIFTLIGHT_WINDOW_TITLE = "rl-check-$PID"
$env:RIFTLIGHT_PAGE = 'home'
Remove-Item Env:RIFTLIGHT_DEMO_STATE -ErrorAction SilentlyContinue
cargo run -p riftlight
```

| Start page | Action and result |
| --- | --- |
| `home` | Champion Pool and LP History switched views. Mouse Back and Forward revisited both. On Overview, wheel down and click Show More. Champion Performance expanded from four rows to seven. |
| `home` | Click the first match. Combat replaced Farming. Stats, Timeline, Graphs and Win Probability each replaced the Overview table. |
| `home` | Hover Champions and choose Ranked Solo/Duo Stats. Clicking Pick Rate twice reversed the order. Typing Ahri left one row. Enter opened the build. Counters showed the matchup tables and Abilities showed spell details. |
| `tier_list` | World opened the region menu. Search for Jinx and click the remaining tile. Her bot build opened. |
| `home` | Ctrl+K and a title bar click both opened search. Typing required an extra click inside the field, [#16](https://github.com/hideoneric/blitzgg-rust/issues/16). After that, Enter opened Lux or the synthetic profile `Quartz#TEST`. |
| `home` | The League Classic menu opened Champions, Items, Masteries and Runes. Hovering Infinity Edge showed its tooltip. Spending and resetting one point restored 30 available. Adding a rune changed Statistics and Clear Runes emptied it. |
| `augments_aram_mayhem` | Typing Quiet left one card. Clicking its first portrait opened Syndra's Mayhem build. On the update page, Removed Augments hid the other sections. |
| `articles` | Open the Ahri guide and scroll to its build. Clicking the build variant opened Ahri's champion page. |
| `support` | Report a Bug opened Feedback. Escape dismissed it. The title bar opened Language and Changelog. No feedback was submitted. |
| `settings_league` | Toggled rune import off and back on. App Settings and Overlays opened. Customize on Objective Notifications exposed size, duration and reminders. Demo settings do not persist. |
| `champ_select` | Set `RIFTLIGHT_DEMO_STATE=picks`. Show More expanded the tier list and clicking Ahri produced a demo pick notification. With `builds`, changing the keystone and spells moved the selection. Import now reported runes, items and spells. |
| `live_game` | The first allied portrait opened Darius. Return to game restored the roster. Clicking the player's name opened the profile. |
| `post_game` | Match Details opened, but the champion and duration differed between the two demo fixtures, [#18](https://github.com/hideoneric/blitzgg-rust/issues/18). |
| `overlay` | The Timers, Benchmark, Ultimates and Trinket windows rendered. Their extended styles included `WS_EX_TOPMOST` and `WS_EX_NOACTIVATE` on two samples two seconds apart. Actual stacking and focus over League remain untested. |

## Live Blitz comparison

All five tests passed with `cargo test -p rl-blitz -- --ignored --nocapture`.
The engine's `cargo test -p rl-engine --test blitz -- --ignored --nocapture`
also produced import plans without warnings for Ahri mid and all four
Ezreal ARAM variants. These checks do not send plans to League.

Compare the first printed variant to the website's default Best build.
Check the playstyle and game count before comparing the nine active runes,
first spell pair, Starting Items, Completed Items against core plus late,
and Situational Items. The game counts matched on all six pages. The API
reported patch 16.24 and the website displayed 26.24. Ranked pages showed
Emerald+ while the Standard builds reported a Platinum floor.

| Website | Observed result |
| --- | --- |
| [Ahri mid](https://blitz.gg/lol/champions/Ahri/build/mid) | All compared fields matched. |
| [Jinx bot](https://blitz.gg/lol/champions/Jinx/build/adc) | Runes, spells, starts and the first six completed items matched. The seventh became situational, [#17](https://github.com/hideoneric/blitzgg-rust/issues/17). |
| [Kha'Zix jungle](https://blitz.gg/lol/champions/Khazix/build/jungle) | Items and spells matched. The default keystone and trees differed, [#20](https://github.com/hideoneric/blitzgg-rust/issues/20). |
| [Nautilus support](https://blitz.gg/lol/champions/Nautilus/build/support) | Runes, spells and starts matched. The support upgrade moved to Situational Items, [#19](https://github.com/hideoneric/blitzgg-rust/issues/19). |
| [Kai'Sa bot](https://blitz.gg/lol/champions/Kaisa/build/adc) | Starts matched. A secondary rune, spells and item choices differed. The site also listed seven completed items. See #17 and #20. |
| [Ezreal ARAM](https://blitz.gg/lol/champions/Ezreal/aram) | Items and spells matched. The first variant's secondary runes differed on the first run but matched on a repeat with the same game count. The AP variant decoded with a valid page on both runs. |

The live tests checked starting cost order and item exclusions. The
synthetic `cargo test -p rl-blitz --test decode` cases force the incomplete
tree and low-share keystone fallback paths. A valid live page alone cannot
tell us whether the fallback ran.

## Read-only League client check, 2026-12-13

On Windows at `ea11c39`, a temporary `rl-lcu` test found a signed-in,
idle client with `discover()`. `LcuEvents::connect` opened the WebSocket
and sent the subscription. The test closed the stream before checking for
events. All REST requests used GET.

To repeat the check, use `LcuClient::new` with the discovered credentials
and compare the following results in memory. Keep credentials, player
details and response bodies out of the logs.

- `gameflow_phase` returned `None`. There was no gameflow session, ready
  check, champ select session or end-of-game stats block.
- `current_summoner` returned both identifiers. `current_ranked_stats`,
  `perk_pages`, `perk_inventory` and `item_sets` for that summoner decoded.
  The page list was nonempty.
- For the first entry in `current_match_history(0, 0)`, `game` returned
  the same match ID and duration. `participant_by_puuid` found the signed-in
  player and `game_timeline` returned frames.

This checks a past match. A fresh end-of-game summary still needs a game.

## Local checks and remaining live work

Run `cargo test --workspace --locked` for the offline tests. They cover
trade selection, import planning, the event stream, live timers, retries
and a bounded crawl. The new 429 test checks the limiter after a local
application limit on EUW1 and NA1. Regional requests retain a free slot.

Two temporary probes also exercised the engine against loopback servers.
They are separate from the committed tests.

- For `lookup_summoner`, return a synthetic account and summoner, then
  empty rank and match lists. Both EUW1 and NA1 profiles retained the
  requested platform and level. The local URL bypassed Riot's hosts.
- For `run_import`, use a local HTTPS server, all import parts, a full
  inventory and an editable selected page. Without permission the engine
  skipped runes. With permission it sent a PUT to that page. Adding an
  inactive Riftlight page instead produced a PUT and a selection request.
  Returning 404 on update triggered creation. Returning 400 reported a
  failure without creation. All five runs sent the spell PATCH and kept
  an unrelated item set and its unknown field. No run sent DELETE.

Leave these checks open until a user-driven session is available.

- With a valid key, look up known players on EUW1 and NA1. Check ranks
  and history. Observe Riot's rate headers and any retry delay during
  normal requests. Do not induce a rate limit by flooding the service.
- With `RIOT_API_KEY` set privately, run
  `cargo test -p rl-stats --test crawler live_short_crawl -- --ignored`.
  This uses an in-memory database, one EUW Challenger player and at most
  two match IDs. It needs a recent ranked game to verify ingestion.
- In a real draft, check discovery, ready check and auto-accept, bans,
  hover, lock-in, a trade and each import separately. Check a full rune
  list with and without permission to replace a disposable selected page.
- In a game, compare roster and objective timers. Check overlay visibility
  and keyboard focus in Borderless and Windowed modes. Compare the final
  summary with the same match in history.
