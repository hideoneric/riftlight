//! Live Game: scoreboard, team gold, objective and camp timers, event feed.
//!
//! What it shows while `state.live_game` holds a snapshot:
//! - A header with the game clock, map and mode, a "Reconnecting" hint when
//!   no snapshot arrived for 3 seconds, and a button that opens or closes the
//!   overlay window.
//! - A team summary bar: kills, an item gold estimate per team with the
//!   lead, and towers, inhibitors, drakes (with types), Voidgrubs, Heralds
//!   and Barons taken.
//! - Objective timers from `snapshot.objectives` (dragon or Elder, Baron,
//!   Herald, Voidgrubs, Atakhan when present, respawning inhibitors).
//! - One scoreboard table per team: champion, Riot ID, level, K/D/A, CS,
//!   items, item gold and the respawn countdown of dead players.
//! - Manual camp timers (`snapshot.camps`) with start and reset buttons
//!   that send `Command::StartCampTimer` / `Command::ResetCampTimer`.
//! - An event feed (kills and objectives), newest first.
//!
//! Not in game: an empty state with the client phase.
//!
//! Countdowns use the game clock. The engine polls the game once per
//! second, so the page extrapolates the clock from the last snapshot (at
//! most [`MAX_EXTRAPOLATION`] ahead) and runs its own one-second timer task
//! while it is rendered and a game is running.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, Div, Entity, FontFeatures, IntoElement, Render, Rgba, SharedString,
    Subscription, Window, div, prelude::*, px,
};
use rl_engine::Command;
use rl_engine::ddragon::StaticData;
use rl_engine::live_client::models::{AllGameData, DragonType, EventKind, GameEvent, Player, Team};
use rl_engine::live_client::timers::{Lane, credited_team, parse_inhibitor};
use rl_engine::live_client::{CampKind, CampTimer, ObjectiveKind, ObjectiveTimer, TimerState};

use crate::assets::icons;
use crate::components::{
    ButtonStyle, button, card, champion_icon, empty_state, icon, item_icon, section_header, tooltip,
};
use crate::overlay;
use crate::state::AppState;
use crate::theme;

/// How often the page re-renders its countdowns.
const TICK: Duration = Duration::from_secs(1);

/// The timer task stops when the page was not rendered for this long
/// (another page is showing).
const HIDDEN_AFTER: Duration = Duration::from_millis(2500);

/// Snapshots older than this show the "Reconnecting" hint.
const STALE_AFTER: Duration = Duration::from_secs(3);

/// Farthest the clock runs ahead of the last snapshot, in seconds. The
/// engine polls every second; the cap keeps a paused game from drifting.
const MAX_EXTRAPOLATION: f64 = 1.0;

/// Countdowns under this many seconds turn gold.
const SOON: f64 = 30.0;

/// Most entries shown in the event feed.
const FEED_LIMIT: usize = 50;

/// Summoner's Rift map number.
const SUMMONERS_RIFT: u32 = 11;

/// Prefix of `Player::raw_champion_name` before the Data Dragon id.
const RAW_CHAMPION_PREFIX: &str = "game_character_displayname_";

// Scoreboard column widths.
const COL_ICON: f32 = 40.;
const COL_RESPAWN: f32 = 48.;
const COL_KDA: f32 = 84.;
const COL_CS: f32 = 44.;
const COL_GOLD: f32 = 56.;
const ITEM_SIZE: f32 = 24.;
/// Inventory slots 0 to 5 plus the trinket (slot 6).
const ITEM_SLOTS: usize = 7;

/// The Live Game page.
pub struct LiveGamePage {
    state: Entity<AppState>,
    _observe: Subscription,
    /// Clock anchor for extrapolating game time between snapshots.
    clock: Clock,
    /// True while the one-second timer task runs.
    ticking: bool,
    /// Last render, so the timer task stops while the page is hidden.
    last_render: Instant,
}

impl LiveGamePage {
    /// Creates the page. Called once by `Pages::new`.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |_, _, cx| cx.notify());
        Self {
            state,
            _observe,
            clock: Clock::default(),
            ticking: false,
            last_render: Instant::now(),
        }
    }

    /// Starts the one-second re-render task unless it runs already. It
    /// stops by itself when the game ends or the page is no longer shown;
    /// the next render starts it again.
    fn ensure_ticker(&mut self, cx: &mut Context<Self>) {
        if self.ticking {
            return;
        }
        self.ticking = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let keep = this
                    .update(cx, |page, cx| {
                        let live = page.state.read(cx).live_game.is_some();
                        if live && page.last_render.elapsed() < HIDDEN_AFTER {
                            cx.notify();
                            true
                        } else {
                            page.ticking = false;
                            false
                        }
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }
}

/// Game clock anchor: the last snapshot's game time and when it changed.
struct Clock {
    /// Game time of the anchor snapshot.
    game_time: f64,
    /// When `game_time` was first seen.
    at: Instant,
    /// Identity of the last snapshot payload (`Arc` address), to tell new
    /// polls from re-sent snapshots (camp timer changes reuse the payload).
    payload: usize,
    /// When the last new payload arrived.
    payload_at: Instant,
}

impl Default for Clock {
    fn default() -> Self {
        let now = Instant::now();
        Clock {
            game_time: -1.0,
            at: now,
            payload: 0,
            payload_at: now,
        }
    }
}

impl Clock {
    /// Records a snapshot.
    fn observe(&mut self, data: &Arc<AllGameData>) {
        let payload = Arc::as_ptr(data) as usize;
        if payload != self.payload {
            self.payload = payload;
            self.payload_at = Instant::now();
        }
        let game_time = data.game_data.game_time;
        if game_time.to_bits() != self.game_time.to_bits() {
            self.game_time = game_time;
            self.at = Instant::now();
        }
    }

    /// Current game time, extrapolated from the anchor.
    fn now(&self) -> f64 {
        self.game_time + self.at.elapsed().as_secs_f64().min(MAX_EXTRAPOLATION)
    }

    /// True when no new snapshot arrived for [`STALE_AFTER`].
    fn stale(&self) -> bool {
        self.payload_at.elapsed() > STALE_AFTER
    }
}

impl Render for LiveGamePage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.last_render = Instant::now();
        let Some(live) = self.state.read(cx).live_game.clone() else {
            let state = self.state.read(cx);
            let text = if state.in_game() {
                "Waiting for the game to start.".to_owned()
            } else {
                format!(
                    "Waiting for a game. Client status: {}.",
                    state.phase.as_str()
                )
            };
            return div()
                .flex()
                .flex_col()
                .child(
                    card()
                        .child(section_header("Live Game"))
                        .child(empty_state(text)),
                )
                .into_any_element();
        };

        self.clock.observe(&live.data);
        self.ensure_ticker(cx);
        let now = self.clock.now();
        let stale = self.clock.stale();
        let overlay_open = overlay::is_open(cx);

        let state = self.state.read(cx);
        let data = live.data.as_ref();
        // Seconds the clock ran ahead of the snapshot, for respawn timers.
        let ahead = (now - data.game_data.game_time).max(0.0);
        let totals = [Team::Order, Team::Chaos].map(|team| TeamTotals::new(data, team, state));
        let on_rift = data.game_data.map_number == SUMMONERS_RIFT;

        let overlay_button = {
            let state_entity = self.state.clone();
            let label = if overlay_open {
                "Close overlay"
            } else {
                "Open overlay"
            };
            button("live-overlay", label, ButtonStyle::Secondary).on_click(move |_, _, cx| {
                let open = !overlay::is_open(cx);
                // Keep the setting in step so the shell does not undo this
                // when the game state changes.
                state_entity.update(cx, |s, cx| {
                    s.update_settings(|settings| settings.overlay.enabled = open, cx)
                });
                overlay::set_open(open, &state_entity, cx);
            })
        };

        let header = card()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_4)
                    .child(
                        tabular(div())
                            .text_size(theme::DISPLAY)
                            .font_weight(theme::BOLD)
                            .text_color(theme::TEXT)
                            .child(clock_text(now)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(theme::SECTION)
                                    .font_weight(theme::SEMIBOLD)
                                    .text_color(theme::TEXT)
                                    .child(map_name(data)),
                            )
                            .child(
                                div()
                                    .text_size(theme::META)
                                    .text_color(theme::TEXT_SECONDARY)
                                    .child(mode_name(&data.game_data.game_mode)),
                            ),
                    )
                    .child(overlay_button),
            )
            .when(stale, |c| {
                c.child(
                    div()
                        .text_size(theme::CAPTION)
                        .text_color(theme::TEXT_HINT)
                        .child("Reconnecting to the game client"),
                )
            })
            .child(summary_bar(&totals));

        let objectives = objectives_card(&live.objectives, data, now, on_rift);

        let scoreboards =
            [Team::Order, Team::Chaos].map(|team| team_table(data, team, ahead, state));

        let bottom = div()
            .flex()
            .flex_wrap()
            .items_start()
            .gap(theme::SPACE_4)
            .when(on_rift, |row| {
                row.child(camps_card(&live.camps, now, state))
            })
            .child(feed_card(data));

        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_4)
            .child(header)
            .child(objectives)
            .children(scoreboards)
            .child(bottom)
            .into_any_element()
    }
}

// ---------------------------------------------------------------- formatting

/// Game clock as `m:ss`.
fn clock_text(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Countdown as `m:ss`, rounded up so it reaches 0:00 only when due.
fn countdown_text(seconds: f64) -> String {
    clock_text(seconds.max(0.0).ceil())
}

/// Countdown color: gold under [`SOON`] seconds.
fn countdown_color(seconds: f64) -> Rgba {
    if seconds < SOON {
        theme::YELLOW
    } else {
        theme::TEXT
    }
}

/// Gold as `850` or `12.3k`.
fn gold_text(gold: i64) -> String {
    if gold.abs() < 1000 {
        gold.to_string()
    } else {
        format!("{:.1}k", gold as f64 / 1000.0)
    }
}

/// Tabular digits, so ticking countdowns do not shift the layout.
fn tabular(el: Div) -> Div {
    let mut font = gpui::font(theme::FONT_FAMILY);
    font.features = FontFeatures(Arc::new(vec![("tnum".into(), 1)]));
    el.font(font)
}

fn team_color(team: Team) -> Rgba {
    match team {
        Team::Order => theme::BLUE,
        Team::Chaos => theme::RED,
        Team::Unknown => theme::TEXT_SECONDARY,
    }
}

fn lane_name(lane: Lane) -> &'static str {
    match lane {
        Lane::Top => "Top",
        Lane::Mid => "Mid",
        Lane::Bot => "Bot",
    }
}

fn map_name(data: &AllGameData) -> String {
    match data.game_data.map_number {
        11 => "Summoner's Rift".to_owned(),
        12 => "Howling Abyss".to_owned(),
        _ if !data.game_data.map_name.is_empty() => data.game_data.map_name.clone(),
        _ => "Unknown map".to_owned(),
    }
}

fn mode_name(mode: &str) -> String {
    match mode {
        "CLASSIC" => "Classic".to_owned(),
        "ARAM" => "ARAM".to_owned(),
        "PRACTICETOOL" => "Practice Tool".to_owned(),
        "" => "Unknown mode".to_owned(),
        other => other.to_owned(),
    }
}

/// Riot ID, else game name, else legacy summoner name.
fn player_name(p: &Player) -> &str {
    [&p.riot_id, &p.riot_id_game_name, &p.summoner_name]
        .into_iter()
        .find(|s| !s.is_empty())
        .map(String::as_str)
        .unwrap_or("Unknown")
}

/// Data Dragon champion key of a player.
fn champion_key(data: Option<&StaticData>, p: &Player) -> Option<i64> {
    let data = data?;
    p.raw_champion_name
        .strip_prefix(RAW_CHAMPION_PREFIX)
        .and_then(|id| data.champion_by_id(id))
        .or_else(|| data.champion_by_name_fuzzy(&p.champion_name))
        .map(|c| c.key)
}

/// Gold value of a player's items: Data Dragon total cost when known, else
/// the price the game reports.
fn item_gold(p: &Player, data: Option<&StaticData>) -> i64 {
    p.items
        .iter()
        .map(|item| {
            let unit = data
                .and_then(|d| d.item(item.item_id))
                .map(|i| i.gold.total)
                .unwrap_or(item.price);
            unit * i64::from(item.count.max(1))
        })
        .sum()
}

/// Sort rank of a position, so rows read top, jungle, mid, bot, support.
fn position_rank(position: &str) -> u8 {
    match position {
        "TOP" => 0,
        "JUNGLE" => 1,
        "MIDDLE" => 2,
        "BOTTOM" => 3,
        "UTILITY" => 4,
        _ => 5,
    }
}

/// Owner of a turret from its id (`Turret_T1_L_03_A`) and its lane.
fn parse_turret(id: &str) -> Option<(Team, Option<Lane>)> {
    let mut parts = id.split('_');
    if parts.next()? != "Turret" {
        return None;
    }
    let team = match parts.next()? {
        "T1" => Team::Order,
        "T2" => Team::Chaos,
        _ => return None,
    };
    let lane = match parts.next() {
        Some("L") => Some(Lane::Top),
        Some("C") => Some(Lane::Mid),
        Some("R") => Some(Lane::Bot),
        _ => None,
    };
    Some((team, lane))
}

// ---------------------------------------------------------------- summary

/// What one team has earned so far.
struct TeamTotals {
    team: Team,
    kills: u32,
    gold: i64,
    towers: u32,
    inhibitors: u32,
    drakes: Vec<DragonType>,
    grubs: u32,
    heralds: u32,
    barons: u32,
    atakhans: u32,
}

impl TeamTotals {
    fn new(data: &AllGameData, team: Team, state: &AppState) -> Self {
        let static_data = state.static_data.as_deref();
        let players = &data.all_players;
        let members = players.iter().filter(|p| p.team == team);
        let mut totals = TeamTotals {
            team,
            kills: 0,
            gold: 0,
            towers: 0,
            inhibitors: 0,
            drakes: Vec::new(),
            grubs: 0,
            heralds: 0,
            barons: 0,
            atakhans: 0,
        };
        for p in members {
            totals.kills += p.scores.kills;
            totals.gold += item_gold(p, static_data);
        }
        for event in &data.events.events {
            let by_team = || credited_team(players, event) == Some(team);
            match event.kind() {
                EventKind::TurretKilled => {
                    let owner = event
                        .turret_killed
                        .as_deref()
                        .and_then(parse_turret)
                        .map(|(owner, _)| owner);
                    if owner == Some(team.opposite()) {
                        totals.towers += 1;
                    }
                }
                EventKind::InhibKilled => {
                    let owner = event
                        .inhib_killed
                        .as_deref()
                        .and_then(parse_inhibitor)
                        .map(|(owner, _)| owner);
                    if owner == Some(team.opposite()) {
                        totals.inhibitors += 1;
                    }
                }
                EventKind::DragonKill if by_team() => {
                    if let Some(kind) = event.dragon() {
                        totals.drakes.push(kind);
                    }
                }
                EventKind::HordeKill if by_team() => totals.grubs += 1,
                EventKind::HeraldKill if by_team() => totals.heralds += 1,
                EventKind::BaronKill if by_team() => totals.barons += 1,
                EventKind::AtakhanKill if by_team() => totals.atakhans += 1,
                _ => {}
            }
        }
        totals
    }
}

/// Kills in the center, team gold and objective counts on either side.
fn summary_bar(totals: &[TeamTotals; 2]) -> Div {
    let [blue, red] = totals;
    let lead = blue.gold - red.gold;
    let (lead_text, lead_color) = match lead {
        0 => ("Even gold".to_owned(), theme::TEXT_SECONDARY),
        l if l > 0 => (format!("Blue +{}", gold_text(l)), theme::BLUE),
        l => (format!("Red +{}", gold_text(-l)), theme::RED),
    };
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_4)
        .p(theme::SPACE_3)
        .bg(theme::RAISED)
        .rounded(theme::RADIUS_SMALL)
        .child(team_summary(blue, false))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(2.))
                .flex_none()
                .child(
                    tabular(div())
                        .flex()
                        .items_center()
                        .gap(theme::SPACE_3)
                        .text_size(theme::TITLE)
                        .font_weight(theme::BOLD)
                        .child(div().text_color(theme::BLUE).child(blue.kills.to_string()))
                        .child(icon(icons::SWORDS, px(18.), theme::TEXT_LABEL))
                        .child(div().text_color(theme::RED).child(red.kills.to_string())),
                )
                .child(
                    div()
                        .text_size(theme::CAPTION)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(lead_color)
                        .child(lead_text),
                ),
        )
        .child(team_summary(red, true))
}

/// One side of the summary bar; `mirrored` right-aligns it.
fn team_summary(t: &TeamTotals, mirrored: bool) -> Div {
    let mut stats = vec![
        ("Towers", t.towers),
        ("Inhibs", t.inhibitors),
        ("Drakes", u32::try_from(t.drakes.len()).unwrap_or(u32::MAX)),
        ("Grubs", t.grubs),
        ("Heralds", t.heralds),
        ("Barons", t.barons),
    ];
    if t.atakhans > 0 {
        stats.push(("Atakhan", t.atakhans));
    }
    let drake_types = t
        .drakes
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    let col = div().flex().flex_col().flex_1().gap(theme::SPACE_1);
    let col = if mirrored {
        col.items_end()
    } else {
        col.items_start()
    };
    col.child(
        div()
            .flex()
            .items_baseline()
            .gap(theme::SPACE_2)
            .child(
                div()
                    .text_size(theme::CAPTION)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(team_color(t.team))
                    .child(format!("{} team", t.team.side_name())),
            )
            .child(
                tabular(div())
                    .text_size(theme::HEADING)
                    .font_weight(theme::BOLD)
                    .text_color(theme::YELLOW)
                    .child(gold_text(t.gold)),
            )
            .child(
                div()
                    .text_size(theme::MICRO)
                    .text_color(theme::TEXT_HINT)
                    .child("item gold"),
            ),
    )
    .child(
        div()
            .flex()
            .flex_wrap()
            .gap(theme::SPACE_3)
            .children(stats.into_iter().map(|(label, value)| {
                div()
                    .flex()
                    .gap(theme::SPACE_1)
                    .text_size(theme::CAPTION)
                    .child(
                        div()
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::TEXT)
                            .child(value.to_string()),
                    )
                    .child(div().text_color(theme::TEXT_HINT).child(label))
            })),
    )
    .when(!drake_types.is_empty(), |c| {
        c.child(
            div()
                .text_size(theme::CAPTION)
                .text_color(theme::TEXT_SECONDARY)
                .child(drake_types),
        )
    })
}

// ---------------------------------------------------------------- objectives

/// One tile per objective timer; inhibitors only while respawning.
fn objectives_card(timers: &[ObjectiveTimer], data: &AllGameData, now: f64, on_rift: bool) -> Div {
    let card = card().child(section_header("Objectives"));
    if !on_rift {
        return card.child(empty_state("No objective timers on this map."));
    }
    let monsters = timers
        .iter()
        .filter(|t| !matches!(t.kind, ObjectiveKind::Inhibitor { .. }));
    let inhibitors: Vec<&ObjectiveTimer> = timers
        .iter()
        .filter(|t| {
            matches!(t.kind, ObjectiveKind::Inhibitor { .. })
                && matches!(t.state, TimerState::Respawning { .. })
        })
        .collect();
    let all_standing = inhibitors.is_empty();
    card.child(
        div()
            .flex()
            .flex_wrap()
            .gap(theme::SPACE_3)
            .children(monsters.map(|t| objective_tile(t, data, now)))
            .children(inhibitors.into_iter().map(|t| objective_tile(t, data, now))),
    )
    .when(all_standing, |c| {
        c.child(
            div()
                .text_size(theme::CAPTION)
                .text_color(theme::TEXT_HINT)
                .child("All inhibitors are standing."),
        )
    })
}

fn objective_tile(timer: &ObjectiveTimer, data: &AllGameData, now: f64) -> Div {
    let (value, value_color) = match timer.state {
        TimerState::Alive => ("Up".to_owned(), theme::WIN),
        TimerState::Gone => (
            if timer.team_side.is_some() {
                "Taken"
            } else {
                "Gone"
            }
            .to_owned(),
            theme::TEXT_HINT,
        ),
        TimerState::NotSpawned { .. } | TimerState::Respawning { .. } => {
            let left = timer.remaining(now).unwrap_or(0.0);
            (countdown_text(left), countdown_color(left))
        }
    };
    let title = match timer.kind {
        ObjectiveKind::Dragon => "Dragon".to_owned(),
        ObjectiveKind::Elder => "Elder Dragon".to_owned(),
        ObjectiveKind::Baron => "Baron Nashor".to_owned(),
        ObjectiveKind::Herald => "Rift Herald".to_owned(),
        ObjectiveKind::Voidgrubs => "Voidgrubs".to_owned(),
        ObjectiveKind::Atakhan => "Atakhan".to_owned(),
        ObjectiveKind::Inhibitor { lane } => {
            let side = timer.team_side.map(Team::side_name).unwrap_or("Unknown");
            format!("{side} {} Inhibitor", lane_name(lane))
        }
    };
    let detail = objective_detail(timer, data);
    let accent = timer.team_side.map(team_color).unwrap_or(theme::TEXT_HINT);
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .w(px(176.))
        .p(theme::SPACE_3)
        .bg(theme::RAISED)
        .rounded(theme::RADIUS_SMALL)
        .border_l_2()
        .border_color(accent)
        .child(
            div()
                .text_size(theme::CAPTION)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT_LABEL)
                .child(title),
        )
        .child(
            tabular(div())
                .text_size(theme::TITLE)
                .font_weight(theme::BOLD)
                .text_color(value_color)
                .child(value),
        )
        .child(
            div()
                .text_size(theme::CAPTION)
                .text_color(theme::TEXT_SECONDARY)
                .truncate()
                .child(detail),
        )
}

/// Second line of an objective tile.
fn objective_detail(timer: &ObjectiveTimer, data: &AllGameData) -> String {
    let events = &data.events.events;
    let players = &data.all_players;
    let side = |t: Option<Team>| t.map(Team::side_name).unwrap_or("Unknown");
    match timer.kind {
        ObjectiveKind::Dragon | ObjectiveKind::Elder => {
            let mut blue = 0;
            let mut red = 0;
            let mut last: Option<(&GameEvent, DragonType)> = None;
            for e in events.iter().filter(|e| e.kind() == EventKind::DragonKill) {
                let Some(kind) = e.dragon() else { continue };
                if kind != DragonType::Elder {
                    match credited_team(players, e) {
                        Some(Team::Order) => blue += 1,
                        Some(Team::Chaos) => red += 1,
                        _ => {}
                    }
                }
                last = Some((e, kind));
            }
            match last {
                Some((e, kind)) => format!(
                    "Last: {kind} ({}), Blue {blue}, Red {red}",
                    side(credited_team(players, e))
                ),
                None => "No dragon taken yet".to_owned(),
            }
        }
        ObjectiveKind::Voidgrubs => {
            let (mut blue, mut red) = (0, 0);
            for e in events.iter().filter(|e| e.kind() == EventKind::HordeKill) {
                match credited_team(players, e) {
                    Some(Team::Order) => blue += 1,
                    Some(Team::Chaos) => red += 1,
                    _ => {}
                }
            }
            format!("Blue {blue}, Red {red}")
        }
        ObjectiveKind::Inhibitor { .. } => match timer.state {
            TimerState::Respawning { at } => format!("Respawns at {}", clock_text(at)),
            _ => "Standing".to_owned(),
        },
        _ => match (timer.state, timer.team_side) {
            (TimerState::NotSpawned { spawns_at }, _) => {
                format!("Spawns at {}", clock_text(spawns_at))
            }
            (TimerState::Respawning { at }, team) => {
                format!("Last: {}, back at {}", side(team), clock_text(at))
            }
            (_, Some(team)) => format!("Last: {}", team.side_name()),
            (TimerState::Gone, None) => "Despawned".to_owned(),
            (_, None) => "Not taken yet".to_owned(),
        },
    }
}

// ---------------------------------------------------------------- scoreboard

/// Scoreboard table of one team.
fn team_table(data: &AllGameData, team: Team, ahead: f64, state: &AppState) -> Div {
    let mut players: Vec<&Player> = data.all_players.iter().filter(|p| p.team == team).collect();
    players.sort_by_key(|p| position_rank(&p.position));
    let active = data.active_player.as_ref();
    let is_me = |p: &Player| {
        active.is_some_and(|a| {
            if a.riot_id.is_empty() {
                p.is_named(&a.summoner_name)
            } else {
                p.riot_id == a.riot_id
            }
        })
    };

    let header = div()
        .flex()
        .items_center()
        .gap(theme::SPACE_3)
        .px(theme::SPACE_2)
        .text_size(theme::MICRO)
        .text_color(theme::TEXT_HINT)
        .child(div().w(px(COL_ICON)).flex_none())
        .child(div().flex_1().min_w(px(0.)).child("Player"))
        .child(div().w(px(COL_RESPAWN)).flex_none())
        .child(
            div()
                .w(px(COL_KDA))
                .flex_none()
                .text_center()
                .child("K / D / A"),
        )
        .child(div().w(px(COL_CS)).flex_none().text_center().child("CS"))
        .child(
            div()
                .w(px(
                    ITEM_SIZE * ITEM_SLOTS as f32 + 2. * (ITEM_SLOTS as f32 - 1.)
                ))
                .flex_none()
                .child("Items"),
        )
        .child(div().w(px(COL_GOLD)).flex_none().text_right().child("Gold"));

    let rows = players
        .into_iter()
        .map(|p| player_row(p, is_me(p), ahead, state));

    card()
        .gap(theme::SPACE_2)
        .border_l_2()
        .border_color(team_color(team))
        .child(
            div()
                .text_size(theme::SECTION)
                .font_weight(theme::SEMIBOLD)
                .text_color(team_color(team))
                .child(format!("{} team", team.side_name())),
        )
        .child(header)
        .children(rows)
}

fn player_row(p: &Player, me: bool, ahead: f64, state: &AppState) -> Div {
    let static_data = state.static_data.as_deref();
    let portrait = champion_key(static_data, p).and_then(|key| state.champion_image(key));

    let mut slots: [Option<i64>; ITEM_SLOTS] = [None; ITEM_SLOTS];
    for item in &p.items {
        if let Some(slot) = slots.get_mut(item.slot as usize) {
            *slot = Some(item.item_id);
        }
    }
    let items = div().flex().gap(px(2.)).flex_none().children(
        slots
            .into_iter()
            .map(|id| item_icon(id.and_then(|id| state.item_image(id)), px(ITEM_SIZE))),
    );

    let respawn: AnyElement = if p.is_dead {
        let left = (p.respawn_timer - ahead).max(0.0).ceil();
        tabular(div())
            .text_size(theme::META)
            .font_weight(theme::SEMIBOLD)
            .text_color(theme::LOSS)
            .child(format!("{left:.0}s"))
            .into_any_element()
    } else {
        div().into_any_element()
    };

    let s = &p.scores;
    let mut name_line = div()
        .flex()
        .items_center()
        .gap(theme::SPACE_1)
        .min_w(px(0.))
        .child(
            div()
                .text_size(theme::BODY)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT)
                .truncate()
                .child(SharedString::from(player_name(p).to_owned())),
        );
    if me {
        name_line = name_line.child(
            div()
                .flex_none()
                .px(theme::SPACE_1)
                .rounded(px(4.))
                .bg(theme::PRIMARY)
                .text_size(theme::MICRO)
                .font_weight(theme::BOLD)
                .text_color(theme::SHADE0)
                .child("You"),
        );
    }

    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_3)
        .px(theme::SPACE_2)
        .py(theme::SPACE_1)
        .rounded(theme::RADIUS_SMALL)
        .when(me, |row| row.bg(theme::RAISED))
        .child(
            div()
                .relative()
                .flex_none()
                .size(px(COL_ICON))
                .when(p.is_dead, |d| d.opacity(0.35))
                .child(champion_icon(portrait, &p.champion_name, px(COL_ICON)))
                .child(
                    div()
                        .absolute()
                        .bottom(px(-2.))
                        .right(px(-2.))
                        .size(px(18.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(9.))
                        .bg(theme::SHADE10)
                        .border_1()
                        .border_color(theme::SHADE4)
                        .text_size(theme::MICRO)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .child(p.level.to_string()),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .child(name_line)
                .child(
                    div()
                        .text_size(theme::CAPTION)
                        .text_color(theme::TEXT_SECONDARY)
                        .truncate()
                        .child(format!("{}, level {}", p.champion_name, p.level)),
                ),
        )
        .child(div().w(px(COL_RESPAWN)).flex_none().child(respawn))
        .child(
            tabular(div())
                .w(px(COL_KDA))
                .flex_none()
                .text_center()
                .text_size(theme::BODY)
                .text_color(theme::TEXT)
                .child(format!("{} / {} / {}", s.kills, s.deaths, s.assists)),
        )
        .child(
            tabular(div())
                .w(px(COL_CS))
                .flex_none()
                .text_center()
                .text_size(theme::BODY)
                .text_color(theme::TEXT_SECONDARY)
                .child(s.creep_score.to_string()),
        )
        .child(items)
        .child(
            tabular(div())
                .w(px(COL_GOLD))
                .flex_none()
                .text_right()
                .text_size(theme::BODY)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::YELLOW)
                .child(gold_text(item_gold(p, static_data))),
        )
}

// ---------------------------------------------------------------- camps

/// Manual camp timers, one row per camp.
fn camps_card(camps: &[CampTimer], now: f64, state: &AppState) -> Div {
    let rows = CampKind::ALL.into_iter().enumerate().map(|(i, kind)| {
        let timer = camps.iter().find(|c| c.kind == kind);
        let (value, color) = match timer {
            None => ("--".to_owned(), theme::TEXT_HINT),
            Some(t) if t.is_up(now) => ("Up".to_owned(), theme::WIN),
            Some(t) => {
                let left = t.remaining(now);
                (countdown_text(left), countdown_color(left))
            }
        };
        let respawn = kind.timing().respawn;
        let start = {
            let commands = state.commands.clone();
            button(
                ("live-camp-start", i),
                if timer.is_some() { "Restart" } else { "Start" },
                ButtonStyle::Secondary,
            )
            .h(px(28.))
            .px(theme::SPACE_3)
            .text_size(theme::META)
            .tooltip(tooltip(format!(
                "Start when the camp dies. It respawns {} later.",
                clock_text(respawn)
            )))
            .on_click(move |_, _, _| commands.send(Command::StartCampTimer(kind)))
        };
        let reset = {
            let commands = state.commands.clone();
            button(("live-camp-reset", i), "Reset", ButtonStyle::Ghost)
                .h(px(28.))
                .px(theme::SPACE_3)
                .text_size(theme::META)
                .when(timer.is_none(), |b| b.invisible())
                .on_click(move |_, _, _| commands.send(Command::ResetCampTimer(kind)))
        };
        div()
            .flex()
            .items_center()
            .gap(theme::SPACE_3)
            .h(px(36.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .text_size(theme::BODY)
                    .text_color(theme::TEXT)
                    .truncate()
                    .child(kind.label()),
            )
            .child(
                tabular(div())
                    .w(px(56.))
                    .flex_none()
                    .text_right()
                    .text_size(theme::SECTION)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(color)
                    .child(value),
            )
            .child(start)
            .child(reset)
    });

    card()
        .flex_1()
        .min_w(px(340.))
        .gap(theme::SPACE_2)
        .child(section_header("Camp timers"))
        .child(
            div()
                .text_size(theme::CAPTION)
                .text_color(theme::TEXT_HINT)
                .child(
                    "The game does not report camp kills, so start a timer when a camp dies. \
                     There is one timer per camp type.",
                ),
        )
        .children(rows)
}

// ---------------------------------------------------------------- feed

/// Kills and objectives, newest first.
fn feed_card(data: &AllGameData) -> Div {
    let players = &data.all_players;
    let lines: Vec<(f64, Vec<(String, Rgba)>)> = data
        .events
        .events
        .iter()
        .rev()
        .filter_map(|e| feed_line(e, players).map(|line| (e.event_time, line)))
        .take(FEED_LIMIT)
        .collect();

    let body = if lines.is_empty() {
        empty_state("No kills or objectives yet.").into_any_element()
    } else {
        div()
            .id("live-feed")
            .flex()
            .flex_col()
            .gap(theme::SPACE_2)
            .max_h(px(360.))
            .overflow_y_scroll()
            .children(lines.into_iter().map(|(time, parts)| {
                div()
                    .flex()
                    .items_start()
                    .gap(theme::SPACE_3)
                    .child(
                        tabular(div())
                            .w(px(40.))
                            .flex_none()
                            .text_size(theme::CAPTION)
                            .text_color(theme::TEXT_HINT)
                            .child(clock_text(time)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(4.))
                            .text_size(theme::META)
                            .children(
                                parts
                                    .into_iter()
                                    .map(|(text, color)| div().text_color(color).child(text)),
                            ),
                    )
            }))
            .into_any_element()
    };

    card()
        .flex_1()
        .min_w(px(340.))
        .child(section_header("Events"))
        .child(body)
}

/// A player (champion name in team color) or a non-player killer.
fn who(players: &[Player], name: &str) -> (String, Rgba) {
    if let Some(p) = players.iter().find(|p| p.is_named(name)) {
        let label = if p.champion_name.is_empty() {
            player_name(p).to_owned()
        } else {
            p.champion_name.clone()
        };
        return (label, team_color(p.team));
    }
    let label = if name.starts_with("Turret") {
        "A turret"
    } else if name.contains("Minion") {
        "Minions"
    } else if name.starts_with("SRU_") {
        "A monster"
    } else if name.is_empty() {
        "Someone"
    } else {
        name
    };
    (label.to_owned(), theme::TEXT_SECONDARY)
}

/// A team name in its color.
fn side(team: Option<Team>) -> (String, Rgba) {
    match team {
        Some(team) => (format!("{} team", team.side_name()), team_color(team)),
        None => ("A team".to_owned(), theme::TEXT_SECONDARY),
    }
}

fn text(s: &str) -> (String, Rgba) {
    (s.to_owned(), theme::TEXT_SECONDARY)
}

/// Feed line of an event as colored parts, `None` for events the feed skips.
fn feed_line(e: &GameEvent, players: &[Player]) -> Option<Vec<(String, Rgba)>> {
    let killer = || who(players, e.killer_name.as_deref().unwrap_or(""));
    let credited = || side(credited_team(players, e));
    let stolen = |mut parts: Vec<(String, Rgba)>| {
        if e.stolen {
            parts.push(("(stolen)".to_owned(), theme::YELLOW));
        }
        parts
    };
    let line = match e.kind() {
        EventKind::ChampionKill => {
            let mut parts = vec![
                killer(),
                text("killed"),
                who(players, e.victim_name.as_deref().unwrap_or("")),
            ];
            if !e.assisters.is_empty() {
                parts.push(text(&format!("({} assists)", e.assisters.len())));
            }
            parts
        }
        EventKind::FirstBlood => vec![
            ("First blood".to_owned(), theme::PRIMARY),
            text("for"),
            who(players, e.recipient.as_deref().unwrap_or("")),
        ],
        EventKind::Multikill => {
            let label = match e.kill_streak.unwrap_or(0) {
                2 => "Double kill",
                3 => "Triple kill",
                4 => "Quadra kill",
                5 => "Penta kill",
                _ => "Multikill",
            };
            vec![(label.to_owned(), theme::YELLOW), text("by"), killer()]
        }
        EventKind::Ace => vec![side(e.acing_team), text("scored an ace")],
        EventKind::DragonKill => {
            let name = match e.dragon() {
                Some(DragonType::Elder) => "the Elder Dragon".to_owned(),
                Some(kind) => format!("the {kind} Drake"),
                None => "a dragon".to_owned(),
            };
            stolen(vec![credited(), text("took"), text(&name)])
        }
        EventKind::BaronKill => stolen(vec![credited(), text("took Baron Nashor")]),
        EventKind::HeraldKill => stolen(vec![credited(), text("took the Rift Herald")]),
        EventKind::HordeKill => stolen(vec![credited(), text("took a Voidgrub")]),
        EventKind::AtakhanKill => stolen(vec![credited(), text("took Atakhan")]),
        EventKind::FirstBrick => vec![
            ("First turret".to_owned(), theme::PRIMARY),
            text("by"),
            killer(),
        ],
        EventKind::TurretKilled => {
            let (owner, lane) = e.turret_killed.as_deref().and_then(parse_turret)?;
            let lane = lane
                .map(lane_name)
                .map(|l| format!(" {l}"))
                .unwrap_or_default();
            vec![
                (
                    format!("{}{lane} turret", owner.side_name()),
                    team_color(owner),
                ),
                text("destroyed by"),
                killer(),
            ]
        }
        EventKind::InhibKilled => {
            let (owner, lane) = e.inhib_killed.as_deref().and_then(parse_inhibitor)?;
            vec![
                (
                    format!("{} {} inhibitor", owner.side_name(), lane_name(lane)),
                    team_color(owner),
                ),
                text("destroyed by"),
                killer(),
            ]
        }
        EventKind::InhibRespawned => {
            // The inhibitor id is in an `InhibRespawned` field, which the
            // model keeps in `extra`.
            let id = e.extra.get("InhibRespawned").and_then(|v| v.as_str());
            let (owner, lane) = id.and_then(parse_inhibitor)?;
            vec![
                (
                    format!("{} {} inhibitor", owner.side_name(), lane_name(lane)),
                    team_color(owner),
                ),
                text("respawned"),
            ]
        }
        EventKind::GameEnd => vec![text(&format!(
            "Game over: {}",
            e.result.as_deref().unwrap_or("finished")
        ))],
        _ => return None,
    };
    Some(line)
}
