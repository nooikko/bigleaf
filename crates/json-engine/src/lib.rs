//! A lazy, memory-mapped JSON reader for very large documents.
//!
//! Files are memory-mapped and never fully parsed up front. A node's identity
//! is its byte range within the mapping, so navigation needs no mutable
//! server-side index: every lookup re-slices the mapping by range and parses
//! only one level at a time.

mod error;
mod index;
mod materialize;
mod session;

pub use error::{EngineError, Result};
pub use index::{NodeKind, NodeRef, NodeSummary};
pub use materialize::{get_children, get_value};
pub use session::FileSession;
