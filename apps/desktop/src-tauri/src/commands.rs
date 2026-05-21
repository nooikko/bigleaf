use std::sync::RwLock;

use json_engine::{FileSession, NodeRef, NodeSummary};
use tauri::State;

/// Holds the single open document. A viewer only inspects one file at a time,
/// so a single slot keeps the IPC surface and lifetime management simple.
#[derive(Default)]
pub struct AppState {
    session: RwLock<Option<FileSession>>,
}

/// Opens and indexes the file at `path`, returning a summary of its root node.
///
/// `async` so Tauri runs it off the webview's main thread: memory-mapping and
/// the root scan must never block the UI event loop (that is what produces the
/// macOS beachball on large files).
#[tauri::command]
pub async fn open_file(path: String, state: State<'_, AppState>) -> Result<NodeSummary, String> {
    let session = FileSession::open(&path).map_err(|e| e.to_string())?;
    let root = session.root().map_err(|e| e.to_string())?;
    let mut guard = state
        .session
        .write()
        .map_err(|_| "state lock poisoned".to_string())?;
    *guard = Some(session);
    Ok(root)
}

/// Returns a page of the immediate children of `node`.
///
/// `async` to keep the parse off the main thread; see [`open_file`].
#[tauri::command]
pub async fn get_children(
    node: NodeRef,
    offset: usize,
    limit: usize,
    state: State<'_, AppState>,
) -> Result<Vec<NodeSummary>, String> {
    let guard = state
        .session
        .read()
        .map_err(|_| "state lock poisoned".to_string())?;
    let session = guard.as_ref().ok_or_else(|| "no file open".to_string())?;
    json_engine::get_children(session.buffer(), node, offset, limit).map_err(|e| e.to_string())
}

/// Returns the raw JSON text of `node` (used to show scalar/leaf values).
///
/// `async` to keep slicing/copying off the main thread; see [`open_file`].
#[tauri::command]
pub async fn get_value(node: NodeRef, state: State<'_, AppState>) -> Result<String, String> {
    let guard = state
        .session
        .read()
        .map_err(|_| "state lock poisoned".to_string())?;
    let session = guard.as_ref().ok_or_else(|| "no file open".to_string())?;
    json_engine::get_value(session.buffer(), node).map_err(|e| e.to_string())
}
