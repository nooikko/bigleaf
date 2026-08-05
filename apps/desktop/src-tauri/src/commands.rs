use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use json_engine::{
    search as engine_search, DerivedSchema, FileSession, NodeRef, NodeSummary, RenderOptions,
    SearchHit, SearchQuery, StructuralIndex,
};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};

use crate::config::{self, FileConfig};
use crate::ipc::ProgressEvent;

/// Holds the single open document, its structural index, and its per-file
/// config. A viewer inspects one file at a time, so a single slot per concern
/// keeps the IPC surface and lifetime management simple. The index is `None`
/// until the background build finishes (search waits for it).
#[derive(Default)]
pub struct AppState {
    session: RwLock<Option<Arc<FileSession>>>,
    index: RwLock<Option<Arc<StructuralIndex>>>,
    config: RwLock<Option<FileConfig>>,
    path: RwLock<Option<PathBuf>>,
}

fn lock_poisoned() -> String {
    "state lock poisoned".to_string()
}

/// Opens and memory-maps the file at `path`, returning a summary of its root
/// node immediately. The structural index is built on a background thread and
/// its progress streamed over `channel`, so the tree renders without waiting.
#[tauri::command]
pub async fn open_file(
    app: AppHandle,
    path: String,
    channel: Channel<ProgressEvent>,
) -> Result<NodeSummary, String> {
    let session = Arc::new(FileSession::open(&path).map_err(|e| e.to_string())?);
    // Return a root shell immediately, with no document scan, so the tree renders
    // at once. The exact child count is deferred — the background build reports it
    // (and the element ranges that drive the parallel build) from a single scan.
    let root = json_engine::root_shell(session.buffer()).map_err(|e| e.to_string())?;
    let config = config::load(&app, Path::new(&path)).unwrap_or_default();
    {
        let state = app.state::<AppState>();
        *state.session.write().map_err(|_| lock_poisoned())? = Some(Arc::clone(&session));
        *state.index.write().map_err(|_| lock_poisoned())? = None;
        *state.config.write().map_err(|_| lock_poisoned())? = Some(config);
        *state.path.write().map_err(|_| lock_poisoned())? = Some(PathBuf::from(&path));
    }
    spawn_index_build(app.clone(), session, channel);
    Ok(root)
}

/// Builds the index off the main thread (CPU-bound) and stores it on the shared
/// state when done, emitting progress and a terminal event over `channel`. The
/// terminal event carries the root's exact child count (which the open path
/// deferred). An array root is scanned once here for its element ranges and built
/// in parallel; other roots use the serial build.
fn spawn_index_build(app: AppHandle, session: Arc<FileSession>, channel: Channel<ProgressEvent>) {
    tauri::async_runtime::spawn_blocking(move || {
        let buffer = session.buffer();
        let total_bytes = buffer.len() as u64;
        let on_progress = |nodes_scanned: u32, bytes_scanned: u64| {
            let _ = channel.send(ProgressEvent::Indexing {
                nodes_scanned,
                bytes_scanned,
                total_bytes,
            });
        };
        let built = match json_engine::top_level_array_ranges(buffer) {
            Ok(Some((start, end, ranges))) => {
                StructuralIndex::build_with_ranges(buffer, start, end, &ranges, on_progress)
            }
            _ => StructuralIndex::build(buffer, on_progress),
        };
        match built {
            Ok(index) => {
                let node_count = index.node_count() as u32;
                let is_partial = index.is_partial();
                let root_child_count = index.root_child_count();
                if let Ok(mut guard) = app.state::<AppState>().index.write() {
                    *guard = Some(Arc::new(index));
                }
                let _ = channel.send(ProgressEvent::IndexComplete {
                    node_count,
                    is_partial,
                    root_child_count,
                });
            }
            Err(error) => {
                let _ = channel.send(ProgressEvent::Error {
                    message: error.to_string(),
                });
            }
        }
    });
}

/// Returns a page of the immediate children of `node`. Object children are
/// labeled with the configured primary-display-key, with hidden fields dropped
/// and previews built from the configured preview fields when set.
#[tauri::command]
pub async fn get_children(
    node: NodeRef,
    offset: usize,
    limit: usize,
    state: State<'_, AppState>,
) -> Result<Vec<NodeSummary>, String> {
    // Snapshot config so we don't hold the lock across the engine call. Cloning
    // the small Vec<String> sets is cheaper than a long-lived read guard.
    let (display_key, hidden_fields, preview_fields) = {
        let guard = state.config.read().map_err(|_| lock_poisoned())?;
        guard.as_ref().map_or((None, Vec::new(), Vec::new()), |c| {
            (
                c.primary_display_key.clone(),
                c.hidden_fields.clone(),
                c.preview_fields.clone(),
            )
        })
    };
    let session = state
        .session
        .read()
        .map_err(|_| lock_poisoned())?
        .as_ref()
        .map(Arc::clone)
        .ok_or_else(|| "no file open".to_string())?;
    // Once built, the index answers each child's count outright, so the preview
    // walk can stop after a few children instead of running to the end of every
    // one. Before it exists this is `None` and the walk counts as it goes — the
    // results are identical either way, only the work differs.
    let index = state
        .index
        .read()
        .map_err(|_| lock_poisoned())?
        .as_ref()
        .map(Arc::clone);
    // Summarizing a page is CPU-bound and scales with the children's size, so
    // it belongs on the blocking pool, not the async runtime shared with every
    // other command.
    tauri::async_runtime::spawn_blocking(move || {
        let options = RenderOptions {
            display_key: display_key.as_deref(),
            hidden_fields: &hidden_fields,
            preview_fields: &preview_fields,
            index: index.as_deref(),
        };
        json_engine::get_children(session.buffer(), node, offset, limit, &options)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

/// Returns the raw JSON text of `node` (used to show scalar/leaf values).
#[tauri::command]
pub async fn get_value(node: NodeRef, state: State<'_, AppState>) -> Result<String, String> {
    let guard = state.session.read().map_err(|_| lock_poisoned())?;
    let session = guard.as_ref().ok_or_else(|| "no file open".to_string())?;
    json_engine::get_value(session.buffer(), node).map_err(|e| e.to_string())
}

/// Searches the indexed document. Errors clearly if the index is not yet ready.
/// The scan is CPU-bound and runs on `spawn_blocking` so it never stalls the
/// async runtime (which would freeze every other IPC command for its duration).
#[tauri::command]
pub async fn search(
    query: SearchQuery,
    state: State<'_, AppState>,
) -> Result<Vec<SearchHit>, String> {
    // Clone the Arcs out so the search runs without holding any lock, and so
    // the closure below owns everything it needs to run on the blocking pool.
    let session = state
        .session
        .read()
        .map_err(|_| lock_poisoned())?
        .as_ref()
        .map(Arc::clone)
        .ok_or_else(|| "no file open".to_string())?;
    let index = state
        .index
        .read()
        .map_err(|_| lock_poisoned())?
        .as_ref()
        .map(Arc::clone)
        .ok_or_else(|| "index not ready".to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        engine_search(session.buffer(), index.as_ref(), &query)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

/// Derives the common schema of the root array's object records (sampled).
#[tauri::command]
pub async fn derive_schema(
    sample_limit: usize,
    state: State<'_, AppState>,
) -> Result<DerivedSchema, String> {
    let session = state
        .session
        .read()
        .map_err(|_| lock_poisoned())?
        .as_ref()
        .map(Arc::clone)
        .ok_or_else(|| "no file open".to_string())?;
    // Deriving the schema scans the root value's full extent before sampling,
    // so it is O(file) and must not run on the async runtime.
    tauri::async_runtime::spawn_blocking(move || {
        json_engine::derive_schema(session.buffer(), sample_limit)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

/// Returns the persisted config for the open file (defaults if none).
#[tauri::command]
pub async fn get_session(state: State<'_, AppState>) -> Result<FileConfig, String> {
    Ok(state
        .config
        .read()
        .map_err(|_| lock_poisoned())?
        .clone()
        .unwrap_or_default())
}

/// Sets and persists the primary display key for the open file.
#[tauri::command]
pub async fn set_primary_display_key(
    app: AppHandle,
    key: Option<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    mutate_config(&app, &state, |config| config.primary_display_key = key)
}

/// Sets and persists the list of object keys to hide everywhere.
#[tauri::command]
pub async fn set_hidden_fields(
    app: AppHandle,
    fields: Vec<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    mutate_config(&app, &state, |config| config.hidden_fields = fields)
}

/// Sets and persists the ordered list of object keys to inline in container
/// previews (empty falls back to the auto first-few-children preview).
#[tauri::command]
pub async fn set_preview_fields(
    app: AppHandle,
    fields: Vec<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    mutate_config(&app, &state, |config| config.preview_fields = fields)
}

/// Loads, mutates, and persists the open file's config, then stores the
/// stamped result back on shared state. Errors when no file is open.
fn mutate_config<F: FnOnce(&mut FileConfig)>(
    app: &AppHandle,
    state: &State<'_, AppState>,
    mutate: F,
) -> Result<(), String> {
    let path = state
        .path
        .read()
        .map_err(|_| lock_poisoned())?
        .clone()
        .ok_or_else(|| "no file open".to_string())?;
    let mut config = state
        .config
        .read()
        .map_err(|_| lock_poisoned())?
        .clone()
        .unwrap_or_default();
    mutate(&mut config);
    let stamped = config::save(app, &path, config)?;
    *state.config.write().map_err(|_| lock_poisoned())? = Some(stamped);
    Ok(())
}
