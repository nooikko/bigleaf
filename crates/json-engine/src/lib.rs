//! A lazy, memory-mapped JSON reader for very large documents.
//!
//! Files are memory-mapped and never fully parsed up front. A node's identity
//! is its byte range within the mapping, so navigation needs no mutable
//! server-side index: every lookup re-slices the mapping by range and parses
//! only one level at a time.

mod error;
mod index;
mod materialize;
mod scan;
mod schema;
mod search;
mod session;
mod unescape;

pub use error::{EngineError, Result};
pub use index::{
    top_level_array_ranges, ArrayLayout, NodeKind, NodeRef, NodeSummary, StructuralIndex,
};
pub use materialize::{child_position, get_children, get_value, root_shell, RenderOptions};
pub use schema::{derive_schema, DerivedSchema, KeyStat};
pub use search::{
    search, search_visible, CharSpan, SearchHit, SearchMode, SearchQuery, SearchScope,
};
pub use session::FileSession;
