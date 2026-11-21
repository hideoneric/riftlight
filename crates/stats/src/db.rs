//! SQLite store: schema, ingest and aggregation queries.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use parking_lot::{Mutex, RwLock};
use rl_riot_api::dto::{MatchDto, TimelineDto};
use rusqlite::{Connection, OptionalExtension, params};

use crate::aggregate::{PlayerRow, aggregate_rows, build_from, tier_entries};
use crate::classify::ItemClassifier;
use crate::error::{Error, Result};
use crate::ingest::{MatchFacts, match_facts};
use crate::model::{
    Build, ChampionAggregate, ChampionStats, Matchup, Role, RunePage, Skill, TierEntry, ratio,
};

/// Schema migrations; `PRAGMA user_version` is the number applied.
const MIGRATIONS: &[&str] = &[r"
CREATE TABLE matches (
    match_id     TEXT PRIMARY KEY NOT NULL,
    patch        TEXT NOT NULL,
    queue_id     INTEGER NOT NULL,
    game_start   INTEGER NOT NULL,  -- epoch ms
    duration     INTEGER NOT NULL,  -- seconds
    counted      INTEGER NOT NULL,  -- 0 for remakes and other maps
    has_timeline INTEGER NOT NULL
);
CREATE INDEX matches_patch ON matches (patch, game_start);

-- One row per player with a role. Lists are comma separated ids; skills
-- are letters (QWER). Timeline columns are NULL without a timeline.
CREATE TABLE participants (
    match_id       TEXT NOT NULL REFERENCES matches (match_id) ON DELETE CASCADE,
    participant_id INTEGER NOT NULL,
    puuid          TEXT NOT NULL,
    patch          TEXT NOT NULL,
    champion_id    INTEGER NOT NULL,
    role           TEXT NOT NULL,
    team_id        INTEGER NOT NULL,
    win            INTEGER NOT NULL,
    spell1         INTEGER NOT NULL,
    spell2         INTEGER NOT NULL,
    primary_style  INTEGER,
    sub_style      INTEGER,
    perks          TEXT,  -- 4 primary, 2 secondary, offense, flex, defense
    starting_items TEXT,
    items          TEXT,
    skills         TEXT,
    PRIMARY KEY (match_id, participant_id)
);
CREATE INDEX participants_lookup ON participants (patch, role, champion_id);

CREATE TABLE bans (
    match_id    TEXT NOT NULL REFERENCES matches (match_id) ON DELETE CASCADE,
    patch       TEXT NOT NULL,
    champion_id INTEGER NOT NULL,
    PRIMARY KEY (match_id, champion_id)
);
CREATE INDEX bans_patch ON bans (patch, champion_id);

-- Crawl cursor: when each seed player's match list was last walked.
CREATE TABLE crawled_players (
    puuid      TEXT PRIMARY KEY NOT NULL,
    crawled_at INTEGER NOT NULL  -- epoch seconds
);
"];

/// Thresholds for aggregation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatsConfig {
    /// A champion needs this many games in a role and patch before
    /// [`StatsDb::best_build`] returns a computed build.
    pub min_build_games: u32,
    /// A champion needs this many games in a role and patch to appear in
    /// the tier list.
    pub min_tier_games: u32,
}

impl Default for StatsConfig {
    fn default() -> Self {
        StatsConfig {
            min_build_games: 5,
            min_tier_games: 20,
        }
    }
}

/// What [`StatsDb::ingest_match`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IngestOutcome {
    /// The match was new and is now stored.
    Inserted,
    /// The match was stored without a timeline and has been replaced by the
    /// version with one.
    TimelineAdded,
    /// The match was already stored; nothing changed.
    AlreadyStored,
    /// The match has no id and was not stored.
    Invalid,
}

/// The local match database.
///
/// The connection sits behind a mutex, so one `StatsDb` can be shared
/// across threads in an `Arc`. Queries are short; callers on an async
/// runtime may call them directly or from `spawn_blocking` for big
/// aggregations.
pub struct StatsDb {
    conn: Mutex<Connection>,
    classifier: RwLock<Option<Arc<dyn ItemClassifier>>>,
    config: RwLock<StatsConfig>,
}

impl std::fmt::Debug for StatsDb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StatsDb")
            .field("config", &*self.config.read())
            .field("has_classifier", &self.classifier.read().is_some())
            .finish_non_exhaustive()
    }
}

impl StatsDb {
    /// Opens (or creates) the database at `path`, creating parent
    /// directories, enabling WAL mode and applying migrations.
    pub fn open(path: &Path) -> Result<StatsDb> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|source| Error::Io {
                path: parent.to_owned(),
                source,
            })?;
        }
        let conn = Connection::open(path)?;
        // `journal_mode` returns the resulting mode as a row.
        let mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
        if !mode.eq_ignore_ascii_case("wal") {
            tracing::warn!(mode, "stats database is not in WAL mode");
        }
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        Self::init(conn)
    }

    /// Opens a private in-memory database (for tests and previews).
    pub fn open_in_memory() -> Result<StatsDb> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<StatsDb> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        migrate(&mut conn)?;
        Ok(StatsDb {
            conn: Mutex::new(conn),
            classifier: RwLock::new(None),
            config: RwLock::new(StatsConfig::default()),
        })
    }

    /// Sets the item classifier used for core items, boots and situational
    /// items. Without one those lists stay empty. Pass Data Dragon's
    /// `StaticData` once it is loaded.
    pub fn set_item_classifier(&self, classifier: Arc<dyn ItemClassifier>) {
        *self.classifier.write() = Some(classifier);
    }

    /// Replaces the aggregation thresholds.
    pub fn set_config(&self, config: StatsConfig) {
        *self.config.write() = config;
    }

    /// The current aggregation thresholds.
    pub fn config(&self) -> StatsConfig {
        *self.config.read()
    }

    /// Stores a match and, when given, facts from its timeline.
    ///
    /// Idempotent by match id: ingesting a stored match again does nothing,
    /// except that a match stored without a timeline is replaced when a
    /// timeline is supplied. Players without a `teamPosition` are skipped.
    /// Remakes (under 5 minutes) and games off Summoner's Rift are remembered
    /// but contribute no rows.
    pub fn ingest_match(
        &self,
        m: &MatchDto,
        timeline: Option<&TimelineDto>,
    ) -> Result<IngestOutcome> {
        let match_id = &m.metadata.match_id;
        if match_id.is_empty() {
            tracing::warn!("ignoring match without an id");
            return Ok(IngestOutcome::Invalid);
        }
        if let Some(t) = timeline
            && t.metadata.match_id != *match_id
        {
            return Err(Error::TimelineMismatch {
                match_id: match_id.clone(),
                timeline_id: t.metadata.match_id.clone(),
            });
        }
        let facts = match_facts(m, timeline);

        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        let stored: Option<bool> = tx
            .query_row(
                "SELECT has_timeline FROM matches WHERE match_id = ?1",
                [match_id],
                |r| r.get(0),
            )
            .optional()?;
        let outcome = match stored {
            Some(true) => return Ok(IngestOutcome::AlreadyStored),
            Some(false) if !facts.has_timeline => return Ok(IngestOutcome::AlreadyStored),
            Some(false) => {
                for table in ["participants", "bans", "matches"] {
                    tx.execute(
                        &format!("DELETE FROM {table} WHERE match_id = ?1"),
                        [match_id],
                    )?;
                }
                IngestOutcome::TimelineAdded
            }
            None => IngestOutcome::Inserted,
        };
        insert_facts(&tx, &facts)?;
        tx.commit()?;
        tracing::debug!(
            match_id,
            ?outcome,
            players = facts.participants.len(),
            "ingested match"
        );
        Ok(outcome)
    }

    /// True when the match is stored (with or without a timeline).
    pub fn has_match(&self, match_id: &str) -> Result<bool> {
        let conn = self.conn.lock();
        Ok(conn
            .query_row(
                "SELECT 1 FROM matches WHERE match_id = ?1",
                [match_id],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    /// The stored match's patch and whether its timeline is stored, or
    /// `None` when the match is not stored.
    pub fn match_state(&self, match_id: &str) -> Result<Option<(String, bool)>> {
        let conn = self.conn.lock();
        Ok(conn
            .query_row(
                "SELECT patch, has_timeline FROM matches WHERE match_id = ?1",
                [match_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }

    /// Number of stored matches that count toward statistics, optionally
    /// for one patch.
    pub fn match_count(&self, patch: Option<&str>) -> Result<u32> {
        let conn = self.conn.lock();
        Ok(conn.query_row(
            "SELECT COUNT(*) FROM matches WHERE counted = 1 AND (?1 IS NULL OR patch = ?1)",
            [patch],
            |r| r.get(0),
        )?)
    }

    /// The patch of the most recently started counted match.
    pub fn latest_patch(&self) -> Result<Option<String>> {
        let conn = self.conn.lock();
        Ok(conn
            .query_row(
                "SELECT patch FROM matches WHERE counted = 1 ORDER BY game_start DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Start (epoch ms) of the earliest stored match of `patch`.
    pub fn patch_start(&self, patch: &str) -> Result<Option<i64>> {
        let conn = self.conn.lock();
        Ok(conn.query_row(
            "SELECT MIN(game_start) FROM matches WHERE patch = ?1",
            [patch],
            |r| r.get(0),
        )?)
    }

    /// Games, wins, pick and ban rate of a champion in a role, or `None`
    /// when it has no games there.
    pub fn champion_stats(
        &self,
        champion_id: i64,
        role: Role,
        patch: &str,
    ) -> Result<Option<ChampionStats>> {
        let conn = self.conn.lock();
        let (games, wins): (u32, u32) = conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(win), 0) FROM participants
             WHERE patch = ?1 AND role = ?2 AND champion_id = ?3",
            params![patch, role.as_str(), champion_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if games == 0 {
            return Ok(None);
        }
        let totals = Totals::load(&conn, patch, role)?;
        let bans: u32 = conn.query_row(
            "SELECT COUNT(*) FROM bans WHERE patch = ?1 AND champion_id = ?2",
            params![patch, champion_id],
            |r| r.get(0),
        )?;
        Ok(Some(totals.stats(champion_id, role, games, wins, bans)))
    }

    /// Every aggregate for a champion in a role and patch, or `None` when it
    /// has no games there.
    pub fn aggregate(
        &self,
        champion_id: i64,
        role: Role,
        patch: &str,
    ) -> Result<Option<ChampionAggregate>> {
        let Some(stats) = self.champion_stats(champion_id, role, patch)? else {
            return Ok(None);
        };
        let rows = self.player_rows(champion_id, role, patch)?;
        let classifier = self.classifier.read().clone();
        Ok(Some(aggregate_rows(
            patch,
            stats,
            &rows,
            classifier.as_deref(),
        )))
    }

    /// The most played rune page, spells, items and skill order of a
    /// champion in a role, or `None` below [`StatsConfig::min_build_games`].
    /// `games` and `win_rate` are the champion's totals in the role.
    pub fn best_build(&self, champion_id: i64, role: Role, patch: &str) -> Result<Option<Build>> {
        let min_games = self.config().min_build_games.max(1);
        Ok(self
            .aggregate(champion_id, role, patch)?
            .filter(|agg| agg.stats.games >= min_games)
            .map(|agg| build_from(&agg)))
    }

    /// The tier list of a role, best first. See [`crate::tier_score`] for
    /// the score and [`crate::TIER_PERCENTILES`] for the grades.
    pub fn tier_list(&self, role: Role, patch: &str) -> Result<Vec<TierEntry>> {
        let conn = self.conn.lock();
        let totals = Totals::load(&conn, patch, role)?;
        let mut bans = HashMap::new();
        let mut stmt = conn.prepare_cached(
            "SELECT champion_id, COUNT(*) FROM bans WHERE patch = ?1 GROUP BY champion_id",
        )?;
        for row in stmt.query_map([patch], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, u32>(1)?)))? {
            let (champion, count) = row?;
            bans.insert(champion, count);
        }
        let mut stmt = conn.prepare_cached(
            "SELECT champion_id, COUNT(*), SUM(win) FROM participants
             WHERE patch = ?1 AND role = ?2 GROUP BY champion_id",
        )?;
        let stats = stmt
            .query_map(params![patch, role.as_str()], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, u32>(1)?,
                    r.get::<_, u32>(2)?,
                ))
            })?
            .map(|row| {
                row.map(|(champion, games, wins)| {
                    let banned = bans.get(&champion).copied().unwrap_or(0);
                    totals.stats(champion, role, games, wins, banned)
                })
            })
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(tier_entries(stats, self.config().min_tier_games))
    }

    /// Results against each opposing champion in the same role, most
    /// played first.
    pub fn matchups(&self, champion_id: i64, role: Role, patch: &str) -> Result<Vec<Matchup>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare_cached(
            "SELECT o.champion_id, COUNT(*), SUM(p.win)
             FROM participants p
             JOIN participants o
               ON o.match_id = p.match_id AND o.role = p.role AND o.team_id <> p.team_id
             WHERE p.patch = ?1 AND p.role = ?2 AND p.champion_id = ?3
             GROUP BY o.champion_id
             ORDER BY COUNT(*) DESC, o.champion_id",
        )?;
        let rows = stmt.query_map(params![patch, role.as_str(), champion_id], |r| {
            let games: u32 = r.get(1)?;
            let wins: u32 = r.get(2)?;
            Ok(Matchup {
                opponent_champion_id: r.get(0)?,
                games,
                wins,
                win_rate: ratio(wins, games),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// When a seed player's match list was last crawled (epoch seconds).
    pub(crate) fn player_crawled_at(&self, puuid: &str) -> Result<Option<i64>> {
        let conn = self.conn.lock();
        Ok(conn
            .query_row(
                "SELECT crawled_at FROM crawled_players WHERE puuid = ?1",
                [puuid],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Records that a seed player's match list was crawled at `at` (epoch seconds).
    pub(crate) fn mark_player_crawled(&self, puuid: &str, at: i64) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO crawled_players (puuid, crawled_at) VALUES (?1, ?2)
             ON CONFLICT (puuid) DO UPDATE SET crawled_at = excluded.crawled_at",
            params![puuid, at],
        )?;
        Ok(())
    }

    fn player_rows(&self, champion_id: i64, role: Role, patch: &str) -> Result<Vec<PlayerRow>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare_cached(
            "SELECT win, spell1, spell2, primary_style, sub_style, perks,
                    starting_items, items, skills
             FROM participants WHERE patch = ?1 AND role = ?2 AND champion_id = ?3",
        )?;
        let rows = stmt.query_map(params![patch, role.as_str(), champion_id], |r| {
            let primary: Option<i64> = r.get(3)?;
            let sub: Option<i64> = r.get(4)?;
            let perks: Option<String> = r.get(5)?;
            Ok(PlayerRow {
                win: r.get(0)?,
                spells: [r.get(1)?, r.get(2)?],
                runes: decode_page(primary, sub, perks.as_deref()),
                starting_items: r.get::<_, Option<String>>(6)?.map(|s| decode_ids(&s)),
                items: r.get::<_, Option<String>>(7)?.map(|s| decode_ids(&s)),
                skills: r.get::<_, Option<String>>(8)?.map(|s| decode_skills(&s)),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

/// Denominators for pick and ban rates of one role and patch.
struct Totals {
    role_matches: u32,
    matches: u32,
}

impl Totals {
    fn load(conn: &Connection, patch: &str, role: Role) -> rusqlite::Result<Totals> {
        let role_matches = conn.query_row(
            "SELECT COUNT(DISTINCT match_id) FROM participants WHERE patch = ?1 AND role = ?2",
            params![patch, role.as_str()],
            |r| r.get(0),
        )?;
        let matches = conn.query_row(
            "SELECT COUNT(*) FROM matches WHERE patch = ?1 AND counted = 1",
            [patch],
            |r| r.get(0),
        )?;
        Ok(Totals {
            role_matches,
            matches,
        })
    }

    fn stats(
        &self,
        champion_id: i64,
        role: Role,
        games: u32,
        wins: u32,
        bans: u32,
    ) -> ChampionStats {
        ChampionStats {
            champion_id,
            role,
            games,
            wins,
            win_rate: ratio(wins, games),
            pick_rate: ratio(games, self.role_matches.saturating_mul(2)),
            ban_rate: ratio(bans, self.matches),
        }
    }
}

fn migrate(conn: &mut Connection) -> Result<()> {
    let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let supported = i64::try_from(MIGRATIONS.len()).unwrap_or(i64::MAX);
    if version > supported {
        return Err(Error::SchemaTooNew {
            found: version,
            supported,
        });
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(version.max(0) as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", index as i64 + 1)?;
        tx.commit()?;
        tracing::info!(version = index + 1, "migrated stats database");
    }
    Ok(())
}

fn insert_facts(tx: &rusqlite::Transaction<'_>, facts: &MatchFacts) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO matches (match_id, patch, queue_id, game_start, duration, counted, has_timeline)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            facts.match_id,
            facts.patch,
            facts.queue_id,
            facts.game_start,
            facts.duration,
            facts.counted,
            facts.has_timeline
        ],
    )?;
    let mut player = tx.prepare_cached(
        "INSERT OR IGNORE INTO participants (match_id, participant_id, puuid, patch, champion_id,
             role, team_id, win, spell1, spell2, primary_style, sub_style, perks,
             starting_items, items, skills)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
    )?;
    for p in &facts.participants {
        let timeline = p.timeline.as_ref();
        player.execute(params![
            facts.match_id,
            p.participant_id,
            p.puuid,
            facts.patch,
            p.champion_id,
            p.role.as_str(),
            p.team_id,
            p.win,
            p.spells[0],
            p.spells[1],
            p.runes.map(|r| r.primary_style),
            p.runes.map(|r| r.sub_style),
            p.runes.map(|r| encode_ids(&r.perks)),
            timeline.map(|t| encode_ids(&t.starting_items)),
            timeline.map(|t| encode_ids(&t.items)),
            timeline.map(|t| t.skills.iter().map(|s| s.as_char()).collect::<String>()),
        ])?;
    }
    let mut ban = tx.prepare_cached(
        "INSERT OR IGNORE INTO bans (match_id, patch, champion_id) VALUES (?1, ?2, ?3)",
    )?;
    for champion in &facts.bans {
        ban.execute(params![facts.match_id, facts.patch, champion])?;
    }
    Ok(())
}

fn encode_ids(ids: &[i64]) -> String {
    ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
}

fn decode_ids(text: &str) -> Vec<i64> {
    text.split(',')
        .filter_map(|s| s.trim().parse().ok())
        .collect()
}

fn decode_skills(text: &str) -> Vec<Skill> {
    text.chars().filter_map(Skill::from_char).collect()
}

fn decode_page(primary: Option<i64>, sub: Option<i64>, perks: Option<&str>) -> Option<RunePage> {
    let perks: [i64; 9] = decode_ids(perks?).try_into().ok()?;
    Some(RunePage {
        primary_style: primary?,
        sub_style: sub?,
        perks,
    })
}
