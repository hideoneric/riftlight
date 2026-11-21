//! Assets compiled into the binary.
//!
//! gpui loads `svg()` paths through the [`AssetSource`] given to
//! `Application::with_assets`. Riftlight's icons are original line icons in
//! `crates/app/assets/icons/`, embedded with `include_bytes!`. Use the
//! constants in [`icons`] instead of writing paths by hand.

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

/// Paths of the embedded icons, for `svg().path(..)`.
pub mod icons {
    /// Home (profile).
    pub const HOME: &str = "icons/home.svg";
    /// Champion select.
    pub const SWORDS: &str = "icons/swords.svg";
    /// Champions and tier list.
    pub const GRID: &str = "icons/grid.svg";
    /// Live game.
    pub const RADAR: &str = "icons/radar.svg";
    /// Summoner search.
    pub const SEARCH: &str = "icons/search.svg";
    /// Settings.
    pub const GEAR: &str = "icons/gear.svg";
    /// Back.
    pub const CHEVRON_LEFT: &str = "icons/chevron-left.svg";
    /// Forward.
    pub const CHEVRON_RIGHT: &str = "icons/chevron-right.svg";
    /// Close (window control, toast dismiss).
    pub const CLOSE: &str = "icons/close.svg";
    /// Minimize window.
    pub const MINIMIZE: &str = "icons/minimize.svg";
    /// Maximize or restore window.
    pub const MAXIMIZE: &str = "icons/maximize.svg";
    /// Riftlight app mark.
    pub const LOGO: &str = "icons/logo.svg";
    /// Dropdown caret.
    pub const CARET_DOWN: &str = "icons/caret-down.svg";
    /// Copy link.
    pub const LINK: &str = "icons/link.svg";
    /// Top lane.
    pub const ROLE_TOP: &str = "icons/role-top.svg";
    /// Jungle.
    pub const ROLE_JUNGLE: &str = "icons/role-jungle.svg";
    /// Mid lane.
    pub const ROLE_MID: &str = "icons/role-mid.svg";
    /// Bot lane.
    pub const ROLE_BOT: &str = "icons/role-bot.svg";
    /// Support.
    pub const ROLE_SUPPORT: &str = "icons/role-support.svg";
}

/// Every embedded file, by asset path.
const FILES: &[(&str, &[u8])] = &[
    (icons::HOME, include_bytes!("../assets/icons/home.svg")),
    (icons::SWORDS, include_bytes!("../assets/icons/swords.svg")),
    (icons::GRID, include_bytes!("../assets/icons/grid.svg")),
    (icons::RADAR, include_bytes!("../assets/icons/radar.svg")),
    (icons::SEARCH, include_bytes!("../assets/icons/search.svg")),
    (icons::GEAR, include_bytes!("../assets/icons/gear.svg")),
    (
        icons::CHEVRON_LEFT,
        include_bytes!("../assets/icons/chevron-left.svg"),
    ),
    (
        icons::CHEVRON_RIGHT,
        include_bytes!("../assets/icons/chevron-right.svg"),
    ),
    (icons::CLOSE, include_bytes!("../assets/icons/close.svg")),
    (
        icons::MINIMIZE,
        include_bytes!("../assets/icons/minimize.svg"),
    ),
    (
        icons::MAXIMIZE,
        include_bytes!("../assets/icons/maximize.svg"),
    ),
    (icons::LOGO, include_bytes!("../assets/icons/logo.svg")),
    (
        icons::CARET_DOWN,
        include_bytes!("../assets/icons/caret-down.svg"),
    ),
    (icons::LINK, include_bytes!("../assets/icons/link.svg")),
    (
        icons::ROLE_TOP,
        include_bytes!("../assets/icons/role-top.svg"),
    ),
    (
        icons::ROLE_JUNGLE,
        include_bytes!("../assets/icons/role-jungle.svg"),
    ),
    (
        icons::ROLE_MID,
        include_bytes!("../assets/icons/role-mid.svg"),
    ),
    (
        icons::ROLE_BOT,
        include_bytes!("../assets/icons/role-bot.svg"),
    ),
    (
        icons::ROLE_SUPPORT,
        include_bytes!("../assets/icons/role-support.svg"),
    ),
];

/// The app's [`AssetSource`]: a fixed table of embedded files.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(FILES
            .iter()
            .find(|(p, _)| *p == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(FILES
            .iter()
            .filter(|(p, _)| p.starts_with(path))
            .map(|(p, _)| SharedString::from(*p))
            .collect())
    }
}
