use indexmap::IndexMap;
use serde_json::value::RawValue;

use crate::error::{EngineError, Result};
use crate::index::{NodeKind, NodeRef, NodeSummary};

const PREVIEW_MAX_CHARS: usize = 80;

/// Returns the immediate children of `node`, paginated by `offset`/`limit`.
/// Scalars have no children and yield an empty list.
pub fn get_children(
    buffer: &[u8],
    node: NodeRef,
    offset: usize,
    limit: usize,
) -> Result<Vec<NodeSummary>> {
    let slice = slice_of(buffer, node)?;
    match kind_of(slice) {
        NodeKind::Object => {
            let map: IndexMap<String, &RawValue> = serde_json::from_slice(slice)?;
            map.into_iter()
                .skip(offset)
                .take(limit)
                .map(|(key, raw)| summarize(buffer, Some(key), raw.get()))
                .collect()
        }
        NodeKind::Array => {
            let items: Vec<&RawValue> = serde_json::from_slice(slice)?;
            items
                .into_iter()
                .skip(offset)
                .take(limit)
                .map(|raw| summarize(buffer, None, raw.get()))
                .collect()
        }
        _ => Ok(Vec::new()),
    }
}

/// Returns the raw JSON text of a node, used to display leaf/scalar values.
pub fn get_value(buffer: &[u8], node: NodeRef) -> Result<String> {
    let slice = slice_of(buffer, node)?;
    Ok(std::str::from_utf8(slice)?.trim().to_string())
}

/// Builds a [`NodeSummary`] for the raw JSON `text`, which must be a subslice
/// of `buffer` so its absolute byte offset can be recovered by pointer math.
pub(crate) fn summarize(buffer: &[u8], key: Option<String>, text: &str) -> Result<NodeSummary> {
    let kind = kind_of(text.as_bytes());
    let (child_count, preview) = match kind {
        NodeKind::Object => {
            let map: IndexMap<String, &RawValue> = serde_json::from_str(text)?;
            let len = map.len();
            (len as u64, format!("{{ {} }}", count_label(len, "key")))
        }
        NodeKind::Array => {
            let items: Vec<&RawValue> = serde_json::from_str(text)?;
            let len = items.len();
            (len as u64, format!("[ {} ]", count_label(len, "item")))
        }
        _ => (0, preview_scalar(text)),
    };

    Ok(NodeSummary {
        node: NodeRef {
            offset: offset_in(buffer, text),
            len: text.len() as u64,
        },
        key,
        kind,
        child_count,
        preview,
    })
}

fn slice_of(buffer: &[u8], node: NodeRef) -> Result<&[u8]> {
    let start = node.offset as usize;
    let end = start
        .checked_add(node.len as usize)
        .ok_or(EngineError::InvalidNode)?;
    buffer.get(start..end).ok_or(EngineError::InvalidNode)
}

fn kind_of(bytes: &[u8]) -> NodeKind {
    match bytes.iter().copied().find(|b| !b.is_ascii_whitespace()) {
        Some(b'{') => NodeKind::Object,
        Some(b'[') => NodeKind::Array,
        Some(b'"') => NodeKind::String,
        Some(b't' | b'f') => NodeKind::Bool,
        Some(b'n') => NodeKind::Null,
        _ => NodeKind::Number,
    }
}

fn offset_in(buffer: &[u8], text: &str) -> u64 {
    // `text` is a subslice of `buffer`; recover its absolute byte offset.
    let base = buffer.as_ptr() as usize;
    let here = text.as_ptr() as usize;
    (here - base) as u64
}

fn preview_scalar(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= PREVIEW_MAX_CHARS {
        return trimmed.to_string();
    }
    let truncated: String = trimmed.chars().take(PREVIEW_MAX_CHARS).collect();
    format!("{truncated}…")
}

fn count_label(n: usize, singular: &str) -> String {
    if n == 1 {
        format!("1 {singular}")
    } else {
        format!("{n} {singular}s")
    }
}
