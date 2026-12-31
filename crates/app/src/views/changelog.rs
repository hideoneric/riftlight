//! The changelog dialog: Riftlight's releases on the left (version, "Latest"
//! tag, age), the selected release's notes on the right, grouped in
//! sections with an icon heading. The notes are a static list in
//! [`RELEASES`], newest first.

use gpui::{
    Context, Entity, IntoElement, Render, ScrollHandle, SharedString, Subscription, Window, div,
    prelude::*, px,
};

use crate::assets::icons;
use crate::components::{icon, scroll_container};
use crate::state::AppState;
use crate::theme;
use crate::views::dialogs::dialog_header;

/// One release.
struct Release {
    version: &'static str,
    /// Release date (year, month, day); `None` while in development.
    date: Option<(i64, u32, u32)>,
    sections: &'static [Section],
}

/// A group of notes under an icon heading.
struct Section {
    title: &'static str,
    icon: &'static str,
    color: gpui::Rgba,
    notes: &'static [Note],
}

/// A heading with a paragraph and optional bullets.
struct Note {
    heading: &'static str,
    body: &'static str,
    bullets: &'static [&'static str],
}

/// Riftlight's releases, newest first.
const RELEASES: &[Release] = &[
    Release {
        version: "v0.2.0",
        date: None,
        sections: &[
            Section {
                title: "General",
                icon: icons::LOGO,
                color: theme::PRIMARY,
                notes: &[
                    Note {
                        heading: "New look",
                        body: "Every page was rebuilt with a title bar, a navigation row with \
                               menus, and a page column that matches the rest of the app.",
                        bullets: &[],
                    },
                    Note {
                        heading: "Settings dialog",
                        body: "Settings now open in a dialog with App, League of Legends, \
                               Overlays and Account sections. Changes still save at once.",
                        bullets: &[],
                    },
                    Note {
                        heading: "Help",
                        body: "Send feedback from the title bar: Riftlight opens a prefilled \
                               issue on the project page in your browser. The Support page \
                               links to the project.",
                        bullets: &[],
                    },
                ],
            },
            Section {
                title: "League of Legends",
                icon: icons::GAME_LEAGUE,
                color: theme::ACCENT,
                notes: &[
                    Note {
                        heading: "Overlays list",
                        body: "Each overlay has its own switch, and Customize opens its \
                               options in place.",
                        bullets: &[],
                    },
                    Note {
                        heading: "Accounts",
                        body: "Riftlight remembers the League accounts that log in on this \
                               computer and lists them under Settings and Account.",
                        bullets: &[],
                    },
                    Note {
                        heading: "Language",
                        body: "Pick the language of champion, item, rune and spell names from \
                               the title bar.",
                        bullets: &[],
                    },
                ],
            },
        ],
    },
    Release {
        version: "v0.1.14",
        date: Some((2026, 12, 31)),
        sections: &[
            Section {
                title: "Overlays",
                icon: icons::GAME_LEAGUE,
                color: theme::ACCENT,
                notes: &[
                    Note {
                        heading: "Clicks reach the game",
                        body: "Clicking on an overlay no longer takes you out of the game. Only \
                               its buttons and handles still react to the mouse.",
                        bullets: &[],
                    },
                    Note {
                        heading: "Shorter objective alerts",
                        body: "The alert shows for 5 seconds when an objective is one minute \
                               away. Its size, duration and reminder times can be changed in \
                               the overlay settings, and now take effect.",
                        bullets: &[],
                    },
                    Note {
                        heading: "Gold difference",
                        body: "The item gold difference shows whenever the scoreboard is open, \
                               has a new look, and compares the whole teams as well as each \
                               lane.",
                        bullets: &[],
                    },
                    Note {
                        heading: "Exact CS per minute",
                        body: "Riftlight reads your creep score from the screen, so the number \
                               follows every minion instead of every tenth.",
                        bullets: &[],
                    },
                    Note {
                        heading: "Loading screen",
                        body: "The cards lie on the game's own champion cards, and they are \
                               gone once the game starts. Arena has no loading overlay.",
                        bullets: &[],
                    },
                    Note {
                        heading: "Smaller fixes",
                        body: "Benchmarks show numbers from the first second, and the timer \
                               panel has room for every monster and camp.",
                        bullets: &[],
                    },
                ],
            },
            Section {
                title: "General",
                icon: icons::LOGO,
                color: theme::PRIMARY,
                notes: &[
                    Note {
                        heading: "Narrow windows",
                        body: "Rune trees stay next to each other and shrink to fit.",
                        bullets: &[],
                    },
                    Note {
                        heading: "macOS title bar",
                        body: "The logo no longer sits under the window buttons.",
                        bullets: &[],
                    },
                ],
            },
        ],
    },
    Release {
        version: "v0.1.13",
        date: Some((2026, 12, 28)),
        sections: &[Section {
            title: "General",
            icon: icons::LOGO,
            color: theme::PRIMARY,
            notes: &[
                Note {
                    heading: "One click to update",
                    body: "When a new version is out, a green Update button shows beside the \
                           logo. Click it once and Riftlight downloads the update, installs it \
                           and restarts. The popup about new versions is gone.",
                    bullets: &[],
                },
                Note {
                    heading: "Tidier messages",
                    body: "Messages have a new look and show at the top right. Long ones wrap, \
                           so the close button stays inside the box.",
                    bullets: &[],
                },
                Note {
                    heading: "Smooth scrollbar",
                    body: "The scrollbar moves along while you scroll. Before, it stood still \
                           and then jumped to its place.",
                    bullets: &[],
                },
            ],
        }],
    },
    Release {
        version: "v0.1.12",
        date: Some((2026, 12, 23)),
        sections: &[Section {
            title: "General",
            icon: icons::LOGO,
            color: theme::PRIMARY,
            notes: &[Note {
                heading: "Your profile without League",
                body: "While the League client is closed, Riftlight opens the profile of the \
                       last account that logged in, with its ranks, recent games and LP \
                       history. Log in to League once with this version to save it.",
                bullets: &[],
            }],
        }],
    },
    Release {
        version: "v0.1.11",
        date: Some((2026, 12, 23)),
        sections: &[Section {
            title: "General",
            icon: icons::LOGO,
            color: theme::PRIMARY,
            notes: &[Note {
                heading: "Your account stays visible",
                body: "While the League client is closed, the title bar, the profile switcher \
                       and the settings show the last account that logged in instead of \
                       \"Offline\" and \"Not signed in\".",
                bullets: &[],
            }],
        }],
    },
    Release {
        version: "v0.1.10",
        date: Some((2026, 12, 23)),
        sections: &[
            Section {
                title: "General",
                icon: icons::LOGO,
                color: theme::PRIMARY,
                notes: &[
                    Note {
                        heading: "Refreshed design",
                        body: "Every page has softer cards, larger text, clearer tables and \
                               more champion art.",
                        bullets: &[
                            "Scroll areas have a scrollbar you can drag.",
                            "The changelog button stays blue until you have read the notes of \
                             your version.",
                        ],
                    },
                    Note {
                        heading: "Overlays on macOS",
                        body: "The in-game overlays now open in front of League's borderless \
                               window.",
                        bullets: &[],
                    },
                ],
            },
            Section {
                title: "League of Legends",
                icon: icons::GAME_LEAGUE,
                color: theme::ACCENT,
                notes: &[
                    Note {
                        heading: "Profile and match details",
                        body: "Match cards show more stats, and match details have a clearer \
                               overview, timeline and graphs.",
                        bullets: &[
                            "Your profile shows your Arena God Challenge progress.",
                            "Share copies the summary card of an Arena or ARAM Mayhem game as \
                             an image.",
                        ],
                    },
                    Note {
                        heading: "Champion pages",
                        body: "The crown button switches to builds from high-elo games, and a \
                               small arrow marks builds whose win rate changed since the last \
                               patch.",
                        bullets: &[],
                    },
                    Note {
                        heading: "Champion select and Live Game",
                        body: "Player cards show champion art and rank frames, and the damage \
                               bars no longer cut off their percent.",
                        bullets: &[],
                    },
                    Note {
                        heading: "In-game overlays",
                        body: "You can close an objective alert until the next spawn, and set \
                               how transparent the overlays get under the pointer.",
                        bullets: &[
                            "The benchmark box shows its lock and gear only under the pointer. \
                             Turn off Hide Settings to always show them.",
                        ],
                    },
                ],
            },
        ],
    },
    Release {
        version: "v0.1.9",
        date: Some((2026, 12, 22)),
        sections: &[
            Section {
                title: "General",
                icon: icons::LOGO,
                color: theme::PRIMARY,
                notes: &[Note {
                    heading: "Updates from inside the app",
                    body: "The Update button now downloads the new version, checks it, \
                           installs it and starts Riftlight again.",
                    bullets: &[],
                }],
            },
            Section {
                title: "League of Legends",
                icon: icons::GAME_LEAGUE,
                color: theme::ACCENT,
                notes: &[
                    Note {
                        heading: "In-game overlays",
                        body: "The overlays show again in real games, and only while the game \
                               is in front.",
                        bullets: &[
                            "The switch for all overlays is on the Overlays tab.",
                            "Ultimate ranks and relic timers follow the minimap's size and \
                             corner.",
                            "The thin border around the overlays is gone.",
                        ],
                    },
                    Note {
                        heading: "Tiers for offered augments and items",
                        body: "When ARAM Mayhem or Arena offers you three cards, Riftlight reads \
                               their names from the screen and shows their tiers below them.",
                        bullets: &[],
                    },
                    Note {
                        heading: "After a game",
                        body: "The Live Game page shows the match details scoreboard, and \
                               switches to the full match details once the game is listed.",
                        bullets: &[],
                    },
                    Note {
                        heading: "Pro builds",
                        body: "Rows show the completed items instead of the starting potions.",
                        bullets: &[],
                    },
                ],
            },
        ],
    },
    Release {
        version: "v0.1.8",
        date: Some((2026, 12, 17)),
        sections: &[Section {
            title: "League of Legends",
            icon: icons::GAME_LEAGUE,
            color: theme::ACCENT,
            notes: &[Note {
                heading: "ARAM Mayhem champion cards",
                body: "Pick a Champion in ARAM Mayhem champ select now shows the champions \
                       the client offers you, in the client's order, and the cards fit \
                       inside the panel. Plain ARAM goes straight to builds.",
                bullets: &[],
            }],
        }],
    },
    Release {
        version: "v0.1.7",
        date: Some((2026, 12, 17)),
        sections: &[Section {
            title: "League of Legends",
            icon: icons::GAME_LEAGUE,
            color: theme::ACCENT,
            notes: &[
                Note {
                    heading: "ARAM and ARAM Mayhem builds in Live Game",
                    body: "The Live Game build panel now loads ARAM builds on the Howling \
                           Abyss instead of ranked ones. ARAM Mayhem hides the rune page, and \
                           player cards show each player's mastery.",
                    bullets: &[],
                },
                Note {
                    heading: "Skill order and build order",
                    body: "The skill order uses new colors for Q, W, E and R and shows the \
                           passive. Build Order lists the most played order of each core \
                           item, not just the core items.",
                    bullets: &[],
                },
                Note {
                    heading: "Champ select in ARAM",
                    body: "Mastery now comes from the League client, so it shows without a \
                           Riot API key. ARAM champ select also lists one-trick and pro \
                           builds.",
                    bullets: &[],
                },
                Note {
                    heading: "Post game",
                    body: "ARAM Mayhem games are no longer named KIWI. Once the game is in \
                           your match history, Live Game shows its match details.",
                    bullets: &[],
                },
            ],
        }],
    },
    Release {
        version: "v0.1.6",
        date: Some((2026, 12, 15)),
        sections: &[Section {
            title: "League of Legends",
            icon: icons::GAME_LEAGUE,
            color: theme::ACCENT,
            notes: &[Note {
                heading: "Live Game build panel fits its content",
                body: "The Builds panel on the Live Game page now ends right below the skill \
                       order. Before, it stretched hundreds of pixels past its last row and \
                       left an empty box at the bottom of the page, in every game mode.",
                bullets: &[],
            }],
        }],
    },
    Release {
        version: "v0.1.5",
        date: Some((2026, 12, 15)),
        sections: &[Section {
            title: "League of Legends",
            icon: icons::GAME_LEAGUE,
            color: theme::ACCENT,
            notes: &[Note {
                heading: "Skill order in item sets",
                body: "Imported item sets show the skill order in the shop: the first three \
                       level-ups and which ability to max first. Aphelios' points show the \
                       stat they buy, and Udyr's max order includes R.",
                bullets: &[],
            }],
        }],
    },
    Release {
        version: "v0.1.4",
        date: Some((2026, 12, 15)),
        sections: &[Section {
            title: "General",
            icon: icons::LOGO,
            color: theme::PRIMARY,
            notes: &[Note {
                heading: "Smoother scrolling",
                body: "The mouse wheel now scrolls long pages more smoothly, especially on \
                       high refresh rate displays. Quick wheel turns keep their momentum \
                       until you change direction.",
                bullets: &[],
            }],
        }],
    },
    Release {
        version: "v0.1.3",
        date: Some((2026, 12, 15)),
        sections: &[Section {
            title: "General",
            icon: icons::LOGO,
            color: theme::PRIMARY,
            notes: &[
                Note {
                    heading: "Finding the League client",
                    body: "On Windows, Riftlight now opens only the League client to connect to \
                           it. It no longer opens the game or any other program, and it finds \
                           the client faster.",
                    bullets: &[],
                },
                Note {
                    heading: "Hidden players",
                    body: "Players the game hides in champ select stay anonymous. Riftlight no \
                           longer looks up their name, rank or recent games.",
                    bullets: &[],
                },
            ],
        }],
    },
    Release {
        version: "v0.1.2",
        date: Some((2026, 12, 14)),
        sections: &[Section {
            title: "General",
            icon: icons::LOGO,
            color: theme::PRIMARY,
            notes: &[
                Note {
                    heading: "Faster pages",
                    body: "Pages open in about one frame instead of waiting up to two seconds. \
                           Pointing at a menu entry loads its page before the click, and going \
                           back to one of the last four pages shows it at once.",
                    bullets: &[],
                },
                Note {
                    heading: "Champions and players",
                    body: "Reopening a champion or looking up a player again shows the last \
                           answer right away while a new one loads.",
                    bullets: &[],
                },
            ],
        }],
    },
    Release {
        version: "v0.1.1",
        date: Some((2026, 12, 14)),
        sections: &[Section {
            title: "General",
            icon: icons::LOGO,
            color: theme::PRIMARY,
            notes: &[
                Note {
                    heading: "Scrolling",
                    body: "The mouse wheel scrolls like a browser: each step eases out, quick \
                           steps add up, and a list inside a page scrolls without moving the \
                           page.",
                    bullets: &[],
                },
                Note {
                    heading: "Window on Windows",
                    body: "Dragging the title bar moves the window again, and the minimize, \
                           maximize and close buttons work.",
                    bullets: &[],
                },
            ],
        }],
    },
    Release {
        version: "v0.1.0",
        date: Some((2026, 11, 21)),
        sections: &[
            Section {
                title: "General",
                icon: icons::LOGO,
                color: theme::PRIMARY,
                notes: &[Note {
                    heading: "First version",
                    body: "Riftlight connects to the League client on this computer and to a \
                           running game. It never reads game memory and never plays for you.",
                    bullets: &[
                        "Demo mode (RIFTLIGHT_DEMO=1) fills every page with invented data.",
                        "Settings are saved to a private file as soon as you change them.",
                    ],
                }],
            },
            Section {
                title: "League of Legends",
                icon: icons::GAME_LEAGUE,
                color: theme::ACCENT,
                notes: &[
                    Note {
                        heading: "Champion select",
                        body: "Builds for your champion and role, imported when you lock in.",
                        bullets: &[
                            "Rune pages are overwritten in place and never deleted.",
                            "Item sets and summoner spells, with Flash on the key you choose.",
                            "Ready checks can be accepted automatically after a delay.",
                        ],
                    },
                    Note {
                        heading: "Builds and tier lists",
                        body: "Champion pages and tier lists from Blitz.gg's public data, with \
                               statistics from crawled ranked matches as a fallback.",
                        bullets: &[],
                    },
                    Note {
                        heading: "Live game",
                        body: "A live scoreboard, objective timers and a small always-on-top \
                               timer window.",
                        bullets: &[],
                    },
                    Note {
                        heading: "Profiles",
                        body: "Your profile and match history from the client, and summoner \
                               search with your own Riot API key.",
                        bullets: &[],
                    },
                ],
            },
        ],
    },
];

/// The changelog dialog's content.
pub struct ChangelogDialog {
    state: Entity<AppState>,
    selected: usize,
    /// Scroll position of the version list, for its scrollbar.
    list_scroll: ScrollHandle,
    _observe: Subscription,
}

impl ChangelogDialog {
    /// Creates the dialog content. Called once by `Pages::new`.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |_, _, cx| cx.notify());
        ChangelogDialog {
            state,
            selected: 0,
            list_scroll: ScrollHandle::new(),
            _observe,
        }
    }
}

impl Render for ChangelogDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let today = days_since_epoch_now();
        let list = RELEASES.iter().enumerate().map(|(i, release)| {
            let selected = i == self.selected;
            div()
                .id(("changelog-release", i))
                .w(px(156.))
                .flex()
                .flex_col()
                .gap(px(3.))
                .px(px(16.))
                .py(px(14.))
                .rounded(px(6.))
                .cursor_pointer()
                .when(selected, |d| d.bg(theme::SHADE6))
                .when(!selected, |d| d.hover(|s| s.bg(theme::SHADE7)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected = i;
                    cx.notify();
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_size(px(17.))
                                .line_height(px(22.))
                                .font_weight(theme::SEMIBOLD)
                                .text_color(if selected { theme::TEXT } else { theme::SHADE2 })
                                .child(release.version),
                        )
                        .when(i == 0, |d| {
                            d.child(
                                div()
                                    .text_size(theme::META)
                                    .font_weight(theme::SEMIBOLD)
                                    .text_color(theme::BLUE)
                                    .child("Latest"),
                            )
                        }),
                )
                .child(
                    div()
                        .text_size(theme::META)
                        .line_height(px(16.))
                        .font_weight(if selected {
                            theme::SEMIBOLD
                        } else {
                            theme::REGULAR
                        })
                        .text_color(if selected { theme::TEXT } else { theme::SHADE2 })
                        .child(SharedString::from(age_label(release.date, today))),
                )
        });

        let release = &RELEASES[self.selected.min(RELEASES.len() - 1)];
        let sections = release.sections.iter().map(|section| {
            div()
                .flex()
                .flex_col()
                .gap(px(20.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .mb(px(-4.))
                        .child(
                            div()
                                .size(px(28.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(4.))
                                .bg(theme::alpha(section.color, 0.18))
                                .child(icon(
                                    // Riot's emblem replaces the drawn one
                                    // once it is downloaded.
                                    if section.icon == icons::GAME_LEAGUE {
                                        crate::components::league_icon()
                                    } else {
                                        section.icon
                                    },
                                    px(18.),
                                    section.color,
                                )),
                        )
                        .child(
                            div()
                                .text_size(px(26.))
                                .font_weight(theme::SEMIBOLD)
                                .child(section.title),
                        ),
                )
                .children(section.notes.iter().map(|note| {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .child(
                            div()
                                .text_size(theme::HEADING)
                                .font_weight(theme::SEMIBOLD)
                                .child(note.heading),
                        )
                        .child(
                            div()
                                .text_size(theme::SECTION)
                                .line_height(px(23.))
                                .font_weight(theme::MEDIUM)
                                .text_color(theme::SHADE2)
                                .child(note.body),
                        )
                        .children(note.bullets.iter().map(|bullet| {
                            div()
                                .flex()
                                .gap(px(10.))
                                .pl(px(6.))
                                .text_size(theme::SECTION)
                                .line_height(px(23.))
                                .font_weight(theme::MEDIUM)
                                .text_color(theme::SHADE2)
                                .child("\u{2022}")
                                .child(div().flex_1().child(*bullet))
                        }))
                }))
        });

        div()
            .id("changelog-dialog")
            .w(px(800.))
            .h(px(714.))
            .flex()
            .flex_col()
            .rounded(px(12.))
            .bg(theme::SHADE9)
            .border_1()
            .border_color(theme::SHADE6)
            .child(dialog_header("Riftlight Changelog", &self.state))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .pl(px(20.))
                    .pb(px(20.))
                    .child(
                        div().w(px(182.)).flex_none().h_full().child(
                            scroll_container(
                                "changelog-list",
                                div().flex().flex_col().children(list),
                            )
                            .track_scroll(&self.list_scroll),
                        ),
                    )
                    .child(
                        div().flex_1().min_w_0().h_full().child(scroll_container(
                            "changelog-notes",
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(60.))
                                .pl(px(58.))
                                .pr(px(60.))
                                .pt(px(7.))
                                .pb(px(24.))
                                .children(sections),
                        )),
                    ),
            )
    }
}

/// Days since 1970-01-01 now, in UTC.
fn days_since_epoch_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| (d.as_secs() / 86_400) as i64)
        .unwrap_or(0)
}

/// Days since 1970-01-01 of a civil date (Howard Hinnant's
/// `days_from_civil`).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = i64::from(m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// "Today", "Yesterday", "3 Days Ago", "Last Week", "2 Weeks Ago", "Last
/// Month", "4 Months Ago"; "In Development" without a date.
fn age_label(date: Option<(i64, u32, u32)>, today: i64) -> String {
    let Some((y, m, d)) = date else {
        return "In Development".to_owned();
    };
    let days = (today - days_from_civil(y, m, d)).max(0);
    match days {
        0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        2..=6 => format!("{days} Days Ago"),
        7..=13 => "Last Week".to_owned(),
        14..=29 => format!("{} Weeks Ago", days / 7),
        30..=59 => "Last Month".to_owned(),
        60..=364 => format!("{} Months Ago", days / 30),
        _ => "Over a Year Ago".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates_count_days() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(days_from_civil(2026, 11, 21), 20_778);
    }

    #[test]
    fn ages_read_like_the_reference() {
        let release = days_from_civil(2026, 11, 21);
        let date = Some((2026, 11, 21));
        assert_eq!(age_label(date, release), "Today");
        assert_eq!(age_label(date, release + 2), "2 Days Ago");
        assert_eq!(age_label(date, release + 8), "Last Week");
        assert_eq!(age_label(date, release + 21), "3 Weeks Ago");
        assert_eq!(age_label(date, release + 40), "Last Month");
        assert_eq!(age_label(None, release), "In Development");
    }

    #[test]
    fn the_running_version_is_listed() {
        let version = concat!("v", env!("CARGO_PKG_VERSION"));
        assert!(RELEASES.iter().any(|r| r.version == version));
    }
}
