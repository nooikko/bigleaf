use serde::Serialize;

/// Progress streamed to the frontend over a [`tauri::ipc::Channel`] while the
/// structural index builds in the background after a file is opened.
#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ProgressEvent {
    /// Periodic progress during the index build.
    Indexing {
        nodes_scanned: u32,
        bytes_scanned: u64,
        total_bytes: u64,
    },
    /// The index finished; search is now available. `is_partial` is true if the
    /// node cap (or the 4 GiB offset limit) stopped indexing early.
    IndexComplete { node_count: u32, is_partial: bool },
    /// The index build failed; search stays unavailable.
    Error { message: String },
}
