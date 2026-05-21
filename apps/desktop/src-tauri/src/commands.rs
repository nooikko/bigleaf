use std::sync::{Arc, RwLock};

use json_engine::{
    search as engine_search, FileSession, NodeRef, NodeSummary, SearchHit, SearchQuery,
    StructuralIndex,
};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};

use crate::ipc::ProgressEvent;

/// Holds the single open document plus its structural index. A viewer inspects
/// one file at a time, so a single slot per concern keeps the IPC surface and
/// lifetime management simple. The index is `None` until the background build
/// finishes (search waits for it).
#[derive(Default)]
pub struct AppState {
    session: RwLock<Option<Arc<FileSession>>>,
    index: RwLock<Option<Arc<StructuralIndex>>>,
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
    let root = session.root().map_err(|e| e.to_string())?;
    {
        let state = app.state::<AppState>();
        *state.session.write().map_err(|_| lock_poisoned())? = Some(Arc::clone(&session));
        *state.index.write().map_err(|_| lock_poisoned())? = None;
    }
    spawn_index_build(app.clone(), session, channel);
    Ok(root)
}

/// Builds the index off the main thread (CPU-bound) and stores it on the shared
/// state when done, emitting progress and a terminal event over `channel`.
fn spawn_index_build(app: AppHandle, session: Arc<FileSession>, channel: Channel<ProgressEvent>) {
    tauri::async_runtime::spawn_blocking(move || {
        let buffer = session.buffer();
        let total_bytes = buffer.len() as u64;
        let built = StructuralIndex::build(buffer, |nodes_scanned, bytes_scanned| {
            let _ = channel.send(ProgressEvent::Indexing {
                nodes_scanned,
                bytes_scanned,
                total_bytes,
            });
        });
        match built {
            Ok(index) => {
                let node_count = index.node_count() as u32;
                let is_partial = index.is_partial();
                if let Ok(mut guard) = app.state::<AppState>().index.write() {
                    *guard = Some(Arc::new(index));
                }
                let _ = channel.send(ProgressEvent::IndexComplete {
                    node_count,
                    is_partial,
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

/// Returns a page of the immediate children of `node`.
#[tauri::command]
pub async fn get_children(
    node: NodeRef,
    offset: usize,
    limit: usize,
    state: State<'_, AppState>,
) -> Result<Vec<NodeSummary>, String> {
    let guard = state.session.read().map_err(|_| lock_poisoned())?;
    let session = guard.as_ref().ok_or_else(|| "no file open".to_string())?;
    json_engine::get_children(session.buffer(), node, offset, limit).map_err(|e| e.to_string())
}

/// Returns the raw JSON text of `node` (used to show scalar/leaf values).
#[tauri::command]
pub async fn get_value(node: NodeRef, state: State<'_, AppState>) -> Result<String, String> {
    let guard = state.session.read().map_err(|_| lock_poisoned())?;
    let session = guard.as_ref().ok_or_else(|| "no file open".to_string())?;
    json_engine::get_value(session.buffer(), node).map_err(|e| e.to_string())
}

/// Searches the indexed document. Errors clearly if the index is not yet ready.
#[tauri::command]
pub async fn search(
    query: SearchQuery,
    state: State<'_, AppState>,
) -> Result<Vec<SearchHit>, String> {
    // Clone the Arcs out so the search runs without holding any lock.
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
    engine_search(session.buffer(), index.as_ref(), &query).map_err(|e| e.to_string())
}
