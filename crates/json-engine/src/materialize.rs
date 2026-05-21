use std::fmt;

use serde::de::{Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};

use crate::error::{EngineError, Result};
use crate::index::{NodeKind, NodeRef, NodeSummary};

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
        out.push(summarize(buffer, key, text)?);
    }
    Ok(out)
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
    })
}

/// One immediate child located by [`ChildScanner`]: a value byte-range plus,
/// for objects, the raw (still-quoted) byte-range of its key.
struct Child {
    key: Option<(usize, usize)>,
    start: usize,
    end: usize,
}

/// A cheap structural cursor over a container's bytes. It locates the byte
/// range of each immediate child without descending into them, so a caller can
/// pull exactly the page it needs and then stop — the basis of lazy paging.
struct ChildScanner<'a> {
    bytes: &'a [u8],
    pos: usize,
    container: NodeKind,
    first: bool,
    done: bool,
}

impl<'a> ChildScanner<'a> {
    fn new(bytes: &'a [u8], container: NodeKind) -> Result<Self> {
        let open = match container {
            NodeKind::Object => b'{',
            NodeKind::Array => b'[',
            _ => return Err(EngineError::InvalidNode),
        };
        let pos = skip_ws(bytes, 0);
        if bytes.get(pos) != Some(&open) {
            return Err(EngineError::InvalidNode);
        }
        Ok(Self {
            bytes,
            pos: pos + 1,
            container,
            first: true,
            done: false,
        })
    }

    /// Advances to the next child, or `None` once the container is exhausted.
    fn next_child(&mut self) -> Result<Option<Child>> {
        if self.done {
            return Ok(None);
        }
        let close = if self.container == NodeKind::Object {
            b'}'
        } else {
            b']'
        };

        self.pos = skip_ws(self.bytes, self.pos);
        if self.bytes.get(self.pos) == Some(&close) {
            self.done = true;
            return Ok(None);
        }
        if !self.first {
            if self.bytes.get(self.pos) != Some(&b',') {
                return Err(EngineError::InvalidNode);
            }
            self.pos = skip_ws(self.bytes, self.pos + 1);
        }
        self.first = false;

        let key = if self.container == NodeKind::Object {
            let key_start = self.pos;
            if self.bytes.get(key_start) != Some(&b'"') {
                return Err(EngineError::InvalidNode);
            }
            let key_end = scan_string(self.bytes, key_start)?;
            self.pos = skip_ws(self.bytes, key_end);
            if self.bytes.get(self.pos) != Some(&b':') {
                return Err(EngineError::InvalidNode);
            }
            self.pos = skip_ws(self.bytes, self.pos + 1);
            Some((key_start, key_end))
        } else {
            None
        };

        let start = self.pos;
        let end = scan_value(self.bytes, start)?;
        self.pos = end;
        Ok(Some(Child { key, start, end }))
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

/// Skips ASCII whitespace, returning the index of the next significant byte.
fn skip_ws(bytes: &[u8], mut pos: usize) -> usize {
    while let Some(&b) = bytes.get(pos) {
        if b.is_ascii_whitespace() {
            pos += 1;
        } else {
            break;
        }
    }
    pos
}

/// Returns the index just past the JSON value starting at `start`.
fn scan_value(bytes: &[u8], start: usize) -> Result<usize> {
    match bytes.get(start) {
        Some(b'"') => scan_string(bytes, start),
        Some(b'{' | b'[') => scan_container(bytes, start),
        Some(_) => Ok(scan_scalar(bytes, start)),
        None => Err(EngineError::InvalidNode),
    }
}

/// Returns the index just past the string literal beginning at `start`
/// (which must be the opening quote), honoring `\`-escapes.
fn scan_string(bytes: &[u8], start: usize) -> Result<usize> {
    let mut i = start + 1;
    while let Some(&b) = bytes.get(i) {
        match b {
            b'\\' => i += 2,
            b'"' => return Ok(i + 1),
            _ => i += 1,
        }
    }
    Err(EngineError::InvalidNode)
}

/// Returns the index just past the object/array beginning at `start`, tracking
/// nesting depth while ignoring brackets that appear inside strings.
fn scan_container(bytes: &[u8], start: usize) -> Result<usize> {
    let mut depth = 0usize;
    let mut in_string = false;
    let mut i = start;
    while let Some(&b) = bytes.get(i) {
        if in_string {
            match b {
                b'\\' => {
                    i += 2;
                    continue;
                }
                b'"' => in_string = false,
                _ => {}
            }
        } else {
            match b {
                b'"' => in_string = true,
                b'{' | b'[' => depth += 1,
                b'}' | b']' => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(i + 1);
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    Err(EngineError::InvalidNode)
}

/// Returns the index just past a scalar (number/`true`/`false`/`null`) starting
/// at `start`, i.e. up to the next structural character or whitespace.
fn scan_scalar(bytes: &[u8], start: usize) -> usize {
    let mut i = start;
    while let Some(&b) = bytes.get(i) {
        if matches!(b, b',' | b']' | b'}') || b.is_ascii_whitespace() {
            break;
        }
        i += 1;
    }
    i
}

/// Decodes an object key from its raw (quoted) JSON span, honoring escapes.
fn decode_key(raw: &[u8]) -> Result<String> {
    Ok(serde_json::from_slice::<String>(raw)?)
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

fn count_label(n: u64, singular: &str) -> String {
    if n == 1 {
        format!("1 {singular}")
    } else {
        format!("{n} {singular}s")
    }
}
