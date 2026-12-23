//! Pure parsers for the content sources. Each takes the response text and
//! returns view models or a message. They ignore unknown fields and skip
//! entries they cannot use instead of failing the whole list.

use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use serde_json::Value;

use super::markup::{self, Block};
use super::{
    Article, ArticleKind, ArticleSummary, Augment, AugmentList, AugmentMode, AugmentRarity, Band,
    ClassicChampion, ClassicRune, Headliner, Mastery, MasteryRow, MasteryTree, MayhemUpdate,
    Milestone, Mission, MissionTier, Reward, RuneSlot,
};

/// CommunityDragon root for the client's game data plugin.
pub const CDRAGON_GAME_DATA: &str =
    "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default";
/// CommunityDragon root for game files.
pub const CDRAGON_GAME: &str = "https://raw.communitydragon.org/latest/game";
/// Riot's League site.
pub const RIOT_SITE: &str = "https://www.leagueoflegends.com";

/// League Classic champion ids are the champion key plus this.
pub const CLASSIC_ID_OFFSET: i64 = 60000;

fn json<T: for<'de> Deserialize<'de>>(text: &str, what: &str) -> Result<T, String> {
    serde_json::from_str(text).map_err(|e| format!("Could not read {what}: {e}"))
}

// ---------------------------------------------------------------- classic

#[derive(Deserialize)]
struct RawChampion {
    #[serde(default)]
    id: i64,
    #[serde(default)]
    name: String,
}

/// League Classic champions from CommunityDragon's `champion-summary.json`:
/// every entry with an id above [`CLASSIC_ID_OFFSET`], sorted by name.
pub fn classic_champions(text: &str) -> Result<Vec<ClassicChampion>, String> {
    let raw: Vec<RawChampion> = json(text, "the champion list")?;
    let mut out: Vec<ClassicChampion> = raw
        .into_iter()
        .filter(|c| c.id > CLASSIC_ID_OFFSET && c.id < CLASSIC_ID_OFFSET + 10000)
        .filter(|c| !c.name.is_empty())
        .map(|c| ClassicChampion {
            classic_id: c.id,
            champion_id: c.id - CLASSIC_ID_OFFSET,
            icon_url: format!("{CDRAGON_GAME_DATA}/v1/champion-icons/{}.png", c.id),
            name: c.name,
        })
        .collect();
    out.sort_by_key(|c| c.name.to_lowercase());
    Ok(out)
}

#[derive(Deserialize)]
struct RawMasteries {
    #[serde(default)]
    trees: Vec<RawTree>,
}

#[derive(Deserialize)]
struct RawTree {
    #[serde(default)]
    name: String,
    #[serde(default)]
    rows: Vec<RawRow>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRow {
    #[serde(default)]
    points_required: u32,
    #[serde(default)]
    masteries: Vec<Option<RawMastery>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawMastery {
    #[serde(default)]
    id: i64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    max_rank: u32,
    #[serde(default)]
    description: String,
}

/// Mastery icon URL (the lit version).
pub fn mastery_icon(id: i64) -> String {
    format!("{CDRAGON_GAME_DATA}/assets/loadouts/jademasteries/{id}_on.png")
}

/// League Classic mastery trees from Blitz.gg's `masteries.json`.
pub fn classic_masteries(text: &str) -> Result<Vec<MasteryTree>, String> {
    let raw: RawMasteries = json(text, "the mastery trees")?;
    let trees: Vec<MasteryTree> = raw
        .trees
        .into_iter()
        .map(|t| MasteryTree {
            name: t.name,
            rows: t
                .rows
                .into_iter()
                .map(|r| MasteryRow {
                    points_required: r.points_required,
                    slots: r
                        .masteries
                        .into_iter()
                        .map(|m| {
                            m.filter(|m| m.id > 0).map(|m| Mastery {
                                icon_url: mastery_icon(m.id),
                                id: m.id,
                                name: m.name,
                                max_rank: m.max_rank.max(1),
                                description: m.description,
                            })
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect();
    if trees.is_empty() {
        return Err("The mastery data has no trees.".to_owned());
    }
    Ok(trees)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRune {
    #[serde(default)]
    id: i64,
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    stat_name: String,
    #[serde(default)]
    tooltip: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    amount: f64,
    #[serde(default)]
    is_per_level: bool,
    #[serde(default)]
    is_low_quality: bool,
}

/// Rune icon URL by slot, for runes [`rune_icons`] has no icon for.
pub fn rune_icon(slot: RuneSlot) -> String {
    let file = match slot {
        RuneSlot::Mark => "r_1_3",
        RuneSlot::Seal => "y_1_3",
        RuneSlot::Glyph => "b_1_3",
        RuneSlot::Quintessence => "bl_1_3",
    };
    format!("{CDRAGON_GAME_DATA}/assets/loadouts/jaderunes/{file}.png")
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRuneIcon {
    #[serde(default)]
    id: i64,
    #[serde(default)]
    icon_path: String,
}

/// Rune icon URLs by rune id, from the client's `jade-perks.json` on
/// CommunityDragon. Runes without an icon are left out.
pub fn rune_icons(text: &str) -> Result<HashMap<i64, String>, String> {
    let raw: Vec<RawRuneIcon> = json(text, "the rune icons")?;
    Ok(raw
        .into_iter()
        .filter_map(|r| {
            // "/lol-game-data/assets/ASSETS/..." is ".../default/assets/..."
            // on CommunityDragon, in lowercase.
            let path = r.icon_path.to_lowercase();
            let path = path.strip_prefix("/lol-game-data/assets/")?;
            Some((r.id, format!("{CDRAGON_GAME_DATA}/{path}")))
        })
        .collect())
}

/// League Classic runes from Blitz.gg's `runes.json`, ordered by slot,
/// then stat name, then strength. `icons` are the [`rune_icons`].
pub fn classic_runes(text: &str, icons: &HashMap<i64, String>) -> Result<Vec<ClassicRune>, String> {
    let raw: Vec<RawRune> = json(text, "the rune list")?;
    let mut out: Vec<ClassicRune> = raw
        .into_iter()
        .filter_map(|r| {
            let slot = match r.kind.as_str() {
                "kMark" => RuneSlot::Mark,
                "kSeal" => RuneSlot::Seal,
                "kGlyph" => RuneSlot::Glyph,
                "kQuintessence" => RuneSlot::Quintessence,
                _ => return None,
            };
            Some(ClassicRune {
                id: r.id,
                slot,
                title: r.title,
                tooltip: r.tooltip,
                stat_name: r.stat_name,
                amount: r.amount,
                per_level: r.is_per_level,
                low_quality: r.is_low_quality,
                icon_url: icons.get(&r.id).cloned().unwrap_or_else(|| rune_icon(slot)),
            })
        })
        .collect();
    out.sort_by(|a, b| {
        slot_order(a.slot)
            .cmp(&slot_order(b.slot))
            .then_with(|| a.stat_name.cmp(&b.stat_name))
            .then_with(|| a.low_quality.cmp(&b.low_quality))
    });
    Ok(out)
}

fn slot_order(slot: RuneSlot) -> u8 {
    match slot {
        RuneSlot::Mark => 0,
        RuneSlot::Seal => 1,
        RuneSlot::Glyph => 2,
        RuneSlot::Quintessence => 3,
    }
}

// ---------------------------------------------------------------- augments

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct RawAugment {
    #[serde(default)]
    id: i64,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    tooltip: String,
    #[serde(default)]
    icon_large: String,
    #[serde(default)]
    rarity: i64,
    #[serde(default = "yes")]
    enabled: bool,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
struct RawTierRows {
    #[serde(default)]
    data: Vec<RawTierRow>,
}

#[derive(Deserialize)]
struct RawTierRow {
    #[serde(default)]
    augment_id: Value,
    #[serde(default)]
    stats: RawTierStats,
}

#[derive(Deserialize, Default)]
struct RawTierStats {
    #[serde(default)]
    tier: Option<u8>,
    #[serde(default)]
    top_champions: Option<Vec<RawTopChampion>>,
}

#[derive(Deserialize)]
struct RawTopChampion {
    #[serde(default)]
    champion_id: Value,
}

/// A number that may come as a JSON number or a string.
fn loose_id(value: &Value) -> Option<i64> {
    match value {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// Augment icon URL for a mode and the `iconLarge` file name.
pub fn augment_icon(mode: AugmentMode, file: &str) -> String {
    let dir = match mode {
        AugmentMode::AramMayhem => "kiwi",
        AugmentMode::Arena => "cherry",
    };
    let file = file.rsplit('/').next().unwrap_or(file).to_lowercase();
    format!("{CDRAGON_GAME_DATA}/assets/ux/{dir}/augments/icons/{file}")
}

fn rarity(raw: i64) -> Option<AugmentRarity> {
    match raw {
        0 => Some(AugmentRarity::Silver),
        1 => Some(AugmentRarity::Gold),
        2 => Some(AugmentRarity::Prismatic),
        _ => None,
    }
}

fn raw_augments(text: &str) -> Result<Vec<RawAugment>, String> {
    let map: HashMap<String, RawAugment> = json(text, "the augment list")?;
    Ok(map.into_values().collect())
}

fn convert_augment(raw: RawAugment, mode: AugmentMode) -> Option<Augment> {
    if !raw.enabled || raw.display_name.trim().is_empty() {
        return None;
    }
    let rarity = rarity(raw.rarity)?;
    let description = if raw.description.trim().is_empty() {
        raw.tooltip
    } else {
        raw.description
    };
    Some(Augment {
        id: raw.id,
        icon_url: augment_icon(mode, &raw.icon_large),
        name: raw.display_name,
        description,
        rarity,
        tier: None,
        top_champions: Vec::new(),
    })
}

fn sort_augments(list: &mut [Augment]) {
    list.sort_by(|a, b| {
        a.rarity
            .cmp(&b.rarity)
            .then_with(|| a.tier.unwrap_or(u8::MAX).cmp(&b.tier.unwrap_or(u8::MAX)))
            .then_with(|| a.name.cmp(&b.name))
    });
}

/// An augment tier list from the static augment JSON and, when it loaded,
/// the tier rows from the data API. Augments without a tier row keep
/// `tier: None`. Disabled augments and special rarities are left out.
pub fn augment_list(
    static_text: &str,
    tiers_text: Option<&str>,
    mode: AugmentMode,
    patch: &str,
) -> Result<AugmentList, String> {
    let mut tiers: HashMap<i64, (u8, Vec<i64>)> = HashMap::new();
    if let Some(text) = tiers_text {
        let rows: RawTierRows = json(text, "the augment tiers")?;
        for row in rows.data {
            let (Some(id), Some(tier)) = (loose_id(&row.augment_id), row.stats.tier) else {
                continue;
            };
            let champions = row
                .stats
                .top_champions
                .unwrap_or_default()
                .iter()
                .filter_map(|c| loose_id(&c.champion_id))
                .collect();
            tiers.insert(id, (tier.clamp(1, 5), champions));
        }
    }
    let mut augments: Vec<Augment> = raw_augments(static_text)?
        .into_iter()
        .filter_map(|raw| convert_augment(raw, mode))
        .map(|mut a| {
            if let Some((tier, champions)) = tiers.get(&a.id) {
                a.tier = Some(*tier);
                a.top_champions = champions.clone();
            }
            a
        })
        .collect();
    sort_augments(&mut augments);
    if augments.is_empty() {
        return Err("The augment list is empty.".to_owned());
    }
    Ok(AugmentList {
        patch: patch.to_owned(),
        augments,
    })
}

/// Ids and names of the augments in the static augment JSON. Disabled
/// ones are left out.
pub fn augment_names(text: &str) -> Result<Vec<(i64, String)>, String> {
    Ok(raw_augments(text)?
        .into_iter()
        .filter(|a| a.enabled && !a.display_name.trim().is_empty())
        .map(|a| (a.id, a.display_name))
        .collect())
}

/// Ids and names of the items in Data Dragon's `item.json`.
pub fn item_names(text: &str) -> Result<Vec<(i64, String)>, String> {
    #[derive(Deserialize)]
    struct Items {
        data: HashMap<String, Item>,
    }
    #[derive(Deserialize)]
    struct Item {
        #[serde(default)]
        name: String,
    }
    let items: Items = json(text, "the item list")?;
    Ok(items
        .data
        .into_iter()
        .filter_map(|(id, item)| Some((id.parse().ok()?, item.name)))
        .collect())
}

// ---------------------------------------------------------------- mayhem update

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawStage {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    short_description: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    icon: Option<String>,
}

#[derive(Deserialize)]
struct RawMission {
    #[serde(default)]
    band: String,
    #[serde(default)]
    order: i64,
    #[serde(default)]
    tiers: Vec<RawMissionTier>,
}

#[derive(Deserialize)]
struct RawMissionTier {
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    tier: i64,
}

#[derive(Deserialize)]
struct RawRewardTrack {
    #[serde(default)]
    stage: Option<String>,
    #[serde(default)]
    milestones: Vec<RawMilestone>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawMilestone {
    #[serde(default)]
    missions_completed: u32,
    #[serde(default)]
    rewards: Vec<RawReward>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawReward {
    #[serde(default)]
    name: Option<String>,
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    quantity: u32,
    #[serde(default)]
    icon: Option<String>,
}

/// Icon of a stage. Stage icons are named by hash, which CommunityDragon
/// serves from `game/unknown/`.
fn stage_icon(icon: Option<&str>) -> Option<String> {
    let icon = icon?.trim();
    if icon.is_empty() || icon.contains('/') {
        return None;
    }
    Some(format!("{CDRAGON_GAME}/unknown/{}", icon.to_lowercase()))
}

/// Icon of a reward. Augments and Fame have known folders; hash-named
/// icons come from `game/unknown/`. Other rewards have no icon.
fn reward_icon(kind: &str, icon: Option<&str>) -> Option<String> {
    let icon = icon?.trim().to_lowercase();
    if icon.is_empty() || icon.contains('/') {
        return None;
    }
    if kind == "augment" {
        return Some(augment_icon(AugmentMode::AramMayhem, &icon));
    }
    let stem = icon.trim_end_matches(".png");
    if stem.len() == 16 && stem.chars().all(|c| c.is_ascii_hexdigit()) {
        return Some(format!("{CDRAGON_GAME}/unknown/{icon}"));
    }
    None
}

fn milestones(raw: Vec<RawMilestone>) -> Vec<Milestone> {
    let mut out: Vec<Milestone> = Vec::new();
    for m in raw {
        let rewards: Vec<Reward> = m
            .rewards
            .into_iter()
            .filter_map(|r| {
                let name = r.name.filter(|n| !n.trim().is_empty())?;
                Some(Reward {
                    icon_url: reward_icon(&r.kind, r.icon.as_deref()),
                    name,
                    kind: r.kind,
                    quantity: r.quantity.max(1),
                })
            })
            .collect();
        if rewards.is_empty() {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.threshold == m.missions_completed => last.rewards.extend(rewards),
            _ => out.push(Milestone {
                threshold: m.missions_completed,
                rewards,
            }),
        }
    }
    out
}

/// Inputs of [`mayhem_update`]: the response texts.
pub struct MayhemTexts<'a> {
    /// Augments of the current patch.
    pub augments: &'a str,
    /// Augments of the previous patch.
    pub previous_augments: &'a str,
    /// Stages (headliners).
    pub stages: &'a str,
    /// Missions.
    pub missions: &'a str,
    /// Reward tracks.
    pub rewards: &'a str,
}

/// The ARAM Mayhem update: augments added and removed between two patches,
/// headliners, Superstar Rank and band missions.
pub fn mayhem_update(
    texts: MayhemTexts<'_>,
    patch: &str,
    previous_patch: &str,
) -> Result<MayhemUpdate, String> {
    let mode = AugmentMode::AramMayhem;
    let current: Vec<Augment> = raw_augments(texts.augments)?
        .into_iter()
        .filter_map(|r| convert_augment(r, mode))
        .collect();
    let previous: Vec<Augment> = raw_augments(texts.previous_augments)?
        .into_iter()
        .filter_map(|r| convert_augment(r, mode))
        .collect();
    let current_ids: HashSet<i64> = current.iter().map(|a| a.id).collect();
    let previous_ids: HashSet<i64> = previous.iter().map(|a| a.id).collect();
    let mut new_augments: Vec<Augment> = current
        .into_iter()
        .filter(|a| !previous_ids.contains(&a.id))
        .collect();
    let mut removed_augments: Vec<Augment> = previous
        .into_iter()
        .filter(|a| !current_ids.contains(&a.id))
        .collect();
    sort_augments(&mut new_augments);
    sort_augments(&mut removed_augments);

    let stages: HashMap<String, RawStage> = json(texts.stages, "the headliners")?;
    let missions: HashMap<String, RawMission> = json(texts.missions, "the missions")?;
    let mut tracks: HashMap<String, RawRewardTrack> = json(texts.rewards, "the rewards")?;

    // Band id -> stage id, from the reward tracks.
    let band_stage: HashMap<String, String> = tracks
        .iter()
        .filter_map(|(band, t)| Some((band.clone(), t.stage.clone()?)))
        .collect();
    let stages_with_missions: HashSet<&str> = missions
        .values()
        .filter_map(|m| band_stage.get(&m.band).map(String::as_str))
        .collect();

    let mut headliners: Vec<Headliner> = stages
        .values()
        .filter(|s| !s.name.trim().is_empty())
        .map(|s| Headliner {
            id: s.id.clone(),
            name: s.name.clone(),
            short: markup::plain_text(&s.short_description),
            description: s.description.clone(),
            icon_url: stage_icon(s.icon.as_deref()),
            has_missions: stages_with_missions.contains(s.id.as_str()),
        })
        .collect();
    headliners.sort_by(|a, b| {
        b.has_missions
            .cmp(&a.has_missions)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    let superstar = tracks
        .remove("Superstar")
        .map(|t| milestones(t.milestones))
        .unwrap_or_default();

    let mut band_ids: Vec<&String> = band_stage.keys().collect();
    band_ids.sort();
    let mut bands = Vec::new();
    for band_id in band_ids {
        let Some(stage) = band_stage.get(band_id).and_then(|s| stages.get(s)) else {
            continue;
        };
        let mut band_missions: Vec<&RawMission> =
            missions.values().filter(|m| &m.band == band_id).collect();
        band_missions.sort_by_key(|m| m.order);
        let missions: Vec<Mission> = band_missions
            .into_iter()
            .map(|m| {
                let mut tiers: Vec<&RawMissionTier> = m.tiers.iter().collect();
                tiers.sort_by_key(|t| t.tier);
                Mission {
                    tiers: tiers
                        .into_iter()
                        .map(|t| MissionTier {
                            name: t.name.clone(),
                            description: t.description.clone(),
                        })
                        .collect(),
                }
            })
            .filter(|m| !m.tiers.is_empty())
            .collect();
        let milestones = tracks
            .remove(band_id)
            .map(|t| milestones(t.milestones))
            .unwrap_or_default();
        bands.push(Band {
            name: stage.name.clone(),
            short: markup::plain_text(&stage.short_description),
            icon_url: stage_icon(stage.icon.as_deref()),
            missions,
            milestones,
        });
    }

    Ok(MayhemUpdate {
        patch: patch.to_owned(),
        previous_patch: previous_patch.to_owned(),
        new_augments,
        removed_augments,
        headliners,
        superstar,
        bands,
    })
}

// ---------------------------------------------------------------- versions

/// The newest two patches ("16.23", "16.22") and the newest full version
/// ("16.23.1") from a version list such as Data Dragon's `versions.json`.
pub fn patches(text: &str) -> Result<(String, String, String), String> {
    let versions: Vec<String> = json(text, "the version list")?;
    let short = |v: &str| v.split('.').take(2).collect::<Vec<_>>().join(".");
    let mut seen: Vec<String> = Vec::new();
    for v in &versions {
        let s = short(v);
        if !seen.contains(&s) {
            seen.push(s);
        }
        if seen.len() == 2 {
            break;
        }
    }
    match (versions.first(), seen.first(), seen.get(1)) {
        (Some(full), Some(current), previous) => Ok((
            current.clone(),
            previous.cloned().unwrap_or_else(|| current.clone()),
            full.clone(),
        )),
        _ => Err("The version list is empty.".to_owned()),
    }
}

// ---------------------------------------------------------------- articles

/// The page data that Riot's site embeds in each page.
fn next_data(html: &str) -> Result<Value, String> {
    let marker = "<script id=\"__NEXT_DATA__\" type=\"application/json\">";
    let start = html
        .find(marker)
        .ok_or_else(|| "The news page has no page data.".to_owned())?
        + marker.len();
    let end = html[start..]
        .find("</script>")
        .ok_or_else(|| "The news page data is cut off.".to_owned())?;
    json(&html[start..start + end], "the news page")
}

fn blades(data: &Value) -> &[Value] {
    data.pointer("/props/pageProps/page/blades")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn str_at<'a>(v: &'a Value, pointer: &str) -> Option<&'a str> {
    v.pointer(pointer)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
}

fn absolute(url: &str) -> Option<String> {
    if url.starts_with("https://www.leagueoflegends.com/") {
        Some(url.to_owned())
    } else if url.starts_with('/') && !url.starts_with("//") {
        Some(format!("{RIOT_SITE}{url}"))
    } else {
        None
    }
}

/// Unix seconds of an ISO 8601 UTC time (`2026-11-20T23:00:00.000Z`).
pub fn iso_to_unix(text: &str) -> Option<i64> {
    let date = text.get(..10)?;
    let mut parts = date.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let d: i64 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let (hh, mm, ss) = match text.get(11..19) {
        Some(t) => {
            let mut p = t.split(':');
            (
                p.next()?.parse::<i64>().ok()?,
                p.next()?.parse::<i64>().ok()?,
                p.next()?.parse::<i64>().ok()?,
            )
        }
        None => (0, 0, 0),
    };
    // Days from civil, Howard Hinnant's algorithm.
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + hh * 3600 + mm * 60 + ss)
}

fn summary_from_card(item: &Value) -> Option<ArticleSummary> {
    if str_at(item, "/action/type")? != "weblink" {
        return None;
    }
    let url = absolute(str_at(item, "/action/payload/url")?)?;
    if !url.contains("/news/") {
        return None;
    }
    let title = str_at(item, "/title")?.trim().to_owned();
    let description = str_at(item, "/description/body")
        .map(markup::plain_text)
        .unwrap_or_default();
    Some(ArticleSummary {
        title,
        description,
        url,
        image_url: str_at(item, "/imageMedia/url")
            .or_else(|| str_at(item, "/media/url"))
            .filter(|u| u.starts_with("https://"))
            .map(str::to_owned),
        published: str_at(item, "/publishedAt")
            .and_then(iso_to_unix)
            .unwrap_or(0),
        category: str_at(item, "/category/title").unwrap_or("News").to_owned(),
        kind: ArticleKind::News,
        source: "Riot Games".to_owned(),
    })
}

/// Articles from Riot's news list page, newest first. Videos and links to
/// other sites are left out because they have no article to show.
pub fn riot_news(html: &str) -> Result<Vec<ArticleSummary>, String> {
    let data = next_data(html)?;
    let mut out: Vec<ArticleSummary> = blades(&data)
        .iter()
        .filter_map(|b| b.get("items").and_then(Value::as_array))
        .flatten()
        .filter_map(summary_from_card)
        .collect();
    let mut seen = HashSet::new();
    out.retain(|a| seen.insert(a.url.clone()));
    out.sort_by_key(|a| std::cmp::Reverse(a.published));
    if out.is_empty() {
        return Err("Riot's news page lists no articles.".to_owned());
    }
    Ok(out)
}

/// One article from its page on Riot's site.
pub fn riot_article(html: &str, url: &str) -> Result<Article, String> {
    let data = next_data(html)?;
    let blades = blades(&data);
    let masthead = blades
        .iter()
        .find(|b| b.get("type").and_then(Value::as_str) == Some("articleMasthead"))
        .ok_or_else(|| "The page is not an article.".to_owned())?;
    let body: String = blades
        .iter()
        .filter_map(|b| str_at(b, "/richText/body"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut blocks = markup::parse_html(&body);
    // Patch notes start with an empty anchor heading.
    blocks.retain(|b| !matches!(b, Block::Heading { text, .. } if text.trim().is_empty()));
    let authors: Vec<&str> = masthead
        .get("authors")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| x.get("name").and_then(Value::as_str))
                .collect()
        })
        .unwrap_or_default();
    let banner_url = str_at(masthead, "/banner/url")
        .filter(|u| u.starts_with("https://"))
        .map(str::to_owned);
    Ok(Article {
        summary: ArticleSummary {
            title: str_at(masthead, "/title").unwrap_or("Article").to_owned(),
            description: str_at(masthead, "/description/body")
                .map(markup::plain_text)
                .unwrap_or_default(),
            url: url.to_owned(),
            image_url: banner_url.clone(),
            published: str_at(masthead, "/publishDate")
                .and_then(iso_to_unix)
                .unwrap_or(0),
            category: str_at(masthead, "/category/title")
                .unwrap_or("News")
                .to_owned(),
            kind: ArticleKind::News,
            source: "Riot Games".to_owned(),
        },
        author: (!authors.is_empty()).then(|| authors.join(", ")),
        banner_url,
        blocks,
    })
}
