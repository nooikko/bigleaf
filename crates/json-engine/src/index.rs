use serde::{Deserialize, Serialize};

use crate::error::{EngineError, Result};
use crate::scan::{classify, ensure_no_trailing, scan_scalar, scan_string, skip_ws, ChildScanner};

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
    /// True when `child_count` is not yet known — a non-empty root returned
    /// before its background index finished. The UI shows a placeholder preview
    /// and treats the node as expandable until the exact count is backfilled.
    pub count_pending: bool,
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

/// Narrows a byte position into the index's 32-bit offset space, or `None` when
/// it does not fit.
///
/// Node addresses are stored as `u32` to keep the columns compact, which caps
/// what the index can describe at 4 GiB. Past that the index is marked partial —
/// navigation still works on the whole file through the scanner, which uses
/// `u64` byte ranges. Every conversion goes through here so no path can quietly
/// truncate an address into one that points at the wrong bytes.
fn fits_offsets(position: usize) -> Option<u32> {
    u32::try_from(position).ok()
}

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
    /// Number of immediate children per node, accumulated as each child is
    /// pushed. Counting on demand would mean scanning the node's descendant
    /// range; this trades ~4 bytes per node for an O(1) lookup, which is what
    /// lets `get_children` summarize a container without walking all of it.
    child_counts: Vec<u32>,
    partial: bool,
}

impl StructuralIndex {
    /// Indexes an array whose top-level element byte ranges are already known,
    /// building each element's subtree in parallel ([`rayon`]) and merging.
    ///
    /// This only pays off when the caller **already has** the element ranges: a
    /// standalone scan to find them costs about as much as the whole serial build
    /// (it must walk every element's structure), so it would not be worth it on
    /// its own. The open path, however, must scan the root array anyway to count
    /// its children — so it reuses that one scan for both the count and these
    /// ranges, and the background build here drops to just the (parallel) per-
    /// element work. The merge preserves the serial build's invariants — `offsets`
    /// ascending, `parents[i] < i`, pre-order — so the result is identical to
    /// [`build`], just produced across cores.
    pub fn build_with_ranges(
        buffer: &[u8],
        array_start: usize,
        array_end: usize,
        ranges: &[(usize, usize)],
        mut on_progress: impl FnMut(u32, u64),
    ) -> Result<Self> {
        use rayon::prelude::*;

        // Each element is an independent subtree → index them in parallel. Offsets
        // are element-relative (0-based) and each sub-index's root is local slot 0.
        let subs: Vec<StructuralIndex> = ranges
            .par_iter()
            .map(|&(s, e)| StructuralIndex::build(&buffer[s..e], |_, _| {}))
            .collect::<Result<Vec<_>>>()?;

        let total = 1 + subs.iter().map(StructuralIndex::node_count).sum::<usize>();
        let mut index = Self::default();
        index.reserve(total.min(DEFAULT_NODE_CAP as usize + 1));
        // The root itself must be addressable before anything can hang off it.
        if fits_offsets(array_start).is_none() {
            index.partial = true;
            on_progress(0, buffer.len() as u64);
            return Ok(index);
        }
        // Global root (slot 0): the whole array.
        index.push(
            array_start,
            array_end.min(u32::MAX as usize),
            None,
            NodeKind::Array,
            NO_PARENT,
        );
        index.partial |= array_end > u32::MAX as usize;

        let mut base = 1u32; // global slot where the current element's nodes start
        let mut reported = 0usize;
        for (&(s, e), sub) in ranges.iter().zip(&subs) {
            let n = sub.node_count();
            if index.offsets.len() + n > DEFAULT_NODE_CAP as usize {
                index.partial = true;
                break;
            }
            // Everything in this element must be addressable in the 32-bit
            // offset space. The serial build stops at the same boundary and
            // reports `partial`; without this the rebase below would silently
            // truncate, producing offsets that point at the wrong bytes.
            let (Some(s), Some(_)) = (fits_offsets(s), fits_offsets(e)) else {
                index.partial = true;
                break;
            };
            index.partial |= sub.partial;
            // Rebase: offsets/key-offsets become absolute (+s); parents become
            // global (+base), and each element's local root (NO_PARENT) re-parents
            // to the global array root (slot 0).
            index.offsets.extend(sub.offsets.iter().map(|&o| o + s));
            index.lengths.extend_from_slice(&sub.lengths);
            index.key_lengths.extend_from_slice(&sub.key_lengths);
            index.key_offsets.extend(
                sub.key_offsets
                    .iter()
                    .zip(&sub.key_lengths)
                    .map(|(&ko, &kl)| if kl > 0 { ko + s } else { 0 }),
            );
            index.kinds.extend_from_slice(&sub.kinds);
            index.parents.extend(
                sub.parents
                    .iter()
                    .map(|&p| if p == NO_PARENT { 0 } else { p + base }),
            );
            // Child counts are position-independent, so they carry over as-is —
            // but each element's local root becomes a child of the global array
            // root, which `push` is not doing for us on this path.
            index.child_counts.extend_from_slice(&sub.child_counts);
            index.child_counts[0] += 1;
            base += n as u32;
            if index.offsets.len() >= reported + PROGRESS_INTERVAL {
                reported = index.offsets.len();
                on_progress(reported as u32, e as u64);
            }
        }

        index.shrink_to_fit();
        on_progress(index.offsets.len() as u32, buffer.len() as u64);
        Ok(index)
    }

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
                None => return Err(EngineError::Malformed), // unterminated container
                Some(&b) if b == close => {
                    let p = parent as usize;
                    // A container ending past the 32-bit space cannot record its
                    // true length; clamp and mark partial rather than truncate
                    // into a length that points somewhere else entirely.
                    let extent = pos + 1 - index.offsets[p] as usize;
                    index.lengths[p] = fits_offsets(extent).unwrap_or_else(|| {
                        index.partial = true;
                        u32::MAX
                    });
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
                    return Err(EngineError::Malformed);
                }
                pos = skip_ws(buffer, pos + 1);
            }

            let key = if container == NodeKind::Object {
                let key_start = pos;
                if buffer.get(key_start) != Some(&b'"') {
                    return Err(EngineError::Malformed);
                }
                let key_end = scan_string(buffer, key_start)?;
                pos = skip_ws(buffer, key_end);
                if buffer.get(pos) != Some(&b':') {
                    return Err(EngineError::Malformed);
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

        // A document holds exactly one value; anything left over means this is
        // NDJSON or has trailing junk, which would otherwise index as just the
        // first value. Skipped when capped, where stopping early is expected.
        if !index.partial {
            ensure_no_trailing(buffer, pos)?;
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
            return Err(EngineError::Malformed);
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
                if end == start {
                    return Err(EngineError::Malformed); // e.g. a trailing comma
                }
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
        self.child_counts.reserve(n);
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
        self.child_counts.shrink_to_fit();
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
        self.child_counts.push(0);
        if parent != NO_PARENT {
            self.child_counts[parent as usize] += 1;
        }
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

    /// Number of immediate children of the root. Used to backfill the root's
    /// deferred child count once the build finishes.
    pub fn root_child_count(&self) -> u64 {
        self.child_count_at(0).unwrap_or(0)
    }

    /// Number of immediate children of node `i`.
    pub fn child_count_at(&self, i: usize) -> Option<u64> {
        self.child_counts.get(i).map(|&n| u64::from(n))
    }

    /// The slot holding the node that starts at `offset`, if it was indexed.
    ///
    /// Every node begins at a distinct byte and the build is pre-order, so
    /// `offsets` is strictly ascending and a binary search is exact. Returns
    /// `None` for a byte range the index never reached (a partial index), so
    /// callers fall back to scanning rather than reporting a wrong count.
    pub fn slot_for_offset(&self, offset: u64) -> Option<usize> {
        if offset > u64::from(u32::MAX) {
            return None;
        }
        self.offsets.binary_search(&(offset as u32)).ok()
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

/// The layout of an array root: `(array_start, array_end, element_ranges)`, each
/// element range an absolute `(start, end)` byte span; `element_ranges.len()` is
/// the array's child count.
pub type ArrayLayout = (usize, usize, Vec<(usize, usize)>);

/// For an array root, returns its [`ArrayLayout`]; `None` when the root is not an
/// array. A single structural pass (via [`ChildScanner`]); the open path uses it
/// both to count the root's children and to drive the parallel build, so the
/// document is scanned once instead of twice.
pub fn top_level_array_ranges(buffer: &[u8]) -> Result<Option<ArrayLayout>> {
    let start = skip_ws(buffer, 0);
    if buffer.get(start) != Some(&b'[') {
        return Ok(None);
    }
    let mut scanner = ChildScanner::new(&buffer[start..], NodeKind::Array)?;
    let mut ranges = Vec::new();
    while let Some(child) = scanner.next_child()? {
        ranges.push((start + child.start, start + child.end));
    }
    // The element ends just before whitespace + the closing ']'.
    let after_last = ranges.last().map_or(start + 1, |&(_, end)| end);
    let array_end = skip_ws(buffer, after_last) + 1;
    // This fast path skips the whole-document walk that `build` uses to notice
    // a second document, so it has to make the same check itself.
    ensure_no_trailing(buffer, array_end)?;
    Ok(Some((start, array_end, ranges)))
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
