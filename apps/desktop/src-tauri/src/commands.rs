use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use json_engine::{
    search_visible, DerivedSchema, FileSession, NodeRef, NodeSummary, RenderOptions, SearchHit,
    SearchQuery, StructuralIndex,
};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};

use crate::config::{self, FileConfig};
use crate::ipc::ProgressEvent;

/// The currently open document.
///
/// The session and its index live behind **one** lock because they are only
/// meaningful together: the index stores byte offsets into that exact mapping.
/// Read separately, a command could pair one file's buffer with another file's
/// offsets, which slices out of bounds.
struct OpenDocument {
    /// Identifies this open. A background build stamped with an older
    /// generation has been superseded and must not install its index.
    generation: u64,
    session: Arc<FileSession>,
    /// `None` until the background build finishes; search waits for it.
    index: Option<Arc<StructuralIndex>>,
}

/// Holds the single open document and its per-file config. A viewer inspects
/// one file at a time, so a single slot keeps the IPC surface and lifetime
/// management simple.
#[derive(Default)]
pub struct AppState {
    open: RwLock<Option<OpenDocument>>,
    config: RwLock<Option<FileConfig>>,
    path: RwLock<Option<PathBuf>>,
    /// Source of `OpenDocument::generation`; increments on every open.
    generation: AtomicU64,
}

fn lock_poisoned() -> String {
    "state lock poisoned".to_string()
}

impl AppState {
    /// The open session, plus its index if the build has finished — read
    /// together under one lock so the pair is always consistent.
    fn session_and_index(
        &self,
    ) -> Result<(Arc<FileSession>, Option<Arc<StructuralIndex>>), String> {
        let guard = self.open.read().map_err(|_| lock_poisoned())?;
        let open = guard.as_ref().ok_or_else(|| "no file open".to_string())?;
        Ok((Arc::clone(&open.session), open.index.clone()))
    }

    /// Publishes a newly opened document and returns its generation.
    fn publish_open(&self, session: Arc<FileSession>) -> Result<u64, String> {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        *self.open.write().map_err(|_| lock_poisoned())? = Some(OpenDocument {
            generation,
            session,
            index: None,
        });
        Ok(generation)
    }

    /// Attaches a finished index to the open it was built from, reporting
    /// whether it still belongs. A build for a file the user has since navigated
    /// away from must not have its offsets paired with the current buffer —
    /// search would read outside it.
    fn install_index(&self, generation: u64, index: StructuralIndex) -> bool {
        match self.open.write() {
            Ok(mut guard) => match guard.as_mut() {
                Some(open) if open.generation == generation => {
                    open.index = Some(Arc::new(index));
                    true
                }
                _ => false,
            },
            Err(_) => false,
        }
    }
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
    let generation = {
        let state = app.state::<AppState>();
        // Claim a generation before publishing, so a build still running for the
        // previously open file can tell that it has been superseded.
        let generation = state.publish_open(Arc::clone(&session))?;
        *state.config.write().map_err(|_| lock_poisoned())? = Some(config);
        *state.path.write().map_err(|_| lock_poisoned())? = Some(PathBuf::from(&path));
        generation
    };
    spawn_index_build(app.clone(), session, channel, generation);
    Ok(root)
}

/// Builds the index off the main thread (CPU-bound) and stores it on the shared
/// state when done, emitting progress and a terminal event over `channel`. The
/// terminal event carries the root's exact child count (which the open path
/// deferred). An array root is scanned once here for its element ranges and built
/// in parallel; other roots use the serial build.
fn spawn_index_build(
    app: AppHandle,
    session: Arc<FileSession>,
    channel: Channel<ProgressEvent>,
    generation: u64,
) {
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
                if !app.state::<AppState>().install_index(generation, index) {
                    return; // superseded: stay silent rather than report on a file that is gone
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
    // Once built, the index answers each child's count outright, so the preview
    // walk can stop after a few children instead of running to the end of every
    // one. Before it exists this is `None` and the walk counts as it goes — the
    // results are identical either way, only the work differs.
    let (session, index) = state.session_and_index()?;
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

/// Finds where the child starting at byte `target` sits among `node`'s visible
/// children, so the page holding it can be fetched directly.
#[tauri::command]
pub async fn child_position(
    node: NodeRef,
    target: u64,
    state: State<'_, AppState>,
) -> Result<Option<u64>, String> {
    let hidden_fields = state
        .config
        .read()
        .map_err(|_| lock_poisoned())?
        .as_ref()
        .map_or_else(Vec::new, |config| config.hidden_fields.clone());
    let (session, _) = state.session_and_index()?;
    // Scans up to the target, which can be most of the file.
    tauri::async_runtime::spawn_blocking(move || {
        json_engine::child_position(session.buffer(), node, target, &hidden_fields)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

/// Returns the raw JSON text of `node` (used to show scalar/leaf values).
#[tauri::command]
pub async fn get_value(node: NodeRef, state: State<'_, AppState>) -> Result<String, String> {
    let (session, _) = state.session_and_index()?;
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
    let hidden_fields = state
        .config
        .read()
        .map_err(|_| lock_poisoned())?
        .as_ref()
        .map_or_else(Vec::new, |config| config.hidden_fields.clone());
    let (session, index) = state.session_and_index()?;
    let index = index.ok_or_else(|| "index not ready".to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        search_visible(session.buffer(), index.as_ref(), &query, &hidden_fields)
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
    let (session, _) = state.session_and_index()?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn session_of(content: &str) -> (Arc<FileSession>, tempfile::NamedTempFile) {
        let mut file = tempfile::NamedTempFile::new().expect("temp");
        file.write_all(content.as_bytes()).expect("write");
        let session = Arc::new(FileSession::open(file.path()).expect("open"));
        (session, file)
    }

    fn index_of(content: &str) -> StructuralIndex {
        StructuralIndex::build(content.as_bytes(), |_, _| {}).expect("build")
    }

    #[test]
    fn a_superseded_build_does_not_install_its_index() {
        // Open a file, open a second before the first's build finishes, then let
        // the first finish. Installing it would pair one file's offsets with the
        // other's buffer, which reads out of bounds during search.
        let state = AppState::default();
        let (first, _f1) = session_of(r#"[{"a":1}]"#);
        let (second, _f2) = session_of(r#"[2]"#);

        let stale_generation = state.publish_open(first).expect("publish");
        let current_generation = state.publish_open(second).expect("publish");
        assert_ne!(stale_generation, current_generation);

        assert!(
            !state.install_index(stale_generation, index_of(r#"[{"a":1}]"#)),
            "a build from the superseded open must be rejected"
        );
        let (_, index) = state.session_and_index().expect("state");
        assert!(index.is_none(), "the current open must still have no index");

        assert!(
            state.install_index(current_generation, index_of(r#"[2]"#)),
            "the build belonging to the current open must be accepted"
        );
        let (_, index) = state.session_and_index().expect("state");
        assert!(index.is_some());
    }

    #[test]
    fn session_and_index_are_read_as_a_pair() {
        let state = AppState::default();
        assert!(state.session_and_index().is_err(), "no file open");

        let (session, _f) = session_of(r#"[1,2,3]"#);
        let generation = state.publish_open(session).expect("publish");
        let (_, index) = state.session_and_index().expect("state");
        assert!(index.is_none(), "index is absent until the build lands");

        state.install_index(generation, index_of(r#"[1,2,3]"#));
        let (session, index) = state.session_and_index().expect("state");
        // The pair comes from one lock acquisition, so it always describes the
        // same document: the index's offsets address this exact buffer.
        let index = index.expect("index");
        assert_eq!(index.root_child_count(), 3);
        assert_eq!(session.buffer().len(), 7);
    }
}
