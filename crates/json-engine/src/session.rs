use std::fs::File;
use std::path::Path;

use memmap2::Mmap;

use crate::error::{EngineError, Result};
use crate::index::NodeSummary;
use crate::materialize;

const UTF8_BOM: &[u8] = b"\xEF\xBB\xBF";

/// The bytes a session navigates.
enum Source {
    /// A read-only memory map, viewed from `start` so a byte-order mark is
    /// never mistaken for the document's first value.
    Mapped { mmap: Mmap, start: usize },
    /// Newline-delimited JSON rewritten as one array. Records and the array
    /// around them need distinct offsets, which the file itself cannot give
    /// them, so this is the one format held in memory.
    Records(Vec<u8>),
}

/// An opened JSON file. Plain JSON is memory-mapped, so only OS-paged bytes are
/// resident; node values are materialized lazily on demand.
pub struct FileSession {
    source: Source,
}

impl FileSession {
    /// Opens and memory-maps the file at `path`.
    #[allow(unsafe_code)]
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let file = File::open(path)?;
        // SAFETY: the file is opened read-only and the mapping is never mutated.
        // `Mmap::map` is `unsafe` only because concurrent external modification
        // of the underlying file is undefined behaviour; for a desktop viewer
        // opening a user-selected file, this is an accepted tradeoff.
        let mmap = unsafe { Mmap::map(&file)? };
        // Hint sequential access so the kernel reads ahead aggressively for the
        // initial full-file scans (root count + index build). Best-effort, Unix
        // only; failure or unsupported platforms simply forgo the hint.
        #[cfg(unix)]
        let _ = mmap.advise(memmap2::Advice::Sequential);
        let start = if mmap.starts_with(UTF8_BOM) {
            UTF8_BOM.len()
        } else {
            0
        };
        let source = if is_newline_delimited(path) {
            Source::Records(records_to_array(&mmap[start..])?)
        } else {
            Source::Mapped { mmap, start }
        };
        Ok(Self { source })
    }

    /// The document's bytes. Node offsets are absolute within this slice.
    pub fn buffer(&self) -> &[u8] {
        match &self.source {
            Source::Mapped { mmap, start } => &mmap[*start..],
            Source::Records(bytes) => bytes,
        }
    }

    /// Summarizes the root value of the document.
    pub fn root(&self) -> Result<NodeSummary> {
        let buffer = self.buffer();
        let text = std::str::from_utf8(buffer)?.trim();
        if text.is_empty() {
            return Err(EngineError::EmptyDocument);
        }
        materialize::summarize(buffer, None, text)
    }
}

fn is_newline_delimited(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("jsonl") || extension.eq_ignore_ascii_case("ndjson")
        })
}

/// Joins newline-delimited records into the bytes of a single JSON array.
///
/// JSON strings cannot contain a raw newline, so every newline is a record
/// boundary and no string needs to be inspected.
fn records_to_array(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut array = Vec::with_capacity(bytes.len() + 2);
    array.push(b'[');
    let mut start = 0;
    for end in memchr::memchr_iter(b'\n', bytes).chain(std::iter::once(bytes.len())) {
        let record = bytes[start..end].trim_ascii();
        start = end + 1;
        if record.is_empty() {
            continue;
        }
        if array.len() > 1 {
            array.push(b',');
        }
        array.extend_from_slice(record);
    }
    if array.len() == 1 {
        return Err(EngineError::EmptyDocument);
    }
    array.push(b']');
    Ok(array)
}
