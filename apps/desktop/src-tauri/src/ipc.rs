use serde::Serialize;

/// Progress streamed to the frontend over a [`tauri::ipc::Channel`] while the
/// structural index builds in the background after a file is opened.
// `rename_all` on the enum only camelCases the variant tags — struct-variant
// *fields* need their own per-variant `rename_all`, or they serialize snake_case
// and the frontend reads `undefined`.
#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ProgressEvent {
    /// Periodic progress during the index build.
    #[serde(rename_all = "camelCase")]
    Indexing {
        nodes_scanned: u32,
        bytes_scanned: u64,
        total_bytes: u64,
    },
    /// The index finished; search is now available. `is_partial` is true if the
    /// node cap (or the 4 GiB offset limit) stopped indexing early.
    /// `root_child_count` backfills the count the open path deferred.
    #[serde(rename_all = "camelCase")]
    IndexComplete {
        node_count: u32,
        is_partial: bool,
        root_child_count: u64,
    },
    /// The index build failed; search stays unavailable.
    Error { message: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_complete_fields_are_camel_case() {
        let json = serde_json::to_string(&ProgressEvent::IndexComplete {
            node_count: 5,
            is_partial: false,
            root_child_count: 1517,
        })
        .expect("serialize");
        assert!(json.contains(r#""kind":"indexComplete""#), "{json}");
        assert!(json.contains(r#""rootChildCount":1517"#), "{json}");
        assert!(json.contains(r#""nodeCount":5"#), "{json}");
        assert!(json.contains(r#""isPartial":false"#), "{json}");
    }
}
