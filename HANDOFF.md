# Handoff

Status as of 2026-11-21. The build workflow stopped partway because the
account hit its model rate limit. This file lists what is done and what is
left.

## Current state

- `cargo build --workspace`, `cargo test --workspace` and
  `cargo clippy --workspace --all-targets -- -D warnings` all pass.
- `cargo run -p riftlight` opens the window and runs for 12 seconds without a
  panic. Nobody has looked at the rendered UI yet, and nothing has been tested
  against a running League client.

| Crate | State |
| --- | --- |
| `rl-lcu` | Done. Endpoints checked against the LCU schema for client 16.21. |
| `rl-ddragon` | Done. One-off check against the live CDN on 16.23.1 passed. |
| `rl-riot-api` | Done. |
| `rl-live-client` | Done. |
| `rl-stats` | Done. |
| `rl-blitz` | Done and reviewed. Live tests (`cargo test -p rl-blitz -- --ignored`) matched blitz.gg for Ahri mid and Jinx bot. Not wired into the engine yet. |
| `rl-engine` | Done, but it does not know about `rl-blitz` yet. |
| `riftlight` (app) | Shell, theme, state, Home, Settings and Overlay are done. Champion Select, Champions, Live Game and Search were cut off by the rate limit. They compile, but may be unfinished. |

## Remaining work, in order

1. Finish and check the four views cut off by the rate limit:
   `crates/app/src/views/{champ_select,champions,live_game,search}.rs`.
2. Integration:
   - Make Home use the shared `views/match_row.rs`. Remove the
     `#[expect(dead_code)]` on `MatchSummary::from_lcu` when you do.
   - Mount `match_row` from `views/mod.rs` instead of through `#[path]` in
     `search.rs`.
   - Check that the engine handles every `Command` and that `AppState`
     applies every `EngineEvent`.
3. Wire `rl-blitz` into `rl-engine`:
   - Add a build source setting: Blitz (default), local stats, or user
     overrides. Overrides always win.
   - Make the Blitz base URL editable in Settings.
   - Build `StaticRefs` from `rl-ddragon`.
   - Use Blitz for the champ select import and the Champions page. Use the
     Blitz champion stats for the tier list when that source is selected.
4. Fix the known `rl-blitz` gaps:
   - Mutually exclusive items appear together in late and situational items,
     for example two Last Whisper items or both support quest upgrades.
   - Starting items keep the API's order. The site shows the cheaper item
     first.
   - Ezreal's ARAM "AP" variant fails with
     `Incomplete("no rune for primary tree 8300 row 2")`.
5. Match the layout in `docs/UI_REFERENCE.md`:
   - Keep the palette in `docs/ARCHITECTURE.md`, which uses Blitz's colors.
   - Keep Riftlight's own name, logo and icons.
   - The reference screenshots are in `/tmp/blitz-ref/`. They are not in the
     repo and must stay out of it. Capture them again if `/tmp` was cleared.
6. Review each area, verify the findings, and fix the confirmed ones.
7. Docs:
   - `README.md`, `AGENTS.md`, `docs/FEATURES.md` and `docs/DATA_SOURCES.md`.
   - Add `rl-blitz` to `docs/ARCHITECTURE.md`.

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
- `vendor/xattr` patches a gpui transitive dependency so it builds with
  current `libc`. See `vendor/xattr/PATCHED.md`.
- Pushing to `origin` (github.com/hideoneric/blitzgg-rust, private) waits for
  the owner's go-ahead.
