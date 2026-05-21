use serde::{Deserialize, Serialize};

/// The JSON type of a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeKind {
    Object,
    Array,
    String,
    Number,
    Bool,
    Null,
}

/// Addresses a node by its byte range within the memory-mapped file.
///
/// The byte offset is the node's stable identity, so navigation needs no
/// mutable server-side index: every lookup re-slices the mapping by range.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeRef {
    pub offset: u64,
    pub len: u64,
}

/// A small, IPC-friendly description of a node — never the full value.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeSummary {
    pub node: NodeRef,
    pub key: Option<String>,
    pub kind: NodeKind,
    pub child_count: u64,
    pub preview: String,
}
