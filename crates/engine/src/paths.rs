//! Where Riftlight keeps its files.
//!
//! The default locations come from
//! `directories::ProjectDirs::from("gg", "riftlight", "Riftlight")`. On Windows
//! that is `%APPDATA%\riftlight\Riftlight\{config,data}` and
//! `%LOCALAPPDATA%\riftlight\Riftlight\cache`; on Linux, where Riftlight is
//! developed, `~/.config/riftlight`, `~/.local/share/riftlight` and
//! `~/.cache/riftlight`. Tests use [`Paths::under`] to keep everything in a
//! temporary directory.

use std::io;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;

/// Config, data and cache directories.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// `settings.toml` and `builds/`.
    pub config_dir: PathBuf,
    /// `stats.sqlite` and `last_profile.json`.
    pub data_dir: PathBuf,
    /// `ddragon/`, `images/` and `updates/`.
    pub cache_dir: PathBuf,
}

impl Paths {
    /// The platform's standard directories for Riftlight, or `None` when no
    /// home directory can be found.
    pub fn from_project_dirs() -> Option<Paths> {
        let dirs = ProjectDirs::from("gg", "riftlight", "Riftlight")?;
        Some(Paths {
            config_dir: dirs.config_dir().to_path_buf(),
            data_dir: dirs.data_dir().to_path_buf(),
            cache_dir: dirs.cache_dir().to_path_buf(),
        })
    }

    /// `root/config`, `root/data` and `root/cache`. For tests and portable
    /// installs.
    pub fn under(root: &Path) -> Paths {
        Paths {
            config_dir: root.join("config"),
            data_dir: root.join("data"),
            cache_dir: root.join("cache"),
        }
    }

    /// `<config>/settings.toml`.
    pub fn settings_file(&self) -> PathBuf {
        self.config_dir.join("settings.toml")
    }

    /// `<config>/lp_history.json`, recorded ranked standings.
    pub fn lp_history_file(&self) -> PathBuf {
        self.config_dir.join("lp_history.json")
    }

    /// `<config>/builds`, the build override directory.
    pub fn builds_dir(&self) -> PathBuf {
        self.config_dir.join("builds")
    }

    /// `<data>/stats.sqlite`.
    pub fn stats_db(&self) -> PathBuf {
        self.data_dir.join("stats.sqlite")
    }

    /// `<data>/last_profile.json`, the logged-in player's last profile.
    pub fn last_profile_file(&self) -> PathBuf {
        self.data_dir.join("last_profile.json")
    }

    /// `<cache>/ddragon`.
    pub fn ddragon_dir(&self) -> PathBuf {
        self.cache_dir.join("ddragon")
    }

    /// `<cache>/images`.
    pub fn images_dir(&self) -> PathBuf {
        self.cache_dir.join("images")
    }

    /// `<cache>/updates`, where a downloaded update waits to be installed.
    pub fn updates_dir(&self) -> PathBuf {
        self.cache_dir.join("updates")
    }

    /// Creates the three directories if they do not exist.
    pub fn create_dirs(&self) -> io::Result<()> {
        for dir in [&self.config_dir, &self.data_dir, &self.cache_dir] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn under_root_layout() {
        let p = Paths::under(Path::new("/tmp/rl"));
        assert_eq!(p.settings_file(), Path::new("/tmp/rl/config/settings.toml"));
        assert_eq!(p.builds_dir(), Path::new("/tmp/rl/config/builds"));
        assert_eq!(p.stats_db(), Path::new("/tmp/rl/data/stats.sqlite"));
        assert_eq!(
            p.last_profile_file(),
            Path::new("/tmp/rl/data/last_profile.json")
        );
        assert_eq!(p.ddragon_dir(), Path::new("/tmp/rl/cache/ddragon"));
        assert_eq!(p.images_dir(), Path::new("/tmp/rl/cache/images"));
        assert_eq!(p.updates_dir(), Path::new("/tmp/rl/cache/updates"));
    }
}
