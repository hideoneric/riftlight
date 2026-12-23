//! Fetches content and caches it.
//!
//! Text responses are kept in memory: Blitz.gg and CommunityDragon data for
//! two hours, Riot's news list for 15 minutes, articles for an hour.
//! Failures are not cached. Images go to `<images dir>/content/` and are
//! downloaded once; only HTTPS URLs on the hosts in [`IMAGE_HOSTS`] are
//! fetched. Images wider than [`MAX_IMAGE_WIDTH`] are scaled down once on
//! disk, because the UI decodes every image at full size. Thumbnails
//! ([`ContentClient::thumbnail`]) are scaled copies made once next to the
//! full image.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::parse::{self, CDRAGON_GAME_DATA, MayhemTexts, RIOT_SITE};
use super::{AugmentMode, ContentRequest, ContentResponse};

/// Blitz.gg's static JSON host (augment names, patch list).
pub const BLITZ_STATIC: &str = "https://utils.iesdev.com/static/json/lol";
/// Blitz.gg's CDN for League Classic masteries and runes.
pub const BLITZ_CDN: &str = "https://blitz-cdn-plain.blitz.gg/blitz/lol/league-classic";

/// Riot's static data (item names).
const DATA_DRAGON: &str = "https://ddragon.leagueoflegends.com";

/// Hosts images may come from.
pub const IMAGE_HOSTS: [&str; 4] = [
    "raw.communitydragon.org",
    "cmsassets.rgpub.io",
    "ddragon.leagueoflegends.com",
    "i.ytimg.com",
];

/// Widest an image is drawn: the page's maximum width (1056 px) at a
/// display scale of two. Riot's articles sometimes embed images 7000 px
/// wide, which take over 100 MB once decoded.
pub const MAX_IMAGE_WIDTH: u32 = 2112;

const KIWI_ICONS: &str = "/ux/kiwi/augments/icons/";
const CHERRY_ICONS: &str = "/ux/cherry/augments/icons/";

const DATA_TTL: Duration = Duration::from_secs(2 * 60 * 60);
const NEWS_TTL: Duration = Duration::from_secs(15 * 60);
const ARTICLE_TTL: Duration = Duration::from_secs(60 * 60);

const USER_AGENT: &str = concat!("Riftlight/", env!("CARGO_PKG_VERSION"));

/// Response texts by URL, with the time they were fetched.
type TextCache = HashMap<String, (Instant, Arc<str>)>;

/// Fetches and caches content. Cloning is cheap; clones share the cache.
#[derive(Debug, Clone)]
pub struct ContentClient {
    http: reqwest::Client,
    cache: Arc<Mutex<TextCache>>,
    images_dir: PathBuf,
    blitz_api: String,
}

/// File name an image URL is stored under: a stable hash of the URL plus
/// its extension.
pub fn image_file_name(url: &str) -> String {
    // FNV-1a, stable across Rust versions so cached files stay valid.
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in url.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let ext = path
        .rsplit('/')
        .next()
        .and_then(|f| f.rsplit_once('.'))
        .map(|(_, e)| e.to_ascii_lowercase())
        .filter(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif"))
        .unwrap_or_else(|| "png".to_owned());
    format!("{hash:016x}.{ext}")
}

/// Whether an image URL may be downloaded.
pub fn image_allowed(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    IMAGE_HOSTS.contains(&host)
}

/// Riot's locale path segment for a settings locale (`en_US` to `en-us`).
pub fn riot_locale(locale: &str) -> String {
    let l = locale.trim().replace('_', "-").to_ascii_lowercase();
    if l.len() == 5 && l.as_bytes()[2] == b'-' {
        l
    } else {
        "en-us".to_owned()
    }
}

impl ContentClient {
    /// Creates a client. `images_dir` is the app's image cache folder;
    /// `blitz_api` is the Blitz.gg data API base URL.
    pub fn new(images_dir: PathBuf, blitz_api: &str) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| format!("Could not start the HTTP client: {e}"))?;
        Ok(ContentClient {
            http,
            cache: Arc::default(),
            images_dir: images_dir.join("content"),
            blitz_api: blitz_api.trim_end_matches('/').to_owned(),
        })
    }

    /// The Blitz.gg data API base URL in use.
    pub fn blitz_api(&self) -> &str {
        &self.blitz_api
    }

    /// Answers one request. Never fails: errors become the `Err` side of
    /// the response.
    pub async fn load(&self, request: ContentRequest, locale: &str) -> ContentResponse {
        match request {
            ContentRequest::ClassicChampions => ContentResponse::ClassicChampions(
                self.text(
                    &format!("{CDRAGON_GAME_DATA}/v1/champion-summary.json"),
                    DATA_TTL,
                )
                .await
                .and_then(|t| parse::classic_champions(&t))
                .map(Arc::new),
            ),
            ContentRequest::ClassicMasteries => ContentResponse::ClassicMasteries(
                self.classic("masteries")
                    .await
                    .and_then(|t| parse::classic_masteries(&t).map(Arc::new)),
            ),
            ContentRequest::ClassicRunes => {
                ContentResponse::ClassicRunes(self.classic_runes().await.map(Arc::new))
            }
            ContentRequest::Augments(mode) => {
                ContentResponse::Augments(mode, self.augments(mode).await.map(Arc::new))
            }
            ContentRequest::CardNames(mode) => {
                ContentResponse::CardNames(mode, self.card_names(mode, locale).await.map(Arc::new))
            }
            ContentRequest::MayhemUpdate => {
                ContentResponse::MayhemUpdate(self.mayhem_update().await.map(Arc::new))
            }
            ContentRequest::Articles => {
                let url = format!("{RIOT_SITE}/{}/news/", riot_locale(locale));
                ContentResponse::Articles(
                    self.text(&url, NEWS_TTL)
                        .await
                        .and_then(|t| parse::riot_news(&t))
                        .map(Arc::new),
                )
            }
            ContentRequest::Article { url } => {
                let result = if url.starts_with(&format!("{RIOT_SITE}/")) {
                    self.text(&url, ARTICLE_TTL)
                        .await
                        .and_then(|t| parse::riot_article(&t, &url))
                        .map(Arc::new)
                } else {
                    Err("Only articles from Riot's site can be opened.".to_owned())
                };
                ContentResponse::Article { url, result }
            }
            ContentRequest::Image { url } => {
                let path = self.image(&url).await;
                ContentResponse::Image { url, path }
            }
            ContentRequest::Thumbnail { url, width, height } => {
                let path = self.thumbnail(&url, width, height).await;
                ContentResponse::Thumbnail {
                    url,
                    width,
                    height,
                    path,
                }
            }
        }
    }

    /// Current patch, previous patch and full version, from Blitz.gg's
    /// version list (the files below exist for these patches).
    async fn patches(&self) -> Result<(String, String, String), String> {
        let text = self
            .text(&format!("{BLITZ_STATIC}/riot/versions"), DATA_TTL)
            .await?;
        parse::patches(&text)
    }

    async fn classic(&self, file: &str) -> Result<Arc<str>, String> {
        let (_, _, full) = self.patches().await?;
        self.text(
            &format!("{BLITZ_CDN}/{file}.json?patch={full}&lang=en"),
            DATA_TTL,
        )
        .await
    }

    async fn classic_runes(&self) -> Result<Vec<super::ClassicRune>, String> {
        let icons_url = format!("{CDRAGON_GAME_DATA}/v1/jade-perks.json");
        let (runes, icons) = futures::join!(self.classic("runes"), self.text(&icons_url, DATA_TTL));
        let icons = icons
            .and_then(|t| parse::rune_icons(&t))
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "rune icons failed, using one icon per slot");
                Default::default()
            });
        parse::classic_runes(&runes?, &icons)
    }

    async fn augments(&self, mode: AugmentMode) -> Result<super::AugmentList, String> {
        let (patch, _, _) = self.patches().await?;
        let (dir, query) = match mode {
            AugmentMode::AramMayhem => ("mayham", "aram_mayhem_augments"),
            AugmentMode::Arena => ("arena", "arena_augments"),
        };
        let names = self
            .text(
                &format!("{BLITZ_STATIC}/{dir}/{patch}/augments_en_us"),
                DATA_TTL,
            )
            .await?;
        let tiers = self
            .text(&format!("{}/{query}", self.blitz_api), DATA_TTL)
            .await;
        if let Err(e) = &tiers {
            tracing::warn!(error = %e, "augment tiers failed, showing augments without tiers");
        }
        parse::augment_list(&names, tiers.as_deref().ok(), mode, &patch)
    }

    /// The names on a mode's cards in `locale`. Fails only when nothing
    /// loads; a list that failed on its own is empty.
    async fn card_names(
        &self,
        mode: AugmentMode,
        locale: &str,
    ) -> Result<super::CardNames, String> {
        let (patch, _, full) = self.patches().await?;
        let dir = match mode {
            AugmentMode::AramMayhem => "mayham",
            AugmentMode::Arena => "arena",
        };
        let language = locale.to_ascii_lowercase();
        let augments = self
            .text(
                &format!("{BLITZ_STATIC}/{dir}/{patch}/augments_{language}"),
                DATA_TTL,
            )
            .await
            .and_then(|text| parse::augment_names(&text));
        let items = match mode {
            AugmentMode::AramMayhem => Ok(Vec::new()),
            AugmentMode::Arena => {
                let url = format!("{DATA_DRAGON}/cdn/{full}/data/{locale}/item.json");
                self.text(&url, DATA_TTL)
                    .await
                    .and_then(|text| parse::item_names(&text))
            }
        };
        for error in [augments.as_ref().err(), items.as_ref().err()]
            .into_iter()
            .flatten()
        {
            tracing::warn!(%error, locale, "names on the offer cards failed to load");
        }
        let (augments, items) = match (augments, items) {
            (Err(e), Ok(items)) if items.is_empty() => return Err(e),
            (Err(e), Err(_)) => return Err(e),
            (augments, items) => (augments.unwrap_or_default(), items.unwrap_or_default()),
        };
        Ok(super::CardNames {
            locale: locale.to_owned(),
            augments,
            items,
        })
    }

    async fn mayhem_update(&self) -> Result<super::MayhemUpdate, String> {
        let (patch, previous, _) = self.patches().await?;
        let file = |p: &str, name: &str| format!("{BLITZ_STATIC}/mayham/{p}/{name}_en_us");
        let urls = [
            file(&patch, "augments"),
            file(&previous, "augments"),
            file(&patch, "stages"),
            file(&patch, "missions"),
            file(&patch, "rewards"),
        ];
        let (augments, previous_augments, stages, missions, rewards) = futures::join!(
            self.text(&urls[0], DATA_TTL),
            self.text(&urls[1], DATA_TTL),
            self.text(&urls[2], DATA_TTL),
            self.text(&urls[3], DATA_TTL),
            self.text(&urls[4], DATA_TTL),
        );
        parse::mayhem_update(
            MayhemTexts {
                augments: &augments?,
                previous_augments: &previous_augments?,
                stages: &stages?,
                missions: &missions?,
                rewards: &rewards?,
            },
            &patch,
            &previous,
        )
    }

    /// GETs `url` as text, from the cache when fresh.
    async fn text(&self, url: &str, ttl: Duration) -> Result<Arc<str>, String> {
        {
            let cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((at, text)) = cache.get(url)
                && at.elapsed() < ttl
            {
                return Ok(Arc::clone(text));
            }
        }
        tracing::trace!(%url, "content request");
        let host = url
            .split("//")
            .nth(1)
            .and_then(|r| r.split('/').next())
            .unwrap_or(url)
            .to_owned();
        let response = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|e| format!("Could not reach {host}: {e}"))?;
        let status = response.status();
        if !status.is_success() {
            return Err(format!("{host} answered {status}."));
        }
        let text: Arc<str> = response
            .text()
            .await
            .map_err(|e| format!("Could not read the answer from {host}: {e}"))?
            .into();
        self.cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(url.to_owned(), (Instant::now(), Arc::clone(&text)));
        Ok(text)
    }

    /// Local path of an image, downloading it once.
    pub async fn image(&self, url: &str) -> Option<PathBuf> {
        if !image_allowed(url) {
            tracing::debug!(%url, "image host not allowed");
            return None;
        }
        let path = self.images_dir.join(image_file_name(url));
        if tokio::fs::try_exists(&path).await.unwrap_or(false) {
            // Files cached before images were scaled down may be too wide.
            return Some(fit_width(path).await);
        }
        // ARAM Mayhem augment icons live in the Mayhem folder or, for
        // augments shared with Arena, in the Arena folder.
        let fallback = url.replace(KIWI_ICONS, CHERRY_ICONS);
        let mut bytes = self.download(url).await;
        if bytes.is_none() && fallback != url {
            bytes = self.download(&fallback).await;
        }
        let bytes = bytes?;
        tokio::fs::create_dir_all(&self.images_dir).await.ok()?;
        // Write to a temporary name first so a half-written file is never
        // taken for a cached image.
        let tmp = path.with_extension("part");
        tokio::fs::write(&tmp, &bytes).await.ok()?;
        tokio::fs::rename(&tmp, &path).await.ok()?;
        Some(fit_width(path).await)
    }

    /// Local path of a copy of an image scaled down to cover `width` x
    /// `height`, made once next to the full image (`<name>-<w>x<h>.<ext>`).
    /// The full image's path when it is small enough already or cannot be
    /// scaled.
    pub async fn thumbnail(&self, url: &str, width: u32, height: u32) -> Option<PathBuf> {
        let full = self.image(url).await?;
        let thumb = thumbnail_path(&full, width, height);
        if tokio::fs::try_exists(&thumb).await.unwrap_or(false) {
            return Some(thumb);
        }
        let (src, dst) = (full.clone(), thumb.clone());
        match tokio::task::spawn_blocking(move || shrink_to_cover(&src, &dst, width, height)).await
        {
            Ok(Ok(true)) => Some(thumb),
            Ok(Ok(false)) => Some(full),
            Ok(Err(e)) => {
                tracing::debug!(path = %full.display(), error = %e, "could not make a thumbnail");
                Some(full)
            }
            Err(e) => {
                tracing::debug!(error = %e, "thumbnail task failed");
                Some(full)
            }
        }
    }

    async fn download(&self, url: &str) -> Option<Vec<u8>> {
        match self.http.get(url).send().await {
            Ok(r) if r.status().is_success() => r.bytes().await.ok().map(|b| b.to_vec()),
            Ok(r) => {
                tracing::debug!(%url, status = %r.status(), "image download failed");
                None
            }
            Err(e) => {
                tracing::debug!(%url, error = %e, "image download failed");
                None
            }
        }
    }
}

/// Scales the image at `path` down to [`MAX_IMAGE_WIDTH`] if it is wider,
/// on a blocking thread. Returns `path`; on failure the file stays as it
/// was.
async fn fit_width(path: PathBuf) -> PathBuf {
    let file = path.clone();
    match tokio::task::spawn_blocking(move || shrink_to_width(&file, MAX_IMAGE_WIDTH)).await {
        Ok(Ok(true)) => tracing::debug!(path = %path.display(), "scaled down a wide image"),
        Ok(Ok(false)) => {}
        Ok(Err(e)) => tracing::debug!(path = %path.display(), error = %e, "could not scale image"),
        Err(e) => tracing::debug!(error = %e, "image scaling task failed"),
    }
    path
}

/// Replaces the image file at `path` with a copy `max_width` pixels wide
/// when it is wider, keeping its format and aspect ratio. Only the header
/// is read when the image is narrow enough. JPEG, PNG and WebP are scaled;
/// other formats are left alone. Returns whether the file changed.
pub fn shrink_to_width(path: &Path, max_width: u32) -> Result<bool, String> {
    use image::{ImageFormat, ImageReader, imageops::FilterType};

    let reader = ImageReader::open(path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| e.to_string())?;
    let Some(format) = reader.format() else {
        return Ok(false);
    };
    if !matches!(
        format,
        ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP
    ) {
        return Ok(false);
    }
    let (width, _) = reader.into_dimensions().map_err(|e| e.to_string())?;
    if width <= max_width {
        return Ok(false);
    }
    let image = ImageReader::open(path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())?
        .resize(max_width, u32::MAX, FilterType::CatmullRom);
    save_as(&image, format, path)?;
    Ok(true)
}

/// Path of the `width` x `height` thumbnail of the image at `full`:
/// `<stem>-<width>x<height>.<ext>` in the same folder.
pub fn thumbnail_path(full: &Path, width: u32, height: u32) -> PathBuf {
    let stem = full.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
    let name = match full.extension().and_then(|e| e.to_str()) {
        Some(ext) => format!("{stem}-{width}x{height}.{ext}"),
        None => format!("{stem}-{width}x{height}"),
    };
    full.with_file_name(name)
}

/// Writes to `dst` a copy of the image at `src` scaled down, keeping its
/// aspect ratio, to the smallest size that still covers `width` x
/// `height`. A view that crops it to cover that box then shows the same
/// part of the picture as with the full image. Returns `false` and writes
/// nothing when the image is not larger than that or its format is not
/// JPEG, PNG or WebP.
pub fn shrink_to_cover(src: &Path, dst: &Path, width: u32, height: u32) -> Result<bool, String> {
    use image::{ImageFormat, ImageReader, imageops::FilterType};

    let reader = ImageReader::open(src)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| e.to_string())?;
    let Some(format) = reader.format() else {
        return Ok(false);
    };
    if !matches!(
        format,
        ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP
    ) {
        return Ok(false);
    }
    let (w, h) = reader.into_dimensions().map_err(|e| e.to_string())?;
    if w == 0 || h == 0 {
        return Ok(false);
    }
    let scale = (f64::from(width) / f64::from(w)).max(f64::from(height) / f64::from(h));
    if scale >= 1.0 {
        return Ok(false);
    }
    let size = |v: u32| ((f64::from(v) * scale).ceil() as u32).max(1);
    let image = ImageReader::open(src)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())?
        .resize_exact(size(w), size(h), FilterType::CatmullRom);
    save_as(&image, format, dst)?;
    Ok(true)
}

/// Encodes `image` in `format` (JPEG at quality 90) and writes it to
/// `path` through a temporary file, so a half-written file never appears
/// under the final name.
fn save_as(
    image: &image::DynamicImage,
    format: image::ImageFormat,
    path: &Path,
) -> Result<(), String> {
    let mut bytes = Vec::new();
    match format {
        image::ImageFormat::Jpeg => {
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 90).encode_image(image)
        }
        _ => image.write_to(&mut std::io::Cursor::new(&mut bytes), format),
    }
    .map_err(|e| e.to_string())?;
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_names_are_stable_and_keep_the_extension() {
        let a = image_file_name("https://raw.communitydragon.org/x/a.PNG?v=1");
        assert!(a.ends_with(".png"));
        assert_eq!(
            a,
            image_file_name("https://raw.communitydragon.org/x/a.PNG?v=1")
        );
        assert_ne!(
            a,
            image_file_name("https://raw.communitydragon.org/x/b.png")
        );
        assert!(image_file_name("https://cmsassets.rgpub.io/i/abc").ends_with(".png"));
    }

    #[test]
    fn only_known_https_hosts_are_allowed() {
        assert!(image_allowed(
            "https://raw.communitydragon.org/latest/a.png"
        ));
        assert!(image_allowed("https://cmsassets.rgpub.io/sanity/x.jpg"));
        assert!(!image_allowed("http://raw.communitydragon.org/a.png"));
        assert!(!image_allowed(
            "https://raw.communitydragon.org.evil.test/a.png"
        ));
        assert!(!image_allowed("https://example.com/a.png"));
    }

    #[test]
    fn wide_images_shrink_to_the_max_width() {
        let dir = std::env::temp_dir().join(format!("rl-shrink-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wide = dir.join("wide.jpg");
        let narrow = dir.join("narrow.png");
        image::RgbImage::new(300, 100).save(&wide).unwrap();
        image::RgbaImage::new(100, 50).save(&narrow).unwrap();
        let narrow_bytes = std::fs::read(&narrow).unwrap();

        assert_eq!(shrink_to_width(&wide, 150), Ok(true));
        let shrunk = image::ImageReader::open(&wide)
            .unwrap()
            .with_guessed_format()
            .unwrap();
        assert_eq!(shrunk.format(), Some(image::ImageFormat::Jpeg));
        assert_eq!(shrunk.into_dimensions().unwrap(), (150, 50));
        assert_eq!(shrink_to_width(&wide, 150), Ok(false));

        assert_eq!(shrink_to_width(&narrow, 150), Ok(false));
        assert_eq!(std::fs::read(&narrow).unwrap(), narrow_bytes);
        assert!(shrink_to_width(&dir.join("missing.png"), 150).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn thumbnails_cover_the_box() {
        let dir = std::env::temp_dir().join(format!("rl-thumb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let full = dir.join("splash.jpg");
        image::RgbImage::new(1920, 1080).save(&full).unwrap();
        let thumb = thumbnail_path(&full, 670, 334);
        assert_eq!(thumb, dir.join("splash-670x334.jpg"));

        // 16:9 into a 2:1 box: the width decides, the height overflows.
        assert_eq!(shrink_to_cover(&full, &thumb, 670, 334), Ok(true));
        let made = image::ImageReader::open(&thumb)
            .unwrap()
            .with_guessed_format()
            .unwrap();
        assert_eq!(made.format(), Some(image::ImageFormat::Jpeg));
        assert_eq!(made.into_dimensions().unwrap(), (670, 377));
        // The full image is left alone.
        let kept = image::ImageReader::open(&full).unwrap();
        assert_eq!(kept.into_dimensions().unwrap(), (1920, 1080));

        // Already small enough: nothing is written.
        let other = dir.join("other.jpg");
        assert_eq!(shrink_to_cover(&thumb, &other, 670, 377), Ok(false));
        assert!(!other.exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn riot_locales() {
        assert_eq!(riot_locale("en_US"), "en-us");
        assert_eq!(riot_locale("de_DE"), "de-de");
        assert_eq!(riot_locale("weird"), "en-us");
    }
}
