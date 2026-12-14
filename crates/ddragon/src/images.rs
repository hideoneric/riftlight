//! On-disk cache for Data Dragon images.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::client::{DEFAULT_BASE_URL, fetch_bytes};

/// ARAM Mayhem and Arena augment icon folders on CommunityDragon.
const MAYHEM_ICONS: &str = "/assets/ux/kiwi/augments/icons/";
const ARENA_ICONS: &str = "/assets/ux/cherry/augments/icons/";

/// CommunityDragon's raw file host, for [`ImageKind::CommunityDragon`].
pub const COMMUNITY_DRAGON_URL: &str = "https://raw.communitydragon.org";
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
    /// A file from CommunityDragon's unversioned game assets (augment
    /// icons). The name is the path under `latest/game/`, for example
    /// `assets/ux/cherry/augments/icons/<icon>.png`.
    CommunityDragon,
    /// A file from the League client's UI assets on CommunityDragon
    /// (position icons, ranked crests). The name is the path under
    /// `latest/plugins/`, for example
    /// `rcp-fe-lol-champ-select/global/default/svg/position-top.svg`.
    ClientAsset,
    /// Loading screen art of a champion's base skin, `<Champion.id>_0.jpg`,
    /// served unversioned from `/cdn/img/champion/loading/`.
    ChampionLoading,
    /// Splash art of a champion's base skin, `<Champion.id>_0.jpg`, served
    /// unversioned from `/cdn/img/champion/splash/`.
    ChampionSplash,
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
            Self::CommunityDragon => "cdragon",
            Self::ClientAsset => "cdragon-plugins",
            Self::ChampionLoading => "champion/loading",
            Self::ChampionSplash => "champion/splash",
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
    cdragon_url: String,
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
        // A test server stands in for both hosts.
        let cdragon_url = if base_url == DEFAULT_BASE_URL {
            COMMUNITY_DRAGON_URL.to_owned()
        } else {
            base_url.clone()
        };
        Self {
            http,
            base_url,
            cdragon_url,
            dir,
            version,
            in_flight: Arc::default(),
        }
    }

    /// Points the cache at another host, for Data Dragon and
    /// CommunityDragon files alike. Used by tests.
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into().trim_end_matches('/').to_owned();
        self.cdragon_url = self.base_url.clone();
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
                let mut fetched = fetch_bytes(&self.http, &url).await;
                // ARAM Mayhem reuses many Arena augment icons, which
                // CommunityDragon keeps only in the Arena folder.
                if fetched.is_err()
                    && kind == ImageKind::CommunityDragon
                    && url.contains(MAYHEM_ICONS)
                {
                    let fallback = url.replace(MAYHEM_ICONS, ARENA_ICONS);
                    fetched = fetch_bytes(&self.http, &fallback).await;
                }
                match fetched {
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

    /// Every image already on disk for this version, as `(kind, name,
    /// path)`, so a caller can skip asking for them one by one. Reads
    /// directories: call it from a blocking task. Directories that cannot
    /// be read count as empty.
    pub fn cached_files(&self) -> Vec<(ImageKind, String, PathBuf)> {
        use ImageKind::*;
        let mut found = Vec::new();
        for kind in [
            ChampionSquare,
            Item,
            Spell,
            Passive,
            ProfileIcon,
            Rune,
            CommunityDragon,
            ClientAsset,
            ChampionLoading,
            ChampionSplash,
        ] {
            // The folder `locate` puts this kind's files in.
            let root = match kind {
                CommunityDragon | ClientAsset | Rune => self.dir.join(kind.dir()),
                ChampionLoading | ChampionSplash => self.dir.join(kind.dir().replace('/', "-")),
                _ => self.dir.join(&self.version).join(kind.dir()),
            };
            // These names are paths under the folder.
            let nested = matches!(kind, CommunityDragon | ClientAsset | Rune);
            list_files(&root, "", nested, &mut |name, path| {
                found.push((kind, name, path))
            });
        }
        found
    }

    /// Local path and CDN URL for an image.
    fn locate(&self, kind: ImageKind, name: &str) -> Result<(PathBuf, String)> {
        if kind == ImageKind::CommunityDragon {
            validate_relative_name(name, true)?;
            let path = self.dir.join(kind.dir()).join(name);
            let url = format!("{}/latest/game/{name}", self.cdragon_url);
            return Ok((path, url));
        }
        if kind == ImageKind::ClientAsset {
            validate_relative_name(name, true)?;
            let path = self.dir.join(kind.dir()).join(name);
            let url = format!("{}/latest/plugins/{name}", self.cdragon_url);
            return Ok((path, url));
        }
        if matches!(kind, ImageKind::ChampionLoading | ImageKind::ChampionSplash) {
            validate_relative_name(name, false)?;
            let path = self.dir.join(kind.dir().replace('/', "-")).join(name);
            let url = format!("{}/cdn/img/{}/{name}", self.base_url, kind.dir());
            return Ok((path, url));
        }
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

/// Calls `found` with the name (relative to the first `dir`, `/`-separated)
/// and path of each file in `dir`, and in its subfolders when `nested`.
/// Skips hidden files, such as unfinished downloads.
fn list_files(dir: &Path, prefix: &str, nested: bool, found: &mut impl FnMut(String, PathBuf)) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let name = format!("{prefix}{name}");
        if file_type.is_file() {
            found(name, entry.path());
        } else if nested && file_type.is_dir() {
            list_files(&entry.path(), &format!("{name}/"), true, found);
        }
    }
}
