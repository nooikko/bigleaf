use std::fs::File;
use std::path::Path;

use memmap2::Mmap;

use crate::error::Result;
use crate::index::NodeSummary;
use crate::materialize;

/// An opened JSON file backed by a read-only memory map. Only the OS-paged
/// mapping is resident; node values are materialized lazily on demand.
pub struct FileSession {
    mmap: Mmap,
}

impl FileSession {
    /// Opens and memory-maps the file at `path`.
    #[allow(unsafe_code)]
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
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
        Ok(Self { mmap })
    }

    /// The raw mapped bytes. Node offsets are absolute within this slice.
    pub fn buffer(&self) -> &[u8] {
        &self.mmap
    }

    /// Summarizes the root value of the document.
    pub fn root(&self) -> Result<NodeSummary> {
        let buffer = self.buffer();
        let text = std::str::from_utf8(buffer)?.trim();
        if text.is_empty() {
            return Err(crate::error::EngineError::EmptyDocument);
        }
        materialize::summarize(buffer, None, text)
    }
}
