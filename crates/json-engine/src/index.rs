use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::scan::{kind_of, scan_value, skip_ws, ChildScanner};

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

/// Default ceiling on indexed nodes. Bounds worst-case index memory (~20 B per
/// node ⇒ ~100 MB) on pathological documents; beyond it the index is marked
/// partial and search covers only the indexed prefix.
const DEFAULT_NODE_CAP: u32 = 5_000_000;

const NO_PARENT: u32 = u32::MAX;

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
    /// Builds the index over `buffer`, invoking `on_progress(nodes, bytes)`
    /// periodically so callers can stream progress to the UI.
    pub fn build(buffer: &[u8], mut on_progress: impl FnMut(u32, u64)) -> Result<Self> {
        let mut index = Self::default();
        let total_bytes = buffer.len() as u64;

        let root_start = skip_ws(buffer, 0);
        if root_start >= buffer.len() {
            return Ok(index); // empty / whitespace-only document
        }
        let root_end = scan_value(buffer, root_start)?;
        if root_end > u32::MAX as usize {
            index.partial = true; // document exceeds the 4 GiB offset space
            return Ok(index);
        }

        let root_kind = kind_of(&buffer[root_start..root_end]);
        index.push(root_start, root_end, None, root_kind, NO_PARENT);

        let mut stack: Vec<Frame> = Vec::new();
        if matches!(root_kind, NodeKind::Object | NodeKind::Array) {
            stack.push(Frame {
                parent: 0,
                base: root_start,
                scanner: ChildScanner::new(&buffer[root_start..root_end], root_kind)?,
            });
        }

        loop {
            let next = match stack.last_mut() {
                None => break,
                Some(frame) => match frame.scanner.next_child()? {
                    None => None,
                    Some(child) => Some((frame.parent, frame.base, child)),
                },
            };
            let Some((parent, base, child)) = next else {
                stack.pop();
                continue;
            };

            let start = base + child.start;
            let end = base + child.end;
            if index.offsets.len() as u32 >= DEFAULT_NODE_CAP || end > u32::MAX as usize {
                index.partial = true;
                break;
            }

            let key = child.key.map(|(ks, ke)| (base + ks, base + ke));
            let kind = kind_of(&buffer[start..end]);
            let slot = index.push(start, end, key, kind, parent);

            if index.offsets.len() % 10_000 == 0 {
                on_progress(index.offsets.len() as u32, start as u64);
            }
            if matches!(kind, NodeKind::Object | NodeKind::Array) {
                stack.push(Frame {
                    parent: slot,
                    base: start,
                    scanner: ChildScanner::new(&buffer[start..end], kind)?,
                });
            }
        }

        on_progress(index.offsets.len() as u32, total_bytes);
        Ok(index)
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

/// A container being iterated during the index build. `base` is the absolute
/// offset of the container slice, so child positions are `base + child.start`.
struct Frame<'a> {
    parent: u32,
    base: usize,
    scanner: ChildScanner<'a>,
}
