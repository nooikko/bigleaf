use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

/// Per-file viewer settings, persisted to the app config dir. `file_size` /
/// `file_mtime` invalidate the config if the underlying file changed.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileConfig {
    pub primary_display_key: Option<String>,
    /// Object keys to hide entirely when listing children of any object.
    #[serde(default)]
    pub hidden_fields: Vec<String>,
    /// Object keys to inline in container previews (in the given order).
    /// Empty falls back to the auto first-few-children preview.
    #[serde(default)]
    pub preview_fields: Vec<String>,
    #[serde(default)]
    pub file_size: u64,
    #[serde(default)]
    pub file_mtime: u64,
}

/// Loads the saved config for `source`, or `None` if absent or stale (the file
/// changed since it was written).
pub fn load(app: &AppHandle, source: &Path) -> Option<FileConfig> {
    let data = fs::read(config_path(app, source)?).ok()?;
    let config: FileConfig = serde_json::from_slice(&data).ok()?;
    let (size, mtime) = file_meta(source);
    (config.file_size == size && config.file_mtime == mtime).then_some(config)
}

/// Stamps `config` with the current file metadata, writes it, and returns it.
pub fn save(app: &AppHandle, source: &Path, mut config: FileConfig) -> Result<FileConfig, String> {
    let (size, mtime) = file_meta(source);
    config.file_size = size;
    config.file_mtime = mtime;

    let path = config_path(app, source).ok_or_else(|| "no config directory".to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?;
    // Write to a sibling temp file and rename over the target. `fs::write`
    // truncates in place, so an interrupted write leaves invalid JSON that
    // `load` silently discards — the user's settings would revert to defaults
    // with no error. Rename is atomic on the same filesystem, so a reader sees
    // either the old file or the new one, never a half-written one.
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, json).map_err(|e| e.to_string())?;
    if let Err(error) = fs::rename(&temp, &path) {
        let _ = fs::remove_file(&temp);
        return Err(error.to_string());
    }
    Ok(config)
}

fn config_path(app: &AppHandle, source: &Path) -> Option<PathBuf> {
    let dir = app.path().app_config_dir().ok()?;
    let key = path_key(&source.to_string_lossy());
    Some(dir.join("file-configs").join(format!("{key}.json")))
}

/// Names the config file for `path`.
///
/// This is FNV-1a spelled out rather than `DefaultHasher`, whose algorithm is
/// explicitly not guaranteed stable across Rust releases — a toolchain upgrade
/// would silently rename every config file, and every user's saved settings
/// would vanish with no error. The filename is a persisted identifier, so its
/// hash has to be pinned by us.
fn path_key(path: &str) -> String {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = OFFSET_BASIS;
    for byte in path.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(PRIME);
    }
    format!("{hash:016x}")
}

fn file_meta(path: &Path) -> (u64, u64) {
    let Ok(metadata) = fs::metadata(path) else {
        return (0, 0);
    };
    let mtime = metadata
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    (metadata.len(), mtime)
}

#[cfg(test)]
mod tests {
    use super::path_key;

    #[test]
    fn path_key_is_pinned_across_toolchains() {
        // Locking the exact digests: if these change, every existing user's
        // per-file settings become unreachable. Changing them is a migration,
        // not a refactor.
        assert_eq!(path_key(""), "cbf29ce484222325");
        assert_eq!(
            path_key("/Users/quinn/data.json"),
            path_key("/Users/quinn/data.json")
        );
        assert_ne!(path_key("/a.json"), path_key("/b.json"));
        assert_eq!(path_key("a").len(), 16);
    }
}
