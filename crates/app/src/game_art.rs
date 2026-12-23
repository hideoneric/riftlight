//! Riot's game art, loaded at runtime from CommunityDragon.
//!
//! Position icons and ranked crests are Riot's files, so they are never
//! copied into the repo. `AppState` asks the engine to download [`files`]
//! once static data has loaded. Until a file is on disk the helpers here
//! return `None` and callers fall back to Riftlight's drawn icons.
//!
//! Position icons are read into memory on a background thread and served
//! to `svg()` by the asset source ([`svg_bytes`]) under their
//! CommunityDragon name, so they are tinted like the built-in icons.
//! Crests keep Riot's colors and are shown with `img()` from disk (gpui
//! renders SVG files there too).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, RwLock};

use gpui::Context;
use rl_engine::stats::Role;

use crate::state::AppState;

/// Riot's position icons (two tones: the lane and a dimmed rest of the map).
const POSITIONS: [(Role, &str); 5] = [
    (
        Role::Top,
        "rcp-fe-lol-champ-select/global/default/svg/position-top.svg",
    ),
    (
        Role::Jungle,
        "rcp-fe-lol-champ-select/global/default/svg/position-jungle.svg",
    ),
    (
        Role::Middle,
        "rcp-fe-lol-champ-select/global/default/svg/position-middle.svg",
    ),
    (
        Role::Bottom,
        "rcp-fe-lol-champ-select/global/default/svg/position-bottom.svg",
    ),
    (
        Role::Utility,
        "rcp-fe-lol-champ-select/global/default/svg/position-utility.svg",
    ),
];

/// League of Legends' "L" emblem (SVG, one color at 80% opacity).
const LEAGUE_LOGO: &str =
    "rcp-fe-lol-store/global/default/storefront/addon/public/img/ric-lol-icon.svg";

/// Files served to `svg()` (tinted), not shown with `img()`.
fn tinted(name: &str) -> bool {
    name == LEAGUE_LOGO || POSITIONS.iter().any(|(_, n)| *n == name)
}

/// Folder of the small ranked crests (SVG, about 20x20).
const MINI_CREST_DIR: &str = "rcp-fe-lol-static-assets/global/default/images/ranked-mini-crests/";
/// Folder of the full-color ranked crests (PNG, 500x500).
const CREST_DIR: &str = "rcp-fe-lol-shared-components/global/default/";

/// Folder of the client's game mode art.
macro_rules! mode_art {
    ($path:literal) => {
        concat!(
            "rcp-be-lol-game-data/global/default/content/src/leagueclient/gamemodeassets/",
            $path
        )
    };
}

/// Summoner's Rift (PNG, 100x100).
pub const MODE_RIFT: &str = mode_art!("classic_sru/img/game-select-icon-active.png");
/// Howling Abyss, for ARAM and ARAM Mayhem (PNG, 100x100).
pub const MODE_ARAM: &str = mode_art!("aram/img/game-select-icon-active.png");
/// Arena (PNG, 60x60).
pub const MODE_ARENA: &str = mode_art!("cherry/img/icon-v2.png");
/// Rotating game modes, for URF (PNG, 400x400).
pub const MODE_ROTATING: &str = mode_art!("gamemodex/img/game-select-icon-active.png");

/// The client's match history objective icons in one gray sprite, 80px
/// frames from the top: tower, inhibitor, Baron, dragon, Herald, Voidgrubs
/// (PNG, 80x560).
pub const OBJECTIVES: &str = "rcp-fe-lol-match-history/global/default/right_icons_grub.png";

// Landscapes, requested by the views that draw them (`AppState::image`).

/// Summoner's Rift landscape (JPEG, 1055x1329).
pub const RIFT_LANDSCAPE: &str = mode_art!("classic_sru/img/parties-background.jpg");
/// Howling Abyss landscape (JPEG, 1055x1329).
pub const ABYSS_LANDSCAPE: &str = mode_art!("aram/img/parties-background.jpg");
/// Arena landscape (JPEG, 1056x720).
pub const ARENA_LANDSCAPE: &str = mode_art!("cherry/img/gameflow-background.jpg");

/// Folder of the client's League Classic art.
macro_rules! classic_art {
    ($file:literal) => {
        concat!("rcp-fe-lol-jade/global/default/", $file)
    };
}

/// League Classic's rune board (PNG, 658x441).
pub const RUNE_BOARD: &str = classic_art!("runesbackground.png");
/// Empty mark, seal and glyph slots of the rune board (PNG, 49x56).
pub const RUNE_SLOTS: [&str; 3] = [
    classic_art!("runetargetred.png"),
    classic_art!("runetargetyellow.png"),
    classic_art!("runetargetblue.png"),
];
/// The glowing glyph of a quintessence slot (PNG, 462x418).
pub const QUINTESSENCE_SLOT: &str = classic_art!("runetargetblack.png");
/// The three painted mastery trees side by side (PNG, 1981x1148).
pub const MASTERY_TREES: &str = classic_art!("masteries-background.png");
/// The bar between a mastery and the one it needs, once that one has its
/// highest rank (PNG, 22x250).
pub const MASTERY_LINK: &str = classic_art!("req_bar_long_max.png");
/// [`MASTERY_LINK`] before that.
pub const MASTERY_LINK_OFF: &str = classic_art!("req_bar_long_disabled.png");
/// The old Summoner's Rift, for League Classic (PNG, 1376x768).
pub const CLASSIC_RIFT: &str = "rcp-fe-lol-jade/global/default/old_sr_illustration.png";

/// Tier names as CommunityDragon spells them.
const TIERS: [&str; 10] = [
    "iron",
    "bronze",
    "silver",
    "gold",
    "platinum",
    "emerald",
    "diamond",
    "master",
    "grandmaster",
    "challenger",
];

/// Opacity of the dimmed part of a position icon. Riot's files use 0.5;
/// the reference draws it at 0.35 (`#696a6e` over `#181a20`).
const POSITION_DIM: &str = "opacity=\"0.35\"";

#[derive(Default)]
struct Loaded {
    svgs: HashMap<String, Arc<[u8]>>,
    files: HashMap<String, PathBuf>,
}

static LOADED: LazyLock<RwLock<Loaded>> = LazyLock::new(RwLock::default);

/// The splash art of a champion's base skin with the champion in the middle
/// (JPEG, 1280x720). `id` is Data Dragon's, such as `MonkeyKing`.
pub fn centered_splash(id: &str) -> String {
    let id = id.to_ascii_lowercase();
    format!(
        "rcp-be-lol-game-data/global/default/assets/characters/{id}/skins/base/images/\
         {id}_splash_centered_0.jpg"
    )
}

/// Every file to download, as `ImageKind::ClientAsset` names.
pub fn files() -> Vec<String> {
    let mut files: Vec<String> = POSITIONS.iter().map(|(_, n)| (*n).to_owned()).collect();
    files.push(LEAGUE_LOGO.to_owned());
    files.extend([MODE_RIFT, MODE_ARAM, MODE_ARENA, MODE_ROTATING, OBJECTIVES].map(String::from));
    for tier in TIERS {
        files.push(format!("{MINI_CREST_DIR}{tier}.svg"));
        files.push(format!("{CREST_DIR}{tier}.png"));
    }
    files
}

/// Records a downloaded file. Tinted SVG files are read on a background
/// thread; the state notifies its views once the bytes are in memory.
pub fn file_ready(name: String, path: PathBuf, cx: &mut Context<AppState>) {
    if !tinted(&name) {
        if let Ok(mut loaded) = LOADED.write() {
            loaded.files.insert(name, path);
        }
        return;
    }
    let read = cx
        .background_executor()
        .spawn(async move { std::fs::read(&path) });
    cx.spawn(async move |this, cx| {
        let bytes = match read.await {
            Ok(bytes) => bytes,
            Err(e) => {
                tracing::debug!(%name, error = %e, "could not read game art");
                return;
            }
        };
        // The tint sets the color, so only the opacities matter: dim the
        // position icons like the reference and draw the logo at full
        // strength.
        let bytes = String::from_utf8_lossy(&bytes)
            .replace("opacity=\"0.5\"", POSITION_DIM)
            .replace("<g opacity=\"0.8\">", "<g>")
            .into_bytes();
        if let Ok(mut loaded) = LOADED.write() {
            loaded.svgs.insert(name, bytes.into());
        }
        this.update(cx, |_, cx| cx.notify()).ok();
    })
    .detach();
}

/// Bytes of a loaded SVG, for the asset source.
pub fn svg_bytes(path: &str) -> Option<Arc<[u8]>> {
    LOADED.read().ok()?.svgs.get(path).cloned()
}

/// `svg()` path of Riot's position icon, once loaded.
pub fn position(role: Role) -> Option<&'static str> {
    let loaded = LOADED.read().ok()?;
    POSITIONS
        .iter()
        .find(|(r, _)| *r == role)
        .map(|(_, name)| *name)
        .filter(|name| loaded.svgs.contains_key(*name))
}

/// Local path of a downloaded file (one of [`files`], like
/// [`MODE_RIFT`]).
pub fn file(name: &str) -> Option<PathBuf> {
    LOADED.read().ok()?.files.get(name).cloned()
}

/// `svg()` path of League of Legends' "L" emblem, once loaded.
pub fn league_logo() -> Option<&'static str> {
    let loaded = LOADED.read().ok()?;
    loaded.svgs.contains_key(LEAGUE_LOGO).then_some(LEAGUE_LOGO)
}

fn tier_name(tier: &str) -> Option<&'static str> {
    let tier = tier.to_ascii_lowercase();
    TIERS.iter().copied().find(|t| *t == tier)
}

/// SVG file of the small crest of `tier` ("GOLD", "gold"), once
/// downloaded.
pub fn mini_crest(tier: &str) -> Option<PathBuf> {
    file(&format!("{MINI_CREST_DIR}{}.svg", tier_name(tier)?))
}

/// PNG file of the large crest of `tier`, once downloaded.
pub fn crest(tier: &str) -> Option<PathBuf> {
    file(&format!("{CREST_DIR}{}.png", tier_name(tier)?))
}
