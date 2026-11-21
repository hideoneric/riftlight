//! Turns match-v5 DTOs into the minimal facts the store keeps.

use std::collections::HashMap;

use rl_riot_api::dto::{EventType, MatchDto, ParticipantDto, TimelineDto};

use crate::model::{Role, RunePage, Skill};

/// Purchases before this game time (milliseconds) count as starting items.
pub const STARTING_ITEMS_WINDOW_MS: i64 = 60_000;

/// Games shorter than this (seconds) are treated as remakes: the match is
/// remembered so it is not fetched again, but no player rows or bans are
/// stored.
pub const REMAKE_MAX_SECS: i64 = 300;

/// Summoner's Rift map id. Other maps have no lanes and are not aggregated.
pub const SUMMONERS_RIFT: i32 = 11;

/// Match-level facts.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MatchFacts {
    pub match_id: String,
    pub patch: String,
    pub queue_id: i32,
    /// Epoch milliseconds.
    pub game_start: i64,
    /// Seconds.
    pub duration: i64,
    /// False for remakes and non-Summoner's Rift games.
    pub counted: bool,
    pub has_timeline: bool,
    pub participants: Vec<ParticipantFacts>,
    /// Banned champion keys, each once.
    pub bans: Vec<i64>,
}

/// Facts about one player.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ParticipantFacts {
    pub participant_id: i32,
    pub puuid: String,
    pub champion_id: i64,
    pub role: Role,
    pub team_id: i32,
    pub win: bool,
    pub spells: [i64; 2],
    /// `None` when the page is incomplete.
    pub runes: Option<RunePage>,
    /// `None` when no timeline was given.
    pub timeline: Option<TimelineFacts>,
}

/// What the timeline says about one player.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TimelineFacts {
    /// Items bought before [`STARTING_ITEMS_WINDOW_MS`], net of undos and
    /// sells in that window, in purchase order.
    pub starting_items: Vec<i64>,
    /// Every purchase net of undos, in purchase order. Sold items stay in
    /// the list because they were still part of the build path.
    pub items: Vec<i64>,
    /// Skill level-ups in order (evolutions excluded).
    pub skills: Vec<Skill>,
}

/// Extracts the stored facts from a match and its optional timeline.
pub(crate) fn match_facts(m: &MatchDto, timeline: Option<&TimelineDto>) -> MatchFacts {
    let info = &m.info;
    // Before patch 11.20 `gameDuration` was in milliseconds and
    // `gameEndTimestamp` did not exist.
    let duration = if info.game_end_timestamp.is_some() {
        info.game_duration
    } else {
        info.game_duration / 1000
    };
    let game_start = if info.game_start_timestamp > 0 {
        info.game_start_timestamp
    } else {
        info.game_creation
    };
    let counted = info.map_id == SUMMONERS_RIFT && duration >= REMAKE_MAX_SECS;

    let per_player = timeline.map(timeline_facts);
    let mut participants = Vec::new();
    let mut bans = Vec::new();
    if counted {
        participants = info
            .participants
            .iter()
            .filter_map(|p| {
                let role = Role::from_team_position(&p.team_position)?;
                let timeline = match (timeline, &per_player) {
                    (Some(t), Some(facts)) => Some(
                        facts
                            .get(&timeline_participant_id(t, p))
                            .cloned()
                            .unwrap_or_default(),
                    ),
                    _ => None,
                };
                Some(ParticipantFacts {
                    participant_id: p.participant_id,
                    puuid: p.puuid.clone(),
                    champion_id: p.champion_id,
                    role,
                    team_id: p.team_id,
                    win: p.win,
                    spells: [p.summoner1_id, p.summoner2_id],
                    runes: rune_page(p),
                    timeline,
                })
            })
            .collect();
        for ban in info.teams.iter().flat_map(|t| &t.bans) {
            if ban.champion_id > 0 && !bans.contains(&ban.champion_id) {
                bans.push(ban.champion_id);
            }
        }
    }

    MatchFacts {
        match_id: m.metadata.match_id.clone(),
        patch: rl_ddragon::patch_of(&info.game_version),
        queue_id: info.queue_id,
        game_start,
        duration,
        counted,
        has_timeline: timeline.is_some(),
        participants,
        bans,
    }
}

/// The timeline participant id of a match participant: found by PUUID when
/// the timeline lists PUUIDs, else the match participant id.
fn timeline_participant_id(timeline: &TimelineDto, p: &ParticipantDto) -> i32 {
    timeline
        .info
        .participants
        .iter()
        .find(|t| !p.puuid.is_empty() && t.puuid == p.puuid)
        .map_or(p.participant_id, |t| t.participant_id)
}

/// The nine-perk page in LCU order, or `None` when a part is missing.
pub(crate) fn rune_page(p: &ParticipantDto) -> Option<RunePage> {
    let primary = p.perks.primary()?;
    let secondary = p.perks.secondary()?;
    if primary.selections.len() != 4 || secondary.selections.len() != 2 {
        return None;
    }
    let shards = p.perks.stat_perks;
    let mut perks = [0i64; 9];
    for (slot, sel) in perks
        .iter_mut()
        .zip(primary.selections.iter().chain(&secondary.selections))
    {
        *slot = sel.perk;
    }
    perks[6] = shards.offense;
    perks[7] = shards.flex;
    perks[8] = shards.defense;
    if primary.style <= 0 || secondary.style <= 0 || perks.iter().any(|&id| id <= 0) {
        return None;
    }
    Some(RunePage {
        primary_style: primary.style,
        sub_style: secondary.style,
        perks,
    })
}

/// Per-player purchases and skill orders, keyed by timeline participant id.
///
/// Purchases follow these rules:
/// - `ITEM_PURCHASED` appends the item.
/// - `ITEM_UNDO` with a `beforeId` undoes the latest purchase of that item.
/// - `ITEM_UNDO` with `beforeId` 0 and an `afterId` undoes a sell; that only
///   matters for starting items, because sells never remove items from the
///   purchase list.
/// - `ITEM_SOLD` inside the starting window removes the item from the
///   starting items (the player changed their mind).
/// - `ITEM_DESTROYED` (components merged, potions drunk) is ignored.
pub fn timeline_facts(timeline: &TimelineDto) -> HashMap<i32, TimelineFacts> {
    #[derive(Default)]
    struct State {
        purchases: Vec<(i64, i64)>,
        starting: Vec<i64>,
        sold_early: Vec<i64>,
        skills: Vec<Skill>,
    }

    let mut events: Vec<_> = timeline.events().collect();
    // Frames are already in order; a stable sort guards against shuffled
    // input without reordering same-time events.
    events.sort_by_key(|e| e.timestamp);

    let mut states: HashMap<i32, State> = HashMap::new();
    for e in events {
        let Some(pid) = e.participant_id.filter(|&id| id > 0) else {
            continue;
        };
        let early = e.timestamp < STARTING_ITEMS_WINDOW_MS;
        let state = states.entry(pid).or_default();
        match e.kind {
            EventType::ItemPurchased => {
                if let Some(item) = e.item_id.filter(|&id| id > 0) {
                    state.purchases.push((item, e.timestamp));
                    if early {
                        state.starting.push(item);
                    }
                }
            }
            EventType::ItemUndo => {
                let before = e.before_id.unwrap_or(0);
                let after = e.after_id.unwrap_or(0);
                if before > 0 {
                    if let Some(pos) = state.purchases.iter().rposition(|&(id, _)| id == before) {
                        let (_, bought_at) = state.purchases.remove(pos);
                        if bought_at < STARTING_ITEMS_WINDOW_MS {
                            remove_last(&mut state.starting, before);
                        }
                    }
                } else if after > 0 && remove_last(&mut state.sold_early, after) {
                    state.starting.push(after);
                }
            }
            EventType::ItemSold if early => {
                if let Some(item) = e.item_id
                    && remove_last(&mut state.starting, item)
                {
                    state.sold_early.push(item);
                }
            }
            EventType::SkillLevelUp => {
                if e.level_up_type.as_deref() == Some("EVOLVE") {
                    continue;
                }
                if let Some(skill) = e.skill_slot.and_then(Skill::from_slot) {
                    state.skills.push(skill);
                }
            }
            _ => {}
        }
    }

    states
        .into_iter()
        .map(|(pid, s)| {
            (
                pid,
                TimelineFacts {
                    starting_items: s.starting,
                    items: s.purchases.into_iter().map(|(id, _)| id).collect(),
                    skills: s.skills,
                },
            )
        })
        .collect()
}

fn remove_last(list: &mut Vec<i64>, item: i64) -> bool {
    match list.iter().rposition(|&id| id == item) {
        Some(pos) => {
            list.remove(pos);
            true
        }
        None => false,
    }
}
