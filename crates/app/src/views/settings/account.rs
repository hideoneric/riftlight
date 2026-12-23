//! Account tab: the logged-in League account, Riftlight's folders and the
//! accounts that logged in on this computer. Riftlight has no account of
//! its own and sells nothing, so the reference's sign out, payment and
//! transaction parts have no equivalent.

use std::path::PathBuf;

use gpui::{AnyElement, Context, Div, IntoElement, SharedString, div, prelude::*, px};
use rl_engine::settings::SeenAccount;

use super::{SettingsPage, soft_button};
use crate::assets::icons;
use crate::components::{ButtonStyle, avatar, button, icon, micro_text};
use crate::format::platform_name;
use crate::theme;
use crate::views::ProfileTab;

impl SettingsPage {
    pub(super) fn account_tab(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![
            self.profile_card(cx).into_any_element(),
            self.app_data().into_any_element(),
            self.accounts_list(cx).into_any_element(),
        ]
    }

    /// The logged-in account (or the last one seen) with Riot ID, level,
    /// region, PUUID and last login.
    fn profile_card(&self, cx: &mut Context<Self>) -> Div {
        let state = self.state.read(cx);
        let logged_in = state.summoner.as_ref().map(|s| SeenAccount {
            puuid: s.puuid.clone(),
            game_name: s.game_name.clone(),
            tag_line: s.tag_line.clone(),
            profile_icon_id: s.profile_icon_id,
            summoner_level: s.summoner_level,
            last_seen: 0,
        });
        let online = logged_in.is_some();
        let account = logged_in.or_else(|| state.settings.seen_accounts.first().cloned());
        let last_seen = account.as_ref().and_then(|a| {
            state
                .settings
                .seen_accounts
                .iter()
                .find(|s| s.puuid == a.puuid)
                .map(|s| s.last_seen)
        });
        let region = platform_name(state.settings.platform);
        let icon_path = account
            .as_ref()
            .and_then(|a| state.profile_icon_image(a.profile_icon_id));

        // gpui clips to rectangles, so the banner rounds its own corners.
        let banner_radius = theme::RADIUS_CARD - px(1.);
        let banner = div()
            .h(px(47.))
            .rounded_t(banner_radius)
            .bg(gpui::linear_gradient(
                90.,
                gpui::linear_color_stop(theme::SHADE4, 0.),
                gpui::linear_color_stop(theme::SHADE5, 1.),
            ));
        let card = div()
            .flex()
            .flex_col()
            .rounded(theme::RADIUS_CARD)
            .border_1()
            .border_color(theme::CARD_BORDER)
            .bg(theme::SHADE8)
            .overflow_hidden()
            .child(banner);

        let Some(account) = account else {
            return card.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .p(px(20.))
                    .child(
                        div()
                            .text_size(theme::TITLE)
                            .font_weight(theme::BOLD)
                            .child("No League account yet"),
                    )
                    .child(
                        div()
                            .text_size(theme::LABEL)
                            .text_color(theme::SHADE2)
                            .child(
                                "Riftlight has no account of its own. It reads the account you \
                                 log in with in the League client. Start the client and log in.",
                            ),
                    ),
            );
        };

        let puuid = if self.show_details {
            account.puuid.clone()
        } else {
            mask(&account.puuid)
        };
        let fields = div()
            .flex()
            .flex_wrap()
            .gap_y(px(14.))
            .px(px(20.))
            .py(px(18.))
            .rounded(px(8.))
            .bg(theme::INFO_BOX)
            .child(field("RIOT ID", account.riot_id()))
            .child(field("LEVEL", account.summoner_level.to_string()))
            .child(field("REGION", region.to_owned()))
            .child(field("PUUID", puuid))
            .child(field(
                "LAST LOGIN",
                if online {
                    "Logged in now".to_owned()
                } else {
                    last_seen
                        .map(format_time)
                        .unwrap_or_else(|| "--".to_owned())
                },
            ));

        let entity = self.state.clone();
        let view_profile = button("account-view-profile", "View Profile", ButtonStyle::Primary)
            .h(px(36.))
            .px(px(12.))
            .on_click(move |_, _, cx| {
                entity.update(cx, |s, cx| {
                    s.set_modal(None, cx);
                    s.open_profile(false, ProfileTab::Overview, cx);
                })
            });
        let details = soft_button(
            "account-show-details",
            if self.show_details {
                "Hide Details"
            } else {
                "Show Details"
            },
        )
        .h(px(36.))
        .px(px(12.))
        .text_size(theme::TAB)
        .on_click(cx.listener(|page, _, _, cx| {
            page.show_details = !page.show_details;
            cx.notify();
        }))
        // The eye sits before the label, as in the reference.
        .flex_row_reverse()
        .child(icon(icons::EYE, px(20.), theme::alpha(theme::SHADE1, 0.85)));

        card.child(
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .px(px(24.))
                .pb(px(24.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(17.))
                        .mt(px(-17.))
                        .mb(px(2.))
                        .child(
                            div()
                                .rounded_full()
                                .border_4()
                                .border_color(theme::SHADE9)
                                .child(avatar(icon_path, &account.game_name, px(64.))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .text_size(theme::TITLE)
                                        .font_weight(theme::BOLD)
                                        .child(SharedString::from(account.game_name.clone())),
                                )
                                .when(online, |d| {
                                    d.child(div().size(px(8.)).rounded_full().bg(theme::ONLINE))
                                }),
                        ),
                )
                .child(fields)
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .when(online, |d| d.child(view_profile))
                        .child(details),
                ),
        )
    }

    /// Riftlight's folders, as tiles that open them.
    fn app_data(&self) -> Div {
        let mut tiles = div().flex().gap(px(10.));
        if let Some(paths) = &self.paths {
            let entries: [(&str, &str, PathBuf); 3] = [
                (
                    "Settings",
                    "Settings and build overrides",
                    paths.config_dir.clone(),
                ),
                (
                    "Statistics",
                    "Crawled matches database",
                    paths.data_dir.clone(),
                ),
                ("Cache", "Game data and images", paths.cache_dir.clone()),
            ];
            for (i, (title, detail, dir)) in entries.into_iter().enumerate() {
                tiles = tiles.child(
                    div()
                        .id(("account-folder", i))
                        .w(px(162.))
                        .h(px(120.))
                        .flex()
                        .flex_col()
                        .justify_between()
                        .p(px(14.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(theme::SHADE6)
                        .bg(gpui::linear_gradient(
                            180.,
                            gpui::linear_color_stop(theme::SHADE6, 0.),
                            gpui::linear_color_stop(theme::SHADE8, 1.),
                        ))
                        .cursor_pointer()
                        .hover(|s| s.border_color(theme::SHADE5))
                        .on_click(move |_, _, cx| {
                            let _ = std::fs::create_dir_all(&dir);
                            cx.open_with_system(&dir)
                        })
                        .child(icon(icons::FOLDER, px(18.), theme::SHADE1))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(theme::TAB)
                                        .font_weight(theme::SEMIBOLD)
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .text_size(theme::META)
                                        .text_color(theme::SHADE1)
                                        .child(detail),
                                ),
                        ),
                );
            }
        }
        section_card(
            "App Data",
            "Riftlight's files on this computer. Click a folder to open it.",
        )
        .child(tiles)
    }

    /// Every account seen on this computer, the logged-in one marked.
    fn accounts_list(&self, cx: &mut Context<Self>) -> Div {
        let state = self.state.read(cx);
        let current = state.summoner.as_ref().map(|s| s.puuid.clone());
        let accounts = state.settings.seen_accounts.clone();
        let mut card = section_card(
            "League Accounts",
            "Accounts that logged in to the League client on this computer. Forget removes one \
             from this list.",
        );
        if accounts.is_empty() {
            card = card.child(
                div()
                    .text_size(theme::LABEL)
                    .text_color(theme::SHADE3)
                    .child("No account has logged in yet."),
            );
        }
        for (i, account) in accounts.into_iter().enumerate() {
            let is_current = current.as_deref() == Some(account.puuid.as_str());
            let entity = self.state.clone();
            let puuid = account.puuid.clone();
            let forget = div()
                .id(("account-forget", i))
                .h(px(36.))
                .px(px(12.))
                .flex()
                .items_center()
                .rounded(px(6.))
                .bg(theme::alpha(theme::RED, 0.16))
                .text_size(theme::TAB)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::RED)
                .cursor_pointer()
                .hover(|s| s.bg(theme::alpha(theme::RED, 0.26)))
                .on_click(move |_, _, cx| {
                    let puuid = puuid.clone();
                    entity.update(cx, |s, cx| {
                        s.update_settings(|st| st.seen_accounts.retain(|a| a.puuid != puuid), cx)
                    })
                })
                .child("Forget");
            card = card.child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(px(12.))
                    .px(px(16.))
                    .pt(px(17.))
                    .pb(px(20.))
                    .rounded(px(8.))
                    .border_1()
                    .map(|d| {
                        if is_current {
                            d.border_color(theme::alpha(theme::BLUE, 0.4))
                                .bg(theme::mix(theme::SHADE8, theme::BLUE, 0.06))
                        } else {
                            d.border_color(theme::SHADE6).bg(theme::SHADE7)
                        }
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(22.))
                            .pt(px(1.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .text_size(theme::HEADING)
                                            .font_weight(theme::MEDIUM)
                                            .child(format!(
                                                "{} \u{2022} Level {}",
                                                account.riot_id(),
                                                account.summoner_level
                                            )),
                                    )
                                    .when(is_current, |d| {
                                        d.child(
                                            micro_text("LOGGED IN")
                                                .px(px(8.))
                                                .py(px(4.))
                                                .rounded(px(3.))
                                                .bg(theme::alpha(theme::BLUE, 0.18))
                                                .text_color(theme::BLUE),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(6.))
                                    .text_size(theme::META)
                                    .child(div().text_color(theme::SHADE3).child("Last login:"))
                                    .child(
                                        div()
                                            .font_weight(theme::MEDIUM)
                                            .text_color(theme::SHADE2)
                                            .child(format_time(account.last_seen)),
                                    ),
                            ),
                    )
                    .child(forget),
            );
        }
        card
    }
}

/// A card with a 15px title and a 12px subtitle, the content below.
fn section_card(title: &'static str, subtitle: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .px(px(20.))
        .pt(px(18.))
        .pb(px(20.))
        .rounded(theme::RADIUS_CARD)
        .border_1()
        .border_color(theme::CARD_BORDER)
        .bg(theme::SHADE8)
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(theme::HEADING)
                        .font_weight(theme::SEMIBOLD)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(theme::LABEL)
                        .font_weight(theme::MEDIUM)
                        .text_color(theme::SHADE2)
                        .child(subtitle),
                ),
        )
        // Full-width divider under the header, as in the reference.
        .child(div().mx(px(-20.)).mb(px(8.)).h(px(1.)).bg(theme::SHADE6))
}

/// A label over a value, a third of the row wide.
fn field(label: &'static str, value: String) -> Div {
    div()
        .w(gpui::relative(1. / 3.))
        .flex()
        .flex_col()
        .child(micro_text(label).text_color(theme::SHADE2))
        .child(
            div()
                .text_size(theme::TAB)
                .font_weight(theme::SEMIBOLD)
                .child(value),
        )
}

/// The first 6 characters, the rest as dots.
fn mask(puuid: &str) -> String {
    let head: String = puuid.chars().take(6).collect();
    format!("{head}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}")
}

/// Unix seconds as "2026-11-21 14:03 UTC", or "--" for 0.
fn format_time(secs: u64) -> String {
    if secs == 0 {
        return "--".to_owned();
    }
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02} UTC",
        rem / 3600,
        rem % 3600 / 60
    )
}

/// Days since 1970-01-01 to (year, month, day), from Howard Hinnant's
/// `civil_from_days`.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_format_as_utc_dates() {
        assert_eq!(format_time(0), "--");
        assert_eq!(format_time(86_400), "1970-01-02 00:00 UTC");
        // 2026-11-21 14:03:00 UTC.
        assert_eq!(format_time(1_795_269_780), "2026-11-21 14:03 UTC");
        assert_eq!(format_time(951_782_400), "2000-02-29 00:00 UTC");
    }

    #[test]
    fn puuids_are_masked() {
        assert_eq!(
            mask("abcdefghij"),
            "abcdef\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}"
        );
    }
}
