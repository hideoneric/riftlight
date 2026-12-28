//! Assets compiled into the binary.
//!
//! gpui loads `svg()` paths through the [`AssetSource`] given to
//! `Application::with_assets`. Riftlight's icons are original line icons in
//! `crates/app/assets/icons/`, embedded with `include_bytes!`. Use the
//! constants in [`icons`] instead of writing paths by hand. To add an icon,
//! put the SVG in that folder and add one line to the `icons!` list below.

use std::borrow::Cow;

use gpui::{App, AssetSource, Result, SharedString};

/// Declares the icon constants and the embedded file table in one list.
macro_rules! icons {
    ($($(#[$doc:meta])* $name:ident => $file:literal,)*) => {
        /// Paths of the embedded icons, for `svg().path(..)`.
        pub mod icons {
            $($(#[$doc])* pub const $name: &str = concat!("icons/", $file);)*
        }

        const FILES: &[(&str, &[u8])] = &[
            $((concat!("icons/", $file), include_bytes!(concat!("../assets/icons/", $file))),)*
        ];
    };
}

icons! {
    /// Champion select.
    SWORDS => "swords.svg",
    /// Champions and tier list.
    GRID => "grid.svg",
    /// Search.
    SEARCH => "search.svg",
    /// Settings.
    GEAR => "gear.svg",
    /// Back.
    CHEVRON_LEFT => "chevron-left.svg",
    /// Forward.
    CHEVRON_RIGHT => "chevron-right.svg",
    /// Close.
    CLOSE => "close.svg",
    /// A warning or an error.
    ALERT => "alert.svg",
    /// A new release to download.
    DOWNLOAD => "download.svg",
    /// Window close, a 1px cross for the title bar.
    CLOSE_THIN => "close-thin.svg",
    /// The overlay switch in the nav row: a screen between two side bars.
    OVERLAY_TOGGLE => "overlay-toggle.svg",
    /// Window minimize.
    MINIMIZE => "minimize.svg",
    /// Window maximize.
    MAXIMIZE => "maximize.svg",
    /// Riftlight's Halo mark. Use img for the red gradient or icon for a tint.
    LOGO => "logo.svg",
    /// Riftlight lettering for the title bar.
    WORDMARK => "wordmark.svg",
    /// A build whose win rate rose since the last patch.
    TREND_UP => "trend-up.svg",
    /// A build whose win rate fell since the last patch.
    TREND_DOWN => "trend-down.svg",
    /// Dropdown caret.
    CARET_DOWN => "caret-down.svg",
    /// Closed section caret.
    CARET_RIGHT => "caret-right.svg",
    /// Share as an image.
    SHARE => "share.svg",
    /// Copy link.
    LINK => "link.svg",
    /// Top lane.
    ROLE_TOP => "role-top.svg",
    /// Jungle.
    ROLE_JUNGLE => "role-jungle.svg",
    /// Mid lane.
    ROLE_MID => "role-mid.svg",
    /// Bot lane.
    ROLE_BOT => "role-bot.svg",
    /// Support.
    ROLE_SUPPORT => "role-support.svg",
    /// Reload.
    REFRESH => "refresh.svg",
    /// Language picker.
    LANGUAGE => "language.svg",
    /// Bug report.
    BUG => "bug.svg",
    /// Changelog.
    CHANGELOG => "changelog.svg",
    /// League Classic rune slot (filled hexagon).
    HEXAGON => "hexagon.svg",
    /// Video play button.
    PLAY => "play.svg",
    /// Fame and Superstar Rank.
    STAR => "star.svg",
    /// Augment pages.
    DIAMOND => "diamond.svg",
    /// Article pages.
    ARTICLE => "article.svg",
    /// League Classic pages.
    COLUMNS => "columns.svg",
    /// Up and down chevrons (switcher).
    CHEVRONS_UP_DOWN => "chevrons-up-down.svg",
    /// League of Legends glyph, drawn on a filled badge.
    GAME_LEAGUE => "game-league.svg",
    /// Overlay layer toggle.
    LAYERS => "layers.svg",
    /// Account.
    USER => "user.svg",
    /// Selected option.
    CHECK => "check.svg",
    /// Show details.
    EYE => "eye.svg",
    /// Open a folder.
    FOLDER => "folder.svg",
    /// Add an entry.
    PLUS => "plus.svg",
    /// Step up (number input).
    CARET_UP => "caret-up.svg",
    /// Source code, project page.
    CODE => "code.svg",
    ROLE_ALL => "role-all.svg",
    GLOBE => "globe.svg",
    CHEVRON_UP => "chevron-up.svg",
    /// Overlay marker over a HUD slot (skill order, trinket reminder).
    CHEVRON_DOWN_WIDE => "chevron-down-wide.svg",
    TIER_SHIELD => "tier-shield.svg",
    /// Dark outline drawn under [`TIER_SHIELD`].
    TIER_SHIELD_OUTLINE => "tier-shield-outline.svg",
    /// Tier shield under 28px, with a thinner outline and gap.
    TIER_SHIELD_SMALL => "tier-shield-small.svg",
    /// Dark outline drawn under [`TIER_SHIELD_SMALL`].
    TIER_SHIELD_SMALL_OUTLINE => "tier-shield-small-outline.svg",
    MODE_RIFT => "mode-rift.svg",
    MODE_BRIDGE => "mode-bridge.svg",
    MODE_URF => "mode-urf.svg",
    MODE_ARENA => "mode-arena.svg",
    MODE_CLASSIC => "mode-classic.svg",
    /// One-trick builds.
    CROWN => "crown.svg",
    CS_SPARKLES => "cs-sparkles.svg",
    CS_BUILDS => "cs-builds.svg",
    CS_RING => "cs-ring.svg",
    CS_MOUSE_LEFT => "cs-mouse-left.svg",
    CS_MOUSE_RIGHT => "cs-mouse-right.svg",
    CS_LOCK => "cs-lock.svg",
    CS_HOURGLASS => "cs-hourglass.svg",
    CS_STAR => "cs-star.svg",
    CS_TREND => "cs-trend.svg",
    CS_USERS => "cs-users.svg",
    CS_CLIMB => "cs-climb.svg",
    CS_HELMET => "cs-helmet.svg",
    CS_CHECK => "cs-check.svg",
    CS_BADGE => "cs-badge.svg",
    CS_PLUS => "cs-plus.svg",
    CS_WINGS => "cs-wings.svg",
    /// Rank crest above live game player cards, tinted by tier.
    RANK_CREST => "rank-crest.svg",
    /// Unlocked padlock (overlay position).
    LOCK_OPEN => "lock-open.svg",
    /// Builds panel badge.
    BUILDS => "builds.svg",
    /// Epic monster (objective alert).
    OBJECTIVE => "objective.svg",
    /// Attack damage stat.
    STAT_AD => "stat-ad.svg",
    /// Largest critical strike stat.
    STAT_CRIT => "stat-crit.svg",
    /// Dragon (objective alert).
    DRAGON_HEAD => "dragon-head.svg",
    /// Badge: most gold.
    COIN => "coin.svg",
    /// Badge: deathless or most damage taken; armor stat.
    SHIELD => "shield.svg",
    /// Health stat.
    HEART => "heart.svg",
    /// Ability power in game text.
    STAT_AP => "stat-ap.svg",
    /// On-hit effects in game text.
    STAT_ON_HIT => "stat-on-hit.svg",
    /// Gold in game text.
    COINS => "coins.svg",
    /// Combat analysis and damage stat.
    COMBAT => "combat.svg",
    /// Warning triangle.
    TRIANGLE => "triangle.svg",
    /// Turrets destroyed.
    TOWER => "tower.svg",
    /// Dragons slain.
    DRAGON => "dragon.svg",
    /// Barons slain.
    BARON => "baron.svg",
    /// Inhibitor (stand-in until Riot's sprite is downloaded).
    INHIBITOR => "inhibitor.svg",
    /// More information (tooltip trigger).
    INFO => "info.svg",
    /// Match badge glyphs, drawn inside a round medal.
    BADGE_RANK => "badge-rank.svg",
    BADGE_MULTIKILL => "badge-multikill.svg",
    BADGE_GOLD => "badge-gold.svg",
    BADGE_CS => "badge-cs.svg",
    BADGE_DAMAGE => "badge-damage.svg",
    BADGE_DEATHLESS => "badge-deathless.svg",
    BADGE_TANK => "badge-tank.svg",
    BADGE_FIRST_BLOOD => "badge-firstblood.svg",
    BADGE_VISION => "badge-vision.svg",
    /// Suggestion weight presets.
    CS_CROSSHAIR => "cs-crosshair.svg",
    CS_SWORD => "cs-sword.svg",
    /// Unlocked suggestion weight.
    CS_UNLOCK => "cs-unlock.svg",
    /// Magic resist stat.
    MAGIC_RESIST => "magic-resist.svg",
}

/// The asset source passed to `Application::with_assets`.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some((_, bytes)) = FILES.iter().find(|(p, _)| *p == path) {
            return Ok(Some(Cow::Borrowed(*bytes)));
        }
        // Riot's SVG files downloaded at runtime (see `game_art`).
        Ok(crate::game_art::svg_bytes(path).map(|bytes| Cow::Owned(bytes.to_vec())))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(FILES
            .iter()
            .filter(|(p, _)| p.starts_with(path))
            .map(|(p, _)| SharedString::from(*p))
            .collect())
    }
}

/// Inter 4.1 (SIL Open Font License, `assets/fonts/OFL.txt`) in the four
/// weights the theme uses. They are registered at startup so text looks the
/// same whether or not Inter is installed: the system fallback (Segoe UI on
/// Windows) has no medium weight and wider spacing.
const FONTS: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../assets/fonts/Inter-Bold.ttf"),
];

/// Adds the embedded Inter files to gpui's text system.
pub fn load_fonts(cx: &App) {
    let fonts = FONTS.iter().map(|bytes| Cow::Borrowed(*bytes)).collect();
    if let Err(e) = cx.text_system().add_fonts(fonts) {
        tracing::warn!(error = %e, "could not load the embedded Inter font");
    }
}
