# Architecture

NOK JSON Viewer is a [Tauri 2](https://v2.tauri.app) desktop app: a React and TypeScript
frontend over a Rust engine. The repository is a pnpm workspace (run through Turborepo) and a
Cargo workspace side by side.

```
apps/desktop                 Tauri app: React frontend (src/) and Rust shell (src-tauri/)
crates/json-engine           Engine: file access, structural index, search, lazy materialization
packages/ui                  Shared shadcn/ui components on Tailwind v4
packages/logger              Structured pino logger
packages/typescript-config   Shared tsconfig bases
```

## Opening a file

The engine memory-maps a `.json` file, so only the pages the operating system brings in are
resident and the document is never parsed whole. JSON Lines files (`.jsonl`, `.ndjson`) are the
exception: they are read into memory and presented as an array of records.

Opening returns a summary of the root value without scanning the document, so the tree can
render straight away. The root's child count follows when the index is ready.

## Browsing

A node's identity is its **byte range** (offset and length) in the document. Expanding a node
slices that range and scans one level of it, returning a page of at most 1,000 child summaries.
What crosses between Rust and the frontend, and what reaches the DOM, therefore follows the
visible page rather than the size of the file.

Containers are summarized by their first few children and a count of the rest. Scalars carry
their full value, up to a 100,000-character ceiling.

The frontend keeps a flat array of the visible nodes and renders it with
`@tanstack/react-virtual`.

## Indexing and search

After a file opens, a background thread builds a compact columnar index: each node's offset,
length, key position, kind, parent and child count, at about 25 bytes per node. Progress streams
to the frontend over a Tauri `Channel`. When the root is an array, its elements are indexed in
parallel.

Search runs over that index, matching plain text with SIMD-accelerated search (`memchr` and
`aho-corasick`) or patterns with `regex`. Each match carries its ancestor path and highlight
positions, which is how the frontend can expand the tree down to a match it has not loaded yet.

The index addresses the first 4 GiB of a document and at most 30 million nodes. Beyond either
limit, search covers the indexed part; browsing still reaches the whole file.

## Per-file settings

The display key, hidden fields and preview fields are saved in the app's configuration
directory, one file per document. They are discarded when the document's size or modification
time changes.

Measurements and the benchmark method are in [performance.md](performance.md).
