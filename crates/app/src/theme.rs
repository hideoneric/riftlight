//! Colors, type scale, spacing and fixed layout sizes.
//!
//! The color values are the binding palette from the "Color palette" section
//! of `docs/ARCHITECTURE.md`, plus the extra tokens that
//! `docs/UI_REFERENCE.md` ("Riftlight styling") adds. Change them there
//! first. Everything is a `const`, so views write `theme::SHADE7` or
//! `theme::BODY` directly.
//!
//! Colors are [`Rgba`]. They work anywhere gpui takes a color (`bg`,
//! `text_color`, `border_color`). Use [`alpha`] for a transparent variant
//! and [`mix`] for tints such as the match card result tint.

use std::sync::Arc;

use gpui::{FontFeatures, FontWeight, Pixels, Point, Rgba, px};
use rl_engine::stats::TierGrade;

/// Builds an opaque color from `0xRRGGBB`.
pub const fn hex(rgb: u32) -> Rgba {
    Rgba {
        r: ((rgb >> 16) & 0xFF) as f32 / 255.0,
        g: ((rgb >> 8) & 0xFF) as f32 / 255.0,
        b: (rgb & 0xFF) as f32 / 255.0,
        a: 1.0,
    }
}

/// `color` with its alpha set to `a` (0.0 to 1.0).
pub const fn alpha(color: Rgba, a: f32) -> Rgba {
    Rgba { a, ..color }
}

/// Mixes `top` into `base`: `amount` 0.0 gives `base`, 1.0 gives `top`.
/// Used for result and tier tints ("mix win into shade7 at 14%").
pub const fn mix(base: Rgba, top: Rgba, amount: f32) -> Rgba {
    Rgba {
        r: base.r + (top.r - base.r) * amount,
        g: base.g + (top.g - base.g) * amount,
        b: base.b + (top.b - base.b) * amount,
        a: base.a + (top.a - base.a) * amount,
    }
}

// ---------------------------------------------------------------- grays

/// Primary text.
pub const SHADE0: Rgba = hex(0xEBECF0);
/// Secondary text.
pub const SHADE1: Rgba = hex(0xAFB1B6);
/// Labels, inactive tabs and nav icons, table headers.
pub const SHADE2: Rgba = hex(0x999CA3);
/// Hints, placeholders, disabled text, "--".
pub const SHADE3: Rgba = hex(0x787C87);
/// Strong borders, scrollbars.
pub const SHADE4: Rgba = hex(0x53575F);
/// Hover, selected rows and segments, card borders, dividers, input borders.
pub const SHADE5: Rgba = hex(0x2E3138);
/// Raised surfaces: inputs, dropdowns, chips, table headers.
pub const SHADE6: Rgba = hex(0x1D1F26);
/// Cards and panels.
pub const SHADE7: Rgba = hex(0x16181D);
/// Sidebar background.
pub const SHADE8: Rgba = hex(0x15181E);
/// Window background.
pub const SHADE9: Rgba = hex(0x0E1015);
/// Deepest wells, empty item slots, overlay base.
pub const SHADE10: Rgba = hex(0x07090E);
/// Top bar. Documented palette token; nothing draws it yet.
#[allow(dead_code)]
pub const NAV_BAR: Rgba = hex(0x101318);
/// Line under the nav row.
pub const NAV_BORDER: Rgba = hex(0x1A1D24);
/// Background of the build list column inside a build card.
pub const BUILD_LIST_BG: Rgba = hex(0x1A1D24);
/// Search field of the title bar.
pub const TITLE_FIELD: Rgba = hex(0x25282F);
/// Nav menus, the search dialog's input row, search fields and role groups.
pub const MENU_SURFACE: Rgba = hex(0x181A20);
/// Fields box of the account card in the settings.
pub const INFO_BOX: Rgba = hex(0x181C22);
/// Hovered or selected menu row, selected settings nav row, key chips,
/// borders of filter controls and their selected segment.
pub const MENU_HOVER: Rgba = hex(0x353940);
/// Selected nav and tab underline, "New" badges, the game badge.
pub const ACCENT: Rgba = hex(0xD5A038);
/// Online dot (League client connected), switched-on toggle knobs and
/// "Enabled" text.
pub const ONLINE: Rgba = hex(0x00E600);
/// Track of a pill group in the settings.
pub const PILL_TRACK: Rgba = hex(0x20232A);
/// Track of a switched-on toggle.
pub const TOGGLE_ON: Rgba = hex(0x0F5016);
/// Track of a switched-off toggle.
pub const TOGGLE_OFF: Rgba = hex(0x32353B);
/// Knob of a switched-off toggle.
pub const TOGGLE_KNOB_OFF: Rgba = hex(0x73777F);
/// Fill of an overlay card's "Enabled" button.
pub const ENABLED_FILL: Rgba = hex(0x0C3412);
/// Settings row whose switch is on.
pub const ROW_ON: Rgba = hex(0x141E1D);

// ---------------------------------------------------------------- semantic aliases

/// Primary text (same as [`SHADE0`]).
pub const TEXT: Rgba = SHADE0;
/// Secondary text (same as [`SHADE1`]).
pub const TEXT_SECONDARY: Rgba = SHADE1;
/// Labels (same as [`SHADE2`]).
pub const TEXT_LABEL: Rgba = SHADE2;
/// Hints and disabled text (same as [`SHADE3`]).
pub const TEXT_HINT: Rgba = SHADE3;
/// Border of inputs, segments and dividers (same as [`SHADE5`]).
pub const BORDER: Rgba = SHADE5;
/// Faint border around cards.
pub const CARD_BORDER: Rgba = hex(0x1C1F25);
/// Hover fill (same as [`SHADE5`]).
pub const HOVER: Rgba = SHADE5;
/// Card surface (same as [`SHADE8`]).
pub const SURFACE: Rgba = SHADE8;
/// Raised surface (same as [`SHADE6`]).
pub const RAISED: Rgba = SHADE6;

// ---------------------------------------------------------------- accent and semantic colors

/// Accent: selected tab and nav bars, focus ring, primary buttons.
pub const PRIMARY: Rgba = hex(0xF5003D);
/// Primary button hover.
pub const PRIMARY_HOVER: Rgba = hex(0xDE4A5E);
/// Victories, positive deltas, high win rate, connected dot.
pub const WIN: Rgba = hex(0x30D9D3);
/// Defeats, negative deltas, low win rate.
pub const LOSS: Rgba = hex(0xE44E4E);
/// Highlights, KDA 3 to 4.9.
pub const TURQ: Rgba = hex(0x00F0E5);
/// Gold values, warnings, KDA 5+, countdown warning.
pub const YELLOW: Rgba = hex(0xFCD600);
/// Blue side, info.
pub const BLUE: Rgba = hex(0x00B0FF);
/// Red side, errors.
pub const RED: Rgba = hex(0xFF3900);
/// Magic damage.
pub const AP: Rgba = hex(0x7E88F7);
/// Physical damage.
pub const AD: Rgba = hex(0xFF5757);
/// True damage.
pub const TRUE_DMG: Rgba = SHADE0;
/// Dashed micro bars under pick rates.
pub const BAR: Rgba = WIN;

// ---------------------------------------------------------------- League Classic card

/// League Classic build card background (parchment).
pub const CLASSIC_PARCHMENT: Rgba = hex(0xF1E2B8);
/// League Classic card frame and section boxes.
pub const CLASSIC_FRAME: Rgba = hex(0xC98A35);
/// League Classic body text.
pub const CLASSIC_INK: Rgba = hex(0x3A2A15);
/// League Classic section titles.
pub const CLASSIC_TITLE: Rgba = hex(0x660000);
/// League Classic skill table header and taken cells.
pub const CLASSIC_NAVY: Rgba = hex(0x071D2B);
/// Lines around the tabs and boxes on the parchment.
pub const CLASSIC_LINE: Rgba = hex(0xC9A23C);
/// Open build tab on the parchment.
pub const CLASSIC_TAB: Rgba = hex(0xE8DEC1);
/// Shade at the top edge of the open build tab.
pub const CLASSIC_TAB_SHADE: Rgba = hex(0xB1A993);
/// Top of a closed build tab.
pub const CLASSIC_TAB_LIGHT: Rgba = hex(0xEDE8DD);
/// Bottom of a closed build tab.
pub const CLASSIC_TAB_DARK: Rgba = hex(0xDAC691);
/// Lines of the League Classic skill table.
pub const CLASSIC_TABLE_LINE: Rgba = hex(0x80652F);
/// Header text of the League Classic skill table.
pub const CLASSIC_HEADER: Rgba = hex(0xD9C58F);
/// League Classic Offense mastery tree.
pub const MASTERY_OFFENSE: Rgba = hex(0x8E1E16);
/// League Classic Defense mastery tree.
pub const MASTERY_DEFENSE: Rgba = hex(0x1C4F8F);
/// League Classic Utility mastery tree.
pub const MASTERY_UTILITY: Rgba = hex(0x3D7A1F);

// ---------------------------------------------------------------- tier list grades

/// Tier 1 (S).
pub const TIER_1: Rgba = hex(0xF4AF25);
/// Tier 2 (A).
pub const TIER_2: Rgba = hex(0x30D9D3);
/// Tier 3 (B).
pub const TIER_3: Rgba = hex(0x9DD5D7);
/// Tier 4 (C).
pub const TIER_4: Rgba = hex(0xC0D4D8);
/// Tier 5 (D).
pub const TIER_5: Rgba = hex(0x585C65);
/// No tier. Documented palette token; nothing draws it yet.
#[allow(dead_code)]
pub const TIER_NONE: Rgba = hex(0x34363D);

/// Badge color of a tier list grade. S+ and S share tier 1.
pub const fn tier_color(grade: TierGrade) -> Rgba {
    match grade {
        TierGrade::SPlus | TierGrade::S => TIER_1,
        TierGrade::A => TIER_2,
        TierGrade::B => TIER_3,
        TierGrade::C => TIER_4,
        TierGrade::D => TIER_5,
    }
}

// ---------------------------------------------------------------- stats tables

/// Fill of the stats table card and its even rows.
pub const STATS_CARD: Rgba = hex(0x181A20);
/// Fill of the odd rows of a stats table.
pub const STATS_ROW_ALT: Rgba = SHADE8;
/// Border of the stats table card and its row dividers.
pub const STATS_BORDER: Rgba = hex(0x22252B);
/// Header labels and plain numbers in stats tables.
pub const STATS_LABEL: Rgba = hex(0x999CA3);
/// Unlit dashes of a stats table micro bar.
pub const DASH_TRACK: Rgba = hex(0x474A52);
/// Win rate micro bars.
pub const STAT_LIME: Rgba = hex(0x98E10D);
/// Patch change and mastery micro bars.
pub const STAT_PURPLE: Rgba = hex(0xAC5DFF);
/// A clear win rate gain since the last patch.
pub const STAT_GAIN: Rgba = hex(0x06B314);
/// A small win rate change since the last patch.
pub const STAT_FLAT: Rgba = hex(0x595B62);
/// Matches micro bars.
pub const STAT_ORANGE: Rgba = hex(0xFF8A00);
/// Max health glyph in the match details hero.
pub const STAT_HEALTH: Rgba = hex(0x209A5E);
/// Magic resist glyph in the match details hero.
pub const STAT_MR: Rgba = hex(0x5CDCF5);
/// Title of the one-trick rows in a build list.
pub const OTP_TITLE: Rgba = hex(0xF8B85C);
/// Right end of the pick rate bar behind an item name.
pub const ITEM_BAR: Rgba = hex(0x22242B);
/// Gold match badges (MVP, Penta); also the armor glyph.
pub const BADGE_GOLD: Rgba = hex(0xF5CA7A);
/// Silver match badges (2nd, Triple and Quadra Kill).
pub const BADGE_SILVER: Rgba = hex(0xBFBFBF);
/// Bronze match badges (3rd and lower, Double Kill).
pub const BADGE_BRONZE: Rgba = hex(0xC79460);
/// MVP games: tint, portrait border and the word "Victory".
pub const MVP: Rgba = hex(0xFFC562);
/// Empty item slots: a light overlay, so they stay lighter than any card.
pub const EMPTY_SLOT: Rgba = alpha(hex(0xFFFFFF), 0.04);
/// Circle behind the helmet of a player without a champion.
pub const HELMET_WELL: Rgba = hex(0x020912);
/// Left end of the primary button's gradient.
pub const PRIMARY_FROM: Rgba = hex(0xFF005C);
/// Right end of the primary button's gradient.
pub const PRIMARY_TO: Rgba = hex(0xFF0027);
/// Rank pill of the MVP, with [`MVP`] text.
pub const PLACE_MVP: Rgba = hex(0x463B2C);
/// Rank pill of the second best player, with [`BADGE_SILVER`] text.
pub const PLACE_SECOND: Rgba = hex(0x37393E);
/// Rank pill of the third best player, with [`BADGE_BRONZE`] text.
pub const PLACE_THIRD: Rgba = hex(0x39312B);
/// Rank pill of everyone else.
pub const PLACE_REST: Rgba = hex(0x2C2F36);
/// Second place in Arena.
pub const ARENA_SECOND: Rgba = hex(0xBA65C6);
/// Track of the small progress bars on the profile.
pub const BAR_TRACK: Rgba = hex(0x282B31);
/// Left end of the ARAM Mayhem win rate bar.
pub const RATE_BAR_FROM: Rgba = hex(0x2C8484);
/// Right end of the ARAM Mayhem win rate bar.
pub const RATE_BAR_TO: Rgba = hex(0x2FCCC7);
/// Left end of the Arena challenge bar.
pub const CHALLENGE_BAR_FROM: Rgba = hex(0x1176A5);
/// Right end of the Arena challenge bar.
pub const CHALLENGE_BAR_TO: Rgba = hex(0x05A0E6);

/// Colors of one tier block of a tier list grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TierBlockColors {
    /// Badge column gradient, top.
    pub top: Rgba,
    /// Badge column gradient, bottom.
    pub bottom: Rgba,
    /// Fill of the champion grid card.
    pub card: Rgba,
    /// Border of the champion grid card.
    pub border: Rgba,
}

/// Tier block colors of a tier list grade, sampled from the reference.
pub const fn tier_block_colors(grade: TierGrade) -> TierBlockColors {
    match grade {
        TierGrade::SPlus | TierGrade::S => TierBlockColors {
            top: hex(0x806B41),
            bottom: hex(0x81601D),
            card: hex(0x211D16),
            border: hex(0x2A2823),
        },
        TierGrade::A => TierBlockColors {
            top: hex(0x407879),
            bottom: hex(0x1F7574),
            card: hex(0x112024),
            border: hex(0x1C2A2F),
        },
        TierGrade::B => TierBlockColors {
            top: hex(0x63777A),
            bottom: hex(0x567376),
            card: hex(0x1A2024),
            border: hex(0x242A2F),
        },
        TierGrade::C => TierBlockColors {
            top: hex(0x6F777B),
            bottom: hex(0x677277),
            card: hex(0x1C2024),
            border: hex(0x262A2F),
        },
        TierGrade::D => TierBlockColors {
            top: hex(0x4C4F55),
            bottom: hex(0x33363D),
            card: hex(0x14161B),
            border: hex(0x1F2227),
        },
    }
}

/// Text color of a win rate (or any 0..1 rate centered on 50%): red below
/// 45%, light gray at 50%, teal from 56%, blended in between.
pub fn win_rate_color(rate: f64) -> Rgba {
    let rate = rate as f32;
    if rate >= 0.5 {
        mix(TIER_4, WIN, ((rate - 0.5) / 0.06).clamp(0., 1.))
    } else {
        mix(TIER_4, LOSS, ((0.5 - rate) / 0.05).clamp(0., 1.))
    }
}

/// Text color of a KDA, warmer the higher it is; `None` is a deathless
/// game. The steps are read from values visible in the references.
pub fn kda_color(kda: Option<f64>) -> Rgba {
    match kda {
        Some(k) if k < 2.0 => hex(0x828790),
        Some(k) if k < 3.5 => hex(0x978D87),
        Some(k) if k < 5.0 => hex(0xC4A889),
        Some(k) if k < 7.0 => hex(0xDEAF78),
        Some(k) if k < 10.0 => hex(0xE6A850),
        _ => hex(0xFF9417),
    }
}

// ---------------------------------------------------------------- ranked tiers

/// Fill and text color of a ranked tier.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RankColors {
    /// Emblem backgrounds and progress bars.
    pub fill: Rgba,
    /// Rank labels.
    pub text: Rgba,
}

/// Colors of a ranked tier as the LCU and Riot API spell it (`"GOLD"`,
/// `"Gold"`, ...). Unknown or empty tiers (unranked) get gray.
pub fn rank_colors(tier: &str) -> RankColors {
    let (fill, text) = match tier.to_ascii_uppercase().as_str() {
        "IRON" => (0x817678, 0xA29294),
        "BRONZE" => (0x9F6347, 0xB97452),
        "SILVER" => (0x80989D, 0xA2C1C7),
        "GOLD" => (0xCD8837, 0xF1A64E),
        "PLATINUM" => (0x1C91B6, 0x14C0F5),
        "EMERALD" => (0x519847, 0x56D744),
        "DIAMOND" => (0x8141EB, 0x9556FF),
        "MASTER" => (0x9D48E0, 0xA952E5),
        "GRANDMASTER" => (0xD94444, 0xEF4F4F),
        "CHALLENGER" => (0xF4C874, 0xF4C874),
        _ => {
            return RankColors {
                fill: SHADE4,
                text: SHADE3,
            };
        }
    };
    RankColors {
        fill: hex(fill),
        text: hex(text),
    }
}

// ---------------------------------------------------------------- runes and abilities

/// Precision tree.
pub const RUNE_PRECISION: Rgba = hex(0xD9B66F);
/// Domination tree.
pub const RUNE_DOMINATION: Rgba = hex(0xD94444);
/// Sorcery tree.
pub const RUNE_SORCERY: Rgba = hex(0x7F89F7);
/// Resolve tree.
pub const RUNE_RESOLVE: Rgba = hex(0xA1D486);
/// Inspiration tree.
pub const RUNE_INSPIRATION: Rgba = hex(0x49ABBA);

/// Color of a rune tree by its style id from `runesReforged.json`
/// (8000 Precision, 8100 Domination, 8200 Sorcery, 8300 Inspiration,
/// 8400 Resolve). Unknown ids get the secondary text color.
pub const fn rune_tree_color(style_id: i64) -> Rgba {
    match style_id {
        8000 => RUNE_PRECISION,
        8100 => RUNE_DOMINATION,
        8200 => RUNE_SORCERY,
        8300 => RUNE_INSPIRATION,
        8400 => RUNE_RESOLVE,
        _ => SHADE1,
    }
}

/// Ring of the chosen stat shards.
pub const SHARD_RING: Rgba = hex(0xF4C874);

/// Q ability.
pub const KEY_Q: Rgba = hex(0xFF5F00);
/// W ability.
pub const KEY_W: Rgba = hex(0x00F0E5);
/// E ability.
pub const KEY_E: Rgba = hex(0x00B0FF);
/// R ability.
pub const KEY_R: Rgba = hex(0xFCD600);

// ---------------------------------------------------------------- overlay panel

// ---------------------------------------------------------------- content pages

/// Level numbers over the skill grid.
pub const GRID_LEVEL: Rgba = hex(0x898D94);
/// League Classic gold frame around champion and item icons.
pub const CLASSIC_GOLD: Rgba = hex(0x865817);
/// Augment and headliner card fill.
pub const AUGMENT_CARD: Rgba = hex(0x181A20);
/// Price of a League Classic item.
pub const CLASSIC_PRICE: Rgba = hex(0xFDC560);
/// Ability power in game text.
pub const MARKUP_AP: Rgba = hex(0x7168FA);
/// Magic damage in game text.
pub const MARKUP_MAGIC_DAMAGE: Rgba = hex(0x0EC8E4);
/// Attack damage and physical damage in game text.
pub const MARKUP_AD: Rgba = hex(0xF06021);
/// Health in game text.
pub const MARKUP_HEALTH: Rgba = hex(0x1D985A);
/// Healing in game text.
pub const MARKUP_HEALING: Rgba = hex(0x57DE8B);
/// Lifesteal and omnivamp in game text.
pub const MARKUP_LIFESTEAL: Rgba = hex(0xC33754);
/// Shields in game text.
pub const MARKUP_SHIELD: Rgba = hex(0x3EB1C7);
/// Keywords and warnings in game text.
pub const MARKUP_KEYWORD: Rgba = hex(0xD9DC6B);
/// Crowd control in game text.
pub const MARKUP_STATUS: Rgba = hex(0x9D6FB5);
/// Quests and rewards in game text.
pub const MARKUP_QUEST: Rgba = hex(0xEEC105);
/// Attack speed in game text.
pub const MARKUP_ATTACK_SPEED: Rgba = hex(0xF8E184);
/// Armor in game text.
pub const MARKUP_ARMOR: Rgba = hex(0xFFBD40);
/// Magic resist in game text.
pub const MARKUP_MR: Rgba = hex(0x26B3C4);
/// Movement speed in game text.
pub const MARKUP_SPEED: Rgba = hex(0x9D9E81);
/// Ability haste in game text.
pub const MARKUP_HASTE: Rgba = hex(0xADFFD6);
/// Critical strikes in game text.
pub const MARKUP_CRIT: Rgba = hex(0xFAD1AB);
/// Stat names in the stat list of an item.
pub const MARKUP_STATS: Rgba = hex(0x92FC92);
/// "REMOVED" label of an augment.
pub const REMOVED: Rgba = hex(0xFF0000);
/// Left end of the selected section button of the augment update page.
pub const SECTION_BUTTON: Rgba = hex(0x43464E);
/// Prismatic augment section title.
pub const AUGMENT_PRISMATIC: Rgba = hex(0xE0C5F6);
/// Gold augment section title.
pub const AUGMENT_GOLD: Rgba = hex(0xF4C874);
/// Silver augment section title.
pub const AUGMENT_SILVER: Rgba = hex(0x8AA3A6);
/// League Classic parchment panel.
pub const PARCHMENT: Rgba = hex(0xE3C48A);
/// League Classic parchment edge.
pub const PARCHMENT_EDGE: Rgba = hex(0xA9783A);

/// Overlay panel fill: shade10 at 75%.
pub const OVERLAY_BG: Rgba = alpha(SHADE10, 0.75);
/// Overlay panel border: white at 15%.
pub const OVERLAY_BORDER: Rgba = alpha(hex(0xFFFFFF), 0.15);
/// Overlay text outline: black at 60%. gpui 0.2.2 has no text shadow,
/// so it is documented but not drawn.
#[allow(dead_code)]
pub const OVERLAY_TEXT_SHADOW: Rgba = alpha(hex(0x000000), 0.6);

// ---------------------------------------------------------------- type scale

/// Font family. The app embeds Inter's regular, medium, semibold and bold
/// files and registers them at startup (`assets::load_fonts`), so it does
/// not depend on an installed copy.
pub const FONT_FAMILY: &str = "Inter";

/// OpenType features for numbers that line up in columns: tabular figures
/// (`tnum`). Apply them to number cells with
/// [`crate::components::tabular`], not to whole windows: Inter's `tnum`
/// also widens the hyphen, which spaces out names like "Nine-Tailed".
pub fn tabular_features() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

/// 32px bold: gauge scores.
pub const DISPLAY: Pixels = px(32.);
/// 20px semibold: page titles, stat strip values, profile names.
pub const TITLE: Pixels = px(20.);
/// 16px semibold: match result word, card titles in match detail.
pub const HEADING: Pixels = px(16.);
/// 15px semibold: card and table titles.
pub const SECTION: Pixels = px(15.);
/// 14px medium: tabs and sub-nav links.
pub const TAB: Pixels = px(14.);
/// 14px medium: nav row entries.
pub const NAV: Pixels = px(14.);
/// 14px regular to semibold: names, cell values, descriptions. The default
/// text size.
pub const BODY: Pixels = px(14.);
/// 13px semibold: dropdown labels. 13px medium: settings descriptions.
pub const LABEL: Pixels = px(13.);
/// 12px regular: queue, duration, secondary lines.
pub const META: Pixels = px(12.);
/// 11px regular: stat labels, small names.
pub const CAPTION: Pixels = px(11.);
/// 10px semibold uppercase: table headers, counts.
pub const MICRO: Pixels = px(10.);

/// Regular weight.
pub const REGULAR: FontWeight = FontWeight::NORMAL;
/// Medium weight (tabs).
pub const MEDIUM: FontWeight = FontWeight::MEDIUM;
/// Semibold weight (titles, names).
pub const SEMIBOLD: FontWeight = FontWeight::SEMIBOLD;
/// Bold weight (display numbers).
pub const BOLD: FontWeight = FontWeight::BOLD;

// ---------------------------------------------------------------- spacing and shape

/// 4px spacing step.
pub const SPACE_1: Pixels = px(4.);
/// 8px spacing step.
pub const SPACE_2: Pixels = px(8.);
/// 12px spacing step.
pub const SPACE_3: Pixels = px(12.);
/// 16px spacing step: card padding, gap between cards.
pub const SPACE_4: Pixels = px(16.);
/// 24px spacing step: page side padding.
pub const SPACE_6: Pixels = px(24.);

/// Card radius.
pub const RADIUS_CARD: Pixels = px(16.);
/// Radius of a list panel inside a card, and of large portraits.
pub const RADIUS_INNER: Pixels = px(10.);
/// Chips, pills, buttons, list portraits.
pub const RADIUS_SMALL: Pixels = px(6.);
/// Filter controls: inputs, dropdowns and segmented groups.
pub const RADIUS_CONTROL: Pixels = px(8.);

// ---------------------------------------------------------------- layout

/// Title bar height (wordmark, search, window controls).
pub const TITLE_BAR_HEIGHT: Pixels = px(40.);
/// Top left corner of the macOS window buttons (close, minimize, zoom) in the
/// title bar. AppKit's buttons are 16px tall, so this centers them.
pub const MAC_WINDOW_BUTTONS: Point<Pixels> = Point {
    x: px(12.),
    y: px(12.),
};
/// Where the title bar's content starts beside the macOS window buttons.
/// They end 54 to 60px after their left edge, depending on the macOS
/// version.
pub const MAC_WINDOW_BUTTONS_INSET: Pixels = px(84.);
/// Nav row height (profile switcher and menus).
pub const NAV_ROW_HEIGHT: Pixels = px(40.);
/// Width of the page column.
pub const PAGE_MAX_WIDTH: Pixels = px(1056.);
/// Space between the nav row and the page.
pub const PAGE_PADDING: Pixels = px(16.);
/// Height of inputs, dropdowns and buttons.
pub const CONTROL_HEIGHT: Pixels = px(36.);
/// Height of small segmented controls (build list sort).
pub const CONTROL_HEIGHT_SMALL: Pixels = px(32.);
/// Height of a table header row.
pub const TABLE_HEADER_HEIGHT: Pixels = px(34.);
/// Height of a table body row.
pub const TABLE_ROW_HEIGHT: Pixels = px(59.);
/// Height of the stat strip card.
pub const STAT_STRIP_HEIGHT: Pixels = px(82.);

#[cfg(test)]
mod tests {
    use super::*;

    /// Every token in the "Color palette" table of docs/ARCHITECTURE.md and
    /// the extra tokens of docs/UI_REFERENCE.md "Riftlight styling".
    fn token(name: &str) -> Option<Rgba> {
        Some(match name {
            "shade0" => SHADE0,
            "shade1" => SHADE1,
            "shade2" => SHADE2,
            "shade3" => SHADE3,
            "shade4" => SHADE4,
            "shade5" => SHADE5,
            "shade6" => SHADE6,
            "shade7" => SHADE7,
            "shade8" => SHADE8,
            "shade9" => SHADE9,
            "shade10" => SHADE10,
            "card_border" => CARD_BORDER,
            "nav_bar" => NAV_BAR,
            "primary" => PRIMARY,
            "primary_hover" => PRIMARY_HOVER,
            "win" => WIN,
            "loss" => LOSS,
            "turq" => TURQ,
            "yellow" => YELLOW,
            "mvp" => MVP,
            "arena_second" => ARENA_SECOND,
            "primary_from" => PRIMARY_FROM,
            "primary_to" => PRIMARY_TO,
            "blue" => BLUE,
            "red" => RED,
            "ap" => AP,
            "ad" => AD,
            "true_dmg" => TRUE_DMG,
            "bar" => BAR,
            "tier_1" => TIER_1,
            "tier_2" => TIER_2,
            "tier_3" => TIER_3,
            "tier_4" => TIER_4,
            "tier_5" => TIER_5,
            "tier_none" => TIER_NONE,
            "rune_precision" => RUNE_PRECISION,
            "rune_domination" => RUNE_DOMINATION,
            "rune_sorcery" => RUNE_SORCERY,
            "rune_resolve" => RUNE_RESOLVE,
            "rune_inspiration" => RUNE_INSPIRATION,
            "key_q" => KEY_Q,
            "key_w" => KEY_W,
            "key_e" => KEY_E,
            "key_r" => KEY_R,
            "info_box" => INFO_BOX,
            "online" => ONLINE,
            "pill_track" => PILL_TRACK,
            "toggle_on" => TOGGLE_ON,
            "toggle_off" => TOGGLE_OFF,
            "toggle_knob_off" => TOGGLE_KNOB_OFF,
            "enabled_fill" => ENABLED_FILL,
            "row_on" => ROW_ON,
            "classic_parchment" => CLASSIC_PARCHMENT,
            "classic_frame" => CLASSIC_FRAME,
            "classic_ink" => CLASSIC_INK,
            "classic_title" => CLASSIC_TITLE,
            "classic_navy" => CLASSIC_NAVY,
            "mastery_offense" => MASTERY_OFFENSE,
            "mastery_defense" => MASTERY_DEFENSE,
            "mastery_utility" => MASTERY_UTILITY,
            _ => return None,
        })
    }

    /// Table rows like "| `shade0` | `#F3F4F6` | ..." in a markdown file:
    /// (token, hex value). Translucent values ("`#FFFFFF` at 15% opacity")
    /// are skipped; they are checked by name below.
    fn table_tokens(doc: &str) -> Vec<(String, u32)> {
        doc.lines()
            .filter_map(|line| {
                let cells: Vec<&str> = line.split('|').map(str::trim).collect();
                cells.windows(2).find_map(|pair| {
                    let name = pair[0].strip_prefix('`')?.strip_suffix('`')?;
                    if pair[1].contains("opacity") {
                        return None;
                    }
                    let hex = pair[1].strip_prefix("`#")?.get(..6)?;
                    Some((name.to_owned(), u32::from_str_radix(hex, 16).ok()?))
                })
            })
            .collect()
    }

    fn check_doc(doc: &str, min_rows: usize) {
        let rows = table_tokens(doc);
        assert!(rows.len() >= min_rows, "found only {} rows", rows.len());
        for (name, value) in rows {
            let color = token(&name).unwrap_or_else(|| panic!("theme has no token `{name}`"));
            assert_eq!(color, hex(value), "token `{name}`");
        }
    }

    #[test]
    fn palette_matches_architecture_doc() {
        check_doc(include_str!("../../../docs/ARCHITECTURE.md"), 22);
    }

    #[test]
    fn styling_tokens_match_ui_reference() {
        check_doc(include_str!("../../../docs/UI_REFERENCE.md"), 40);
    }

    #[test]
    fn rank_colors_match_architecture_doc() {
        let gold = rank_colors("GOLD");
        assert_eq!(gold.fill, hex(0xCD8837));
        assert_eq!(gold.text, hex(0xF1A64E));
        assert_eq!(rank_colors("Challenger").fill, hex(0xF4C874));
        assert_eq!(rank_colors("").text, SHADE3);
    }

    #[test]
    fn kda_colors_warm_up() {
        assert_eq!(kda_color(Some(0.0)), hex(0x828790));
        assert_eq!(kda_color(Some(3.5)), hex(0xC4A889));
        assert_eq!(kda_color(Some(9.9)), hex(0xE6A850));
        assert_eq!(kda_color(Some(10.0)), kda_color(None));
    }

    #[test]
    fn overlay_tokens() {
        assert_eq!(OVERLAY_BG, alpha(SHADE10, 0.75));
        assert_eq!(OVERLAY_BORDER, alpha(hex(0xFFFFFF), 0.15));
        assert_eq!(OVERLAY_TEXT_SHADOW, alpha(hex(0x000000), 0.6));
    }
}
