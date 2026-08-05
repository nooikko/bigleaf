use serde::{Deserialize, Serialize};

use crate::error::{EngineError, Result};
use crate::scan::{classify, scan_scalar, scan_string, skip_ws};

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
    /// The configured primary-display-key's value for object records, when set.
    pub label: Option<String>,
}

/// Safety ceiling on indexed nodes — a **stop condition, not a pre-allocation**.
/// The columnar arrays grow on demand, so resident memory tracks the document's
/// actual node count (~21 B/node), not this limit; a 5 MB file costs ~5 MB of
/// index regardless of the ceiling. It only bounds a pathological or very dense
/// document, at which point the index is marked partial and search covers the
/// indexed prefix (navigation still works on the whole file via the scanner).
/// 30M nodes ⇒ ~630 MB worst case.
const DEFAULT_NODE_CAP: u32 = 30_000_000;

const NO_PARENT: u32 = u32::MAX;

/// How often (in nodes) to invoke the progress callback during a build.
const PROGRESS_INTERVAL: usize = 50_000;

/// Rough bytes-per-node used to pre-size the columnar arrays so the build does
/// few or no reallocations. Deliberately conservative (real JSON averages well
/// under this), capped so a huge-but-sparse document can't over-allocate.
const NODE_BYTES_ESTIMATE: usize = 32;
const MAX_PRESIZE_NODES: usize = 1 << 20;

/// A compact, immutable structural index of every node in a document, built in
/// one pre-order pass at open time. Columnar (struct-of-arrays) so the search
/// hot loop streams `offsets`/`kinds` cache-tightly; ~20 bytes per node.
///
/// Because the build is pre-order DFS, `offsets` is strictly ascending
/// (document order) and `parents[i] < i`, which makes ancestor-path
/// reconstruction a simple parent-pointer walk. Paging still goes through the
/// lazy scanner; the index exists for search and jump-to-match reveal.
#[derive(Default)]
pub struct StructuralIndex {
    offsets: Vec<u32>,
    lengths: Vec<u32>,
    key_offsets: Vec<u32>, // start of the quoted key; meaningful only when key_lengths > 0
    key_lengths: Vec<u32>, // byte length of the quoted key (0 = no key, e.g. array element)
    kinds: Vec<NodeKind>,
    parents: Vec<u32>, // NO_PARENT for the root
    partial: bool,
}

impl StructuralIndex {
    /// Builds the index over `buffer` in a **single linear pass**: one cursor
    /// walks the document while a stack of open containers tracks nesting. Each
    /// byte is examined exactly once — a container's extent is discovered by
    /// descending into it (length back-patched at its closing bracket), never by
    /// a separate scan-to-end. Pre-order, so `offsets` stays ascending and every
    /// node's `parent` slot precedes it. `on_progress(nodes, bytes)` is invoked
    /// periodically so callers can stream progress to the UI.
    pub fn build(buffer: &[u8], mut on_progress: impl FnMut(u32, u64)) -> Result<Self> {
        let mut index = Self::default();
        let total_bytes = buffer.len() as u64;

        let mut pos = skip_ws(buffer, 0);
        if pos >= buffer.len() {
            on_progress(0, total_bytes); // empty / whitespace-only document
            return Ok(index);
        }
        index.reserve((buffer.len() / NODE_BYTES_ESTIMATE).min(MAX_PRESIZE_NODES));

        // Open container frames sharing the single `pos` cursor. When a frame's
        // closing bracket is reached it is popped and its node's length fixed up.
        let mut stack: Vec<Open> = Vec::new();

        match index.emit(buffer, pos, None, NO_PARENT)? {
            Emit::Capped => index.partial = true,
            Emit::Scalar(end) => pos = end,
            Emit::Container { slot, kind, body } => {
                pos = body;
                stack.push(Open::new(slot, kind));
            }
        }

        while let Some(&Open {
            slot: parent,
            kind: container,
            first,
        }) = stack.last()
        {
            let close = if container == NodeKind::Object {
                b'}'
            } else {
                b']'
            };
            pos = skip_ws(buffer, pos);
            match buffer.get(pos) {
                None => return Err(EngineError::InvalidNode), // unterminated container
                Some(&b) if b == close => {
                    let p = parent as usize;
                    index.lengths[p] = (pos + 1 - index.offsets[p] as usize) as u32;
                    stack.pop();
                    pos += 1;
                    continue;
                }
                _ => {}
            }

            if first {
                if let Some(top) = stack.last_mut() {
                    top.first = false;
                }
            } else {
                if buffer.get(pos) != Some(&b',') {
                    return Err(EngineError::InvalidNode);
                }
                pos = skip_ws(buffer, pos + 1);
            }

            let key = if container == NodeKind::Object {
                let key_start = pos;
                if buffer.get(key_start) != Some(&b'"') {
                    return Err(EngineError::InvalidNode);
                }
                let key_end = scan_string(buffer, key_start)?;
                pos = skip_ws(buffer, key_end);
                if buffer.get(pos) != Some(&b':') {
                    return Err(EngineError::InvalidNode);
                }
                pos = skip_ws(buffer, pos + 1);
                Some((key_start, key_end))
            } else {
                None
            };

            match index.emit(buffer, pos, key, parent)? {
                Emit::Capped => {
                    index.partial = true;
                    break;
                }
                Emit::Scalar(end) => pos = end,
                Emit::Container { slot, kind, body } => {
                    pos = body;
                    stack.push(Open::new(slot, kind));
                }
            }

            if index.offsets.len() % PROGRESS_INTERVAL == 0 {
                on_progress(index.offsets.len() as u32, pos as u64);
            }
        }

        // Geometric growth can leave the arrays over-allocated; the index
        // outlives the build (resident while the file is open), so trim once to
        // hold exactly the document's nodes.
        index.shrink_to_fit();
        on_progress(index.offsets.len() as u32, total_bytes);
        Ok(index)
    }

    /// Records the value starting at `start` (already past any key/whitespace),
    /// returning what was emitted. Containers are pushed with a placeholder
    /// length that [`build`] back-patches on close; scalars are scanned in full.
    fn emit(
        &mut self,
        buffer: &[u8],
        start: usize,
        key: Option<(usize, usize)>,
        parent: u32,
    ) -> Result<Emit> {
        if self.offsets.len() as u32 >= DEFAULT_NODE_CAP || start > u32::MAX as usize {
            return Ok(Emit::Capped);
        }
        let Some(&lead) = buffer.get(start) else {
            return Err(EngineError::InvalidNode);
        };
        let kind = classify(lead);
        match kind {
            NodeKind::Object | NodeKind::Array => {
                // Length is unknown until the matching bracket; store 0 for now.
                let slot = self.push(start, start, key, kind, parent);
                Ok(Emit::Container {
                    slot,
                    kind,
                    body: start + 1,
                })
            }
            NodeKind::String => {
                let end = scan_string(buffer, start)?;
                self.finish_scalar(start, end, key, kind, parent)
            }
            _ => {
                let end = scan_scalar(buffer, start);
                self.finish_scalar(start, end, key, kind, parent)
            }
        }
    }

    fn finish_scalar(
        &mut self,
        start: usize,
        end: usize,
        key: Option<(usize, usize)>,
        kind: NodeKind,
        parent: u32,
    ) -> Result<Emit> {
        if end > u32::MAX as usize {
            return Ok(Emit::Capped); // value crosses the 4 GiB offset space
        }
        self.push(start, end, key, kind, parent);
        Ok(Emit::Scalar(end))
    }

    /// Pre-allocates each columnar array for `n` nodes to avoid repeated growth.
    /// Only a head-start (capped at [`MAX_PRESIZE_NODES`]); the arrays still grow
    /// on demand past it, so a sparse document never over-commits.
    fn reserve(&mut self, n: usize) {
        self.offsets.reserve(n);
        self.lengths.reserve(n);
        self.key_offsets.reserve(n);
        self.key_lengths.reserve(n);
        self.kinds.reserve(n);
        self.parents.reserve(n);
    }

    /// Releases capacity left over from geometric growth, sizing each array to
    /// the node count.
    fn shrink_to_fit(&mut self) {
        self.offsets.shrink_to_fit();
        self.lengths.shrink_to_fit();
        self.key_offsets.shrink_to_fit();
        self.key_lengths.shrink_to_fit();
        self.kinds.shrink_to_fit();
        self.parents.shrink_to_fit();
    }

    fn push(
        &mut self,
        start: usize,
        end: usize,
        key: Option<(usize, usize)>,
        kind: NodeKind,
        parent: u32,
    ) -> u32 {
        let slot = self.offsets.len() as u32;
        self.offsets.push(start as u32);
        self.lengths.push((end - start) as u32);
        let (key_offset, key_len) = key.map_or((0, 0), |(ks, ke)| (ks as u32, (ke - ks) as u32));
        self.key_offsets.push(key_offset);
        self.key_lengths.push(key_len);
        self.kinds.push(kind);
        self.parents.push(parent);
        slot
    }

    /// Number of indexed nodes.
    pub fn node_count(&self) -> usize {
        self.offsets.len()
    }

    /// True if indexing stopped early (node cap or >4 GiB); search then covers
    /// only the indexed prefix.
    pub fn is_partial(&self) -> bool {
        self.partial
    }

    /// The byte range of node `i`.
    pub fn node_ref(&self, i: usize) -> NodeRef {
        NodeRef {
            offset: u64::from(self.offsets[i]),
            len: u64::from(self.lengths[i]),
        }
    }

    /// The JSON kind of node `i`.
    pub fn kind_at(&self, i: usize) -> NodeKind {
        self.kinds[i]
    }

    /// The byte range of node `i`'s quoted key, or `None` for array elements.
    pub fn key_span(&self, i: usize) -> Option<NodeRef> {
        let len = self.key_lengths[i];
        (len > 0).then(|| NodeRef {
            offset: u64::from(self.key_offsets[i]),
            len: u64::from(len),
        })
    }

    /// The slot of node `i`'s parent, or `None` for the root.
    pub fn parent_of(&self, i: usize) -> Option<usize> {
        let parent = self.parents[i];
        (parent != NO_PARENT).then_some(parent as usize)
    }

    /// The ancestor chain of node `i`, root first (excluding `i` itself).
    pub fn ancestors(&self, i: usize) -> Vec<NodeRef> {
        let mut path = Vec::new();
        let mut current = self.parent_of(i);
        while let Some(parent) = current {
            path.push(self.node_ref(parent));
            current = self.parent_of(parent);
        }
        path.reverse();
        path
    }
}

/// An open container on the build stack. `slot` is its node index (whose length
/// is back-patched when the container closes); `first` tracks whether the next
/// member is the first (so no leading comma is required).
#[derive(Clone, Copy)]
struct Open {
    slot: u32,
    kind: NodeKind,
    first: bool,
}

impl Open {
    fn new(slot: u32, kind: NodeKind) -> Self {
        Self {
            slot,
            kind,
            first: true,
        }
    }
}

/// The outcome of emitting one value during the build.
enum Emit {
    /// A scalar/string was recorded; the cursor should resume at this offset.
    Scalar(usize),
    /// A container was opened; `body` is the offset just past its bracket.
    Container {
        slot: u32,
        kind: NodeKind,
        body: usize,
    },
    /// The node cap (or 4 GiB offset limit) was hit; indexing must stop.
    Capped,
}
