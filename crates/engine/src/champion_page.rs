//! Data for the champion page tabs beyond the main build view: one
//! [`PartRequest`] per piece (stats rows of a queue, build variants with
//! their options, item stats, matchups, synergies, one-trick players, pro
//! games, Arena, ARAM Mayhem and League Classic data, insights).
//!
//! The UI sends [`crate::Command::LoadChampionPart`] for each piece a tab
//! shows and gets [`crate::EngineEvent::ChampionPart`] back with the same
//! request, so answers that arrive out of order still land in the right
//! place. Everything comes from the Blitz.gg data API through `rl-blitz`;
//! [`item_builder_choices`] is the pure logic of the Item Builder table.

use std::collections::HashMap;
use std::sync::Arc;

use rl_blitz::{
    ArenaChampion, Augment, AugmentMode, BlitzClient, BuildFilter, BuildKey, BuildOptions,
    BuildTier, ChampionInsights, ClassicBuild, ClassicRune, ItemStat, MasteryTree, MatchupStats,
    MayhemChampion, OtpPlayer, PageBuild, PageStats, ProMatch, Queue, RankFilter, StaticRefs,
    SynergyStats,
};
use rl_stats::Role;

use crate::builds::{blitz_role, stats_role};

/// League Classic mastery trees on the website's CDN.
const CLASSIC_MASTERIES_URL: &str =
    "https://blitz-cdn-plain.blitz.gg/blitz/lol/league-classic/masteries.json";
/// League Classic runes on the website's CDN.
const CLASSIC_RUNES_URL: &str =
    "https://blitz-cdn-plain.blitz.gg/blitz/lol/league-classic/runes.json";

/// Which piece of a champion page to load.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PartKey {
    /// Stats rows of every role in a queue (header, stat strip, damage).
    Stats(Queue),
    /// Build variants with keystone, spell and item options.
    Builds {
        /// Queue of the builds.
        queue: Queue,
        /// One-trick or matchup filter (ranked only).
        filter: BuildFilter,
    },
    /// Item results in the role.
    ItemStats,
    /// Key insights, strengths and weaknesses.
    Insights,
    /// Lane opponents in the role.
    Matchups,
    /// Allies in the given role.
    Synergies(Role),
    /// One-trick players in the role.
    OneTricks,
    /// Recent pro games in the role.
    ProMatches,
    /// Arena stats, augments and items.
    Arena,
    /// ARAM Mayhem augment tiers.
    Mayhem,
    /// League Classic builds, masteries and runes.
    Classic,
}

/// A part of a champion's page: champion, role and piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PartRequest {
    /// Champion key.
    pub champion_id: i64,
    /// Role for role-based parts; `None` uses the most popular role. Parts
    /// that do not depend on a role ignore it.
    pub role: Option<Role>,
    /// The piece.
    pub key: PartKey,
    /// Rank filter of ranked statistics. Ranked builds come from the
    /// closest build pool ([`BuildTier::for_rank`]).
    pub rank: RankFilter,
}

impl PartRequest {
    /// The request with the role cleared for parts that have no role, so
    /// equal data shares one cache entry in the UI.
    pub fn normalized(mut self) -> PartRequest {
        let role_based = match self.key {
            PartKey::Builds { queue, .. } => queue.has_roles(),
            PartKey::ItemStats
            | PartKey::Matchups
            | PartKey::Synergies(_)
            | PartKey::OneTricks
            | PartKey::ProMatches => true,
            PartKey::Stats(_)
            | PartKey::Insights
            | PartKey::Arena
            | PartKey::Mayhem
            | PartKey::Classic => false,
        };
        if !role_based {
            self.role = None;
        }
        let ranked = match self.key {
            PartKey::Stats(queue) | PartKey::Builds { queue, .. } => queue == Queue::RankedSolo,
            PartKey::ItemStats | PartKey::Matchups | PartKey::Synergies(_) => true,
            PartKey::Insights
            | PartKey::OneTricks
            | PartKey::ProMatches
            | PartKey::Arena
            | PartKey::Mayhem
            | PartKey::Classic => false,
        };
        if !ranked {
            self.rank = RankFilter::default();
        }
        self
    }
}

/// The loaded piece.
#[derive(Debug, Clone)]
pub enum ChampionPart {
    /// Stats rows: one per role plus the combined row (`role: None`).
    Stats(Vec<PageStats>),
    /// Build variants, best first.
    Builds(Vec<PageBuild>),
    /// Items, most picked first.
    ItemStats(Vec<ItemStat>),
    /// Tips; `None` when the champion has none.
    Insights(Option<ChampionInsights>),
    /// Lane opponents.
    Matchups(Vec<MatchupStats>),
    /// Allies.
    Synergies(Vec<SynergyStats>),
    /// One-trick players, best first.
    OneTricks(Vec<OtpPlayer>),
    /// Pro games, newest first.
    ProMatches(Vec<ProMatch>),
    /// Arena data and the augment list.
    Arena {
        /// The champion's Arena stats, `None` without data.
        champion: Option<ArenaChampion>,
        /// Names, texts and icons of Arena augments.
        augments: Vec<Augment>,
    },
    /// ARAM Mayhem tiers and the augment list.
    Mayhem {
        /// The champion's augment tiers, `None` without data.
        champion: Option<MayhemChampion>,
        /// Names, texts and icons of ARAM Mayhem augments.
        augments: Vec<Augment>,
    },
    /// League Classic data.
    Classic {
        /// One build per role.
        builds: Vec<ClassicBuild>,
        /// The three mastery trees.
        masteries: Vec<MasteryTree>,
        /// Every rune.
        runes: Vec<ClassicRune>,
    },
}

/// Loads one part. Errors are plain sentences for the UI.
pub async fn load_part(
    client: BlitzClient,
    refs: Option<Arc<StaticRefs>>,
    patch: Option<String>,
    request: PartRequest,
) -> Result<Arc<ChampionPart>, String> {
    let champion_id = request.champion_id;
    let rank = request.rank;
    let tier = BuildTier::for_rank(rank);
    let reason = |e: rl_blitz::Error| format!("Blitz.gg data is unavailable ({e}).");
    // The role for role-based parts: requested, else the most popular one.
    let role = async {
        match request.role {
            Some(role) => Ok(blitz_role(role)),
            None => client
                .most_popular_role(champion_id)
                .await
                .map_err(reason)?
                .ok_or_else(|| "Blitz.gg has no ranked data for this champion.".to_owned()),
        }
    };
    let part = match request.key {
        PartKey::Stats(queue) => ChampionPart::Stats(
            client
                .page_stats(champion_id, queue, rank)
                .await
                .map_err(reason)?,
        ),
        PartKey::Builds { queue, filter } => {
            let refs = refs.ok_or_else(|| "Game data is still loading.".to_owned())?;
            let role = if queue.has_roles() {
                Some(role.await?)
            } else {
                None
            };
            let key = BuildKey::new(champion_id, role, queue, tier);
            ChampionPart::Builds(
                client
                    .page_builds(key, filter, &refs)
                    .await
                    .map_err(reason)?,
            )
        }
        PartKey::ItemStats => {
            let role = role.await?;
            ChampionPart::ItemStats(
                client
                    .item_stats(champion_id, role, rank)
                    .await
                    .map_err(reason)?,
            )
        }
        PartKey::Insights => ChampionPart::Insights(
            client
                .champion_insights(champion_id)
                .await
                .map_err(reason)?,
        ),
        PartKey::Matchups => {
            let role = role.await?;
            ChampionPart::Matchups(
                client
                    .matchups(champion_id, role, rank)
                    .await
                    .map_err(reason)?,
            )
        }
        PartKey::Synergies(ally) => {
            let role = role.await?;
            ChampionPart::Synergies(
                client
                    .synergies(champion_id, role, blitz_role(ally), rank)
                    .await
                    .map_err(reason)?,
            )
        }
        PartKey::OneTricks => {
            let role = role.await?;
            ChampionPart::OneTricks(
                client
                    .otp_players(champion_id, role)
                    .await
                    .map_err(reason)?,
            )
        }
        PartKey::ProMatches => {
            let role = request.role.map(blitz_role);
            ChampionPart::ProMatches(
                client
                    .pro_matches(champion_id, role)
                    .await
                    .map_err(reason)?,
            )
        }
        PartKey::Arena => {
            let champion = client.arena_champion(champion_id).await.map_err(reason)?;
            let augments = match champion.as_ref().map(|c| c.patch.clone()).or(patch) {
                Some(patch) => augment_list(&client, AugmentMode::Arena, &patch).await,
                None => Vec::new(),
            };
            ChampionPart::Arena { champion, augments }
        }
        PartKey::Mayhem => {
            let champion = client.mayhem_champion(champion_id).await.map_err(reason)?;
            let augments = match champion.as_ref().map(|c| c.patch.clone()).or(patch) {
                Some(patch) => augment_list(&client, AugmentMode::AramMayhem, &patch).await,
                None => Vec::new(),
            };
            ChampionPart::Mayhem { champion, augments }
        }
        PartKey::Classic => {
            let builds = client.classic_builds(champion_id).await.map_err(reason)?;
            let query = patch
                .map(|p| format!("?patch={p}&lang=en_US"))
                .unwrap_or_default();
            let masteries = client
                .classic_masteries(&format!("{CLASSIC_MASTERIES_URL}{query}"))
                .await
                .unwrap_or_else(|e| {
                    tracing::warn!(error = %e, "League Classic masteries unavailable");
                    Vec::new()
                });
            let runes = client
                .classic_runes(&format!("{CLASSIC_RUNES_URL}{query}"))
                .await
                .unwrap_or_else(|e| {
                    tracing::warn!(error = %e, "League Classic runes unavailable");
                    Vec::new()
                });
            ChampionPart::Classic {
                builds,
                masteries,
                runes,
            }
        }
    };
    Ok(Arc::new(part))
}

/// The augment list of a mode, empty (with a log line) when it fails, so
/// the tiers still show with placeholder names.
async fn augment_list(client: &BlitzClient, mode: AugmentMode, patch: &str) -> Vec<Augment> {
    client.augments(mode, patch).await.unwrap_or_else(|e| {
        tracing::warn!(error = %e, ?mode, "augment list unavailable");
        Vec::new()
    })
}

/// The role a stats row belongs to, in Riftlight's role type.
pub fn stats_row_role(stats: &PageStats) -> Option<Role> {
    stats.stats.role.map(stats_role)
}

/// One row of the Item Builder table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ItemChoice {
    /// Item id.
    pub item_id: i64,
    /// Games that bought this item next.
    pub games: u64,
    /// Win rate of those games.
    pub win_rate: f64,
    /// Share of the games at this step that bought it.
    pub pick_rate: f64,
    /// Win rate of all games at this step, before the choice.
    pub pre_buy_win_rate: f64,
}

/// The choices for the next item after `chosen`, most bought first. Items
/// 1 to 3 come from the variant's core paths (games whose first items
/// match `chosen`); later items come from the after-core sets of the
/// chosen core, for slot `chosen.len() + 1`.
pub fn item_builder_choices(options: &BuildOptions, chosen: &[i64]) -> Vec<ItemChoice> {
    // (games, wins) per next item, in first-seen order.
    let mut order: Vec<i64> = Vec::new();
    let mut by_item: HashMap<i64, (u64, u64)> = HashMap::new();
    let mut add = |item: i64, games: u64, wins: u64| {
        let entry = by_item.entry(item).or_insert_with(|| {
            order.push(item);
            (0, 0)
        });
        entry.0 += games;
        entry.1 += wins;
    };
    let step = chosen.len();
    if step < 3 {
        for path in &options.core_paths {
            if path.ids.len() > step && path.ids[..step] == *chosen {
                add(path.ids[step], path.sample.games, path.sample.wins);
            }
        }
    } else {
        let mut core: Vec<i64> = chosen[..3].to_vec();
        core.sort_unstable();
        let slot = u8::try_from(step + 1).unwrap_or(u8::MAX);
        for (set_core, set_slot, set) in &options.after_core {
            if *set_core == core && *set_slot == slot {
                for &item in set.ids.iter().filter(|id| !chosen.contains(id)) {
                    add(item, set.sample.games, set.sample.wins);
                }
            }
        }
    }
    let (total_games, total_wins) = by_item
        .values()
        .fold((0, 0), |(g, w), &(games, wins)| (g + games, w + wins));
    let rate = |num: u64, den: u64| {
        if den == 0 {
            0.0
        } else {
            num as f64 / den as f64
        }
    };
    let pre_buy = rate(total_wins, total_games);
    let mut choices: Vec<ItemChoice> = order
        .into_iter()
        .map(|item| {
            let (games, wins) = by_item[&item];
            ItemChoice {
                item_id: item,
                games,
                win_rate: rate(wins, games),
                pick_rate: rate(games, total_games),
                pre_buy_win_rate: pre_buy,
            }
        })
        .collect();
    choices.sort_by(|a, b| b.games.cmp(&a.games).then(a.item_id.cmp(&b.item_id)));
    choices
}

#[cfg(test)]
mod tests {
    use super::*;
    use rl_blitz::{IdSet, Sample};

    fn set(ids: &[i64], games: u64, wins: u64) -> IdSet {
        IdSet {
            ids: ids.to_vec(),
            sample: Sample { games, wins },
        }
    }

    fn options() -> BuildOptions {
        BuildOptions {
            core_paths: vec![
                set(&[1, 2, 3], 60, 33),
                set(&[1, 4, 3], 20, 9),
                set(&[5, 2, 3], 20, 12),
            ],
            after_core: vec![
                (vec![1, 2, 3], 4, set(&[7], 30, 18)),
                (vec![1, 2, 3], 4, set(&[8], 10, 4)),
                (vec![1, 2, 3], 5, set(&[9], 5, 3)),
            ],
            ..BuildOptions::default()
        }
    }

    #[test]
    fn first_item_choices_cover_every_path() {
        let choices = item_builder_choices(&options(), &[]);
        assert_eq!(choices.len(), 2);
        assert_eq!(choices[0].item_id, 1);
        assert_eq!(choices[0].games, 80);
        assert!((choices[0].pick_rate - 0.8).abs() < 1e-9);
        assert!((choices[0].win_rate - 42.0 / 80.0).abs() < 1e-9);
        assert!((choices[0].pre_buy_win_rate - 0.54).abs() < 1e-9);
    }

    #[test]
    fn later_choices_follow_the_chosen_items() {
        let second = item_builder_choices(&options(), &[1]);
        let ids: Vec<i64> = second.iter().map(|c| c.item_id).collect();
        assert_eq!(ids, [2, 4]);
        // The fourth item comes from the after-core sets of core {1, 2, 3},
        // whatever order the core was bought in.
        let fourth = item_builder_choices(&options(), &[2, 1, 3]);
        let ids: Vec<i64> = fourth.iter().map(|c| c.item_id).collect();
        assert_eq!(ids, [7, 8]);
        assert!((fourth[0].pick_rate - 0.75).abs() < 1e-9);
        assert!(item_builder_choices(&options(), &[5, 9]).is_empty());
    }

    #[test]
    fn role_is_dropped_for_parts_without_one() {
        let request = PartRequest {
            champion_id: 55,
            role: Some(Role::Middle),
            key: PartKey::Arena,
            rank: RankFilter::Diamond,
        };
        assert_eq!(request.normalized().role, None);
        assert_eq!(request.normalized().rank, RankFilter::default());
        let matchups = PartRequest {
            key: PartKey::Matchups,
            ..request
        };
        assert_eq!(matchups.normalized().role, Some(Role::Middle));
        assert_eq!(matchups.normalized().rank, RankFilter::Diamond);
        let aram = PartRequest {
            key: PartKey::Builds {
                queue: Queue::Aram,
                filter: BuildFilter::default(),
            },
            ..request
        };
        assert_eq!(aram.normalized().role, None);
        assert_eq!(aram.normalized().rank, RankFilter::default());
    }
}
