//! Byte-level structural scanning primitives shared by lazy materialization
//! (`materialize.rs`) and full-file indexing (`index.rs`).
//!
//! These walk JSON bytes without allocating a value per element, locating the
//! byte ranges of children and whole values. They trust the input to be
//! well-formed JSON; deeper validation happens when a slice is actually parsed.

use crate::error::{EngineError, Result};
use crate::index::NodeKind;

/// One immediate child located by [`ChildScanner`]: a value byte-range plus,
/// for objects, the raw (still-quoted) byte-range of its key.
pub(crate) struct Child {
    pub(crate) key: Option<(usize, usize)>,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

/// A cheap structural cursor over a container's bytes. It locates the byte
/// range of each immediate child without descending into them, so a caller can
/// pull exactly the page it needs and then stop — the basis of lazy paging.
pub(crate) struct ChildScanner<'a> {
    bytes: &'a [u8],
    pos: usize,
    container: NodeKind,
    first: bool,
    done: bool,
}

impl<'a> ChildScanner<'a> {
    /// Creates a scanner over `bytes`, which must begin (after whitespace) with
    /// the opening `{`/`[` matching `container`.
    pub(crate) fn new(bytes: &'a [u8], container: NodeKind) -> Result<Self> {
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
    pub(crate) fn next_child(&mut self) -> Result<Option<Child>> {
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

/// Classifies a JSON value by its first significant byte.
pub(crate) fn kind_of(bytes: &[u8]) -> NodeKind {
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
pub(crate) fn skip_ws(bytes: &[u8], mut pos: usize) -> usize {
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
pub(crate) fn scan_value(bytes: &[u8], start: usize) -> Result<usize> {
    match bytes.get(start) {
        Some(b'"') => scan_string(bytes, start),
        Some(b'{' | b'[') => scan_container(bytes, start),
        Some(_) => Ok(scan_scalar(bytes, start)),
        None => Err(EngineError::InvalidNode),
    }
}

/// Returns the index just past the string literal beginning at `start`
/// (which must be the opening quote), honoring `\`-escapes.
pub(crate) fn scan_string(bytes: &[u8], start: usize) -> Result<usize> {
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
pub(crate) fn scan_container(bytes: &[u8], start: usize) -> Result<usize> {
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
pub(crate) fn scan_scalar(bytes: &[u8], start: usize) -> usize {
    let mut i = start;
    while let Some(&b) = bytes.get(i) {
        if matches!(b, b',' | b']' | b'}') || b.is_ascii_whitespace() {
            break;
        }
        i += 1;
    }
    i
}
