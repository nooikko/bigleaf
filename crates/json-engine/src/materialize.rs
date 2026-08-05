use std::fmt;

use serde::de::{Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};

use crate::error::{EngineError, Result};
use crate::index::{NodeKind, NodeRef, NodeSummary};
use crate::scan::{classify, kind_of, skip_ws, ChildScanner};

const PREVIEW_MAX_CHARS: usize = 80;

/// Returns the immediate children of `node`, paginated by `offset`/`limit`.
///
/// The container is walked with a structural scan that finds each child's byte
/// range without parsing its contents, so we can **stop as soon as the page is
/// full**. Expanding the root of a multi-gigabyte array therefore touches only
/// the bytes up to `offset + limit`, never the whole document. Scalars have no
/// children and yield an empty list.
pub fn get_children(
    buffer: &[u8],
    node: NodeRef,
    offset: usize,
    limit: usize,
    display_key: Option<&str>,
) -> Result<Vec<NodeSummary>> {
    let slice = slice_of(buffer, node)?;
    let kind = kind_of(slice);
    if !matches!(kind, NodeKind::Object | NodeKind::Array) {
        return Ok(Vec::new());
    }

    let mut scanner = ChildScanner::new(slice, kind)?;
    for _ in 0..offset {
        if scanner.next_child()?.is_none() {
            return Ok(Vec::new());
        }
    }

    let mut out = Vec::new();
    while out.len() < limit {
        let Some(child) = scanner.next_child()? else {
            break;
        };
        // `&slice[..]` shares the mmap's backing memory, so `summarize` recovers
        // the child's absolute offset by pointer math (see `offset_in`).
        let text = std::str::from_utf8(&slice[child.start..child.end])?;
        let key = match child.key {
            Some((start, end)) => Some(decode_key(&slice[start..end])?),
            None => None,
        };
        let mut summary = summarize(buffer, key, text)?;
        if let Some(display_key) = display_key {
            if summary.kind == NodeKind::Object {
                summary.label = extract_label(text, display_key);
            }
        }
        out.push(summary);
    }
    Ok(out)
}

/// A root summary built **without scanning the document**, so the tree renders
/// the instant a file opens. For the common non-empty array/object root this
/// touches only the leading/trailing whitespace and the opening bracket: the
/// child count is left unknown (`count_pending`) with a placeholder preview until
/// the background index reports it. Empty containers, scalars, and empty
/// documents fall back to an exact (still cheap) summary.
pub fn root_shell(buffer: &[u8]) -> Result<NodeSummary> {
    let start = skip_ws(buffer, 0);
    let Some(&lead) = buffer.get(start) else {
        return summarize(buffer, None, ""); // empty / whitespace-only document
    };
    let kind = classify(lead);
    if matches!(kind, NodeKind::Object | NodeKind::Array) {
        // Cheap emptiness peek: the first non-whitespace byte after the bracket.
        let close = if kind == NodeKind::Object { b'}' } else { b']' };
        if buffer.get(skip_ws(buffer, start + 1)) != Some(&close) {
            // Trim trailing whitespace by bytes — no whole-document UTF-8 scan.
            let mut end = buffer.len();
            while end > start && buffer[end - 1].is_ascii_whitespace() {
                end -= 1;
            }
            let placeholder = if kind == NodeKind::Object {
                "{ … }"
            } else {
                "[ … ]"
            };
            return Ok(NodeSummary {
                node: NodeRef {
                    offset: start as u64,
                    len: (end - start) as u64,
                },
                key: None,
                kind,
                child_count: 0,
                preview: placeholder.to_string(),
                label: None,
                count_pending: true,
            });
        }
    }
    // Empty container / scalar root: exact, and cheap (the value is small).
    summarize(buffer, None, std::str::from_utf8(buffer)?.trim())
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
            let len = count_children(text.as_bytes(), kind)?;
            (len, format!("{{ {} }}", count_label(len, "key")))
        }
        NodeKind::Array => {
            let len = count_children(text.as_bytes(), kind)?;
            (len, format!("[ {} ]", count_label(len, "item")))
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
        label: None,
        count_pending: false,
    })
}

/// Finds `key` within the object JSON `object_text` and renders its scalar
/// value as a short display label. Returns `None` if the key is absent or its
/// value is a container (objects/arrays don't make useful record labels).
fn extract_label(object_text: &str, key: &str) -> Option<String> {
    let bytes = object_text.as_bytes();
    let mut members = ChildScanner::new(bytes, NodeKind::Object).ok()?;
    loop {
        let member = match members.next_child() {
            Ok(Some(member)) => member,
            _ => return None,
        };
        let Some((start, end)) = member.key else {
            continue;
        };
        let Ok(member_key) = decode_key(&bytes[start..end]) else {
            continue;
        };
        if member_key == key {
            return label_for_value(&bytes[member.start..member.end]);
        }
    }
}

/// Renders a scalar value's bytes as a label (strings are unescaped); container
/// values yield `None`.
fn label_for_value(value: &[u8]) -> Option<String> {
    match kind_of(value) {
        NodeKind::String => {
            let decoded: String = serde_json::from_slice(value).ok()?;
            Some(preview_scalar(&decoded))
        }
        NodeKind::Number | NodeKind::Bool | NodeKind::Null => {
            Some(preview_scalar(std::str::from_utf8(value).ok()?))
        }
        NodeKind::Object | NodeKind::Array => None,
    }
}

/// Counts a container's immediate children without allocating a value per
/// element (each is consumed as [`IgnoredAny`]). serde_json drives the parse,
/// so this also validates the bytes; it is a single structural pass with no
/// per-element heap traffic.
fn count_children(bytes: &[u8], kind: NodeKind) -> Result<u64> {
    let mut de = serde_json::Deserializer::from_slice(bytes);
    let count = match kind {
        NodeKind::Object => (&mut de).deserialize_map(Counter)?,
        NodeKind::Array => (&mut de).deserialize_seq(Counter)?,
        _ => 0,
    };
    Ok(count)
}

struct Counter;

impl<'de> Visitor<'de> for Counter {
    type Value = u64;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a JSON array or object")
    }

    fn visit_seq<A>(self, mut seq: A) -> std::result::Result<u64, A::Error>
    where
        A: SeqAccess<'de>,
    {
        let mut count = 0;
        while seq.next_element::<IgnoredAny>()?.is_some() {
            count += 1;
        }
        Ok(count)
    }

    fn visit_map<A>(self, mut map: A) -> std::result::Result<u64, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut count = 0;
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {
            count += 1;
        }
        Ok(count)
    }
}

fn slice_of(buffer: &[u8], node: NodeRef) -> Result<&[u8]> {
    let start = node.offset as usize;
    let end = start
        .checked_add(node.len as usize)
        .ok_or(EngineError::InvalidNode)?;
    buffer.get(start..end).ok_or(EngineError::InvalidNode)
}

/// Decodes an object key from its raw (quoted) JSON span, honoring escapes.
pub(crate) fn decode_key(raw: &[u8]) -> Result<String> {
    Ok(serde_json::from_slice::<String>(raw)?)
}

fn offset_in(buffer: &[u8], text: &str) -> u64 {
    // `text` is a subslice of `buffer`; recover its absolute byte offset.
    let base = buffer.as_ptr() as usize;
    let here = text.as_ptr() as usize;
    (here - base) as u64
}

/// Trims and truncates raw scalar text into a short, display-ready preview.
pub(crate) fn preview_scalar(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= PREVIEW_MAX_CHARS {
        return trimmed.to_string();
    }
    let truncated: String = trimmed.chars().take(PREVIEW_MAX_CHARS).collect();
    format!("{truncated}…")
}

fn count_label(n: u64, singular: &str) -> String {
    if n == 1 {
        format!("1 {singular}")
    } else {
        format!("{n} {singular}s")
    }
}
