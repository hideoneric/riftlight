//! League of Legends tab: accounts seen on this computer, builds importing,
//! build source, champ select and the build override folder.

use gpui::{
    AnyElement, Context, Div, IntoElement, ObjectFit, SharedString, Stateful, div, prelude::*, px,
};
use rl_engine::settings::{MAX_ACCEPT_DELAY_MS, SeenAccount};
use rl_engine::{BlitzBuildTier, BuildSource, FlashKey, Settings};

use super::{SettingsPage, group, note, row, soft_button, titled_group};
use crate::components::{avatar, tabular, truncate_chars};
use crate::sized_image::sized_img;
use crate::state::AppState;
use crate::theme;
use crate::views::ProfileTab;

/// Step of the accept delay stepper, in milliseconds.
const DELAY_STEP_MS: u64 = 500;
/// Account tile size.
const TILE_WIDTH: f32 = 290.;
const TILE_HEIGHT: f32 = 138.;

/// Shown under the build source rows.
const BLITZ_NOTE: &str = "Blitz.gg data comes from blitz.gg's public website API. It is not an \
    official API and may change without notice. Riftlight caches each response for 2 hours.";

impl SettingsPage {
    pub(super) fn league_tab(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let settings = self.state.read(cx).settings.clone();
        vec![
            self.accounts(&settings, cx).into_any_element(),
            self.imports(&settings).into_any_element(),
            self.build_source(&settings).into_any_element(),
            self.champ_select(&settings).into_any_element(),
            self.overrides().into_any_element(),
        ]
    }

    fn accounts(&self, settings: &Settings, cx: &mut Context<Self>) -> Div {
        let state = self.state.read(cx);
        let tiles: Vec<AnyElement> = settings
            .seen_accounts
            .iter()
            .enumerate()
            .map(|(i, account)| account_tile(i, account, &self.state, state))
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .text_size(px(22.))
                    .font_weight(theme::BOLD)
                    .child("Accounts"),
            )
            .map(|d| {
                if tiles.is_empty() {
                    d.child(
                        div()
                            .w(px(TILE_WIDTH))
                            .h(px(TILE_HEIGHT))
                            .flex()
                            .items_center()
                            .justify_center()
                            .px(px(24.))
                            .rounded(theme::RADIUS_CARD)
                            .border_1()
                            .border_dashed()
                            .border_color(theme::SHADE5)
                            .text_size(theme::LABEL)
                            .text_color(theme::SHADE2)
                            .text_center()
                            .child(div().w_full().child(
                                "Accounts show up here after they log in to the League client \
                                 on this computer.",
                            )),
                    )
                } else {
                    d.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_x(px(15.))
                            .gap_y(px(22.))
                            .children(tiles),
                    )
                }
            })
    }

    fn imports(&self, settings: &Settings) -> Div {
        titled_group(
            "Builds Importing",
            vec![
                self.toggle_row(
                    "settings-import-runes",
                    "Auto import runes",
                    "Load the build's rune page into the League of Legends client when you lock \
                     in a champion.",
                    settings.auto_import_runes,
                    |s, on| s.auto_import_runes = on,
                ),
                self.toggle_row(
                    "settings-import-items",
                    "Auto import items",
                    "Write the build's item set for the in-game item shop.",
                    settings.auto_import_items,
                    |s, on| s.auto_import_items = on,
                ),
                self.toggle_row(
                    "settings-import-spells",
                    "Auto import summoner spells",
                    "Pick the build's summoner spells in the League of Legends client.",
                    settings.auto_import_spells,
                    |s, on| s.auto_import_spells = on,
                ),
                row(
                    "Flash placement",
                    "The key Flash goes on when importing summoner spells.",
                    self.pills(
                        "settings-flash",
                        &[(FlashKey::D, "[D]"), (FlashKey::F, "[F]")],
                        settings.flash_key,
                        |s, key| s.flash_key = key,
                    ),
                ),
                row(
                    "Rune page name",
                    "Prefix of the rune pages and item sets Riftlight creates. Pages with this \
                     prefix are replaced. Saves on Enter.",
                    div().w(px(220.)).child(self.prefix_input.clone()),
                ),
                self.toggle_row(
                    "settings-replace-page",
                    "Replace a page when full",
                    "With no free rune page slot, overwrite the selected page. When off, runes \
                     are skipped.",
                    settings.replace_selected_page_when_full,
                    |s, on| s.replace_selected_page_when_full = on,
                ),
            ],
        )
    }

    fn build_source(&self, settings: &Settings) -> Div {
        let blitz = settings.build_source == BuildSource::Blitz;
        titled_group(
            "Build Source",
            vec![
                row(
                    "Build source",
                    "Where champ select imports and the champion pages get builds. Your build \
                     override files always win. Blitz.gg falls back to local stats.",
                    self.pills(
                        "settings-source",
                        &[
                            (BuildSource::Blitz, "Blitz.gg"),
                            (BuildSource::LocalStats, "Local Stats"),
                            (BuildSource::OverridesOnly, "Overrides"),
                        ],
                        settings.build_source,
                        |s, v| s.build_source = v,
                    ),
                ),
                row(
                    "Blitz.gg player pool",
                    "Ranks the Blitz.gg ranked builds are computed from.",
                    self.pills(
                        "settings-tier",
                        &[
                            (BlitzBuildTier::Standard, BlitzBuildTier::Standard.label()),
                            (BlitzBuildTier::Pro, BlitzBuildTier::Pro.label()),
                        ],
                        settings.blitz_build_tier,
                        |s, v| s.blitz_build_tier = v,
                    ),
                )
                .when(!blitz, |d| d.opacity(0.5)),
                div()
                    .flex()
                    .flex_col()
                    .child(row(
                        "Blitz.gg data URL",
                        "Base URL of the data API. Clear it and press Enter to restore the \
                         default.",
                        div().w(px(300.)).child(self.url_input.clone()),
                    ))
                    .child(note(BLITZ_NOTE, theme::SHADE3))
                    .when(!blitz, |d| d.opacity(0.5)),
            ],
        )
    }

    fn champ_select(&self, settings: &Settings) -> Div {
        group(vec![
            self.toggle_row(
                "settings-auto-accept",
                "Auto accept",
                "Accept the ready check when a match is found.",
                settings.auto_accept,
                |s, on| s.auto_accept = on,
            ),
            row(
                "Accept delay",
                "Wait this long before accepting, so you can still decline.",
                self.delay_stepper(settings.accept_delay_ms, settings.auto_accept),
            )
            .when(!settings.auto_accept, |d| d.opacity(0.5)),
        ])
    }

    fn overrides(&self) -> Div {
        let Some(paths) = &self.paths else {
            return div();
        };
        let dir = paths.builds_dir();
        let description = format!(
            "Your own builds in {} win over every build source.",
            dir.display()
        );
        group(vec![row(
            "Saved builds",
            description,
            soft_button("settings-open-builds", "Open Build Folder").on_click(move |_, _, cx| {
                // The folder may not exist before the first override.
                let _ = std::fs::create_dir_all(&dir);
                cx.open_with_system(&dir)
            }),
        )])
    }

    /// `- 2.0 s +` stepper for the accept delay. With `enabled` false
    /// (auto accept off) the steps ignore clicks.
    fn delay_stepper(&self, delay_ms: u64, enabled: bool) -> Div {
        let delay_ms = delay_ms.min(MAX_ACCEPT_DELAY_MS);
        let step = |id: &'static str, label: &'static str, enabled: bool, target: u64| {
            let state = self.state.clone();
            div()
                .id(id)
                .size(px(38.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(5.))
                .text_size(theme::SECTION)
                .font_weight(theme::SEMIBOLD)
                .child(label)
                .map(|d| {
                    if enabled {
                        d.text_color(theme::SHADE1)
                            .cursor_pointer()
                            .hover(|s| s.bg(theme::SHADE5).text_color(theme::TEXT))
                            .on_click(move |_, _, cx| {
                                state.update(cx, |state, cx| {
                                    state.update_settings(|s| s.accept_delay_ms = target, cx)
                                })
                            })
                    } else {
                        d.text_color(theme::SHADE3)
                    }
                })
        };
        div()
            .flex()
            .items_center()
            .p(px(4.))
            .rounded(px(8.))
            .bg(theme::PILL_TRACK)
            .child(step(
                "settings-delay-down",
                "\u{2212}",
                enabled && delay_ms > 0,
                delay_ms.saturating_sub(DELAY_STEP_MS),
            ))
            .child(
                tabular(div())
                    .w(px(56.))
                    .text_center()
                    .text_size(theme::TAB)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::TEXT)
                    .child(format!("{:.1} s", delay_ms as f64 / 1000.0)),
            )
            .child(step(
                "settings-delay-up",
                "+",
                enabled && delay_ms < MAX_ACCEPT_DELAY_MS,
                (delay_ms + DELAY_STEP_MS).min(MAX_ACCEPT_DELAY_MS),
            ))
    }
}

/// A 290x138 account tile: the profile icon over a dimmed, enlarged copy of
/// itself, inside a border with a dark gap, the Riot ID below. Clicking
/// opens the profile.
fn account_tile(
    index: usize,
    account: &SeenAccount,
    entity: &gpui::Entity<AppState>,
    state: &AppState,
) -> AnyElement {
    let icon_path = state.profile_icon_image(account.profile_icon_id);
    let riot_id = account.riot_id();
    let own = state
        .summoner
        .as_ref()
        .is_some_and(|s| s.puuid == account.puuid);
    let backdrop: Option<AnyElement> = icon_path.clone().map(|path| {
        // Round corners of its own: gpui clips children to a square.
        sized_img(path)
            .absolute()
            .inset_0()
            .size_full()
            .rounded(px(11.))
            .object_fit(ObjectFit::Cover)
            .opacity(0.22)
            .into_any_element()
    });
    let entity = entity.clone();
    let target = riot_id.clone();
    let tile: Stateful<Div> = div()
        .id(("settings-account-tile", index))
        .relative()
        .w(px(TILE_WIDTH))
        .h(px(TILE_HEIGHT))
        .p(px(2.))
        .rounded(px(15.))
        .border_2()
        .border_color(theme::SHADE6)
        .cursor_pointer()
        .hover(|s| s.border_color(theme::SHADE5))
        .on_click(move |_, _, cx| {
            let target = target.clone();
            entity.update(cx, |s, cx| {
                s.set_modal(None, cx);
                if own {
                    s.open_profile(false, ProfileTab::Overview, cx);
                } else {
                    s.lookup_summoner(&target, cx);
                    s.open_profile(true, ProfileTab::Overview, cx);
                }
            })
        })
        .child(
            div()
                .relative()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(11.))
                .bg(theme::SHADE7)
                .children(backdrop)
                .child(avatar(icon_path, &account.game_name, px(68.))),
        );
    div()
        .w(px(TILE_WIDTH))
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(tile)
        .child(
            div()
                .px(px(12.))
                .text_size(theme::TAB)
                .font_weight(theme::SEMIBOLD)
                .child(SharedString::from(truncate_chars(&riot_id, 20))),
        )
        .into_any_element()
}
