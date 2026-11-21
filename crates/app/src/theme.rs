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

use gpui::{FontFeatures, FontWeight, Pixels, Rgba, px};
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
pub const SHADE0: Rgba = hex(0xF3F4F6);
/// Secondary text.
pub const SHADE1: Rgba = hex(0xAFB1B6);
/// Labels, inactive tabs and nav icons, table headers.
pub const SHADE2: Rgba = hex(0x94979E);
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
/// Top bar.
pub const NAV_BAR: Rgba = hex(0x101318);

// ---------------------------------------------------------------- semantic aliases

/// Primary text (same as [`SHADE0`]).
pub const TEXT: Rgba = SHADE0;
/// Secondary text (same as [`SHADE1`]).
pub const TEXT_SECONDARY: Rgba = SHADE1;
/// Labels (same as [`SHADE2`]).
pub const TEXT_LABEL: Rgba = SHADE2;
/// Hints and disabled text (same as [`SHADE3`]).
pub const TEXT_HINT: Rgba = SHADE3;
/// Card and divider border (same as [`SHADE5`]).
pub const BORDER: Rgba = SHADE5;
/// Hover fill (same as [`SHADE5`]).
pub const HOVER: Rgba = SHADE5;
/// Card surface (same as [`SHADE7`]).
pub const SURFACE: Rgba = SHADE7;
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
/// Remake / neutral result.
pub const NEUTRAL: Rgba = SHADE3;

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
/// No tier.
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

/// Q ability.
pub const KEY_Q: Rgba = hex(0xF4AF25);
/// W ability.
pub const KEY_W: Rgba = hex(0x00F0E5);
/// E ability.
pub const KEY_E: Rgba = hex(0x7E88F7);
/// R ability.
pub const KEY_R: Rgba = hex(0xFCD600);

// ---------------------------------------------------------------- overlay panel

/// Overlay panel fill: shade10 at 75%.
pub const OVERLAY_BG: Rgba = alpha(SHADE10, 0.75);
/// Overlay panel border: white at 15%.
pub const OVERLAY_BORDER: Rgba = alpha(hex(0xFFFFFF), 0.15);
/// Overlay text outline: black at 60%.
pub const OVERLAY_TEXT_SHADOW: Rgba = alpha(hex(0x000000), 0.6);

// ---------------------------------------------------------------- type scale

/// Font family. When Inter is not installed, gpui's text system falls back
/// to its built-in stack (Helvetica, Segoe UI, Ubuntu, Cantarell, Noto Sans,
/// DejaVu Sans, Arial; the first one present wins), so a missing Inter never
/// fails to render.
pub const FONT_FAMILY: &str = "Inter";

/// OpenType features for numbers that line up in columns: tabular figures
/// (`tnum`). Apply them to number cells with
/// [`crate::components::tabular`], not to whole windows: Inter's `tnum`
/// also widens the hyphen, which spaces out names like "Nine-Tailed".
pub fn tabular_features() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

/// 36px bold: gauge scores.
pub const DISPLAY: Pixels = px(36.);
/// 22px semibold: page titles, stat strip values.
pub const TITLE: Pixels = px(22.);
/// 17px semibold: match result word, card titles in match detail.
pub const HEADING: Pixels = px(17.);
/// 16px semibold: card and table titles.
pub const SECTION: Pixels = px(16.);
/// 15px medium: tabs and sub-nav links.
pub const TAB: Pixels = px(15.);
/// 14px regular or semibold: names, cell values. The default text size.
pub const BODY: Pixels = px(14.);
/// 13px regular: queue, duration, secondary lines.
pub const META: Pixels = px(13.);
/// 12px regular: stat labels, small names.
pub const CAPTION: Pixels = px(12.);
/// 11px semibold uppercase: table headers, counts.
pub const MICRO: Pixels = px(11.);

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
pub const RADIUS_CARD: Pixels = px(10.);
/// Chips, pills, inputs, buttons, list portraits.
pub const RADIUS_SMALL: Pixels = px(6.);

// ---------------------------------------------------------------- layout

/// Sidebar width.
pub const SIDEBAR_WIDTH: Pixels = px(64.);
/// Top bar height.
pub const TOP_BAR_HEIGHT: Pixels = px(48.);
/// Maximum page width inside the content area.
pub const PAGE_MAX_WIDTH: Pixels = px(1280.);
/// Height of inputs, dropdowns and buttons.
pub const CONTROL_HEIGHT: Pixels = px(36.);
/// Height of small segmented controls (build list sort).
pub const CONTROL_HEIGHT_SMALL: Pixels = px(32.);
/// Height of a table header row.
pub const TABLE_HEADER_HEIGHT: Pixels = px(34.);
/// Height of a table body row.
pub const TABLE_ROW_HEIGHT: Pixels = px(59.);
/// Height of a list row inside a card (queues, champion performance).
pub const LIST_ROW_HEIGHT: Pixels = px(50.);
/// Height of the stat strip card.
pub const STAT_STRIP_HEIGHT: Pixels = px(82.);
/// Gap between match cards.
pub const MATCH_CARD_GAP: Pixels = px(9.);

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
            "nav_bar" => NAV_BAR,
            "primary" => PRIMARY,
            "primary_hover" => PRIMARY_HOVER,
            "win" => WIN,
            "loss" => LOSS,
            "turq" => TURQ,
            "yellow" => YELLOW,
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
    fn overlay_tokens() {
        assert_eq!(OVERLAY_BG, alpha(SHADE10, 0.75));
        assert_eq!(OVERLAY_BORDER, alpha(hex(0xFFFFFF), 0.15));
        assert_eq!(OVERLAY_TEXT_SHADOW, alpha(hex(0x000000), 0.6));
    }
}
