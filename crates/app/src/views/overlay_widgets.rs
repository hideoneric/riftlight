//! The in-game overlay widgets (docs/UI_REFERENCE.md, "In-game overlays").
//!
//! Every widget is one small window that `crate::overlay` places over the
//! game. Sizes and positions are measured on a 2000x1125 screenshot of the
//! game ([`REF_W`] x [`REF_H`]). [`Place`] says where a widget sits on that
//! screen and which screen edge it follows, and the widgets draw in the same
//! reference pixels through [`u`], a rem length. The window sets its rem size
//! to `16px * screen height / 1125 * UI scale`, so a widget keeps its look at
//! any resolution. Widgets that sit on the minimap follow its size and
//! corner instead ([`Place::minimap`]).
//!
//! Data comes from the Live Client Data API snapshot (`state.live_game`),
//! the roster (`state.live_roster`) and the build of the local champion
//! (`state.live_build`). [`visible`] decides which widgets show right now.
//!
//! In demo mode `RIFTLIGHT_PAGE=overlay_scene_<name>` opens [`OverlayScene`],
//! one window that draws a scene's widgets at their places on a plain
//! background, for screenshots.

use std::path::PathBuf;

use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, IntoElement, ObjectFit, PathBuilder, Pixels,
    Rems, Render, Rgba, Stateful, Svg, Window, canvas, div, linear_color_stop, linear_gradient,
    point, prelude::*, px, rems, svg,
};
use rl_engine::blitz::DamageShare;
use rl_engine::live_client::models::{AllGameData, Player};
use rl_engine::live_client::{ObjectiveKind, ObjectiveTimer, TimerState};
use rl_engine::settings::{BenchmarkingOverlay, OverlaySettings, Settings};
use rl_engine::stats::Skill;
use rl_engine::{HudSettings, LiveMode, LiveRoster, RosterPlayer};

use crate::assets::icons;
use crate::components::{rank_crest, tabular, truncate_chars};
use crate::offer_reader::Offers;
use crate::sized_image::sized_img;
use crate::state::{AppState, LiveUpdated};
use crate::theme;
use crate::views::live_game::{party_label, roman, tier_letter};

/// Width of the reference screen.
pub const REF_W: f32 = 2000.0;
/// Height of the reference screen.
pub const REF_H: f32 = 1125.0;

/// A length in reference pixels (see the module doc).
pub fn u(n: f32) -> Rems {
    rems(n / 16.0)
}

/// Panel fill of the small widgets, before the transparency setting.
const PANEL: Rgba = theme::hex(0x17191E);
/// Labels in the benchmark box and the settings panel.
const LABEL: Rgba = theme::hex(0xC5C7CC);
/// Gray values (near the target, no data).
const GRAY: Rgba = theme::hex(0x999CA3);
/// Magic damage in the loading screen donut and legend.
const DONUT_MAGIC: Rgba = theme::hex(0x41518B);
/// Ally blue of the item difference.
const ALLY: Rgba = theme::hex(0x52A8F0);
/// Enemy red of the item difference.
const ENEMY: Rgba = theme::hex(0xFF5A5A);
/// Ally cyan of the loading screen.
const LOADING_ALLY: Rgba = theme::hex(0x17ACF0);
/// Enemy orange red of the loading screen.
const LOADING_ENEMY: Rgba = theme::hex(0xE93D0C);
/// Edge of the item difference diamonds.
const DIAMOND_EDGE: Rgba = theme::hex(0x5B4A2C);
/// Pick rate of an offer from which it counts as popular.
const POPULAR_OFFER: f64 = 0.15;
/// Toggle track and knob when on.
const TOGGLE_ON: (Rgba, Rgba) = (theme::hex(0x1C6B66), theme::hex(0x3EE6D8));
/// Toggle track and knob when off.
const TOGGLE_OFF: (Rgba, Rgba) = (theme::hex(0x3D4048), theme::hex(0xE9EAEC));
/// Slider track and thumb.
const SLIDER: (Rgba, Rgba) = (theme::hex(0x1D3557), theme::hex(0x3B82F6));

/// Stealth Ward, the starting trinket.
const STEALTH_WARD: i64 = 3340;
/// Level from which the trinket reminder shows.
const TRINKET_LEVEL: u32 = 9;
/// An objective alert shows this many seconds before the spawn.
const ALERT_LEAD: f64 = 90.0;
/// First health relic spawns on Howling Abyss (game seconds): the inner
/// pair, then the outer pair.
const RELIC_SPAWNS: [f64; 2] = [105.0, 150.0];

// ---------------------------------------------------------------- places

/// One overlay widget, shown in its own window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Widget {
    /// Objective and camp timers panel (`crate::views::overlay`).
    Timers,
    /// Player cards over the loading screen.
    Loading,
    /// CS, gold, KP, KDA and level against the target rank.
    Benchmark,
    /// Overlay settings, opened from the benchmark box.
    Settings,
    /// "Dragon 57s" before an objective spawns.
    ObjectiveAlert,
    /// Item gold difference per lane while the player is dead.
    ItemDifference,
    /// Marker over the ability to level next.
    SkillOrder,
    /// Chevron over the trinket slot: swap to Oracle Lens.
    Trinket,
    /// Ultimate rank of allies over their HUD portraits.
    Ultimates,
    /// Health relic spawn timers on the ARAM minimap.
    Relics,
    /// Tier and pick rate under the three augment offers.
    Augments,
    /// Tier and pick rate under the three Arena item offers.
    ArenaItems,
}

/// Screen edge a widget follows horizontally.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HAnchor {
    /// Left edge.
    Left,
    /// Screen center.
    Center,
    /// Right edge.
    Right,
}

/// Where a widget sits on the reference screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    /// Left edge in reference pixels.
    pub x: f32,
    /// Top edge in reference pixels.
    pub y: f32,
    /// Width in reference pixels.
    pub w: f32,
    /// Height in reference pixels.
    pub h: f32,
    /// Edge the widget follows on screens of another aspect ratio.
    pub anchor: HAnchor,
    /// True when the widget hangs from the bottom of the screen (the HUD),
    /// so the UI scale grows it upwards.
    pub bottom: bool,
    /// `w` and `h` are plain pixels and do not scale (the timer panel).
    pub fixed: bool,
    /// The widget sits on the minimap or on the ally portraits above it, so
    /// it follows the minimap's size and corner. The UI scale does not
    /// apply, because it would move the widget's parts off their spots.
    pub minimap: bool,
}

const fn place(x: f32, y: f32, w: f32, h: f32, anchor: HAnchor, bottom: bool) -> Place {
    Place {
        x,
        y,
        w,
        h,
        anchor,
        bottom,
        fixed: false,
        minimap: false,
    }
}

/// Side of the minimap's frame on the reference screen for a `MinimapScale`.
/// The frame is a square in the screen's corner. Its size depends on the
/// screen height and this setting only, not on the game's HUD scale.
fn minimap_side(scale: f32) -> f32 {
    (scale / 6.0 + 0.5) * 7.0 / 18.0 * REF_H
}

impl Widget {
    /// Every widget, in window stacking order.
    pub const ALL: [Widget; 12] = [
        Widget::Timers,
        Widget::Loading,
        Widget::Benchmark,
        Widget::Settings,
        Widget::ObjectiveAlert,
        Widget::ItemDifference,
        Widget::SkillOrder,
        Widget::Trinket,
        Widget::Ultimates,
        Widget::Relics,
        Widget::Augments,
        Widget::ArenaItems,
    ];

    /// Where the widget sits. Some sizes depend on the settings and the
    /// game mode.
    pub fn place(self, settings: &Settings, mode: LiveMode) -> Place {
        use HAnchor::{Center, Left, Right};
        match self {
            Widget::Timers => Place {
                fixed: true,
                ..place(24.0, 180.0, 300.0, 380.0, Left, false)
            },
            Widget::Loading => place(140.0, 55.0, 1720.0, 1015.0, Center, false),
            Widget::Benchmark => {
                let rows = bench_switches(&settings.overlays.benchmarking)
                    .iter()
                    .filter(|on| **on)
                    .count();
                place(1872.0, 62.0, 126.0, 33.0 + 18.5 * rows as f32, Right, false)
            }
            Widget::Settings => place(1825.0, 62.0, 172.0, 528.0, Right, false),
            // The pill and its close button.
            Widget::ObjectiveAlert => place(840.0, 143.0, 176.0, 31.0, Center, false),
            Widget::ItemDifference => place(965.0, 335.0, 70.0, 372.0, Center, false),
            Widget::SkillOrder => place(842.0, 970.0, 174.0, 18.0, Center, true),
            Widget::Trinket => place(1219.0, 1017.0, 24.0, 18.0, Center, true),
            Widget::Ultimates => Place {
                minimap: true,
                ..place(1650.0, 640.0, 340.0, 26.0, Right, true)
            },
            Widget::Relics => Place {
                minimap: true,
                ..place(1730.0, 880.0, 180.0, 135.0, Right, true)
            },
            Widget::Augments if mode == LiveMode::Aram => {
                place(548.0, 695.0, 904.0, 67.0, Center, false)
            }
            Widget::Augments | Widget::ArenaItems => {
                place(540.0, 682.0, 920.0, 68.0, Center, false)
            }
        }
    }
}

/// Window bounds of `place` on `screen`, and the rem scale (window pixels
/// per reference pixel) the widget draws with.
pub fn screen_bounds(
    place: Place,
    screen: Bounds<Pixels>,
    ui_scale: f32,
    hud: HudSettings,
) -> (Bounds<Pixels>, f32) {
    let sw = f32::from(screen.size.width);
    let sh = f32::from(screen.size.height);
    let mut k0 = sh / REF_H;
    // Minimap widgets are measured at the reference minimap size. Another
    // size scales them and their distance to the minimap's corner.
    let ref_side = minimap_side(HudSettings::default().minimap_scale);
    let ui_scale = if place.minimap { 1.0 } else { ui_scale };
    if place.minimap {
        k0 *= minimap_side(hud.minimap_scale) / ref_side;
    }
    let k = if place.fixed { 1.0 } else { k0 * ui_scale };
    let (w, h) = if place.fixed {
        (place.w, place.h)
    } else {
        (place.w * k, place.h * k)
    };
    let left = f32::from(screen.origin.x);
    let x = match place.anchor {
        // The left corner holds the same frame, moved over.
        _ if place.minimap && hud.minimap_left => left + (place.x - (REF_W - ref_side)) * k0,
        HAnchor::Left => left + place.x * k0,
        HAnchor::Center => left + sw / 2.0 + (place.x + place.w / 2.0 - REF_W / 2.0) * k0 - w / 2.0,
        HAnchor::Right => left + sw - (REF_W - place.x - place.w) * k0 - w,
    };
    let top = f32::from(screen.origin.y);
    let y = if place.bottom {
        top + sh - (REF_H - place.y - place.h) * k0 - h
    } else {
        top + place.y * k0
    };
    (
        Bounds {
            origin: point(px(x.round()), px(y.round())),
            size: gpui::size(px(w.round()), px(h.round())),
        },
        k,
    )
}

// ---------------------------------------------------------------- visibility

/// The local player's entry in the Live Client player list.
fn me(data: &AllGameData) -> Option<&Player> {
    let active = data.active_player.as_ref()?;
    data.all_players.iter().find(|p| {
        (!active.riot_id.is_empty() && p.riot_id == active.riot_id)
            || (!active.summoner_name.is_empty() && p.summoner_name == active.summoner_name)
    })
}

/// Champion key of the local player in the running game.
pub fn my_champion(state: &AppState) -> Option<i64> {
    let player = me(&state.live_game.as_ref()?.data)?;
    // "game_character_displayname_MonkeyKing". The game and Data Dragon do
    // not agree on the capitals of every name.
    let id = player.raw_champion_name.rsplit('_').next()?;
    let keys = &state.static_data.as_ref()?.champion_keys;
    keys.iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(id))
        .map(|(_, key)| *key)
}

/// Mode of the running game, [`LiveMode::Classic`] without one.
pub fn live_mode(state: &AppState) -> LiveMode {
    state.live_game.as_ref().map_or(LiveMode::Classic, |l| {
        let game = &l.data.game_data;
        LiveMode::detect(&game.game_mode, game.map_number.into())
    })
}

fn roster(state: &AppState) -> Option<&LiveRoster> {
    state
        .live_roster
        .as_ref()?
        .as_ref()
        .ok()
        .map(|r| r.as_ref())
}

/// Which widgets show right now, in [`Widget::ALL`] order.
pub fn visible(state: &AppState) -> Vec<Widget> {
    let o = &state.settings.overlay;
    let v = &state.settings.overlays;
    // Overlays stay above every window, so they must close while the player
    // is tabbed out of the game (`crate::game_focus`).
    if !o.enabled || state.overlay_ui.game_in_background {
        return Vec::new();
    }
    let roster = roster(state);
    let offers = state.overlay_ui.offers;
    let live = state.live_game.as_ref();
    let time = live.map_or(0.0, |l| l.data.game_data.game_time);
    let map = live.map(|l| l.data.game_data.map_number);
    let classic = map == Some(11);
    let aram = map == Some(12);
    let dead = live.and_then(|l| me(&l.data)).is_some_and(|p| p.is_dead);

    Widget::ALL
        .into_iter()
        .filter(|w| match w {
            Widget::Timers => classic && (o.objective_timers || o.camp_timers),
            Widget::Loading => {
                v.loading_screen
                    && state.in_game()
                    && time < 1.0
                    && roster.is_some_and(|r| state.overlay_ui.hidden_loading != Some(r.game_id))
            }
            Widget::Benchmark => {
                classic
                    && v.benchmarking.enabled
                    && (v.benchmarking.always_visible || dead)
                    && bench_switches(&v.benchmarking).iter().any(|on| *on)
            }
            Widget::Settings => live.is_some() && state.overlay_ui.settings_open,
            Widget::ObjectiveAlert => {
                classic
                    && o.objective_timers
                    && live
                        .and_then(|l| alert(&l.objectives, time))
                        .is_some_and(|(kind, left)| {
                            // Closed with its X: this spawn only.
                            state
                                .overlay_ui
                                .closed_alert
                                .is_none_or(|(k, at)| k != kind || (time + left - at).abs() > 5.0)
                        })
            }
            Widget::ItemDifference => classic && v.item_value_difference && dead,
            Widget::SkillOrder => {
                v.skill_order && live.is_some() && next_skill_for(state).is_some()
            }
            Widget::Trinket => {
                classic
                    && v.trinket_reminder
                    && live.and_then(|l| me(&l.data)).is_some_and(needs_lens)
            }
            Widget::Ultimates => {
                // With the portraits on the left edge, their places are not
                // known.
                (classic || aram) && o.ultimate_timers && !state.hud.team_frames_left
            }
            Widget::Relics => {
                aram && v.aram_health_timers && time < RELIC_SPAWNS[1] && live.is_some()
            }
            // `crate::offer_reader` reads the cards on screen.
            Widget::Augments => v.augment_stats && offers.is_some_and(|o| !o.items),
            Widget::ArenaItems => o.arena_items && offers.is_some_and(|o| o.items),
        })
        .collect()
}

/// Widgets of a demo scene (`RIFTLIGHT_PAGE=overlay_scene_<name>`).
pub fn scene_widgets(scene: &str) -> Vec<Widget> {
    match scene {
        "loading" | "loading_screen" => vec![Widget::Loading],
        "objective_alert" => vec![Widget::Benchmark, Widget::ObjectiveAlert],
        "benchmarking" => vec![Widget::Benchmark],
        "benchmarking_settings" => vec![Widget::Settings],
        "item_difference" => vec![Widget::Benchmark, Widget::ItemDifference],
        "skill_order" => vec![Widget::Benchmark, Widget::SkillOrder, Widget::Trinket],
        "ultimate_timers" => vec![Widget::Benchmark, Widget::Ultimates],
        "aram_health" | "aram_health_timers" => vec![Widget::Relics],
        "aram_augments" | "aram_mayhem_augments" | "arena_augments" => vec![Widget::Augments],
        "arena_items" => vec![Widget::ArenaItems],
        _ => Vec::new(),
    }
}

// ---------------------------------------------------------------- render

/// Draws `widget`. `hovered` shows the benchmark box controls.
pub fn render(
    widget: Widget,
    state: &AppState,
    entity: &Entity<AppState>,
    hovered: bool,
) -> AnyElement {
    let o = &state.settings.overlay;
    let live = state.live_game.as_ref();
    let empty = || div().into_any_element();
    match widget {
        Widget::Timers => empty(),
        Widget::Loading => match roster(state) {
            Some(r) => loading_screen(r, state, entity).into_any_element(),
            None => empty(),
        },
        Widget::Benchmark => match live {
            Some(l) => benchmark_box(
                &l.data,
                roster(state),
                o,
                &state.settings.overlays.benchmarking,
                entity,
                hovered,
                !o.hide_controls || hovered || state.overlay_ui.unlocked,
            )
            .into_any_element(),
            None => empty(),
        },
        Widget::Settings => settings_panel(&state.settings, entity).into_any_element(),
        Widget::ObjectiveAlert => {
            match live.and_then(|l| alert(&l.objectives, l.data.game_data.game_time)) {
                Some((kind, left)) => {
                    let now = live.map_or(0.0, |l| l.data.game_data.game_time);
                    alert_pill(kind, left, now + left, o, entity).into_any_element()
                }
                None => empty(),
            }
        }
        Widget::ItemDifference => match live {
            Some(l) => item_difference(&l.data).into_any_element(),
            None => empty(),
        },
        Widget::SkillOrder => match next_skill_for(state) {
            Some(skill) => skill_marker(skill).into_any_element(),
            None => empty(),
        },
        Widget::Trinket => trinket_marker().into_any_element(),
        Widget::Ultimates => match live {
            Some(l) => ultimates(&l.data).into_any_element(),
            None => empty(),
        },
        Widget::Relics => match live {
            Some(l) => relics(l.data.game_data.game_time).into_any_element(),
            None => empty(),
        },
        Widget::Augments | Widget::ArenaItems => match state.overlay_ui.offers {
            Some(offers) => offer_boxes(offers, state).into_any_element(),
            None => empty(),
        },
    }
}

/// Background of a small panel, with the transparency setting applied.
fn panel_bg(o: &OverlaySettings) -> Rgba {
    theme::alpha(PANEL, o.bg_opacity().max(0.05))
}

/// [`panel_bg`] of a panel under the pointer.
fn hover_bg(o: &OverlaySettings) -> Rgba {
    theme::alpha(PANEL, o.hover_opacity().max(0.05))
}

/// An icon sized in reference pixels.
fn glyph(path: &'static str, size: f32, color: Rgba) -> Svg {
    svg().path(path).flex_none().size(u(size)).text_color(color)
}

/// A square picture sized in reference pixels, or a dark square while it
/// loads.
fn picture(path: Option<PathBuf>, size: f32, round: bool) -> AnyElement {
    let frame = div()
        .flex_none()
        .size(u(size))
        .overflow_hidden()
        .bg(theme::SHADE6)
        .map(|d| {
            if round {
                d.rounded_full()
            } else {
                d.rounded(u(2.0))
            }
        });
    match path {
        Some(path) => frame
            .child(
                crate::components::portrait_img(path)
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .map(|i| {
                        if round {
                            i.rounded_full()
                        } else {
                            i.rounded(u(2.0))
                        }
                    }),
            )
            .into_any_element(),
        None => frame.into_any_element(),
    }
}

// ---------------------------------------------------------------- benchmark

/// The five benchmark switches in row order: CSM, GPM, KP, KDA, LVL.
fn bench_switches(b: &BenchmarkingOverlay) -> [bool; 5] {
    [
        b.cs_per_minute,
        b.gold_per_minute,
        b.kill_participation,
        b.kda,
        b.champion_level,
    ]
}

/// One benchmark row: the player's value and the target.
#[derive(Debug, Clone, PartialEq)]
pub struct BenchRow {
    /// "CSM", "GPM", "KP", "KDA" or "LVL".
    pub label: &'static str,
    /// The player's value, `None` in the first minute.
    pub value: Option<f64>,
    /// The target rank's average, `None` without Blitz.gg data.
    pub target: Option<f64>,
    /// Decimals to print.
    pub decimals: usize,
    /// Print as a percentage.
    pub percent: bool,
}

/// Total experience needed to reach each level, from level 1.
fn xp_to_level(level: u32) -> f64 {
    // 280 for level 2, then 100 more per level.
    let n = f64::from(level.saturating_sub(1));
    280.0 * n + 50.0 * n * (n - 1.0)
}

/// Level reached with `xp` experience, capped at 18.
pub fn level_for_xp(xp: f64) -> u32 {
    (1..=18).rev().find(|&l| xp >= xp_to_level(l)).unwrap_or(1)
}

/// The benchmark rows for the local player.
pub fn bench_rows(
    data: &AllGameData,
    roster: Option<&LiveRoster>,
    b: &BenchmarkingOverlay,
) -> Vec<BenchRow> {
    let target = roster.and_then(|r| r.benchmark.as_ref());
    let minutes = data.game_data.game_time / 60.0;
    let me = me(data);
    let per_min = |v: f64| (minutes >= 1.0).then_some(v / minutes);
    let scores = me.map(|p| p.scores.clone()).unwrap_or_default();
    let gold = data.active_player.as_ref().map_or(0.0, |a| a.current_gold)
        + me.map_or(0.0, |p| {
            p.items
                .iter()
                .map(|i| (i.price * i64::from(i.count.max(1))) as f64)
                .sum()
        });
    let team_kills: u32 = me.map_or(0, |m| {
        data.all_players
            .iter()
            .filter(|p| p.team == m.team)
            .map(|p| p.scores.kills)
            .sum()
    });
    let kp = (team_kills > 0 && minutes >= 1.0)
        .then(|| f64::from(scores.kills + scores.assists) / f64::from(team_kills));
    let kda = (me.is_some() && minutes >= 1.0)
        .then(|| f64::from(scores.kills + scores.assists) / f64::from(scores.deaths.max(1)));
    let level = data.active_player.as_ref().map(|a| f64::from(a.level));
    let rows = [
        BenchRow {
            label: "CSM",
            value: per_min(f64::from(scores.creep_score)),
            target: target.map(|b| b.cs_per_min),
            decimals: 1,
            percent: false,
        },
        BenchRow {
            label: "GPM",
            value: per_min(gold),
            target: target.map(|b| b.gold_per_min),
            decimals: 0,
            percent: false,
        },
        BenchRow {
            label: "KP",
            value: kp,
            target: target.and_then(|b| b.kill_participation),
            decimals: 0,
            percent: true,
        },
        BenchRow {
            label: "KDA",
            value: kda,
            target: target.map(|b| b.kda),
            decimals: 1,
            percent: false,
        },
        BenchRow {
            label: "LVL",
            value: level.filter(|_| minutes >= 1.0),
            target: target.map(|b| f64::from(level_for_xp(b.xp_per_min * minutes))),
            decimals: 0,
            percent: false,
        },
    ];
    rows.into_iter()
        .zip(bench_switches(b))
        .filter_map(|(row, on)| on.then_some(row))
        .collect()
}

/// Value color: teal at or over the target, gray within 10% under it,
/// red further under.
pub fn bench_color(value: Option<f64>, target: Option<f64>) -> Rgba {
    match (value, target) {
        (Some(v), Some(t)) if v >= t => theme::WIN,
        (Some(v), Some(t)) if v >= t * 0.9 => GRAY,
        (Some(_), Some(_)) => theme::LOSS,
        _ => GRAY,
    }
}

fn bench_text(row: &BenchRow, v: Option<f64>) -> String {
    match v {
        Some(v) if row.percent => format!("{:.0}%", v * 100.0),
        Some(v) => format!("{v:.*}", row.decimals),
        None => "--".to_owned(),
    }
}

fn benchmark_box(
    data: &AllGameData,
    roster: Option<&LiveRoster>,
    o: &OverlaySettings,
    bench: &BenchmarkingOverlay,
    entity: &Entity<AppState>,
    hovered: bool,
    controls: bool,
) -> Div {
    let header_bg = theme::alpha(theme::SHADE10, 0.35);
    let header = if controls {
        let lock = {
            let entity = entity.clone();
            div()
                .id("bench-lock")
                .cursor_pointer()
                .child(glyph(icons::LOCK_OPEN, 16.0, theme::SHADE0))
                .on_click(move |_, _, cx| {
                    entity.update(cx, |s, cx| {
                        s.update_overlay_ui(|ui| ui.unlocked = !ui.unlocked, cx)
                    });
                })
        };
        let gear = {
            let entity = entity.clone();
            div()
                .id("bench-gear")
                .cursor_pointer()
                .child(glyph(icons::GEAR, 19.0, theme::SHADE1))
                .on_click(move |_, _, cx| {
                    entity.update(cx, |s, cx| {
                        s.update_overlay_ui(|ui| ui.settings_open = !ui.settings_open, cx)
                    });
                })
        };
        div()
            .flex()
            .items_center()
            .h(u(28.0))
            .mb(u(1.5))
            .mx(u(-6.0))
            .pl(u(15.0))
            .pr(u(9.0))
            .rounded_t(u(4.0))
            .bg(header_bg)
            .child(glyph(icons::LOGO, 20.0, theme::WIN))
            .child(div().flex_1())
            .child(lock)
            .child(div().w(u(9.0)))
            .child(gear)
    } else {
        div()
            .flex()
            .items_center()
            .h(u(28.0))
            .mb(u(1.5))
            .mx(u(-6.0))
            .pl(u(8.0))
            .rounded_t(u(4.0))
            .bg(header_bg)
            .text_size(u(10.5))
            .font_weight(theme::BOLD)
            .text_color(theme::SHADE0)
            .child("RIFTLIGHT")
    };
    div()
        .size_full()
        .flex()
        .flex_col()
        .px(u(6.0))
        .rounded(u(4.0))
        .bg(if hovered { hover_bg(o) } else { panel_bg(o) })
        .font_family(theme::FONT_FAMILY)
        .child(header)
        .children(bench_rows(data, roster, bench).into_iter().map(|row| {
            let color = bench_color(row.value, row.target);
            div()
                .flex()
                .items_center()
                .h(u(18.5))
                .pr(u(3.0))
                .child(
                    div()
                        .flex_1()
                        .text_size(u(10.5))
                        .font_weight(theme::BOLD)
                        .text_color(LABEL)
                        .child(row.label),
                )
                .child(
                    tabular(div())
                        .flex()
                        .text_size(u(11.0))
                        .font_weight(theme::SEMIBOLD)
                        .text_color(LABEL)
                        .child(div().text_color(color).child(bench_text(&row, row.value)))
                        .child(format!(" / {}", bench_text(&row, row.target))),
                )
        }))
}

// ---------------------------------------------------------------- settings

/// A boolean overlay setting.
type Switch = fn(&mut Settings) -> &mut bool;

const BENCH_ROWS: [(&str, Switch); 6] = [
    ("CSM", |s| &mut s.overlays.benchmarking.cs_per_minute),
    ("GPM", |s| &mut s.overlays.benchmarking.gold_per_minute),
    ("KP", |s| &mut s.overlays.benchmarking.kill_participation),
    ("KDA", |s| &mut s.overlays.benchmarking.kda),
    ("LVL", |s| &mut s.overlays.benchmarking.champion_level),
    ("Always Visible", |s| {
        &mut s.overlays.benchmarking.always_visible
    }),
];

const OTHER_ROWS: [(&str, Switch); 7] = [
    ("Item Difference", |s| &mut s.overlays.item_value_difference),
    ("Jungle Path", |s| &mut s.overlays.jungle_pathing),
    ("Objective Alerts", |s| &mut s.overlay.objective_timers),
    ("Minimap Timers", |s| &mut s.overlay.camp_timers),
    ("Ultimate Timers", |s| &mut s.overlay.ultimate_timers),
    ("Skill Order", |s| &mut s.overlays.skill_order),
    ("Trinket Reminder", |s| &mut s.overlays.trinket_reminder),
];

fn settings_heading(text: &'static str) -> Div {
    div()
        .h(u(19.0))
        .flex()
        .items_end()
        .pb(u(3.0))
        .text_size(u(9.5))
        .font_weight(theme::BOLD)
        .text_color(theme::SHADE0)
        .child(text)
}

fn settings_divider() -> Div {
    div()
        .h(px(1.))
        .mt(u(6.0))
        .mx(u(-8.0))
        .bg(theme::hex(0x2A2D33))
}

fn switch_row(
    id: usize,
    label: &'static str,
    switch: Switch,
    settings: &Settings,
    entity: &Entity<AppState>,
) -> Stateful<Div> {
    let mut copy = settings.clone();
    let on = *switch(&mut copy);
    let (track, knob) = if on { TOGGLE_ON } else { TOGGLE_OFF };
    let entity = entity.clone();
    div()
        .id(("overlay-switch", id))
        .flex()
        .items_center()
        .h(u(19.5))
        .cursor_pointer()
        .on_click(move |_, _, cx| {
            entity.update(cx, |s, cx| {
                s.update_settings(
                    |st| {
                        let value = switch(st);
                        *value = !*value;
                    },
                    cx,
                )
            });
        })
        .child(
            div()
                .flex_1()
                .text_size(u(10.5))
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::hex(0xCFD1D5))
                .child(label),
        )
        .child(
            div()
                .relative()
                .w(u(25.0))
                .h(u(14.0))
                .rounded_full()
                .bg(track)
                .child(
                    div()
                        .absolute()
                        .top(u(2.0))
                        .map(|d| if on { d.right(u(2.0)) } else { d.left(u(2.0)) })
                        .size(u(10.0))
                        .rounded_full()
                        .bg(knob),
                ),
        )
}

/// A slider of `steps` clickable segments; `fraction` places the thumb.
fn slider(
    id: &'static str,
    label: &'static str,
    text: String,
    fraction: f32,
    steps: usize,
    on_pick: impl Fn(usize, &mut App) + Clone + 'static,
) -> Div {
    let fraction = fraction.clamp(0.0, 1.0);
    div()
        .flex()
        .flex_col()
        .pb(u(2.0))
        .child(
            div()
                .h(u(24.0))
                .flex()
                .items_center()
                .text_size(u(10.5))
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::hex(0xCFD1D5))
                .child(label),
        )
        .child(
            div()
                .relative()
                .h(u(14.0))
                .rounded(u(1.0))
                .bg(SLIDER.0)
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(gpui::relative(fraction * 0.97))
                        .w(u(6.0))
                        .bg(SLIDER.1),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(u(10.5))
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::SHADE0)
                        .child(text),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .children((0..steps).map(|i| {
                            let on_pick = on_pick.clone();
                            div()
                                .id((id, i))
                                .flex_1()
                                .h_full()
                                .cursor_pointer()
                                .on_click(move |_, _, cx| on_pick(i, cx))
                        })),
                ),
        )
}

fn settings_panel(settings: &Settings, entity: &Entity<AppState>) -> Div {
    let o = &settings.overlay;
    let close = {
        let entity = entity.clone();
        div()
            .id("overlay-settings-close")
            .cursor_pointer()
            .child(glyph(icons::CLOSE, 19.0, theme::SHADE1))
            .on_click(move |_, _, cx| {
                entity.update(cx, |s, cx| {
                    s.update_overlay_ui(|ui| ui.settings_open = false, cx)
                });
            })
    };
    let scale = {
        let entity = entity.clone();
        slider(
            "overlay-scale",
            "UI Scale",
            format!("{:.2}", o.ui_scale()),
            (o.ui_scale() - 0.5) / 1.5,
            16,
            move |i, cx| {
                entity.update(cx, |s, cx| {
                    s.update_settings(|st| st.overlay.ui_scale_pct = 50 + i as u16 * 10, cx)
                });
            },
        )
    };
    let transparency = {
        let entity = entity.clone();
        slider(
            "overlay-transparency",
            "BG Transparency",
            format!("{}%", o.bg_transparency_pct.min(100)),
            f32::from(o.bg_transparency_pct.min(100)) / 100.0,
            11,
            move |i, cx| {
                entity.update(cx, |s, cx| {
                    s.update_settings(|st| st.overlay.bg_transparency_pct = i as u8 * 10, cx)
                });
            },
        )
    };
    let hover_transparency = {
        let entity = entity.clone();
        slider(
            "overlay-hover-transparency",
            "Hover Transparency",
            format!("{}%", o.hover_transparency_pct.min(100)),
            f32::from(o.hover_transparency_pct.min(100)) / 100.0,
            11,
            move |i, cx| {
                entity.update(cx, |s, cx| {
                    s.update_settings(|st| st.overlay.hover_transparency_pct = i as u8 * 10, cx)
                });
            },
        )
    };
    div()
        .size_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .px(u(16.0))
        .pb(u(8.0))
        .rounded(u(4.0))
        .bg(panel_bg(o))
        .font_family(theme::FONT_FAMILY)
        .child(
            div()
                .flex()
                .items_center()
                .h(u(28.0))
                .mb(u(12.0))
                .mx(u(-16.0))
                .px(u(8.0))
                .bg(theme::alpha(theme::SHADE10, 0.35))
                .child(
                    div()
                        .flex_1()
                        .text_size(u(11.0))
                        .font_weight(theme::BOLD)
                        .text_color(theme::SHADE0)
                        .child("RIFTLIGHT"),
                )
                .child(close),
        )
        .child(settings_heading("BENCHMARKING"))
        .children(
            BENCH_ROWS
                .iter()
                .enumerate()
                .map(|(i, (label, switch))| switch_row(i, label, *switch, settings, entity)),
        )
        .child(settings_divider())
        .child(settings_heading("OTHER OVERLAYS"))
        .children(
            OTHER_ROWS
                .iter()
                .enumerate()
                .map(|(i, (label, switch))| switch_row(10 + i, label, *switch, settings, entity)),
        )
        .child(settings_divider())
        .child(settings_heading("GENERAL"))
        .child(switch_row(
            20,
            "Hide Settings",
            |s| &mut s.overlay.hide_controls,
            settings,
            entity,
        ))
        .child(scale)
        .child(transparency)
        .child(hover_transparency)
}

// ---------------------------------------------------------------- objective alert

/// The next epic monster spawning within [`ALERT_LEAD`] seconds, with the
/// seconds left.
pub fn alert(objectives: &[ObjectiveTimer], now: f64) -> Option<(ObjectiveKind, f64)> {
    objectives
        .iter()
        .filter(|t| !matches!(t.kind, ObjectiveKind::Inhibitor { .. }))
        .filter(|t| {
            matches!(
                t.state,
                TimerState::NotSpawned { .. } | TimerState::Respawning { .. }
            )
        })
        .filter_map(|t| t.remaining(now).map(|left| (t.kind, left)))
        .filter(|(_, left)| *left > 0.0 && *left <= ALERT_LEAD)
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

fn objective_name(kind: ObjectiveKind) -> &'static str {
    match kind {
        ObjectiveKind::Dragon => "Dragon",
        ObjectiveKind::Elder => "Elder Dragon",
        ObjectiveKind::Baron => "Baron",
        ObjectiveKind::Herald => "Rift Herald",
        ObjectiveKind::Voidgrubs => "Voidgrubs",
        ObjectiveKind::Atakhan => "Atakhan",
        ObjectiveKind::Inhibitor { .. } => "Inhibitor",
    }
}

fn objective_color(kind: ObjectiveKind) -> Rgba {
    match kind {
        ObjectiveKind::Dragon => theme::hex(0xE0954A),
        ObjectiveKind::Elder => theme::hex(0xF0C674),
        ObjectiveKind::Baron | ObjectiveKind::Voidgrubs => theme::hex(0xA970FF),
        ObjectiveKind::Herald => theme::hex(0xB886F5),
        ObjectiveKind::Atakhan | ObjectiveKind::Inhibitor { .. } => theme::LOSS,
    }
}

/// "Dragon 57s" with a bar that runs out, and an X that closes the alert
/// for this spawn at `spawns_at` (game seconds).
fn alert_pill(
    kind: ObjectiveKind,
    left: f64,
    spawns_at: f64,
    o: &OverlaySettings,
    entity: &Entity<AppState>,
) -> Div {
    let color = objective_color(kind);
    let fill = (left / ALERT_LEAD).clamp(0.0, 1.0) as f32;
    let art = match kind {
        ObjectiveKind::Dragon | ObjectiveKind::Elder => icons::DRAGON_HEAD,
        _ => icons::OBJECTIVE,
    };
    let entity = entity.clone();
    let close = div()
        .id("overlay-alert-close")
        .w(u(30.0))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(glyph(icons::CLOSE, 20.0, theme::alpha(theme::SHADE0, 0.8)))
        .on_click(move |_, _, cx| {
            entity.update(cx, |s, cx| {
                s.update_overlay_ui(|ui| ui.closed_alert = Some((kind, spawns_at)), cx)
            });
        });
    let pill = div()
        .relative()
        .w(u(146.0))
        .h_full()
        .overflow_hidden()
        .rounded(u(6.0))
        .bg(panel_bg(o))
        .font_family(theme::FONT_FAMILY)
        .child(
            div()
                .flex()
                .items_center()
                .h(u(28.0))
                .pl(u(13.0))
                .pr(u(9.0))
                .child(glyph(art, 17.0, color))
                .child(
                    div()
                        .ml(u(12.0))
                        .flex_1()
                        .text_size(u(11.5))
                        .font_weight(theme::BOLD)
                        .text_color(theme::hex(0xE4E4E6))
                        .child(objective_name(kind)),
                )
                .child(
                    tabular(div())
                        .text_size(u(11.5))
                        .font_weight(theme::BOLD)
                        .text_color(theme::hex(0xE4E4E6))
                        .child(format!("{:.0}s", left.ceil())),
                ),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(u(2.5))
                .bg(theme::alpha(color, 0.25))
                .child(div().h_full().w(gpui::relative(fill)).bg(color)),
        );
    div().size_full().flex().child(pill).child(close)
}

// ---------------------------------------------------------------- item difference

/// Item gold of a player (Live Client prices).
fn item_value(p: &Player) -> i64 {
    p.items
        .iter()
        .map(|i| i.price * i64::from(i.count.max(1)))
        .sum()
}

/// Ally minus enemy item gold for each lane, in lane order. Players pair
/// by position, or by list order when positions are missing.
pub fn lane_differences(data: &AllGameData) -> Vec<i64> {
    let Some(me) = me(data) else {
        return Vec::new();
    };
    let allies: Vec<&Player> = data
        .all_players
        .iter()
        .filter(|p| p.team == me.team)
        .collect();
    let enemies: Vec<&Player> = data
        .all_players
        .iter()
        .filter(|p| p.team != me.team)
        .collect();
    const LANES: [&str; 5] = ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"];
    fn by_lane<'a>(team: &[&'a Player], lane: &str) -> Option<&'a Player> {
        team.iter().find(|p| p.position == lane).copied()
    }
    let positioned = LANES
        .iter()
        .all(|lane| by_lane(&allies, lane).is_some() && by_lane(&enemies, lane).is_some());
    if positioned {
        LANES
            .iter()
            .filter_map(|lane| {
                Some(item_value(by_lane(&allies, lane)?) - item_value(by_lane(&enemies, lane)?))
            })
            .collect()
    } else {
        allies
            .iter()
            .zip(&enemies)
            .map(|(a, e)| item_value(a) - item_value(e))
            .collect()
    }
}

/// Item difference that gets a double arrow.
const BIG_DIFFERENCE: i64 = 3000;

fn item_difference(data: &AllGameData) -> Div {
    div()
        .size_full()
        .relative()
        .font_family(theme::FONT_FAMILY)
        .children(
            lane_differences(data)
                .into_iter()
                .take(5)
                .enumerate()
                .map(|(i, diff)| {
                    let color = match diff {
                        d if d > 0 => ALLY,
                        d if d < 0 => ENEMY,
                        _ => GRAY,
                    };
                    let arrows = if diff.abs() >= BIG_DIFFERENCE { 2 } else { 1 };
                    let left = diff > 0;
                    div()
                        .absolute()
                        .top(u(7.5 + i as f32 * 77.5))
                        .left_0()
                        .w_full()
                        .h(u(58.5))
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(
                            div().size(u(29.0)).child(
                                canvas(
                                    |_, _, _| {},
                                    move |bounds, _, window, _| {
                                        paint_diamond(
                                            bounds,
                                            color,
                                            arrows,
                                            left,
                                            diff == 0,
                                            window,
                                        );
                                    },
                                )
                                .size_full(),
                            ),
                        )
                        .child(
                            tabular(div())
                                .text_size(u(9.0))
                                .font_weight(theme::BOLD)
                                .text_color(color)
                                .child(diff.abs().to_string()),
                        )
                }),
        )
}

/// A diamond with one or two arrows pointing at the richer side.
fn paint_diamond(
    bounds: Bounds<Pixels>,
    color: Rgba,
    arrows: usize,
    left: bool,
    even: bool,
    window: &mut Window,
) {
    let c = bounds.center();
    let r = bounds.size.width / 2.0;
    let mut fill = PathBuilder::fill();
    fill.add_polygon(
        &[
            point(c.x, c.y - r),
            point(c.x + r, c.y),
            point(c.x, c.y + r),
            point(c.x - r, c.y),
        ],
        true,
    );
    if let Ok(path) = fill.build() {
        let tint = if even { 0. } else { 0.16 };
        window.paint_path(
            path,
            theme::alpha(theme::mix(theme::hex(0x101319), color, tint), 0.92),
        );
    }
    let mut edge = PathBuilder::stroke(px(1.));
    edge.add_polygon(
        &[
            point(c.x, c.y - r),
            point(c.x + r, c.y),
            point(c.x, c.y + r),
            point(c.x - r, c.y),
        ],
        true,
    );
    if let Ok(path) = edge.build() {
        window.paint_path(path, DIAMOND_EDGE);
    }
    if even {
        return;
    }
    let h = r * 0.35;
    let w = r * 0.35;
    let dir = if left { -1.0 } else { 1.0 };
    let offsets: &[f32] = if arrows == 2 { &[-0.2, 0.2] } else { &[0.0] };
    for off in offsets {
        let tip_x = c.x + r * (off + 0.17) * dir;
        let back_x = tip_x - w * dir;
        let mut tri = PathBuilder::fill();
        tri.add_polygon(
            &[
                point(tip_x, c.y),
                point(back_x, c.y - h),
                point(back_x, c.y + h),
            ],
            true,
        );
        if let Ok(path) = tri.build() {
            window.paint_path(path, color);
        }
    }
}

// ---------------------------------------------------------------- skill order

/// Ability levels of the active player as Q, W, E, R.
fn ability_levels(data: &AllGameData) -> Option<(u32, [u32; 4])> {
    let a = data.active_player.as_ref()?;
    let ab = &a.abilities;
    let lv = |x: &rl_engine::live_client::models::Ability| x.ability_level.unwrap_or(0);
    Some((a.level, [lv(&ab.q), lv(&ab.w), lv(&ab.e), lv(&ab.r)]))
}

fn skill_index(skill: Skill) -> usize {
    match skill {
        Skill::Q => 0,
        Skill::W => 1,
        Skill::E => 2,
        Skill::R => 3,
    }
}

/// True when `skill` at rank `rank` may take one more point at `level`.
fn can_level(skill: Skill, rank: u32, level: u32) -> bool {
    match skill {
        Skill::R => rank < 3 && level >= 6 + 5 * rank,
        _ => rank < 5 && level > 2 * rank,
    }
}

/// The ability to level next: the first one in `order` that the player
/// has fewer points in than the order gives at that step and that may be
/// leveled. `None` when no point is unspent.
pub fn next_skill(order: &[Skill], level: u32, ranks: [u32; 4]) -> Option<Skill> {
    if level <= ranks.iter().sum::<u32>() {
        return None;
    }
    let mut counts = [0u32; 4];
    order.iter().copied().find(|&skill| {
        let i = skill_index(skill);
        counts[i] += 1;
        counts[i] > ranks[i] && can_level(skill, ranks[i], level)
    })
}

/// The next ability of the local player, from the build of the local
/// champion in `state.live_build`.
fn next_skill_for(state: &AppState) -> Option<Skill> {
    let live = state.live_game.as_ref()?;
    let me = roster(state)?.me()?;
    let view = state.live_build.build.as_ref()?;
    if view.champion_id != me.champion_id {
        return None;
    }
    let order = &view.build.as_ref()?.build.skill_order;
    let (level, ranks) = ability_levels(&live.data)?;
    next_skill(order, level, ranks)
}

/// A white chevron over the level-up button of `skill`, like the
/// reference. It sits above the button so it does not take its clicks.
fn skill_marker(skill: Skill) -> Div {
    const CENTERS: [f32; 4] = [19.0, 64.0, 110.0, 155.0];
    let center = CENTERS[skill_index(skill)];
    div().size_full().relative().child(
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(u(center - 12.0))
            .child(slot_chevron()),
    )
}

/// White down chevron with a dark outline that points at a HUD slot.
fn slot_chevron() -> Div {
    let chevron = |color: Rgba| {
        svg()
            .path(icons::CHEVRON_DOWN_WIDE)
            .absolute()
            .w(u(24.0))
            .h(u(15.0))
            .text_color(color)
    };
    div()
        .relative()
        .w(u(24.0))
        .h(u(16.5))
        .child(chevron(theme::alpha(theme::hex(0x000000), 0.6)).top(u(1.5)))
        .child(chevron(theme::hex(0xF4F4F5)).top_0())
}

// ---------------------------------------------------------------- trinket

/// True when the player still holds a Stealth Ward at the reminder level.
fn needs_lens(p: &Player) -> bool {
    p.level >= TRINKET_LEVEL && p.items.iter().any(|i| i.item_id == STEALTH_WARD)
}

/// The reference's trinket reminder: a chevron over the trinket slot.
fn trinket_marker() -> Div {
    div()
        .size_full()
        .flex()
        .justify_center()
        .child(slot_chevron())
}

// ---------------------------------------------------------------- ultimates

/// Ultimate rank at a champion level (Live Client levels; the API has no
/// ability ranks or cooldowns for other players).
pub fn ult_rank(level: u32) -> u32 {
    match level {
        0..=5 => 0,
        6..=10 => 1,
        11..=15 => 2,
        _ => 3,
    }
}

fn ultimates(data: &AllGameData) -> Div {
    const CENTERS: [f32; 4] = [39.0, 127.0, 215.0, 303.0];
    let allies: Vec<&Player> = match me(data) {
        Some(me) => data
            .all_players
            .iter()
            .filter(|p| p.team == me.team && p.riot_id != me.riot_id)
            .take(4)
            .collect(),
        None => Vec::new(),
    };
    div()
        .size_full()
        .relative()
        .font_family(theme::FONT_FAMILY)
        .children(allies.into_iter().zip(CENTERS).filter_map(|(p, x)| {
            let rank = ult_rank(p.level);
            (rank > 0).then(|| {
                div()
                    .absolute()
                    .top(u(5.0))
                    .left(u(x - 14.0))
                    .w(u(28.0))
                    .h(u(16.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(u(8.0))
                    .bg(theme::alpha(theme::SHADE10, 0.75))
                    .text_size(u(11.0))
                    .font_weight(theme::BOLD)
                    .text_color(theme::SHADE0)
                    .child(format!("R{rank}"))
            })
        }))
}

// ---------------------------------------------------------------- relics

/// Seconds until each relic spawns at `now`: outer red, inner red, inner
/// blue, outer blue. `None` once it spawned.
pub fn relic_countdowns(now: f64) -> [Option<f64>; 4] {
    let left = |at: f64| (now < at).then_some(at - now);
    [
        left(RELIC_SPAWNS[1]),
        left(RELIC_SPAWNS[0]),
        left(RELIC_SPAWNS[0]),
        left(RELIC_SPAWNS[1]),
    ]
}

/// Centers of the relic timers in the widget, in the order of
/// [`relic_countdowns`].
const RELIC_SPOTS: [(f32, f32); 4] = [(147.0, 13.0), (112.0, 44.0), (67.0, 87.0), (36.0, 120.0)];

fn relics(now: f64) -> Div {
    div()
        .size_full()
        .relative()
        .font_family(theme::FONT_FAMILY)
        .children(
            relic_countdowns(now)
                .into_iter()
                .zip(RELIC_SPOTS)
                .filter_map(|(left, (x, y))| {
                    let left = left?;
                    let secs = left.ceil() as u32;
                    let text = format!("{}:{:02}", secs / 60, secs % 60);
                    let layer = |dx: f32, dy: f32, color: Rgba| {
                        tabular(div())
                            .absolute()
                            .left(u(dx))
                            .top(u(dy))
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(color)
                            .child(text.clone())
                    };
                    let black = theme::alpha(theme::hex(0x000000), 0.75);
                    // gpui has no text outline: the text in black, moved to
                    // each side, under the white text.
                    Some(
                        div()
                            .absolute()
                            .left(u(x - 17.0))
                            .top(u(y - 9.0))
                            .w(u(34.0))
                            .h(u(18.0))
                            .text_size(u(13.0))
                            .font_weight(theme::BOLD)
                            .children(
                                [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)]
                                    .map(|(dx, dy)| layer(dx, dy, black)),
                            )
                            .child(layer(0.0, 0.0, theme::SHADE0)),
                    )
                }),
        )
}

// ---------------------------------------------------------------- augments and items

/// The app's tier shield, letter over a chevron, sized in reference pixels.
fn tier_shield(tier: u8) -> Div {
    let layer = |path: &'static str, color: Rgba| {
        svg()
            .path(path)
            .absolute()
            .inset_0()
            .size_full()
            .text_color(color)
    };
    div()
        .relative()
        .flex_none()
        .w(u(15.5))
        .h(u(20.0))
        .child(layer(icons::TIER_SHIELD_SMALL_OUTLINE, theme::SHADE10))
        .child(layer(
            icons::TIER_SHIELD_SMALL,
            theme::tier_color(rl_engine::builds::blitz_grade(Some(tier))),
        ))
        .child(
            div()
                .absolute()
                .top(u(2.0))
                .left_0()
                .w_full()
                .h(u(14.0))
                .flex()
                .items_center()
                .justify_center()
                .text_size(u(9.5))
                .font_weight(theme::BOLD)
                .text_color(theme::SHADE10)
                .child(tier_letter(tier)),
        )
}

/// Tier box under a card. `champion` is the picture next to the name, or
/// `None` when the tier is not about one champion.
fn offer_box(
    name: String,
    champion: Option<Option<PathBuf>>,
    tier: u8,
    pick_rate: Option<f64>,
    w: f32,
) -> Div {
    let label = |text: &'static str| {
        div()
            .text_size(u(10.0))
            .font_weight(theme::SEMIBOLD)
            .text_color(theme::hex(0xC8CACF))
            .child(text)
    };
    div()
        .w(u(w))
        .h_full()
        .flex()
        .flex_col()
        .rounded(u(7.0))
        .bg(theme::alpha(theme::hex(0x1B1D22), 0.94))
        .pt(u(8.0))
        .gap(u(6.0))
        .child(
            div()
                .h(u(22.0))
                .flex()
                .items_center()
                .justify_center()
                .gap(u(8.0))
                .child(
                    div()
                        .text_size(u(9.5))
                        .font_weight(theme::SEMIBOLD)
                        .text_color(GRAY)
                        .child(name),
                )
                .when_some(champion, |d, icon| d.child(picture(icon, 19.0, false))),
        )
        .child(
            div()
                .h(u(22.0))
                .flex()
                .items_center()
                .justify_center()
                .gap(u(11.0))
                .child(label("Tier"))
                .child(tier_shield(tier))
                .when_some(pick_rate, |d, rate| {
                    let color = match rate {
                        r if r < 0.01 => theme::LOSS,
                        r if r >= POPULAR_OFFER => theme::WIN,
                        _ => theme::hex(0xC8CACF),
                    };
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(u(6.0))
                            .child(label("Pick Rate"))
                            .child(
                                tabular(div())
                                    .text_size(u(10.5))
                                    .font_weight(theme::BOLD)
                                    .text_color(color)
                                    .child(format!("{:.2}%", rate * 100.0)),
                            ),
                    )
                }),
        )
}

fn offer_boxes(offers: Offers, state: &AppState) -> Div {
    let me = my_champion(state);
    let name = me
        .and_then(|id| state.champion_name(id))
        .unwrap_or("")
        .to_uppercase();
    let mayhem = live_mode(state) == LiveMode::Aram;
    let (centers, w): ([f32; 3], f32) = if mayhem {
        ([68.0, 451.0, 834.0], 108.0)
    } else {
        ([90.0, 460.0, 829.0], 175.0)
    };
    div()
        .size_full()
        .relative()
        .font_family(theme::FONT_FAMILY)
        .children(
            offers
                .cards
                .into_iter()
                .zip(centers)
                .filter_map(|(offer, x)| {
                    let offer = offer?;
                    let (name, icon) = if offer.all_champions {
                        ("ALL CHAMPIONS".to_owned(), None)
                    } else {
                        let icon = me.and_then(|id| state.champion_image(id));
                        (name.clone(), Some(icon))
                    };
                    Some(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(u(x - w / 2.0))
                            .child(offer_box(name, icon, offer.tier, offer.pick_rate, w)),
                    )
                }),
        )
}

// ---------------------------------------------------------------- loading screen

const CARD_W: f32 = 253.0;
const CARD_H: f32 = 462.0;
const CARD_STEP: f32 = 267.0;
const CARD_BG: Rgba = theme::SHADE8;

fn loading_bars(split: Option<DamageShare>) -> Div {
    let Some(split) = split else {
        return div()
            .h(u(17.0))
            .flex()
            .items_center()
            .px(u(6.0))
            .rounded(u(4.0))
            .bg(theme::SHADE6)
            .text_size(u(8.5))
            .text_color(theme::TEXT_HINT)
            .child("No damage data");
    };
    let pct = |v: f64| format!("{:.0}%", (v * 100.0).round());
    let shown = (split.physical + split.magic).max(f64::EPSILON);
    let bar = |value: f64, color: Rgba| {
        div()
            .flex_basis(px(0.))
            .min_w(u(26.0))
            .h_full()
            .flex()
            .items_center()
            .px(u(5.0))
            .rounded(u(4.0))
            .bg(theme::mix(CARD_BG, color, 0.16))
            .border_1()
            .border_color(theme::alpha(color, 0.3))
            .text_size(u(8.0))
            .font_weight(theme::BOLD)
            .text_color(color)
            .child(pct(value))
            .map(|d| {
                let mut d = d;
                d.style().flex_grow = Some((value / shown).max(0.02) as f32);
                d
            })
    };
    div()
        .flex()
        .h(u(17.0))
        .gap(u(4.0))
        .child(
            div()
                .flex()
                .flex_1()
                .h_full()
                .gap(u(4.0))
                .when(split.magic >= 0.01, |d| {
                    d.child(bar(split.magic, theme::AP))
                })
                .when(split.physical >= 0.01, |d| {
                    d.child(bar(split.physical, theme::AD))
                }),
        )
        .child(
            div()
                .flex_none()
                .min_w(u(26.0))
                .h_full()
                .px(u(4.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(u(4.0))
                .bg(theme::hex(0x2D3036))
                .text_size(u(8.0))
                .font_weight(theme::BOLD)
                .text_color(theme::SHADE0)
                .child(pct(split.true_damage)),
        )
}

fn loading_card(p: &RosterPlayer, roster: &LiveRoster, state: &AppState) -> Div {
    let tier = p.rank.as_ref().map_or("", |r| r.tier.as_str());
    let colors = theme::rank_colors(tier);
    let ranked = p.rank.is_some();
    let border = if ranked {
        theme::mix(CARD_BG, colors.fill, 0.35)
    } else {
        theme::SHADE6
    };
    let champion = state
        .champion_name(p.champion_id)
        .unwrap_or("Unknown")
        .to_uppercase();
    let gray = GRAY;
    let record = p.record.filter(|r| r.games > 0);
    let wr = record.and_then(|r| r.win_rate());
    let wr_color = match wr {
        Some(v) if v >= 0.5 => theme::WIN,
        Some(_) => theme::LOSS,
        None => gray,
    };
    let (k, d, a) = record.map_or((0.0, 0.0, 0.0), |r| r.averages());
    // Empty cells are dimmer and skip tabular figures, which would widen
    // the "--" placeholders.
    let cell = |text: String, color: Rgba, bold: bool| {
        div()
            .flex_1()
            .text_size(u(10.5))
            .font_weight(if bold { theme::BOLD } else { theme::SEMIBOLD })
            .text_color(if record.is_some() {
                color
            } else {
                theme::SHADE4
            })
            .when(record.is_some(), tabular)
            .child(text)
    };
    let centered = |top: f32| {
        div()
            .absolute()
            .top(u(top))
            .left_0()
            .right_0()
            .flex()
            .flex_col()
            .items_center()
    };

    div()
        .absolute()
        .w(u(CARD_W))
        .h(u(CARD_H))
        .rounded(u(10.0))
        .border_1()
        .border_color(border)
        // A dark ring between the border and the picture.
        .bg(theme::SHADE10)
        .child(
            div()
                .absolute()
                .inset(u(2.0))
                .rounded(u(8.0))
                .overflow_hidden()
                .bg(CARD_BG)
                .when_some(state.champion_loading_image(p.champion_id), |d, path| {
                    d.child(
                        sized_img(path)
                            .absolute()
                            .inset_0()
                            .size_full()
                            .rounded(u(8.0))
                            .object_fit(ObjectFit::Cover)
                            .opacity(0.22),
                    )
                })
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(u(8.0))
                        .bg(linear_gradient(
                            180.,
                            linear_color_stop(theme::alpha(CARD_BG, 0.2), 0.0),
                            linear_color_stop(CARD_BG, 0.78),
                        )),
                ),
        )
        .when(ranked, |card| {
            let rank = p.rank.as_ref();
            card.child(centered(-8.0).child(rank_crest(tier, u(18.0), colors.fill)))
                .child(
                    centered(10.0)
                        .child(
                            div()
                                .text_size(u(9.0))
                                .font_weight(theme::BOLD)
                                .text_color(theme::mix(colors.text, theme::TEXT, 0.45))
                                .child(rank.map(|r| roman(&r.division)).unwrap_or_default()),
                        )
                        .child(
                            tabular(div())
                                .text_size(u(11.5))
                                .font_weight(theme::BOLD)
                                .text_color(colors.text)
                                .child(rank.map_or(String::new(), |r| {
                                    format!("{}W - {}L", r.wins, r.losses)
                                })),
                        ),
                )
        })
        .when_some(party_label(p.party_size), |card, label| {
            card.child(
                div()
                    .absolute()
                    .top(u(6.0))
                    .left(u(6.0))
                    .flex()
                    .items_center()
                    .gap(u(3.0))
                    .px(u(4.0))
                    .h(u(13.0))
                    .rounded(u(3.0))
                    .bg(theme::alpha(LOADING_ALLY, 0.14))
                    .child(div().size(u(5.0)).rounded_full().bg(LOADING_ALLY))
                    .child(
                        div()
                            .text_size(u(8.5))
                            .font_weight(theme::BOLD)
                            .text_color(LOADING_ALLY)
                            .child(label),
                    ),
            )
        })
        .child(
            div()
                .absolute()
                .top(u(5.0))
                .right(u(5.0))
                .flex()
                .gap(u(2.0))
                .children(
                    p.top_champions
                        .iter()
                        .take(3)
                        .map(|&c| picture(state.champion_image(c), 13.0, true)),
                ),
        )
        .child(
            centered(132.0)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(u(4.0))
                        .when(p.is_me, |d| {
                            d.child(glyph(icons::LOGO, 13.0, theme::PRIMARY))
                        })
                        .child(
                            div()
                                .text_size(u(16.0))
                                .font_weight(theme::BOLD)
                                .text_color(theme::TEXT)
                                .child(truncate_chars(&p.game_name, 18)),
                        ),
                )
                .child(
                    div()
                        .mt(u(-3.0))
                        .text_size(u(9.5))
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::hex(0x828186))
                        .child(champion),
                ),
        )
        .child(centered(196.0).child(picture(state.champion_image(p.champion_id), 40.0, true)))
        .child(
            centered(282.0)
                .child(
                    div()
                        .text_size(u(11.0))
                        .font_weight(theme::SEMIBOLD)
                        .text_color(gray)
                        .child(format!("Mastery {}", p.mastery_level.unwrap_or(0))),
                )
                .child(
                    div()
                        .mt(u(6.0))
                        .w(u(130.0))
                        .flex()
                        .text_center()
                        .child(cell(
                            wr.map_or("-- WR".into(), |v| format!("{:.0}% WR", v * 100.0)),
                            wr_color,
                            wr.is_some(),
                        ))
                        .child(cell(
                            record.map_or("-- KDA".into(), |r| format!("{:.1} KDA", r.kda())),
                            gray,
                            false,
                        )),
                )
                .child(
                    div()
                        .w(u(130.0))
                        .flex()
                        .text_center()
                        .child(cell(
                            record.map_or("-- Games".into(), |r| format!("{} Games", r.games)),
                            gray,
                            false,
                        ))
                        .child(cell(
                            record.map_or("- / - / -".into(), |_| {
                                format!("{k:.0} / {d:.0} / {a:.0}")
                            }),
                            gray,
                            false,
                        )),
                ),
        )
        .child(
            div()
                .absolute()
                .left(u(10.0))
                .right(u(10.0))
                .bottom(u(13.0))
                .child(loading_bars(roster.damage.get(&p.champion_id).copied())),
        )
}

/// 0 to 10: how evenly a team splits physical and magic damage.
pub fn mix_score(split: DamageShare) -> u32 {
    let (lo, hi) = if split.physical < split.magic {
        (split.physical, split.magic)
    } else {
        (split.magic, split.physical)
    };
    if hi <= 0.0 {
        return 0;
    }
    (lo / hi * 10.0).round().clamp(0.0, 10.0) as u32
}

/// Damage donut: physical, magic and true damage clockwise from the top,
/// with thin gaps.
fn paint_donut(bounds: Bounds<Pixels>, split: DamageShare, window: &mut Window) {
    let c = bounds.center();
    let stroke = bounds.size.width * 0.16;
    let r = bounds.size.width / 2.0 - stroke / 2.0;
    let total = (split.physical + split.magic + split.true_damage).max(f64::EPSILON);
    let parts = [
        (split.physical, theme::AD),
        (split.magic, DONUT_MAGIC),
        (split.true_damage, theme::hex(0x8A8D93)),
    ];
    let gap = 0.02_f32;
    let mut start = -std::f32::consts::FRAC_PI_2;
    for (value, color) in parts {
        let sweep = (value / total) as f32 * std::f32::consts::TAU;
        if sweep > gap * 2.0 {
            let a0 = start + gap;
            let a1 = start + sweep - gap;
            let at = |a: f32| point(c.x + r * a.cos(), c.y + r * a.sin());
            let mut path = PathBuilder::stroke(stroke);
            path.move_to(at(a0));
            path.arc_to(
                point(r, r),
                px(0.),
                a1 - a0 > std::f32::consts::PI,
                true,
                at(a1),
            );
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        }
        start += sweep;
    }
}

fn team_panel(ally: bool, split: Option<DamageShare>) -> Div {
    let (title, accent, fill) = if ally {
        ("Your Team", LOADING_ALLY, theme::hex(0x0E2030))
    } else {
        ("Enemy Team", LOADING_ENEMY, theme::hex(0x281414))
    };
    let split = split.unwrap_or_default();
    let score = mix_score(split);
    let pct = |v: f64| format!("{:.0}%", (v * 100.0).round());
    let legend = |color: Rgba, name: &'static str, value: f64| {
        div()
            .flex()
            .items_center()
            .w(u(108.0))
            .h(u(19.0))
            .child(div().size(u(6.0)).rounded_full().bg(color))
            .child(
                div()
                    .ml(u(6.0))
                    .flex_1()
                    .text_size(u(10.5))
                    .font_weight(theme::BOLD)
                    .text_color(theme::SHADE0)
                    .child(name),
            )
            .child(
                tabular(div())
                    .text_size(u(10.5))
                    .font_weight(theme::BOLD)
                    .text_color(theme::hex(0xB4B6BB))
                    .child(pct(value)),
            )
    };
    div()
        .relative()
        .w(u(330.0))
        .h(u(193.0))
        .rounded(u(8.0))
        .bg(theme::alpha(fill, 0.95))
        .child(
            div()
                .absolute()
                .left(u(20.0))
                .top(u(16.0))
                .text_size(u(16.0))
                .font_weight(theme::SEMIBOLD)
                .text_color(accent)
                .child(title),
        )
        .child(
            div()
                .absolute()
                .left(u(20.0))
                .top(u(68.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .gap(u(6.0))
                        .text_size(u(10.5))
                        .font_weight(theme::BOLD)
                        .child(div().text_color(theme::SHADE0).child("Damage Mix"))
                        .child(
                            div()
                                .flex()
                                .text_color(GRAY)
                                .child(div().text_color(theme::SHADE0).child(score.to_string()))
                                .child("/10"),
                        ),
                )
                .child(
                    div()
                        .mt(u(4.0))
                        .mb(u(4.0))
                        .flex()
                        .gap(u(2.0))
                        .children((0..10u32).map(|i| {
                            // Lit blocks brighten from the panel color
                            // toward the accent, like the reference.
                            let lit = 0.15 + 0.35 * (i + 1) as f32 / score.max(1) as f32;
                            div().size(u(9.0)).rounded(u(2.0)).bg(if i < score {
                                theme::mix(fill, accent, lit)
                            } else {
                                theme::hex(0x373A42)
                            })
                        })),
                )
                .child(legend(theme::AD, "Physical", split.physical))
                .child(legend(theme::AP, "Magic", split.magic))
                .child(legend(theme::SHADE0, "True", split.true_damage)),
        )
        .child(
            div()
                .absolute()
                .left(u(187.0))
                .top(u(50.0))
                .size(u(124.0))
                .child(
                    canvas(
                        |_, _, _| {},
                        move |bounds, _, window, _| paint_donut(bounds, split, window),
                    )
                    .size_full(),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(u(11.0))
                        .font_weight(theme::BOLD)
                        .text_color(theme::AD)
                        .child(format!("{} AD", pct(split.physical))),
                ),
        )
}

fn matchup_row(
    ally: Option<&RosterPlayer>,
    enemy: Option<&RosterPlayer>,
    rate: Option<f64>,
    state: &AppState,
) -> Div {
    let frame = |p: Option<&RosterPlayer>, color: Rgba| {
        div()
            .flex_none()
            .size(u(37.0))
            .p(u(1.0))
            .rounded(u(5.0))
            .border_1()
            .border_color(color)
            .bg(theme::SHADE10)
            .child(picture(
                p.and_then(|p| state.champion_image(p.champion_id)),
                33.0,
                false,
            ))
    };
    let text_color = match rate {
        Some(r) if r >= 0.5 => theme::SHADE0,
        Some(_) => theme::hex(0x8D9097),
        None => GRAY,
    };
    div()
        .flex()
        .items_center()
        .h(u(37.0))
        .child(frame(ally, theme::mix(theme::SHADE10, LOADING_ALLY, 0.75)))
        .child(
            div()
                .relative()
                .flex_1()
                .h(u(37.0))
                .rounded(u(4.0))
                .bg(theme::alpha(theme::hex(0x1D2026), 0.9))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left_0()
                        .w(gpui::relative(rate.unwrap_or(0.0).clamp(0.0, 1.0) as f32))
                        .rounded(u(4.0))
                        .bg(linear_gradient(
                            90.,
                            linear_color_stop(theme::hex(0x262A31), 0.0),
                            linear_color_stop(theme::hex(0x3A3E46), 1.0),
                        ))
                        .flex()
                        .items_center()
                        .justify_end()
                        .pr(u(6.0))
                        .when_some(rate, |d, r| {
                            d.child(
                                tabular(div())
                                    .text_size(u(13.5))
                                    .font_weight(theme::BOLD)
                                    .text_color(text_color)
                                    .child(format!("{:.1}%", r * 100.0)),
                            )
                        }),
                )
                .when(rate.is_none(), |d| {
                    d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(u(13.5))
                            .font_weight(theme::BOLD)
                            .text_color(GRAY)
                            .child("--"),
                    )
                }),
        )
        .child(frame(
            enemy,
            theme::mix(theme::SHADE10, LOADING_ENEMY, 0.75),
        ))
}

fn loading_screen(roster: &LiveRoster, state: &AppState, entity: &Entity<AppState>) -> Div {
    let ally = roster.local_team;
    let enemy = if ally == 200 { 100 } else { 200 };
    let allies: Vec<&RosterPlayer> = roster.team(ally).collect();
    let enemies: Vec<&RosterPlayer> = roster.team(enemy).collect();
    let o = &state.settings.overlay;
    let hide = {
        let entity = entity.clone();
        let game = roster.game_id;
        div()
            .id("loading-hide")
            .absolute()
            .left(u(1368.0))
            .top(u(958.0))
            .w(u(330.0))
            .h(u(37.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(u(4.0))
            .bg(theme::hex(0x24272E))
            .hover(|s| s.bg(theme::hex(0x2E323A)))
            .cursor_pointer()
            .text_size(u(14.5))
            .font_weight(theme::SEMIBOLD)
            .text_color(theme::hex(0xA5A8AE))
            .child("Click to Hide")
            .on_click(move |_, _, cx| {
                entity.update(cx, |s, cx| {
                    s.update_overlay_ui(|ui| ui.hidden_loading = Some(game), cx)
                });
            })
    };
    let row = |players: &[&RosterPlayer], top: f32| {
        players
            .iter()
            .take(5)
            .enumerate()
            .map(|(i, p)| {
                loading_card(p, roster, state)
                    .left(u(23.0 + i as f32 * CARD_STEP))
                    .top(u(top))
            })
            .collect::<Vec<_>>()
    };
    let vs_line = |left: f32, w: f32| {
        div()
            .absolute()
            .top(u(507.0))
            .left(u(left))
            .w(u(w))
            .h(px(1.))
            .bg(theme::hex(0x2A2D33))
    };
    div()
        .size_full()
        .relative()
        .rounded(u(8.0))
        .bg(theme::alpha(theme::hex(0x121317), o.bg_opacity().max(0.9)))
        .font_family(theme::FONT_FAMILY)
        .children(row(&allies, 22.0))
        .child(vs_line(25.0, 640.0))
        .child(
            div()
                .absolute()
                .top(u(500.0))
                .left(u(665.0))
                .w(u(38.0))
                .flex()
                .justify_center()
                .text_size(u(10.0))
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT_HINT)
                .child("vs"),
        )
        .child(vs_line(703.0, 640.0))
        .children(row(&enemies, 533.0))
        .child(
            div()
                .absolute()
                .left(u(1368.0))
                .top(u(20.0))
                .child(team_panel(true, roster.team_damage(ally))),
        )
        .child(
            div()
                .absolute()
                .left(u(1368.0))
                .top(u(228.0))
                .child(team_panel(false, roster.team_damage(enemy))),
        )
        .child(
            div()
                .absolute()
                .left(u(1378.0))
                .top(u(430.0))
                .w(u(312.0))
                .flex()
                .flex_col()
                .gap(u(6.0))
                .children((0..5).map(|i| {
                    let a = allies.get(i).copied();
                    let e = enemies.get(i).copied();
                    let rate = a.zip(e).and_then(|(a, e)| {
                        roster
                            .lane_win_rates
                            .get(&(a.champion_id, e.champion_id))
                            .copied()
                    });
                    matchup_row(a, e, rate, state)
                })),
        )
        .child(hide)
}

// ---------------------------------------------------------------- demo scene

/// Demo-only window that draws a scene's widgets at their places on a
/// 2000x1125 reference screen scaled to the window.
pub struct OverlayScene {
    state: Entity<AppState>,
    widgets: Vec<Widget>,
    _observe: gpui::Subscription,
    _live: gpui::Subscription,
}

impl OverlayScene {
    /// Creates the scene for `RIFTLIGHT_PAGE=overlay_scene_<name>`.
    pub fn new(state: Entity<AppState>, scene: &str, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |_, _, cx| cx.notify());
        // Live snapshots do not notify observers (see `views` rule 2).
        let _live = cx.subscribe(&state, |_, _, _: &LiveUpdated, cx| cx.notify());
        Self {
            state,
            widgets: scene_widgets(scene),
            _observe,
            _live,
        }
    }
}

impl Render for OverlayScene {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let k = (f32::from(viewport.width) / REF_W).min(f32::from(viewport.height) / REF_H);
        window.set_rem_size(px(16.0 * k));
        let state = self.state.read(cx);
        let mode = live_mode(state);
        let hovered = self.widgets.contains(&Widget::Benchmark) && self.widgets.len() == 1;
        div()
            .size_full()
            .bg(theme::hex(0x2B3442))
            .font_family(theme::FONT_FAMILY)
            .child(
                div()
                    .relative()
                    .w(u(REF_W))
                    .h(u(REF_H))
                    .bg(linear_gradient(
                        160.,
                        linear_color_stop(theme::hex(0x34405A), 0.0),
                        linear_color_stop(theme::hex(0x1C2230), 1.0),
                    ))
                    .children(self.widgets.iter().map(|&w| {
                        let p = w.place(&state.settings, mode);
                        div()
                            .absolute()
                            .left(u(p.x))
                            .top(u(p.y))
                            .w(u(p.w))
                            .h(u(p.h))
                            .child(render(w, state, &self.state, hovered))
                    })),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offer_overlays_follow_the_cards_and_settings() {
        use crate::offer_reader::Offer;
        let (sender, _receiver) = async_channel::unbounded();
        let mut settings = Settings::default();
        settings.overlay.enabled = true;
        let mut state = AppState::new(settings, crate::state::Commands::new(sender), Vec::new());
        assert!(visible(&state).is_empty());

        let offer = Offer {
            tier: 1,
            pick_rate: None,
            all_champions: false,
        };
        let mut offers = Offers {
            items: false,
            cards: [None, Some(offer), None],
        };
        state.overlay_ui.offers = Some(offers);
        assert_eq!(visible(&state), [Widget::Augments]);
        state.settings.overlays.augment_stats = false;
        assert!(visible(&state).is_empty());

        offers.items = true;
        state.overlay_ui.offers = Some(offers);
        assert_eq!(visible(&state), [Widget::ArenaItems]);
        state.overlay_ui.game_in_background = true;
        assert!(visible(&state).is_empty());
    }

    #[test]
    fn next_skill_follows_the_order() {
        use Skill::{E, Q, R, W};
        let order = [Q, W, E, Q, Q, R, Q, E, Q, E, R, E, E, W, W, R, W, W];
        // Level 10 with Q3 W3 E2 R1: the order gives Q next, then E.
        assert_eq!(next_skill(&order, 10, [3, 3, 2, 1]), Some(Q));
        assert_eq!(next_skill(&order, 10, [5, 1, 2, 1]), Some(E));
        // No unspent point.
        assert_eq!(next_skill(&order, 9, [3, 3, 2, 1]), None);
        // R waits for level 6.
        assert_eq!(next_skill(&[R, Q], 3, [0, 2, 0, 0]), Some(Q));
    }

    #[test]
    fn levels_from_experience() {
        assert_eq!(level_for_xp(0.0), 1);
        assert_eq!(level_for_xp(280.0), 2);
        assert_eq!(level_for_xp(659.0), 2);
        assert_eq!(level_for_xp(660.0), 3);
        assert_eq!(level_for_xp(1.0e6), 18);
    }

    #[test]
    fn bench_colors() {
        assert_eq!(bench_color(Some(7.3), Some(7.1)), theme::WIN);
        assert_eq!(bench_color(Some(6.7), Some(7.1)), GRAY);
        assert_eq!(bench_color(Some(0.7), Some(3.8)), theme::LOSS);
        assert_eq!(bench_color(None, Some(3.8)), GRAY);
    }

    #[test]
    fn relic_timers_count_down_then_hide() {
        let at_10 = relic_countdowns(10.0);
        assert_eq!(at_10, [Some(140.0), Some(95.0), Some(95.0), Some(140.0)]);
        assert_eq!(relic_countdowns(120.0)[1], None);
    }

    #[test]
    fn ultimate_ranks() {
        assert_eq!(ult_rank(5), 0);
        assert_eq!(ult_rank(6), 1);
        assert_eq!(ult_rank(11), 2);
        assert_eq!(ult_rank(18), 3);
    }

    #[test]
    fn mixed_damage_score() {
        let even = DamageShare {
            physical: 0.45,
            magic: 0.45,
            true_damage: 0.1,
        };
        assert_eq!(mix_score(even), 10);
        let ad = DamageShare {
            physical: 0.64,
            magic: 0.28,
            true_damage: 0.08,
        };
        assert_eq!(mix_score(ad), 4);
    }

    #[test]
    fn screen_places_follow_their_edge() {
        let screen = Bounds {
            origin: point(px(0.), px(0.)),
            size: gpui::size(px(2560.), px(1440.)),
        };
        let o = Settings::default();
        let hud = HudSettings::default();
        let (b, k) = screen_bounds(
            Widget::Benchmark.place(&o, LiveMode::Classic),
            screen,
            1.0,
            hud,
        );
        assert!((k - 1.28).abs() < 1e-4);
        // Right edge stays 2 reference pixels from the screen edge.
        assert_eq!(f32::from(b.origin.x + b.size.width), 2557.0);
        let wide = Bounds {
            origin: point(px(0.), px(0.)),
            size: gpui::size(px(3440.), px(1440.)),
        };
        let (b, _) = screen_bounds(
            Widget::ObjectiveAlert.place(&o, LiveMode::Classic),
            wide,
            1.0,
            hud,
        );
        // Centered widgets keep their offset from the screen center. The
        // alert's box is the 146px pill and its 30px close button.
        let center = f32::from(b.origin.x) + f32::from(b.size.width) / 2.0;
        assert!((center - (1720.0 + (928.0 - 1000.0) * 1.28)).abs() < 1.0);
    }

    /// Relic spots measured by hand in a 2560x1440 game with
    /// `MinimapScale=1.47`: the outer red one is 134 pixels from the right
    /// edge and 253 from the bottom, the inner blue one 221 and 172.
    #[test]
    fn minimap_widgets_follow_the_minimap() {
        let screen = Bounds {
            origin: point(px(0.), px(0.)),
            size: gpui::size(px(2560.), px(1440.)),
        };
        let place = Widget::Relics.place(&Settings::default(), LiveMode::Aram);
        let mut hud = HudSettings {
            minimap_scale: 1.47,
            ..HudSettings::default()
        };
        let spot = |hud: HudSettings, (x, y): (f32, f32)| {
            // The UI scale must not move the spots.
            let (b, k) = screen_bounds(place, screen, 1.3, hud);
            (f32::from(b.origin.x) + x * k, f32::from(b.origin.y) + y * k)
        };
        let near =
            |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 6.0 && (a.1 - b.1).abs() < 6.0;
        let red = spot(hud, RELIC_SPOTS[0]);
        assert!(near(red, (2560.0 - 134.0, 1440.0 - 253.0)), "{red:?}");
        let blue = spot(hud, RELIC_SPOTS[2]);
        assert!(near(blue, (2560.0 - 221.0, 1440.0 - 172.0)), "{blue:?}");

        // In the left corner everything moves by the free width.
        hud.minimap_left = true;
        let side = minimap_side(1.47) * 1.28;
        let left = spot(hud, RELIC_SPOTS[0]);
        assert!(near(left, (red.0 - (2560.0 - side), red.1)), "{left:?}");
    }

    #[test]
    fn minimap_sides() {
        // Measured on 2560x1440 screens: 490 pixels at 2.25, 417 at 1.47.
        assert!((minimap_side(2.25) * 1.28 - 490.0).abs() < 1.0);
        assert!((minimap_side(1.47) * 1.28 - 417.0).abs() < 1.0);
    }
}
