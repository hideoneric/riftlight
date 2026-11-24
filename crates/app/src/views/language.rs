//! The language dialog: every Data Dragon locale in a 4-column grid. The
//! choice sets `Settings::locale`, which the engine uses for champion,
//! item, rune and spell text from Data Dragon (it reloads the static data
//! when the locale changes).

use gpui::{AnyElement, Entity, IntoElement, div, prelude::*, px};

use crate::assets::icons;
use crate::components::icon;
use crate::state::AppState;
use crate::theme;

/// Data Dragon locales (`https://ddragon.leagueoflegends.com/cdn/languages.json`)
/// with the language's own name and, where one language has several
/// locales, a short region tag.
pub const LOCALES: [(&str, &str, &str); 28] = [
    ("en_US", "English", "US"),
    ("en_GB", "English", "UK"),
    ("en_AU", "English", "AU"),
    ("en_PH", "English", "PH"),
    ("en_SG", "English", "SG"),
    ("de_DE", "Deutsch", ""),
    ("es_ES", "Español", "ES"),
    ("es_MX", "Español", "MX"),
    ("es_AR", "Español", "AR"),
    ("fr_FR", "Français", ""),
    ("it_IT", "Italiano", ""),
    ("pl_PL", "Polski", ""),
    ("pt_BR", "Português", ""),
    ("ro_RO", "Română", ""),
    ("hu_HU", "Magyar", ""),
    ("cs_CZ", "Čeština", ""),
    ("el_GR", "Ελληνικά", ""),
    ("ru_RU", "Русский", ""),
    ("tr_TR", "Türkçe", ""),
    ("ar_AE", "العربية", ""),
    ("id_ID", "Indonesia", ""),
    ("th_TH", "ไทย", ""),
    ("vi_VN", "Tiếng Việt", ""),
    ("ko_KR", "한국어", ""),
    ("ja_JP", "日本語", ""),
    ("zh_CN", "简体中文", ""),
    ("zh_MY", "简体中文", "MY"),
    ("zh_TW", "繁體中文", ""),
];

/// The language's own name for a locale code ("English (US)"), or the
/// code itself.
pub fn locale_name(code: &str) -> String {
    match LOCALES.iter().find(|(c, _, _)| *c == code) {
        Some((_, name, "")) => (*name).to_owned(),
        Some((_, name, region)) => format!("{name} ({region})"),
        None => code.to_owned(),
    }
}

/// The dialog: 600px wide, 24px padding, 126x48 cells, the current one
/// with a fill and a check mark. Picking one saves it and closes the
/// dialog.
pub fn dialog(state: &Entity<AppState>, current: &str) -> AnyElement {
    let cells = LOCALES
        .iter()
        .enumerate()
        .map(|(i, &(code, name, region))| {
            let selected = code == current;
            let state = state.clone();
            div()
                .id(("language", i))
                .w(px(126.))
                .h(px(48.))
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(14.))
                .rounded(px(8.))
                .text_size(theme::SECTION)
                .cursor_pointer()
                .map(|d| {
                    if selected {
                        d.bg(theme::SHADE6)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::TEXT)
                    } else {
                        d.font_weight(theme::MEDIUM)
                            .text_color(theme::SHADE2)
                            .hover(|s| s.bg(theme::SHADE7).text_color(theme::TEXT))
                    }
                })
                .on_click(move |_, _, cx| {
                    state.update(cx, |s, cx| {
                        s.update_settings(|st| st.locale = code.to_owned(), cx);
                        s.set_modal(None, cx);
                    })
                })
                .child(div().whitespace_nowrap().child(name))
                .when(!region.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(theme::CAPTION)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::SHADE3)
                            .child(region),
                    )
                })
                .when(selected, |d| {
                    d.child(icon(icons::CHECK, px(16.), theme::TEXT))
                })
        });
    div()
        .id("language-dialog")
        .w(px(600.))
        .flex()
        .flex_wrap()
        .gap_x(px(15.))
        .gap_y(px(8.))
        .p(px(24.))
        .rounded(px(12.))
        .bg(theme::SHADE8)
        .border_1()
        .border_color(theme::SHADE6)
        .children(cells)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_fall_back_to_the_code() {
        assert_eq!(locale_name("de_DE"), "Deutsch");
        assert_eq!(locale_name("en_GB"), "English (UK)");
        assert_eq!(locale_name("xx_XX"), "xx_XX");
    }

    #[test]
    fn locale_codes_are_unique() {
        let mut codes: Vec<_> = LOCALES.iter().map(|(c, _, _)| *c).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), LOCALES.len());
    }
}
