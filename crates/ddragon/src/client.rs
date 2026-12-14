//! Data Dragon JSON client with an on-disk cache.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::de::DeserializeOwned;

use crate::error::{Error, Result};
use crate::fs_util::{validate_relative_name, version_key, write_atomic};
use crate::images::ImageCache;
use crate::model::{ChampionDetail, DataFile};
use crate::static_data::{StaticData, parse};

/// Public Data Dragon host.
pub const DEFAULT_BASE_URL: &str = "https://ddragon.leagueoflegends.com";

const VERSIONS_FILE: &str = "versions.json";
const STATIC_FILES: [&str; 4] = [
    "champion.json",
    "item.json",
    "runesReforged.json",
    "summoner.json",
];

/// Client for Data Dragon JSON files.
///
/// Versioned files never change once published, so a cached copy under
/// `cache_dir/<version>/<locale>/` is used without asking the server again.
/// Only [`DataDragon::versions`] always goes to the network.
#[derive(Debug, Clone)]
pub struct DataDragon {
    http: reqwest::Client,
    base_url: String,
    cache_dir: PathBuf,
    locale: String,
}

impl DataDragon {
    /// Creates a client that caches under `cache_dir` and requests data in
    /// `locale` (e.g. `en_US`).
    pub fn new(cache_dir: PathBuf, locale: String) -> Result<Self> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(60))
            .user_agent(concat!("riftlight/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(Error::Client)?;
        Ok(Self {
            http,
            base_url: DEFAULT_BASE_URL.to_owned(),
            cache_dir,
            locale,
        })
    }

    /// Points the client at another host. Used by tests.
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into().trim_end_matches('/').to_owned();
        self
    }

    /// The locale passed to [`DataDragon::new`].
    pub fn locale(&self) -> &str {
        &self.locale
    }

    /// Creates an image cache for `version` that stores files under
    /// `images_dir` and shares this client's HTTP connection pool.
    pub fn image_cache(&self, images_dir: PathBuf, version: &str) -> ImageCache {
        ImageCache::with_client(
            self.http.clone(),
            self.base_url.clone(),
            images_dir,
            version.to_owned(),
        )
    }

    /// Lists game versions, newest first, without the old `lolpatch_*`
    /// entries.
    ///
    /// On network failure it returns the last saved list, or failing that the
    /// versions found in the cache directory.
    pub async fn versions(&self) -> Result<Vec<String>> {
        let cache_path = self.cache_dir.join(VERSIONS_FILE);
        let url = format!("{}/api/versions.json", self.base_url);
        let fetched = async {
            let bytes = self.fetch(&url).await?;
            let list: Vec<String> = parse(&bytes, "versions.json")?;
            Ok::<_, Error>((bytes, list))
        }
        .await;

        match fetched {
            Ok((bytes, list)) => {
                if let Err(e) = write_atomic(&cache_path, &bytes).await {
                    tracing::warn!(error = %e, "could not cache versions.json");
                }
                Ok(clean_versions(list))
            }
            Err(err) => {
                tracing::warn!(error = %err, "fetching Data Dragon versions failed, using cache");
                if let Ok(bytes) = tokio::fs::read(&cache_path).await
                    && let Ok(list) = parse::<Vec<String>>(&bytes, "versions.json")
                {
                    let list = clean_versions(list);
                    if !list.is_empty() {
                        return Ok(list);
                    }
                }
                let cached = self.cached_versions().await;
                if cached.is_empty() {
                    Err(err)
                } else {
                    Ok(cached)
                }
            }
        }
    }

    /// The newest version from [`DataDragon::versions`].
    pub async fn latest_version(&self) -> Result<String> {
        self.versions()
            .await?
            .into_iter()
            .next()
            .ok_or(Error::NoVersions)
    }

    /// Loads static data for `version`, downloading and caching any file not
    /// already cached.
    ///
    /// If that fails (offline, server error, bad JSON), it loads the newest
    /// version that is fully cached for this locale instead and logs a
    /// warning. Check [`StaticData::version`] for the version you got. When no
    /// cached version exists, the original error is returned.
    pub async fn load(&self, version: &str) -> Result<StaticData> {
        let err = match self.load_version(version, true).await {
            Ok(data) => return Ok(data),
            Err(err) => err,
        };
        tracing::warn!(%version, error = %err, "loading Data Dragon failed, trying cache");
        for cached in self.cached_versions().await {
            if cached == version {
                continue;
            }
            match self.load_version(&cached, false).await {
                Ok(data) => {
                    tracing::info!(version = %cached, "loaded cached Data Dragon version");
                    return Ok(data);
                }
                Err(e) => tracing::debug!(version = %cached, error = %e, "cached version unusable"),
            }
        }
        Err(err)
    }

    /// Loads full data for one champion from `champion/<id>.json`, where `id`
    /// is the string id such as `MonkeyKing`.
    pub async fn champion_detail(&self, version: &str, id: &str) -> Result<ChampionDetail> {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(Error::InvalidName(id.to_owned()));
        }
        let file: DataFile<ChampionDetail> = self
            .get_json(version, &format!("champion/{id}.json"), true)
            .await?;
        let mut data = file.data;
        data.remove(id)
            .or_else(|| data.into_values().next())
            .ok_or_else(|| Error::ChampionNotFound(id.to_owned()))
    }

    async fn load_version(&self, version: &str, network: bool) -> Result<StaticData> {
        let [champion, item, runes, summoner] = STATIC_FILES;
        // `join!`, not `try_join!`: a failed file must not cancel the others
        // in the middle of writing their cache files.
        let (champions, items, rune_trees, spells) = tokio::join!(
            self.get_json(version, champion, network),
            self.get_json(version, item, network),
            self.get_json(version, runes, network),
            self.get_json(version, summoner, network),
        );
        Ok(StaticData::from_parts(
            version.to_owned(),
            champions?,
            items?,
            rune_trees?,
            spells?,
        ))
    }

    /// Reads `<version>/<locale>/<file>` from the cache, or downloads it,
    /// checks that it parses, and caches it. A cached file that no longer
    /// parses is downloaded again when `network` is true.
    async fn get_json<T: DeserializeOwned>(
        &self,
        version: &str,
        file: &str,
        network: bool,
    ) -> Result<T> {
        validate_relative_name(version, false)?;
        validate_relative_name(&self.locale, false)?;
        let path = self.cache_dir.join(version).join(&self.locale).join(file);

        match tokio::fs::read(&path).await {
            Ok(bytes) => match parse(&bytes, file) {
                Ok(value) => return Ok(value),
                Err(e) if network => {
                    tracing::warn!(path = %path.display(), error = %e, "cached file is corrupt, downloading again");
                }
                Err(e) => return Err(e),
            },
            Err(e) if !network => return Err(Error::io(&path, e)),
            Err(_) => {}
        }

        let url = format!(
            "{}/cdn/{version}/data/{}/{file}",
            self.base_url, self.locale
        );
        let bytes = self.fetch(&url).await?;
        let value = parse(&bytes, file)?;
        if let Err(e) = write_atomic(&path, &bytes).await {
            tracing::warn!(path = %path.display(), error = %e, "could not cache Data Dragon file");
        }
        Ok(value)
    }

    async fn fetch(&self, url: &str) -> Result<Vec<u8>> {
        fetch_bytes(&self.http, url).await
    }

    /// Versions with every static file cached for this locale, newest first.
    async fn cached_versions(&self) -> Vec<String> {
        let mut found: Vec<(Vec<u32>, String)> = Vec::new();
        let Ok(mut entries) = tokio::fs::read_dir(&self.cache_dir).await else {
            return Vec::new();
        };
        while let Ok(Some(entry)) = entries.next_entry().await {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let Some(key) = version_key(&name) else {
                continue;
            };
            let dir = entry.path().join(&self.locale);
            if all_files_exist(&dir).await {
                found.push((key, name));
            }
        }
        found.sort_by(|a, b| b.0.cmp(&a.0));
        found.into_iter().map(|(_, name)| name).collect()
    }
}

/// GETs `url` and returns the body of a 2xx response.
pub(crate) async fn fetch_bytes(http: &reqwest::Client, url: &str) -> Result<Vec<u8>> {
    let http_err = |source| Error::Http {
        url: url.to_owned(),
        source,
    };
    let response = http.get(url).send().await.map_err(http_err)?;
    let status = response.status();
    if !status.is_success() {
        return Err(Error::Status {
            url: url.to_owned(),
            status: status.as_u16(),
        });
    }
    let bytes = response.bytes().await.map_err(http_err)?;
    Ok(bytes.to_vec())
}

async fn all_files_exist(dir: &Path) -> bool {
    for file in STATIC_FILES {
        if !tokio::fs::try_exists(dir.join(file)).await.unwrap_or(false) {
            return false;
        }
    }
    true
}

/// Drops entries like `lolpatch_3.7` and sorts newest first.
fn clean_versions(list: Vec<String>) -> Vec<String> {
    let mut keyed: Vec<_> = list
        .into_iter()
        .filter_map(|v| version_key(&v).map(|k| (k, v)))
        .collect();
    keyed.sort_by(|a, b| b.0.cmp(&a.0));
    keyed.into_iter().map(|(_, v)| v).collect()
}
