//! Live Game: scoreboard, objective and camp timers, player cards and an
//! event feed (docs/UI_REFERENCE.md, "Live game / scoreboard").
//!
//! What it shows while `state.live_game` holds a snapshot:
//! - A page header with the map and mode, the game clock and a button that
//!   opens or closes the overlay window, then two tabs.
//! - "Scoreboard" (the default once the game is past the loading phase):
//!   - An objective timer strip from `snapshot.objectives` (dragon or
//!     Elder, Baron, Herald, Voidgrubs, Atakhan when present, respawning
//!     inhibitors). Each cell's tooltip has the details.
//!   - The scoreboard card: a 64px team summary bar (kills, item gold per
//!     team with the lead under the center, towers, inhibitors, drakes and
//!     Barons), a "Reconnecting" hint when no snapshot arrived for 3
//!     seconds, and 5 lane rows of 64px. Each row pairs an ally (left) with
//!     the enemy in the same position (right, mirrored): portrait with
//!     level, spells, runes, CS, K/D/A and items, and a center marker with
//!     the item gold difference pointing at the leading side.
//!   - Manual camp timers (`snapshot.camps`) that send
//!     `Command::StartCampTimer` / `Command::ResetCampTimer`, and an event
//!     feed (kills and objectives), newest first.
//! - "Players" (the default during the first 90 seconds): the loading
//!   screen layout, one card per player, allies on top.
//!
//! Allies are blue and enemies red, as in the game's own scoreboard. With
//! no active player (spectating), blue side counts as the allies.
//!
//! Not in game: an empty state card with the client phase.
//!
//! Countdowns use the game clock. The engine polls the game once per
//! second, so the page extrapolates the clock from the last snapshot (at
//! most [`MAX_EXTRAPOLATION`] ahead). `AppState` notifies once per second
//! while a live game exists, and gpui only re-renders the page while it is
//! shown, so the countdowns tick only while the page is visible and a game
//! is running.

use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, Div, Entity, IntoElement, Pixels, Render, Rgba, Subscription, Window, div,
    prelude::*, px, relative,
};
use rl_engine::Command;
use rl_engine::ddragon::{Champion, StaticData};
use rl_engine::live_client::models::{
    AllGameData, DragonType, EventKind, GameEvent, Player, SummonerSpell, Team,
};
use rl_engine::live_client::timers::{Lane, credited_team, parse_inhibitor};
use rl_engine::live_client::{CampKind, CampTimer, ObjectiveKind, ObjectiveTimer, TimerState};
use rl_engine::stats::Role;

use crate::assets::icons;
use crate::components::{
    ButtonStyle, PageHeader, avatar, button, card, empty_state, icon, item_icon, micro_text,
    role_icon, rune_icon, section_header, tab_bar, tabular, tooltip, truncate_chars,
    vertical_divider,
};
use crate::overlay;
use crate::state::AppState;
use crate::theme;

/// Snapshots older than this show the "Reconnecting" hint.
const STALE_AFTER: Duration = Duration::from_secs(3);

/// Farthest the clock runs ahead of the last snapshot, in seconds. The
/// engine polls every second; the cap keeps a paused game from drifting.
const MAX_EXTRAPOLATION: f64 = 1.0;

/// Countdowns under this many seconds turn gold.
const SOON: f64 = 30.0;

/// Until this game time the Players tab (loading screen cards) is the
/// default tab.
const LOADING_PHASE: f64 = 90.0;

/// Most entries shown in the event feed.
const FEED_LIMIT: usize = 50;

/// Summoner's Rift map number.
const SUMMONERS_RIFT: u32 = 11;

/// Prefix of `Player::raw_champion_name` before the Data Dragon id.
const RAW_CHAMPION_PREFIX: &str = "game_character_displayname_";

/// Prefix of a summoner spell's `raw_display_name` before its Data Dragon
/// id (`GeneratedTip_SummonerSpell_SummonerFlash_DisplayName`).
const RAW_SPELL_PREFIX: &str = "GeneratedTip_SummonerSpell_";

/// Tab labels; the index is the tab id.
const TABS: [&str; 2] = ["Scoreboard", "Players"];
const TAB_SCOREBOARD: usize = 0;
const TAB_PLAYERS: usize = 1;

// Scoreboard sizes (UI_REFERENCE: summary bar 64px, lane rows 64px).
const SUMMARY_HEIGHT: f32 = 64.;
const LANE_ROW_HEIGHT: f32 = 64.;
const PORTRAIT: f32 = 40.;
/// Spell and rune icons, two stacked per column.
const SMALL_ICON: f32 = 18.;
const COL_CS: f32 = 36.;
const COL_KDA: f32 = 64.;
const COL_CENTER: f32 = 64.;
/// Gap between the groups of a lane row half.
const LANE_GAP: f32 = 8.;
/// Item icon size bounds; the reference uses 40px, narrow windows shrink.
const ITEM_MAX: f32 = 40.;
const ITEM_MIN: f32 = 16.;
/// Inventory slots 0 to 5 plus the trinket (slot 6).
const ITEM_SLOTS: usize = 7;
/// Content widths from which the summary bar shows its team labels.
const WIDE_CONTENT: f32 = 1100.;

// Player card sizes (UI_REFERENCE: loading phase).
const CARD_PORTRAIT: f32 = 72.;
const CARD_ICON: f32 = 32.;
const CARD_TAGS: usize = 3;

// Camp timer rows (UI_REFERENCE: camp timer panel).
const CAMP_ROW_HEIGHT: f32 = 40.;
const CAMP_TIME_WIDTH: f32 = 64.;

/// The Live Game page.
pub struct LiveGamePage {
    state: Entity<AppState>,
    _observe: Subscription,
    /// Clock anchor for extrapolating game time between snapshots.
    clock: Clock,
    /// Tab the user picked; `None` follows the game phase.
    tab: Option<usize>,
}

impl LiveGamePage {
    /// Creates the page. Called once by `Pages::new`.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |_, _, cx| cx.notify());
        Self {
            state,
            _observe,
            clock: Clock::default(),
            tab: None,
        }
    }
}

/// Game clock anchor: the last snapshot's game time and when it changed.
struct Clock {
    /// Game time of the anchor snapshot.
    game_time: f64,
    /// When `game_time` was first seen.
    at: Instant,
    /// The last snapshot payload, to tell new polls from re-sent snapshots
    /// (camp timer changes reuse the payload). A `Weak` keeps the
    /// allocation alive, so a new payload never reuses its address.
    payload: Weak<AllGameData>,
    /// When the last new payload arrived.
    payload_at: Instant,
}

impl Default for Clock {
    fn default() -> Self {
        let now = Instant::now();
        Clock {
            game_time: -1.0,
            at: now,
            payload: Weak::new(),
            payload_at: now,
        }
    }
}

impl Clock {
    /// Records a snapshot.
    fn observe(&mut self, data: &Arc<AllGameData>) {
        if !std::ptr::eq(self.payload.as_ptr(), Arc::as_ptr(data)) {
            self.payload = Arc::downgrade(data);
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(live) = self.state.read(cx).live_game.clone() else {
            self.tab = None;
            let state = self.state.read(cx);
            let status = if state.in_game() {
                "The game is loading.".to_owned()
            } else {
                format!("Client status: {}.", state.phase.as_str())
            };
            return div()
                .flex()
                .flex_col()
                .gap(theme::SPACE_4)
                .child(PageHeader::new("Live Game").description("Scoreboard and timers"))
                .child(
                    card().child(section_header("Waiting for a game")).child(
                        empty_state(status).flex_col().gap(theme::SPACE_1).child(
                            div().text_color(theme::TEXT_HINT).child(
                                "The scoreboard appears when the game client reports a game.",
                            ),
                        ),
                    ),
                )
                .into_any_element();
        };

        self.clock.observe(&live.data);
        let now = self.clock.now();
        let stale = self.clock.stale();
        let overlay_open = overlay::is_open(cx);
        let tab = self.tab.unwrap_or(if now < LOADING_PHASE {
            TAB_PLAYERS
        } else {
            TAB_SCOREBOARD
        });

        let state = self.state.read(cx);
        let data = live.data.as_ref();
        let ctx = Ctx::new(data, state, now, window);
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
        let clock = div()
            .flex()
            .flex_col()
            .items_end()
            .child(micro_text("Game time"))
            .child(
                tabular(div())
                    .text_size(theme::TITLE)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::TEXT)
                    .child(clock_text(now)),
            );
        let header = PageHeader::new("Live Game")
            .title_rest(map_name(data))
            .description(format!(
                "{}, {}",
                mode_name(&data.game_data.game_mode),
                if ctx.sides.known {
                    format!(
                        "you play on {} side",
                        ctx.sides.ally.side_name().to_lowercase()
                    )
                } else {
                    "spectating".to_owned()
                }
            ))
            .action(clock)
            .action(div().w(theme::SPACE_3))
            .action(overlay_button);

        let page = cx.entity().downgrade();
        let tabs = tab_bar("live-tab", TABS, tab, move |i, _, cx| {
            // Fails only while the page is being dropped.
            let _ = page.update(cx, |page, cx| {
                page.tab = Some(i);
                cx.notify();
            });
        });

        let body = if tab == TAB_PLAYERS {
            players_tab(&ctx).into_any_element()
        } else {
            let totals =
                [ctx.sides.ally, ctx.sides.ally.opposite()].map(|team| TeamTotals::new(&ctx, team));
            div()
                .flex()
                .flex_col()
                .gap(theme::SPACE_4)
                .when(on_rift, |c| {
                    c.child(objective_strip(&live.objectives, &ctx))
                })
                .child(scoreboard(&totals, stale, &ctx))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_start()
                        .gap(theme::SPACE_4)
                        .when(on_rift, |row| row.child(camps_card(&live.camps, &ctx)))
                        .child(feed_card(&ctx)),
                )
                .into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_4)
            .child(header)
            .child(tabs)
            .child(body)
            .into_any_element()
    }
}

// ---------------------------------------------------------------- context

/// Ally and enemy colors and names.
#[derive(Clone, Copy)]
struct Sides {
    /// The active player's team, else blue side.
    ally: Team,
    /// True when the active player is known, so "Your" / "Enemy" apply.
    known: bool,
}

impl Sides {
    fn new(data: &AllGameData) -> Self {
        let me = data
            .all_players
            .iter()
            .find(|p| is_active(data, p))
            .map(|p| p.team)
            .filter(|t| *t != Team::Unknown);
        Sides {
            ally: me.unwrap_or(Team::Order),
            known: me.is_some(),
        }
    }

    /// Blue for allies, red for enemies, gray otherwise.
    fn color(self, team: Team) -> Rgba {
        if team == self.ally {
            theme::BLUE
        } else if team == self.ally.opposite() {
            theme::RED
        } else {
            theme::TEXT_SECONDARY
        }
    }

    fn color_of(self, team: Option<Team>) -> Rgba {
        team.map_or(theme::TEXT_SECONDARY, |t| self.color(t))
    }

    /// "Your" / "Enemy" when the active player is known, else the side.
    fn short(self, team: Team) -> &'static str {
        match team {
            Team::Unknown => "Unknown",
            t if self.known && t == self.ally => "Your",
            _ if self.known => "Enemy",
            t => t.side_name(),
        }
    }

    /// "Your team", "Enemy team", "Blue team"...
    fn team_name(self, team: Team) -> String {
        format!("{} team", self.short(team))
    }
}

/// What every part of the page reads.
struct Ctx<'a> {
    data: &'a AllGameData,
    state: &'a AppState,
    static_data: Option<&'a StaticData>,
    sides: Sides,
    /// Extrapolated game time.
    now: f64,
    /// Seconds the clock ran ahead of the snapshot, for respawn timers.
    ahead: f64,
    /// Item icon size in the lane rows, from the window width.
    item_size: f32,
    /// True when the content area is wide enough for the team labels.
    wide: bool,
}

impl<'a> Ctx<'a> {
    fn new(data: &'a AllGameData, state: &'a AppState, now: f64, window: &Window) -> Self {
        let viewport = f32::from(window.viewport_size().width);
        let page_max = f32::from(theme::PAGE_MAX_WIDTH - theme::SPACE_6 * 2.);
        let content = (viewport - f32::from(theme::SIDEBAR_WIDTH + theme::SPACE_6 * 2.))
            .min(page_max)
            .max(0.);
        Ctx {
            data,
            state,
            static_data: state.static_data.as_deref(),
            sides: Sides::new(data),
            now,
            ahead: (now - data.game_data.game_time).max(0.0),
            item_size: item_size_for(content),
            wide: content >= WIDE_CONTENT,
        }
    }

    fn players(&self, team: Team) -> Vec<&'a Player> {
        let mut players: Vec<&Player> = self
            .data
            .all_players
            .iter()
            .filter(|p| p.team == team)
            .collect();
        players.sort_by_key(|p| position_rank(&p.position));
        players
    }

    fn champion(&self, p: &Player) -> Option<&'a Champion> {
        let data = self.static_data?;
        p.raw_champion_name
            .strip_prefix(RAW_CHAMPION_PREFIX)
            .and_then(|id| data.champion_by_id(id))
            .or_else(|| data.champion_by_name_fuzzy(&p.champion_name))
    }

    fn portrait(&self, p: &Player) -> Option<std::path::PathBuf> {
        self.champion(p)
            .and_then(|c| self.state.champion_image(c.key))
    }

    fn spell_image(&self, spell: &SummonerSpell) -> Option<std::path::PathBuf> {
        spell_key(self.static_data, spell).and_then(|key| self.state.spell_image(key))
    }

    fn rune_image(&self, id: i64) -> Option<std::path::PathBuf> {
        (id > 0).then(|| self.state.rune_image(id)).flatten()
    }

    fn is_me(&self, p: &Player) -> bool {
        is_active(self.data, p)
    }
}

/// Item icon size that fits a lane row half in `content` px of page width.
fn item_size_for(content: f32) -> f32 {
    let half = (content - 2. * f32::from(theme::SPACE_4) - COL_CENTER) / 2.;
    // Seven groups (portrait, spells, runes, spacer, CS, K/D/A, items) with
    // six gaps, plus the 4px padding on both sides of the half.
    let fixed = PORTRAIT + 2. * SMALL_ICON + COL_CS + COL_KDA + 6. * LANE_GAP + 8.;
    let gaps = 2. * (ITEM_SLOTS as f32 - 1.);
    ((half - fixed - gaps) / ITEM_SLOTS as f32)
        .floor()
        .clamp(ITEM_MIN, ITEM_MAX)
}

/// True when `p` is the player running this client.
fn is_active(data: &AllGameData, p: &Player) -> bool {
    data.active_player.as_ref().is_some_and(|a| {
        if a.riot_id.is_empty() {
            p.is_named(&a.summoner_name)
        } else {
            p.riot_id == a.riot_id
        }
    })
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

/// KDA ratio, deaths counted as at least 1.
fn kda_ratio(kills: u32, deaths: u32, assists: u32) -> f64 {
    f64::from(kills + assists) / f64::from(deaths.max(1))
}

/// KDA quality color: gold at 5 or more, turquoise from 3, else primary.
fn kda_color(kda: f64) -> Rgba {
    if kda >= 5.0 {
        theme::YELLOW
    } else if kda >= 3.0 {
        theme::TURQ
    } else {
        theme::TEXT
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

/// Game name without the tag, for the player cards.
fn short_name(p: &Player) -> &str {
    if p.riot_id_game_name.is_empty() {
        player_name(p).split('#').next().unwrap_or("Unknown")
    } else {
        &p.riot_id_game_name
    }
}

/// Data Dragon key of a summoner spell from the live client's names.
fn spell_key(data: Option<&StaticData>, spell: &SummonerSpell) -> Option<i64> {
    let data = data?;
    let id = spell
        .raw_display_name
        .strip_prefix(RAW_SPELL_PREFIX)
        .and_then(|rest| rest.split('_').next());
    let by_id = id.and_then(|id| data.summoner_spells.values().find(|s| s.id == id));
    by_id
        .or_else(|| {
            let name = spell.display_name.as_str();
            (!name.is_empty())
                .then(|| data.summoner_spells.values().find(|s| s.name == name))
                .flatten()
        })
        .map(|s| s.key)
}

/// Role of a live client position.
fn position_role(position: &str) -> Option<Role> {
    match position {
        "TOP" => Some(Role::Top),
        "JUNGLE" => Some(Role::Jungle),
        "MIDDLE" => Some(Role::Middle),
        "BOTTOM" => Some(Role::Bottom),
        "UTILITY" => Some(Role::Utility),
        _ => None,
    }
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
    fn new(ctx: &Ctx, team: Team) -> Self {
        Self::from_data(ctx.data, team, ctx.static_data)
    }

    fn from_data(data: &AllGameData, team: Team, static_data: Option<&StaticData>) -> Self {
        let players = &data.all_players;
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
        for p in players.iter().filter(|p| p.team == team) {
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

/// The scoreboard card: summary bar, optional stale hint, lane rows.
fn scoreboard(totals: &[TeamTotals; 2], stale: bool, ctx: &Ctx) -> Div {
    let allies = ctx.players(ctx.sides.ally);
    let enemies = ctx.players(ctx.sides.ally.opposite());
    let rows = (0..allies.len().max(enemies.len()))
        .map(|i| lane_row(i, allies.get(i).copied(), enemies.get(i).copied(), ctx));
    div()
        .flex()
        .flex_col()
        .overflow_hidden()
        .bg(theme::SURFACE)
        .border_1()
        .border_color(theme::BORDER)
        .rounded(theme::RADIUS_CARD)
        .child(summary_bar(totals, ctx))
        .when(stale, |c| {
            c.child(
                div()
                    .px(theme::SPACE_4)
                    .py(theme::SPACE_1)
                    .text_size(theme::CAPTION)
                    .text_color(theme::TEXT_HINT)
                    .child("Reconnecting to the game client"),
            )
        })
        .children(rows)
}

/// Kills in the center with item gold either side and the lead under it;
/// objective counts toward the edges.
fn summary_bar(totals: &[TeamTotals; 2], ctx: &Ctx) -> Div {
    let [ally, enemy] = totals;
    let lead = ally.gold - enemy.gold;
    let (lead_text, lead_color) = match lead {
        0 => ("Even gold".to_owned(), theme::TEXT_SECONDARY),
        l if l > 0 => (
            format!("+{} gold", gold_text(l)),
            ctx.sides.color(ally.team),
        ),
        l => (
            format!("+{} gold", gold_text(-l)),
            ctx.sides.color(enemy.team),
        ),
    };
    let gold = |t: &TeamTotals| {
        tabular(div())
            .flex()
            .items_center()
            .gap(theme::SPACE_1)
            .text_size(theme::BODY)
            .font_weight(theme::SEMIBOLD)
            .text_color(theme::YELLOW)
            .child(gold_text(t.gold))
    };
    let kills = |t: &TeamTotals| {
        tabular(div())
            .min_w(px(32.))
            .text_size(theme::TITLE)
            .font_weight(theme::BOLD)
            .text_color(ctx.sides.color(t.team))
            .child(t.kills.to_string())
    };
    div()
        .flex()
        .items_center()
        .h(px(SUMMARY_HEIGHT))
        .px(theme::SPACE_4)
        .gap(theme::SPACE_4)
        .bg(theme::RAISED)
        .border_b_1()
        .border_color(theme::BORDER)
        .child(team_summary(ally, false, ctx))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .flex_none()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(theme::SPACE_3)
                        .child(gold(ally))
                        .child(kills(ally).text_right())
                        .child(icon(icons::SWORDS, px(18.), theme::TEXT_LABEL))
                        .child(kills(enemy))
                        .child(gold(enemy)),
                )
                .child(
                    tabular(div())
                        .text_size(theme::CAPTION)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(lead_color)
                        .child(lead_text),
                ),
        )
        .child(team_summary(enemy, true, ctx))
}

/// One side of the summary bar: team label and objective counts, from the
/// edge toward the center. `mirrored` lays it out right to left.
fn team_summary(t: &TeamTotals, mirrored: bool, ctx: &Ctx) -> Div {
    let color = ctx.sides.color(t.team);
    let count = |label: &'static str, value: u32| {
        div()
            .flex()
            .flex_col()
            .items_center()
            .min_w(px(44.))
            .child(
                tabular(div())
                    .text_size(theme::BODY)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(if value > 0 { color } else { theme::TEXT_HINT })
                    .child(value.to_string()),
            )
            .child(micro_text(label))
    };
    let drake_names = t
        .drakes
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    let drakes = div()
        .id(("live-drakes", usize::from(mirrored)))
        .child(count(
            "Drakes",
            u32::try_from(t.drakes.len()).unwrap_or(u32::MAX),
        ))
        .when(!drake_names.is_empty(), |d| d.tooltip(tooltip(drake_names)));
    let others = div()
        .id(("live-others", usize::from(mirrored)))
        .child(count("Barons", t.barons))
        .tooltip(tooltip(format!(
            "Voidgrubs {}, Heralds {}, Atakhan {}",
            t.grubs, t.heralds, t.atakhans
        )));

    let mut parts: Vec<AnyElement> = Vec::new();
    if ctx.wide {
        parts.push(
            div()
                .flex()
                .flex_col()
                .when(mirrored, |d| d.items_end())
                .min_w(px(88.))
                .child(
                    div()
                        .text_size(theme::BODY)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(color)
                        .child(ctx.sides.team_name(t.team)),
                )
                .child(
                    div()
                        .text_size(theme::CAPTION)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(format!("{} side", t.team.side_name())),
                )
                .into_any_element(),
        );
    }
    parts.push(count("Towers", t.towers).into_any_element());
    parts.push(count("Inhibs", t.inhibitors).into_any_element());
    parts.push(drakes.into_any_element());
    parts.push(others.into_any_element());
    if mirrored {
        parts.reverse();
    }
    div()
        .flex()
        .items_center()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .gap(theme::SPACE_4)
        .when(mirrored, |d| d.justify_end())
        .children(parts)
}

// ---------------------------------------------------------------- lane rows

/// One lane: the ally on the left, the enemy on the right (mirrored) and
/// the item gold difference in the center.
fn lane_row(index: usize, ally: Option<&Player>, enemy: Option<&Player>, ctx: &Ctx) -> Div {
    let gold = |p: Option<&Player>| p.map_or(0, |p| item_gold(p, ctx.static_data));
    let diff = gold(ally) - gold(enemy);
    div()
        .flex()
        .items_center()
        .h(px(LANE_ROW_HEIGHT))
        .px(theme::SPACE_4)
        .border_t_1()
        .border_color(theme::BORDER)
        .child(lane_half(index, ally, false, ctx))
        .child(gold_marker(diff, ctx))
        .child(lane_half(index, enemy, true, ctx))
}

/// The center marker: a chevron toward the side with more item gold and
/// the difference under it.
fn gold_marker(diff: i64, ctx: &Ctx) -> Div {
    let (color, chevron) = match diff {
        0 => (theme::TEXT_HINT, None),
        d if d > 0 => (ctx.sides.color(ctx.sides.ally), Some(icons::CHEVRON_LEFT)),
        _ => (
            ctx.sides.color(ctx.sides.ally.opposite()),
            Some(icons::CHEVRON_RIGHT),
        ),
    };
    div()
        .w(px(COL_CENTER))
        .flex_none()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(2.))
        .child(
            div()
                .size(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme::RADIUS_SMALL)
                .border_1()
                .border_color(theme::alpha(color, 0.6))
                .bg(theme::alpha(color, 0.15))
                .children(chevron.map(|path| icon(path, px(14.), color))),
        )
        .child(
            tabular(div())
                .text_size(theme::CAPTION)
                .font_weight(theme::SEMIBOLD)
                .text_color(color)
                .child(if diff == 0 {
                    "Even".to_owned()
                } else {
                    diff.abs().to_string()
                }),
        )
}

/// Half of a lane row, from the outer edge to the center: portrait, spells,
/// runes, CS, K/D/A, items. `mirrored` reverses it for the right half.
fn lane_half(index: usize, p: Option<&Player>, mirrored: bool, ctx: &Ctx) -> Div {
    let half = div()
        .flex()
        .items_center()
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_hidden()
        .gap(px(LANE_GAP));
    let Some(p) = p else {
        return half;
    };
    let me = ctx.is_me(p);
    let color = ctx.sides.color(p.team);
    let item_size = px(ctx.item_size);
    let s = &p.scores;

    let mut slots: [Option<i64>; ITEM_SLOTS] = [None; ITEM_SLOTS];
    for item in &p.items {
        if let Some(slot) = slots.get_mut(item.slot as usize) {
            *slot = Some(item.item_id);
        }
    }
    let items = div()
        .flex()
        .flex_none()
        .gap(px(2.))
        .when(mirrored, |d| d.flex_row_reverse())
        .children(
            slots
                .into_iter()
                .map(|id| item_icon(id.and_then(|id| ctx.state.item_image(id)), item_size)),
        );

    let portrait_id = ("live-lane-portrait", index * 2 + usize::from(mirrored));
    let portrait = lane_portrait(p, me, color, ctx)
        .id(portrait_id)
        .tooltip(tooltip(format!(
            "{}, {}{}",
            player_name(p),
            p.champion_name,
            position_role(&p.position)
                .map(|r| format!(", {}", crate::components::role_name(Some(r))))
                .unwrap_or_default()
        )));

    let spells = icon_pair(
        ctx.spell_image(&p.summoner_spells.summoner_spell_one),
        ctx.spell_image(&p.summoner_spells.summoner_spell_two),
    );
    let runes = icon_pair(
        ctx.rune_image(p.runes.keystone.id),
        ctx.rune_image(p.runes.secondary_rune_tree.id),
    );

    let cs = tabular(div())
        .w(px(COL_CS))
        .flex_none()
        .text_center()
        .text_size(theme::BODY)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TEXT)
        .child(s.creep_score.to_string());
    let kda = tabular(div())
        .w(px(COL_KDA))
        .flex_none()
        .text_center()
        .text_size(theme::BODY)
        .text_color(theme::TEXT_SECONDARY)
        .child(format!("{}/{}/{}", s.kills, s.deaths, s.assists));

    let mut parts: Vec<AnyElement> = vec![
        portrait.into_any_element(),
        spells.into_any_element(),
        runes.into_any_element(),
        div().flex_1().into_any_element(),
        cs.into_any_element(),
        kda.into_any_element(),
        items.into_any_element(),
    ];
    if mirrored {
        parts.reverse();
    }
    half.when(me, |d| {
        d.bg(theme::alpha(theme::YELLOW, 0.06))
            .rounded(theme::RADIUS_SMALL)
    })
    .px(theme::SPACE_1)
    .children(parts)
}

/// 40px round portrait with a ring in the team color (gold for the active
/// player), the level on a badge, and the respawn countdown while dead.
fn lane_portrait(p: &Player, me: bool, color: Rgba, ctx: &Ctx) -> Div {
    let size = px(PORTRAIT);
    let respawn = p
        .is_dead
        .then(|| (p.respawn_timer - ctx.ahead).max(0.0).ceil());
    div()
        .relative()
        .flex_none()
        .size(size)
        .child(
            div()
                .size(size)
                .rounded(size / 2.)
                .border_2()
                .border_color(if me { theme::YELLOW } else { color })
                .overflow_hidden()
                .when(p.is_dead, |d| d.opacity(0.35))
                .child(avatar(ctx.portrait(p), &p.champion_name, size - px(4.))),
        )
        .children(respawn.map(|left| {
            tabular(div())
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .text_size(theme::BODY)
                .font_weight(theme::BOLD)
                .text_color(theme::LOSS)
                .child(format!("{left:.0}"))
        }))
        .child(
            level_badge(p.level, px(18.))
                .absolute()
                .bottom(px(-3.))
                .right(px(-3.)),
        )
}

/// A round badge with the champion level.
fn level_badge(level: u32, size: Pixels) -> Div {
    tabular(div())
        .size(size)
        .flex()
        .items_center()
        .justify_center()
        .rounded(size / 2.)
        .bg(theme::SHADE10)
        .border_1()
        .border_color(theme::SHADE4)
        .text_size(theme::MICRO)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TEXT)
        .child(level.to_string())
}

/// Two stacked round icons (spells or runes).
fn icon_pair(top: Option<std::path::PathBuf>, bottom: Option<std::path::PathBuf>) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(2.))
        .child(rune_icon(top, px(SMALL_ICON)))
        .child(rune_icon(bottom, px(SMALL_ICON)))
}

// ---------------------------------------------------------------- objectives

/// One cell per objective timer; inhibitors only while respawning.
fn objective_strip(timers: &[ObjectiveTimer], ctx: &Ctx) -> Div {
    let monsters = timers
        .iter()
        .filter(|t| !matches!(t.kind, ObjectiveKind::Inhibitor { .. }));
    let inhibitors = timers.iter().filter(|t| {
        matches!(t.kind, ObjectiveKind::Inhibitor { .. })
            && matches!(t.state, TimerState::Respawning { .. })
    });
    let mut row = div()
        .flex()
        .h(px(72.))
        .bg(theme::SURFACE)
        .border_1()
        .border_color(theme::BORDER)
        .rounded(theme::RADIUS_CARD);
    for (i, timer) in monsters.chain(inhibitors).enumerate() {
        if i > 0 {
            row = row.child(vertical_divider(theme::SPACE_4));
        }
        row = row.child(objective_cell(i, timer, ctx));
    }
    row
}

fn objective_cell(index: usize, timer: &ObjectiveTimer, ctx: &Ctx) -> impl IntoElement {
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
            let left = timer.remaining(ctx.now).unwrap_or(0.0);
            (countdown_text(left), countdown_color(left))
        }
    };
    let title = match timer.kind {
        ObjectiveKind::Dragon => "Dragon".to_owned(),
        ObjectiveKind::Elder => "Elder Dragon".to_owned(),
        ObjectiveKind::Baron => "Baron".to_owned(),
        ObjectiveKind::Herald => "Herald".to_owned(),
        ObjectiveKind::Voidgrubs => "Voidgrubs".to_owned(),
        ObjectiveKind::Atakhan => "Atakhan".to_owned(),
        ObjectiveKind::Inhibitor { lane } => format!("{} inhib", lane_name(lane)),
    };
    div()
        .id(("live-objective", index))
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .justify_center()
        .gap(theme::SPACE_3)
        .px(theme::SPACE_3)
        .tooltip(tooltip(objective_detail(timer, ctx)))
        .child(objective_badge(timer, ctx.sides))
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .text_size(theme::CAPTION)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(title),
                )
                .child(
                    tabular(div())
                        .text_size(theme::TITLE)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(value_color)
                        .child(value),
                ),
        )
}

/// 24px badge with the objective's initial, tinted by `team_side` (last
/// killer for monsters, owner for inhibitors). The asset set has no
/// objective icons, so this stands in for one.
fn objective_badge(timer: &ObjectiveTimer, sides: Sides) -> Div {
    let letter = match timer.kind {
        ObjectiveKind::Dragon => "D",
        ObjectiveKind::Elder => "E",
        ObjectiveKind::Baron => "B",
        ObjectiveKind::Herald => "H",
        ObjectiveKind::Voidgrubs => "V",
        ObjectiveKind::Atakhan => "A",
        ObjectiveKind::Inhibitor { .. } => "I",
    };
    let color = timer
        .team_side
        .map_or(theme::TEXT_LABEL, |t| sides.color(t));
    div()
        .size(px(24.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme::RADIUS_SMALL)
        .border_1()
        .border_color(color)
        .bg(theme::alpha(color, 0.18))
        .text_size(theme::CAPTION)
        .font_weight(theme::BOLD)
        .text_color(color)
        .child(letter)
}

/// Tooltip text of an objective cell.
fn objective_detail(timer: &ObjectiveTimer, ctx: &Ctx) -> String {
    let data = ctx.data;
    let events = &data.events.events;
    let players = &data.all_players;
    let sides = ctx.sides;
    let team = |t: Option<Team>| t.map_or("Unknown team".to_owned(), |t| sides.team_name(t));
    let counts = |kind: EventKind, skip_elder: bool| {
        let (mut ally, mut enemy) = (0, 0);
        for e in events.iter().filter(|e| e.kind() == kind) {
            if skip_elder && e.dragon() == Some(DragonType::Elder) {
                continue;
            }
            match credited_team(players, e) {
                Some(t) if t == sides.ally => ally += 1,
                Some(t) if t == sides.ally.opposite() => enemy += 1,
                _ => {}
            }
        }
        format!(
            "{} {ally}, {} {enemy}",
            sides.team_name(sides.ally),
            sides.team_name(sides.ally.opposite())
        )
    };
    match timer.kind {
        ObjectiveKind::Dragon | ObjectiveKind::Elder => {
            let last = events
                .iter()
                .rev()
                .filter(|e| e.kind() == EventKind::DragonKill)
                .find_map(|e| e.dragon().map(|kind| (e, kind)));
            match last {
                Some((e, kind)) => format!(
                    "Last: {kind}, {}. Drakes: {}",
                    team(credited_team(players, e)),
                    counts(EventKind::DragonKill, true)
                ),
                None => "No dragon taken yet".to_owned(),
            }
        }
        ObjectiveKind::Voidgrubs => format!("Taken: {}", counts(EventKind::HordeKill, false)),
        ObjectiveKind::Inhibitor { lane } => {
            let owner = team(timer.team_side);
            match timer.state {
                TimerState::Respawning { at } => format!(
                    "{owner} {} inhibitor, respawns at {}",
                    lane_name(lane),
                    clock_text(at)
                ),
                _ => format!("{owner} {} inhibitor", lane_name(lane)),
            }
        }
        _ => match (timer.state, timer.team_side) {
            (TimerState::NotSpawned { spawns_at }, _) => {
                format!("Spawns at {}", clock_text(spawns_at))
            }
            (TimerState::Respawning { at }, t) => {
                format!("Last: {}, back at {}", team(t), clock_text(at))
            }
            (_, Some(t)) => format!("Last: {}", sides.team_name(t)),
            (TimerState::Gone, None) => "Despawned".to_owned(),
            (_, None) => "Not taken yet".to_owned(),
        },
    }
}

// ---------------------------------------------------------------- player cards

/// The loading screen layout: five cards per team, allies on top.
fn players_tab(ctx: &Ctx) -> Div {
    let row = |team: Team, offset: usize| {
        div().flex().gap(theme::SPACE_3).children(
            ctx.players(team)
                .into_iter()
                .enumerate()
                .map(|(i, p)| player_card(offset + i, p, ctx)),
        )
    };
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_3)
        .child(row(ctx.sides.ally, 0))
        .child(row(ctx.sides.ally.opposite(), 5))
}

/// A loading screen card: name, champion, spells, portrait and runes, tag
/// chips, CS and KDA, and the champion's damage profile.
fn player_card(index: usize, p: &Player, ctx: &Ctx) -> impl IntoElement {
    let me = ctx.is_me(p);
    let color = ctx.sides.color(p.team);
    let champion = ctx.champion(p);
    let role = position_role(&p.position);
    let s = &p.scores;

    let portrait_size = px(CARD_PORTRAIT);
    let portrait = div()
        .relative()
        .flex_none()
        .size(portrait_size)
        .child(
            div()
                .size(portrait_size)
                .rounded(portrait_size / 2.)
                .border(px(3.))
                .border_color(if me { theme::YELLOW } else { color })
                .overflow_hidden()
                .child(avatar(
                    ctx.portrait(p),
                    &p.champion_name,
                    portrait_size - px(6.),
                )),
        )
        .children(role.map(|role| {
            div()
                .absolute()
                .bottom(px(-8.))
                .left(portrait_size / 2. - px(11.))
                .size(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(11.))
                .bg(theme::SHADE10)
                .border_1()
                .border_color(theme::SHADE4)
                .child(role_icon(Some(role), px(12.), theme::TEXT))
        }));

    let icons_row = div()
        .flex()
        .items_center()
        .gap(theme::SPACE_1)
        .child(rune_icon(
            ctx.spell_image(&p.summoner_spells.summoner_spell_one),
            px(CARD_ICON),
        ))
        .child(rune_icon(
            ctx.spell_image(&p.summoner_spells.summoner_spell_two),
            px(CARD_ICON),
        ))
        .child(div().px(theme::SPACE_1).child(portrait))
        .child(rune_icon(
            ctx.rune_image(p.runes.keystone.id),
            px(CARD_ICON),
        ))
        .child(rune_icon(
            ctx.rune_image(p.runes.secondary_rune_tree.id),
            px(24.),
        ));

    let mut tags: Vec<String> = Vec::new();
    if me {
        tags.push("You".to_owned());
    }
    if let Some(role) = role {
        tags.push(crate::components::role_name(Some(role)).to_owned());
    }
    if let Some(c) = champion {
        for tag in &c.tags {
            if !tags.contains(tag) {
                tags.push(tag.clone());
            }
        }
    }
    let hidden = tags.len().saturating_sub(CARD_TAGS);
    let chip = |text: String| {
        div()
            .px(theme::SPACE_2)
            .py(px(3.))
            .rounded(theme::RADIUS_SMALL)
            .bg(theme::RAISED)
            .text_size(theme::META)
            .text_color(theme::TEXT_SECONDARY)
            .child(text)
    };
    let chips = div()
        .flex()
        .flex_wrap()
        .justify_center()
        .gap(theme::SPACE_1)
        .content_start()
        .items_start()
        .min_h(px(56.))
        .children(tags.into_iter().take(CARD_TAGS).map(chip))
        .when(hidden > 0, |d| d.child(chip(format!("+{hidden}"))));

    let minutes = ctx.now / 60.0;
    let csm = if minutes >= 1.0 {
        f64::from(s.creep_score) / minutes
    } else {
        0.0
    };
    let kda = kda_ratio(s.kills, s.deaths, s.assists);
    let stat = |value: Div, detail: String| {
        div().flex().flex_col().items_center().child(value).child(
            tabular(div())
                .text_size(theme::META)
                .text_color(theme::TEXT_SECONDARY)
                .child(detail),
        )
    };
    let stats = div()
        .flex()
        .justify_center()
        .gap(theme::SPACE_6)
        .child(stat(
            tabular(div())
                .text_size(theme::BODY)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT)
                .child(format!("{} CS", s.creep_score)),
            format!("{csm:.1} / min"),
        ))
        .child(stat(
            div()
                .flex()
                .gap(px(4.))
                .text_size(theme::BODY)
                .font_weight(theme::SEMIBOLD)
                .child(
                    tabular(div())
                        .text_color(kda_color(kda))
                        .child(format!("{kda:.2}")),
                )
                .child(div().text_color(theme::TEXT_SECONDARY).child("KDA")),
            format!("{} / {} / {}", s.kills, s.deaths, s.assists),
        ));

    div()
        .id(("live-card", index))
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .items_center()
        .overflow_hidden()
        .bg(theme::SURFACE)
        .border_1()
        .border_color(if me {
            theme::alpha(theme::YELLOW, 0.5)
        } else {
            theme::BORDER
        })
        .rounded(theme::RADIUS_CARD)
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .gap(theme::SPACE_4)
                .px(theme::SPACE_3)
                .pt(theme::SPACE_6)
                .pb(theme::SPACE_4)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(
                            div()
                                .text_size(theme::HEADING)
                                .font_weight(theme::SEMIBOLD)
                                .text_color(if me { theme::YELLOW } else { theme::TEXT })
                                .child(truncate_chars(short_name(p), 16)),
                        )
                        .child(micro_text(p.champion_name.clone())),
                )
                .child(icons_row)
                .child(chips)
                .child(stats)
                .children(champion.and_then(damage_profile)),
        )
        .child(div().w_full().h(px(3.)).bg(color))
}

/// The champion's physical / magic split from its Data Dragon attack and
/// magic ratings: a two-part bar with the larger share labeled.
fn damage_profile(champion: &Champion) -> Option<Div> {
    let attack = champion.info.attack.max(0) as f32;
    let magic = champion.info.magic.max(0) as f32;
    let total = attack + magic;
    if total <= 0.0 {
        return None;
    }
    let ad = attack / total;
    let (label, color) = if ad >= 0.5 {
        (format!("{:.0}% AD", ad * 100.0), theme::AD)
    } else {
        (format!("{:.0}% AP", (1.0 - ad) * 100.0), theme::AP)
    };
    Some(
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(theme::SPACE_1)
            .pt(theme::SPACE_2)
            .child(
                div()
                    .flex()
                    .gap(px(4.))
                    .h(px(4.))
                    .when(magic > 0.0, |d| {
                        d.child(
                            div()
                                .h_full()
                                .w(relative(1.0 - ad))
                                .rounded(px(2.))
                                .bg(theme::AP),
                        )
                    })
                    .when(attack > 0.0, |d| {
                        d.child(div().h_full().w(relative(ad)).rounded(px(2.)).bg(theme::AD))
                    }),
            )
            .child(
                div()
                    .flex()
                    .when(ad >= 0.5, |d| d.justify_end())
                    .text_size(theme::BODY)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(color)
                    .child(label),
            ),
    )
}

// ---------------------------------------------------------------- camps

/// Manual camp timers, one 40px row per camp: name, countdown, actions.
fn camps_card(camps: &[CampTimer], ctx: &Ctx) -> Div {
    let now = ctx.now;
    let rows = CampKind::ALL.into_iter().enumerate().map(|(i, kind)| {
        let timer = camps.iter().find(|c| c.kind == kind);
        let (value, color, name_color) = match timer {
            None => ("--".to_owned(), theme::TEXT_HINT, theme::TEXT_SECONDARY),
            Some(t) if t.is_up(now) => ("Up".to_owned(), theme::WIN, theme::TEXT),
            Some(t) => {
                let left = t.remaining(now);
                (countdown_text(left), countdown_color(left), theme::TEXT)
            }
        };
        let respawn = kind.timing().respawn;
        let start = {
            let commands = ctx.state.commands.clone();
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
            let commands = ctx.state.commands.clone();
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
            .h(px(CAMP_ROW_HEIGHT))
            .when(i > 0, |d| d.border_t_1().border_color(theme::BORDER))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .text_size(theme::BODY)
                    .font_weight(theme::MEDIUM)
                    .text_color(name_color)
                    .child(kind.label()),
            )
            .child({
                // Inter's tabular figures widen the hyphen, so "--" stays
                // proportional.
                let cell = if timer.is_some() {
                    tabular(div())
                } else {
                    div()
                };
                cell.w(px(CAMP_TIME_WIDTH))
                    .flex_none()
                    .text_right()
                    .text_size(theme::HEADING)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(color)
                    .child(value)
            })
            .child(start)
            .child(reset)
    });

    card()
        .flex_1()
        .min_w(px(340.))
        .gap(theme::SPACE_2)
        .child(
            section_header("Camp timers").child(
                div()
                    .text_size(theme::CAPTION)
                    .text_color(theme::TEXT_HINT)
                    .child("Start a timer when a camp dies"),
            ),
        )
        .child(div().flex().flex_col().children(rows))
}

// ---------------------------------------------------------------- feed

/// Kills and objectives, newest first.
fn feed_card(ctx: &Ctx) -> Div {
    let players = &ctx.data.all_players;
    let lines: Vec<(f64, Vec<(String, Rgba)>)> = ctx
        .data
        .events
        .events
        .iter()
        .rev()
        .filter_map(|e| feed_line(e, players, ctx.sides).map(|line| (e.event_time, line)))
        .take(FEED_LIMIT)
        .collect();

    let body = if lines.is_empty() {
        empty_state("No kills or objectives yet.").into_any_element()
    } else {
        div()
            .id("live-feed")
            .flex()
            .flex_col()
            .max_h(px(7. * CAMP_ROW_HEIGHT))
            .overflow_y_scroll()
            .children(lines.into_iter().enumerate().map(|(i, (time, parts))| {
                div()
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_3)
                    .min_h(px(32.))
                    .py(theme::SPACE_1)
                    .when(i > 0, |d| d.border_t_1().border_color(theme::BORDER))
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
        .gap(theme::SPACE_2)
        .child(section_header("Events"))
        .child(body)
}

/// A player (champion name in team color) or a non-player killer.
fn who(players: &[Player], name: &str, sides: Sides) -> (String, Rgba) {
    if let Some(p) = players.iter().find(|p| p.is_named(name)) {
        let label = if p.champion_name.is_empty() {
            player_name(p).to_owned()
        } else {
            p.champion_name.clone()
        };
        return (label, sides.color(p.team));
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
fn side(team: Option<Team>, sides: Sides) -> (String, Rgba) {
    match team {
        Some(team) => (sides.team_name(team), sides.color(team)),
        None => ("A team".to_owned(), theme::TEXT_SECONDARY),
    }
}

fn text(s: &str) -> (String, Rgba) {
    (s.to_owned(), theme::TEXT_SECONDARY)
}

/// Feed line of an event as colored parts, `None` for events the feed skips.
fn feed_line(e: &GameEvent, players: &[Player], sides: Sides) -> Option<Vec<(String, Rgba)>> {
    let killer = || who(players, e.killer_name.as_deref().unwrap_or(""), sides);
    let credited = || side(credited_team(players, e), sides);
    let structure = |owner: Team, what: String| {
        (
            format!("{} {what}", sides.short(owner)),
            sides.color_of(Some(owner)),
        )
    };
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
                who(players, e.victim_name.as_deref().unwrap_or(""), sides),
            ];
            if !e.assisters.is_empty() {
                parts.push(text(&format!("({} assists)", e.assisters.len())));
            }
            parts
        }
        EventKind::FirstBlood => vec![
            ("First blood".to_owned(), theme::PRIMARY),
            text("for"),
            who(players, e.recipient.as_deref().unwrap_or(""), sides),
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
        EventKind::Ace => vec![side(e.acing_team, sides), text("scored an ace")],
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
                .map(|l| format!("{} ", lane_name(l).to_lowercase()))
                .unwrap_or_default();
            vec![
                structure(owner, format!("{lane}turret")),
                text("destroyed by"),
                killer(),
            ]
        }
        EventKind::InhibKilled => {
            let (owner, lane) = e.inhib_killed.as_deref().and_then(parse_inhibitor)?;
            vec![
                structure(
                    owner,
                    format!("{} inhibitor", lane_name(lane).to_lowercase()),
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
                structure(
                    owner,
                    format!("{} inhibitor", lane_name(lane).to_lowercase()),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn player(name: &str, team: Team, kills: u32) -> Player {
        Player {
            riot_id: format!("{name}#EUW"),
            riot_id_game_name: name.to_owned(),
            champion_name: format!("{name}Champ"),
            team,
            scores: rl_engine::live_client::models::Scores {
                kills,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn event(name: &str, killer: &str) -> GameEvent {
        GameEvent {
            event_name: name.to_owned(),
            killer_name: Some(killer.to_owned()),
            ..Default::default()
        }
    }

    const SPECTATOR: Sides = Sides {
        ally: Team::Order,
        known: false,
    };

    #[test]
    fn formats_clock_countdown_and_gold() {
        assert_eq!(clock_text(-3.0), "0:00");
        assert_eq!(clock_text(605.9), "10:05");
        assert_eq!(countdown_text(0.2), "0:01");
        assert_eq!(countdown_text(-1.0), "0:00");
        assert_eq!(gold_text(850), "850");
        assert_eq!(gold_text(12_345), "12.3k");
        assert_eq!(gold_text(-1500), "-1.5k");
    }

    #[test]
    fn kda_counts_zero_deaths_as_one() {
        assert_eq!(kda_ratio(4, 0, 6), 10.0);
        assert_eq!(kda_ratio(3, 2, 1), 2.0);
        assert_eq!(kda_color(5.0), theme::YELLOW);
        assert_eq!(kda_color(3.2), theme::TURQ);
        assert_eq!(kda_color(1.0), theme::TEXT);
    }

    #[test]
    fn item_size_shrinks_with_the_window() {
        assert_eq!(item_size_for(1232.), ITEM_MAX);
        assert_eq!(item_size_for(600.), ITEM_MIN);
        let mid = item_size_for(1000.);
        assert!(mid > ITEM_MIN && mid < ITEM_MAX);
    }

    #[test]
    fn parses_turret_ids() {
        assert_eq!(
            parse_turret("Turret_T1_L_03_A"),
            Some((Team::Order, Some(Lane::Top)))
        );
        assert_eq!(
            parse_turret("Turret_T2_C_05_A"),
            Some((Team::Chaos, Some(Lane::Mid)))
        );
        assert_eq!(
            parse_turret("Turret_T2_R_03_A").map(|t| t.1),
            Some(Some(Lane::Bot))
        );
        assert_eq!(parse_turret("Barracks_T1_L1"), None);
        assert_eq!(parse_turret("Turret_TOrder_L_03_A"), None);
    }

    #[test]
    fn player_name_falls_back() {
        let mut p = Player::default();
        assert_eq!(player_name(&p), "Unknown");
        p.summoner_name = "Legacy".to_owned();
        assert_eq!(player_name(&p), "Legacy");
        p.riot_id = "Name#TAG".to_owned();
        assert_eq!(player_name(&p), "Name#TAG");
        assert_eq!(short_name(&p), "Name");
    }

    #[test]
    fn positions_sort_top_to_support() {
        let mut positions = ["UTILITY", "", "TOP", "BOTTOM", "MIDDLE", "JUNGLE"];
        positions.sort_by_key(|p| position_rank(p));
        assert_eq!(
            positions,
            ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY", ""]
        );
        assert_eq!(position_role("MIDDLE"), Some(Role::Middle));
        assert_eq!(position_role(""), None);
    }

    #[test]
    fn sides_follow_the_active_player() {
        let mut data = AllGameData {
            all_players: vec![
                player("Blue1", Team::Order, 0),
                player("Red1", Team::Chaos, 0),
            ],
            ..Default::default()
        };
        let spectator = Sides::new(&data);
        assert_eq!(spectator.ally, Team::Order);
        assert_eq!(spectator.team_name(Team::Chaos), "Red team");

        data.active_player = Some(rl_engine::live_client::models::ActivePlayer {
            riot_id: "Red1#EUW".to_owned(),
            ..Default::default()
        });
        let sides = Sides::new(&data);
        assert_eq!(sides.ally, Team::Chaos);
        assert_eq!(sides.color(Team::Chaos), theme::BLUE);
        assert_eq!(sides.color(Team::Order), theme::RED);
        assert_eq!(sides.team_name(Team::Order), "Enemy team");
        assert_eq!(sides.team_name(Team::Chaos), "Your team");
    }

    #[test]
    fn item_gold_uses_reported_price_without_static_data() {
        let p = Player {
            items: vec![
                rl_engine::live_client::models::Item {
                    item_id: 1055,
                    price: 450,
                    count: 1,
                    ..Default::default()
                },
                rl_engine::live_client::models::Item {
                    item_id: 2003,
                    price: 50,
                    count: 3,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert_eq!(item_gold(&p, None), 600);
    }

    #[test]
    fn team_totals_count_kills_and_objectives() {
        let mut data = AllGameData {
            all_players: vec![
                player("Blue1", Team::Order, 3),
                player("Blue2", Team::Order, 1),
                player("Red1", Team::Chaos, 2),
            ],
            ..Default::default()
        };
        let mut turret = event("TurretKilled", "Blue1");
        turret.turret_killed = Some("Turret_T2_L_03_A".to_owned());
        let mut drake = event("DragonKill", "Red1");
        drake.dragon_type = Some("Fire".to_owned());
        data.events.events = vec![
            turret,
            drake,
            event("HordeKill", "Blue2"),
            event("HordeKill", "Blue2"),
            event("BaronKill", "Red1"),
        ];

        let blue = TeamTotals::from_data(&data, Team::Order, None);
        assert_eq!(blue.kills, 4);
        assert_eq!(blue.towers, 1);
        assert_eq!(blue.grubs, 2);
        assert!(blue.drakes.is_empty());
        assert_eq!(blue.barons, 0);

        let red = TeamTotals::from_data(&data, Team::Chaos, None);
        assert_eq!(red.kills, 2);
        assert_eq!(red.towers, 0);
        assert_eq!(red.drakes, vec![DragonType::Fire]);
        assert_eq!(red.barons, 1);
    }

    #[test]
    fn feed_describes_kills_and_skips_unknown_events() {
        let players = vec![
            player("Blue1", Team::Order, 0),
            player("Red1", Team::Chaos, 0),
        ];
        let mut kill = event("ChampionKill", "Blue1");
        kill.victim_name = Some("Red1".to_owned());
        let texts: Vec<String> = feed_line(&kill, &players, SPECTATOR)
            .map(|parts| parts.into_iter().map(|(t, _)| t).collect())
            .unwrap_or_default();
        assert_eq!(texts, ["Blue1Champ", "killed", "Red1Champ"]);

        let mut turret = event("TurretKilled", "Blue1");
        turret.turret_killed = Some("Turret_T2_L_03_A".to_owned());
        let first = feed_line(&turret, &players, SPECTATOR)
            .and_then(|parts| parts.into_iter().next())
            .map(|(t, _)| t);
        assert_eq!(first.as_deref(), Some("Red top turret"));

        assert!(feed_line(&event("MinionsSpawning", ""), &players, SPECTATOR).is_none());
        assert!(feed_line(&event("GameStart", ""), &players, SPECTATOR).is_none());
    }
}
