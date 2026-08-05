use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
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
    fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(config)
}

fn config_path(app: &AppHandle, source: &Path) -> Option<PathBuf> {
    let dir = app.path().app_config_dir().ok()?;
    let key = path_key(&source.to_string_lossy());
    Some(dir.join("file-configs").join(format!("{key}.json")))
}

fn path_key(path: &str) -> String {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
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
