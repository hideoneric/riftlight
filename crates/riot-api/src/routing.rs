//! Platform and regional routing values.
//!
//! Source: <https://developer.riotgames.com/docs/lol#routing-values> and the
//! routing notes on the match-v5 and account-v1 reference pages (verified
//! November 2026). match-v5 serves NA, BR, LAN and LAS from AMERICAS, KR and
//! JP from ASIA, EUNE, EUW, ME1, TR and RU from EUROPE, and OCE, SG2, TW2 and
//! VN2 from SEA. account-v1 has no SEA cluster; it serves every account from
//! any of AMERICAS, ASIA and EUROPE.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// A League of Legends platform (game server shard).
///
/// Platform-routed endpoints (summoner-v4, league-v4, spectator-v5,
/// champion-mastery-v4) are served from `https://<host>.api.riotgames.com`.
///
/// `Ph2` and `Th2` were merged into `Sg2` on 2025-01-08. The routing page
/// still lists their hosts, but the per-endpoint platform lists in Riot's API
/// reference no longer include them, so [`Platform::host`] sends their
/// platform-routed requests to `sg2`. The variants stay so that settings
/// written before the merge still load.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Platform {
    /// North America.
    Na1,
    /// Europe West.
    Euw1,
    /// Europe Nordic & East.
    Eun1,
    /// Korea.
    Kr,
    /// Japan.
    Jp1,
    /// Brazil.
    Br1,
    /// Latin America North.
    La1,
    /// Latin America South.
    La2,
    /// Oceania.
    Oc1,
    /// Turkey.
    Tr1,
    /// Russia.
    Ru,
    /// Philippines (merged into SG2).
    Ph2,
    /// Singapore, Malaysia and Indonesia (and since 2025 the Philippines and Thailand).
    Sg2,
    /// Thailand (merged into SG2).
    Th2,
    /// Taiwan, Hong Kong and Macao.
    Tw2,
    /// Vietnam.
    Vn2,
    /// Middle East.
    Me1,
}

impl Platform {
    /// Every platform, in the order shown in settings.
    pub const ALL: [Platform; 17] = [
        Platform::Na1,
        Platform::Euw1,
        Platform::Eun1,
        Platform::Kr,
        Platform::Jp1,
        Platform::Br1,
        Platform::La1,
        Platform::La2,
        Platform::Oc1,
        Platform::Tr1,
        Platform::Ru,
        Platform::Ph2,
        Platform::Sg2,
        Platform::Th2,
        Platform::Tw2,
        Platform::Vn2,
        Platform::Me1,
    ];

    /// The platform id as Riot writes it, e.g. `"NA1"`. This is also the
    /// prefix of match ids (`NA1_1234567890`).
    pub fn as_str(self) -> &'static str {
        match self {
            Platform::Na1 => "NA1",
            Platform::Euw1 => "EUW1",
            Platform::Eun1 => "EUN1",
            Platform::Kr => "KR",
            Platform::Jp1 => "JP1",
            Platform::Br1 => "BR1",
            Platform::La1 => "LA1",
            Platform::La2 => "LA2",
            Platform::Oc1 => "OC1",
            Platform::Tr1 => "TR1",
            Platform::Ru => "RU",
            Platform::Ph2 => "PH2",
            Platform::Sg2 => "SG2",
            Platform::Th2 => "TH2",
            Platform::Tw2 => "TW2",
            Platform::Vn2 => "VN2",
            Platform::Me1 => "ME1",
        }
    }

    /// The host label, e.g. `"na1"` for `na1.api.riotgames.com`. `Ph2` and
    /// `Th2` map to `"sg2"`, the shard that now serves them.
    pub fn host(self) -> &'static str {
        match self {
            Platform::Na1 => "na1",
            Platform::Euw1 => "euw1",
            Platform::Eun1 => "eun1",
            Platform::Kr => "kr",
            Platform::Jp1 => "jp1",
            Platform::Br1 => "br1",
            Platform::La1 => "la1",
            Platform::La2 => "la2",
            Platform::Oc1 => "oc1",
            Platform::Tr1 => "tr1",
            Platform::Ru => "ru",
            Platform::Ph2 => "sg2",
            Platform::Sg2 => "sg2",
            Platform::Th2 => "sg2",
            Platform::Tw2 => "tw2",
            Platform::Vn2 => "vn2",
            Platform::Me1 => "me1",
        }
    }

    /// The regional cluster that serves match-v5 for this platform.
    pub fn region(self) -> Region {
        match self {
            Platform::Na1 | Platform::Br1 | Platform::La1 | Platform::La2 => Region::Americas,
            Platform::Kr | Platform::Jp1 => Region::Asia,
            Platform::Euw1 | Platform::Eun1 | Platform::Tr1 | Platform::Ru | Platform::Me1 => {
                Region::Europe
            }
            Platform::Oc1
            | Platform::Ph2
            | Platform::Sg2
            | Platform::Th2
            | Platform::Tw2
            | Platform::Vn2 => Region::Sea,
        }
    }

    /// The cluster to use for account-v1. Account data is global, but there
    /// is no SEA cluster, so SEA platforms use the nearest one, ASIA.
    pub fn account_region(self) -> Region {
        match self.region() {
            Region::Sea => Region::Asia,
            other => other,
        }
    }
}

impl fmt::Display for Platform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Returned when a string does not name a known platform.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown platform {0:?}")]
pub struct ParsePlatformError(pub String);

impl FromStr for Platform {
    type Err = ParsePlatformError;

    /// Accepts platform ids case-insensitively (`"NA1"`, `"euw1"`).
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let trimmed = s.trim();
        Platform::ALL
            .into_iter()
            .find(|p| p.as_str().eq_ignore_ascii_case(trimmed))
            .ok_or_else(|| ParsePlatformError(s.to_owned()))
    }
}

/// A regional routing cluster.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Region {
    /// `americas.api.riotgames.com`
    Americas,
    /// `europe.api.riotgames.com`
    Europe,
    /// `asia.api.riotgames.com`
    Asia,
    /// `sea.api.riotgames.com` (match-v5 only, not account-v1).
    Sea,
}

impl Region {
    /// The host label, e.g. `"americas"`.
    pub fn host(self) -> &'static str {
        match self {
            Region::Americas => "americas",
            Region::Europe => "europe",
            Region::Asia => "asia",
            Region::Sea => "sea",
        }
    }
}

impl fmt::Display for Region {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.host())
    }
}

/// The host a request is sent to: a platform or a regional cluster.
///
/// Riot applies rate limits per routing value, so the host label doubles as
/// the application rate limit key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Route {
    /// A platform host such as `na1`.
    Platform(Platform),
    /// A regional host such as `americas`.
    Region(Region),
}

impl Route {
    /// The host label, e.g. `"na1"` or `"europe"`.
    pub fn host(self) -> &'static str {
        match self {
            Route::Platform(p) => p.host(),
            Route::Region(r) => r.host(),
        }
    }

    /// The production base URL, e.g. `https://na1.api.riotgames.com`.
    pub fn base_url(self) -> String {
        format!("https://{}.api.riotgames.com", self.host())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_regions_follow_riot_table() {
        use Platform::*;
        let expected = [
            (Na1, Region::Americas),
            (Br1, Region::Americas),
            (La1, Region::Americas),
            (La2, Region::Americas),
            (Kr, Region::Asia),
            (Jp1, Region::Asia),
            (Euw1, Region::Europe),
            (Eun1, Region::Europe),
            (Tr1, Region::Europe),
            (Ru, Region::Europe),
            (Me1, Region::Europe),
            (Oc1, Region::Sea),
            (Ph2, Region::Sea),
            (Sg2, Region::Sea),
            (Th2, Region::Sea),
            (Tw2, Region::Sea),
            (Vn2, Region::Sea),
        ];
        assert_eq!(expected.len(), Platform::ALL.len());
        for (platform, region) in expected {
            assert_eq!(platform.region(), region, "{platform}");
        }
    }

    #[test]
    fn account_region_never_uses_sea() {
        for p in Platform::ALL {
            assert_ne!(p.account_region(), Region::Sea, "{p}");
        }
        assert_eq!(Platform::Oc1.account_region(), Region::Asia);
        assert_eq!(Platform::Vn2.account_region(), Region::Asia);
        assert_eq!(Platform::Me1.account_region(), Region::Europe);
        assert_eq!(Platform::Na1.account_region(), Region::Americas);
    }

    #[test]
    fn hosts_and_base_urls() {
        assert_eq!(
            Route::Platform(Platform::Euw1).base_url(),
            "https://euw1.api.riotgames.com"
        );
        assert_eq!(Route::Platform(Platform::Kr).host(), "kr");
        assert_eq!(
            Route::Region(Region::Sea).base_url(),
            "https://sea.api.riotgames.com"
        );
        for p in Platform::ALL {
            match p {
                Platform::Ph2 | Platform::Th2 => assert_eq!(p.host(), "sg2"),
                _ => assert_eq!(p.host(), p.as_str().to_ascii_lowercase()),
            }
        }
    }

    #[test]
    fn parse_and_serde_round_trip() {
        assert_eq!("na1".parse::<Platform>(), Ok(Platform::Na1));
        assert_eq!(" EUW1 ".parse::<Platform>(), Ok(Platform::Euw1));
        assert!("EUW".parse::<Platform>().is_err());
        for p in Platform::ALL {
            let json = serde_json::to_string(&p).expect("serialize");
            assert_eq!(json, format!("\"{}\"", p.as_str()));
            let back: Platform = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(back, p);
        }
        assert_eq!(
            serde_json::to_string(&Region::Americas).expect("serialize"),
            "\"AMERICAS\""
        );
    }
}
