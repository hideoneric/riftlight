//! User build overrides: `<config>/builds/<ChampionId>.json`.

use std::collections::HashMap;
use std::path::Path;

use crate::error::{Error, Result};
use crate::model::Build;

/// Builds the user wrote by hand. They win over computed builds.
///
/// Each file is named after the Data Dragon champion id (`Ahri.json`,
/// `MonkeyKing.json`) and holds one [`Build`] as JSON with camelCase keys.
/// Missing fields take their defaults, so a file may set only `runes`.
/// Lookups ignore ASCII case, because file name case is not reliable across
/// file systems.
#[derive(Debug, Clone, Default)]
pub struct Overrides {
    builds: HashMap<String, Build>,
}

impl Overrides {
    /// Loads every `*.json` file in `dir`. A missing directory gives no
    /// overrides; a file that does not parse is skipped with a warning so one
    /// bad file does not hide the others.
    pub fn load(dir: &Path) -> Result<Overrides> {
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Overrides::default()),
            Err(source) => {
                return Err(Error::Io {
                    path: dir.to_owned(),
                    source,
                });
            }
        };
        let mut builds = HashMap::new();
        for entry in entries {
            let path = match entry {
                Ok(entry) => entry.path(),
                Err(source) => {
                    return Err(Error::Io {
                        path: dir.to_owned(),
                        source,
                    });
                }
            };
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let parsed = std::fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|bytes| {
                    serde_json::from_slice::<Build>(&bytes).map_err(|e| e.to_string())
                });
            match parsed {
                Ok(build) => {
                    builds.insert(name.to_ascii_lowercase(), build);
                }
                Err(error) => {
                    tracing::warn!(path = %path.display(), %error, "skipping invalid build override");
                }
            }
        }
        Ok(Overrides { builds })
    }

    /// Adds or replaces an override in memory.
    pub fn insert(&mut self, champion_key: &str, build: Build) {
        self.builds.insert(champion_key.to_ascii_lowercase(), build);
    }

    /// The override for a Data Dragon champion id such as `"Ahri"`.
    pub fn get(&self, champion_key: &str) -> Option<&Build> {
        self.builds.get(&champion_key.to_ascii_lowercase())
    }

    /// The override when one exists, else `computed`.
    pub fn resolve(&self, champion_key: &str, computed: Option<Build>) -> Option<Build> {
        self.get(champion_key).cloned().or(computed)
    }

    /// Number of loaded overrides.
    pub fn len(&self) -> usize {
        self.builds.len()
    }

    /// True when no override is loaded.
    pub fn is_empty(&self) -> bool {
        self.builds.is_empty()
    }
}
