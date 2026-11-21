//! Small file helpers shared by the JSON and image caches.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::io::AsyncWriteExt;

use crate::error::{Error, Result};

/// Writes `bytes` to `path` so readers never see a partial file.
///
/// The data goes to a temporary file in the same directory, which is synced
/// and then renamed over `path`. Parent directories are created as needed.
pub(crate) async fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let dir = path
        .parent()
        .ok_or_else(|| Error::InvalidName(path.display().to_string()))?;
    let file_name = path
        .file_name()
        .ok_or_else(|| Error::InvalidName(path.display().to_string()))?
        .to_string_lossy();
    tokio::fs::create_dir_all(dir)
        .await
        .map_err(|e| Error::io(dir, e))?;

    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".{file_name}.{}.{n}.tmp", std::process::id()));

    let result = async {
        let mut file = tokio::fs::File::create(&tmp).await?;
        file.write_all(bytes).await?;
        file.sync_all().await?;
        drop(file);
        tokio::fs::rename(&tmp, path).await
    }
    .await;

    if let Err(e) = result {
        // Best effort: the temp file may not exist if creating it failed.
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(Error::io(path, e));
    }
    Ok(())
}

/// Checks that `name` is a relative path made of plain components.
///
/// Rejects empty names, `.` and `..` components, backslashes, colons and
/// leading slashes, so a name from Data Dragon JSON can never point outside
/// the cache directory. With `allow_dirs` false, `/` is rejected too.
pub(crate) fn validate_relative_name(name: &str, allow_dirs: bool) -> Result<()> {
    let bad = name.is_empty()
        || name.contains(['\\', ':', '\0'])
        || (!allow_dirs && name.contains('/'))
        || name
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..");
    if bad {
        Err(Error::InvalidName(name.to_owned()))
    } else {
        Ok(())
    }
}

/// Parses `"16.23.1"` into `[16, 23, 1]` for ordering. Returns `None` for
/// entries such as `"lolpatch_3.7"`.
pub(crate) fn version_key(version: &str) -> Option<Vec<u32>> {
    version.split('.').map(|p| p.parse().ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_escape_are_rejected() {
        assert!(validate_relative_name("Ahri.png", false).is_ok());
        assert!(validate_relative_name("perk-images/Styles/7200_Domination.png", true).is_ok());
        for bad in [
            "",
            "..",
            "../x.png",
            "a/../../b",
            "/etc/passwd",
            "a\\b",
            "C:x",
            "a//b",
        ] {
            assert!(validate_relative_name(bad, true).is_err(), "{bad}");
        }
        assert!(validate_relative_name("a/b.png", false).is_err());
    }

    #[test]
    fn version_key_orders_numerically() {
        assert!(version_key("16.10.1") > version_key("16.9.1"));
        assert_eq!(version_key("lolpatch_3.7"), None);
        assert_eq!(version_key("0.151.2"), Some(vec![0, 151, 2]));
    }
}
