//! On-disk cache for Data Dragon images.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::client::{DEFAULT_BASE_URL, fetch_bytes};
use crate::error::{Error, Result};
use crate::fs_util::{validate_relative_name, write_atomic};

/// The kinds of image Data Dragon serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImageKind {
    /// Champion square, `img/champion/<Champion.image.full>`.
    ChampionSquare,
    /// Item icon, `img/item/<Item.image.full>`.
    Item,
    /// Summoner spell or champion ability icon, `img/spell/<image.full>`.
    Spell,
    /// Champion passive icon, `img/passive/<Passive.image.full>`.
    Passive,
    /// Profile icon, `img/profileicon/<id>.png`.
    ProfileIcon,
    /// Rune or stat shard icon. The name is the `icon` path from
    /// `runesReforged.json`, served unversioned from `/cdn/img/`.
    Rune,
}

impl ImageKind {
    /// Directory name used both in the CDN URL and in the local cache.
    fn dir(self) -> &'static str {
        match self {
            Self::ChampionSquare => "champion",
            Self::Item => "item",
            Self::Spell => "spell",
            Self::Passive => "passive",
            Self::ProfileIcon => "profileicon",
            Self::Rune => "rune",
        }
    }
}

/// Downloads Data Dragon images once and returns their local paths.
///
/// Versioned images are stored at `<dir>/<version>/<kind>/<name>` and rune
/// icons at `<dir>/rune/<icon path>`. Cloning is cheap and clones share the
/// list of in-flight downloads, so concurrent calls for the same file make
/// one request.
#[derive(Debug, Clone)]
pub struct ImageCache {
    http: reqwest::Client,
    base_url: String,
    dir: PathBuf,
    version: String,
    in_flight: Arc<Mutex<HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>>>,
}

impl ImageCache {
    /// Creates a cache for `version` that stores files under `dir`.
    ///
    /// [`crate::DataDragon::image_cache`] does the same while reusing the
    /// Data Dragon client's connection pool.
    pub fn new(dir: PathBuf, version: String) -> Result<Self> {
        let http = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(10))
            .timeout(std::time::Duration::from_secs(60))
            .user_agent(concat!("riftlight/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(Error::Client)?;
        Ok(Self::with_client(
            http,
            DEFAULT_BASE_URL.to_owned(),
            dir,
            version,
        ))
    }

    pub(crate) fn with_client(
        http: reqwest::Client,
        base_url: String,
        dir: PathBuf,
        version: String,
    ) -> Self {
        Self {
            http,
            base_url,
            dir,
            version,
            in_flight: Arc::default(),
        }
    }

    /// Points the cache at another host. Used by tests.
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into().trim_end_matches('/').to_owned();
        self
    }

    /// The game version used for versioned images.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Returns the local path of the image, downloading it first if needed.
    ///
    /// `name` is the file name from the JSON (`image.full`, e.g. `Ahri.png`
    /// or `4567.png` for profile icon 4567), or for [`ImageKind::Rune`] the
    /// `icon` path. Names containing `..`, absolute paths or backslashes are
    /// rejected.
    pub async fn ensure(&self, kind: ImageKind, name: &str) -> Result<PathBuf> {
        let (path, url) = self.locate(kind, name)?;
        if tokio::fs::try_exists(&path).await.unwrap_or(false) {
            return Ok(path);
        }

        let lock = {
            let mut map = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
            map.entry(path.clone()).or_default().clone()
        };
        let result = {
            let _guard = lock.lock().await;
            // Another task may have finished the download while we waited.
            if tokio::fs::try_exists(&path).await.unwrap_or(false) {
                Ok(())
            } else {
                tracing::debug!(%url, "downloading image");
                match fetch_bytes(&self.http, &url).await {
                    Ok(bytes) => write_atomic(&path, &bytes).await,
                    Err(e) => Err(e),
                }
            }
        };
        {
            let mut map = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
            if map.get(&path).is_some_and(|l| Arc::ptr_eq(l, &lock)) {
                map.remove(&path);
            }
        }
        result.map(|()| path)
    }

    /// Returns the local path for an image without downloading it, or
    /// `None` if it is not cached.
    pub async fn cached(&self, kind: ImageKind, name: &str) -> Option<PathBuf> {
        let (path, _) = self.locate(kind, name).ok()?;
        tokio::fs::try_exists(&path)
            .await
            .unwrap_or(false)
            .then_some(path)
    }

    /// Local path and CDN URL for an image.
    fn locate(&self, kind: ImageKind, name: &str) -> Result<(PathBuf, String)> {
        if kind == ImageKind::Rune {
            validate_relative_name(name, true)?;
            let path = self.dir.join(kind.dir()).join(name);
            let url = format!("{}/cdn/img/{name}", self.base_url);
            return Ok((path, url));
        }
        validate_relative_name(name, false)?;
        validate_relative_name(&self.version, false)?;
        let path = self.dir.join(&self.version).join(kind.dir()).join(name);
        let url = format!(
            "{}/cdn/{}/img/{}/{name}",
            self.base_url,
            self.version,
            kind.dir()
        );
        Ok((path, url))
    }
}
