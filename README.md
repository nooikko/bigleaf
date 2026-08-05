# NOK JSON Viewer

A high-performance desktop JSON viewer built with **Tauri 2**, **React**, **TypeScript**,
and a **Rust** engine — aimed at opening and navigating very large JSON files quickly
(competing with tools like Dadroit).

This repository is a Turborepo-style monorepo (pnpm workspaces + a Cargo workspace).

## Architecture

The performance approach is **memory-map + lazy materialization**, plus a compact
structural index built at open for search:

- The Rust engine (`crates/json-engine`) memory-maps the file (`memmap2`) — only
  OS-paged bytes are resident, never a full in-memory parse.
- A node's identity is its **byte range** (`offset`+`len`) in the mapping. `get_children`
  re-slices the mapping and structurally scans exactly one level on demand, returning a
  paged set of child summaries — so the DOM and IPC payloads stay proportional to the
  visible page (one level, ≤1000 children), never the whole document. Containers summarize
  to `{ N keys }`; scalar leaves carry their **full** value so long text is shown without
  truncation (a high safety ceiling guards only against pathological multi-MB blobs).
- On open, a background thread builds a compact **columnar structural index** (≈20 B/node:
  offset, length, key span, kind, parent), streaming progress to the UI over a Tauri
  `Channel`. Search runs over it with SIMD substring (`memchr::memmem`) or `regex`, matching
  keys and/or values, returning each hit's ancestor path and match spans.
- The React frontend keeps a **flattened array of visible nodes** rendered with
  `@tanstack/react-virtual`. Matches are highlighted; next/prev expands the ancestor path
  (paging children on demand) and scrolls the hit into view.

## Features

- **Navigate** huge JSON: lazy, paged tree with a "load more" row for >1000 children.
- **Search**: plain-text + regex, keys and/or values, case toggle, highlight + jump-to-match.
- **Per-file sessions**: choose a **Primary Display Key** (from a derived schema) to label
  each top-level record by one of its values instead of `{ N keys }`; persisted per file.

> Further Dadroit-class extras — JSONPath queries, NDJSON parallel parsing, and binary IPC
> for bulk payloads — are designed for but not yet implemented.

## Layout

```
apps/desktop          Tauri 2 app — React/TS frontend (src/) + Rust shell (src-tauri/)
crates/json-engine    Core Rust engine: mmap, byte-range index, lazy materialization
packages/ui           Shared shadcn/ui components (Tailwind v4)
packages/logger       @nok/logger — structured pino logger
packages/typescript-config   Shared tsconfig bases
```

## Prerequisites

- Node.js 22+ and pnpm 10+
- Rust (stable) and Cargo
- macOS: Xcode Command Line Tools. Linux: the Tauri system dependencies
  (`libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`).

The Tauri CLI is provided by the `@tauri-apps/cli` dev dependency (no global install needed).

## Getting started

```bash
pnpm install
pnpm dev          # launches the desktop app (Tauri + Vite dev server)
```

## Scripts

| Command | Description |
| --- | --- |
| `pnpm dev` | Run the desktop app in development |
| `pnpm build` | Build the frontend bundle (fast; no Rust) |
| `pnpm tauri:build` | Build the full distributable desktop app |
| `pnpm typecheck` | Type-check all TS packages |
| `pnpm lint` / `pnpm format` | Biome lint / format |
| `pnpm check:rust` | `cargo fmt --check` + `cargo clippy -D warnings` |
| `pnpm test:rust` | Run Rust tests |

## Tooling

- **Turborepo** orchestrates `build` / `typecheck` / `dev`.
- **Biome** handles TS/JS lint + format (no ESLint/Prettier).
- **rustfmt + clippy** (`unsafe_code = "deny"`, `clippy::all`) for Rust.

> The committed app icons are generated placeholders — replace
> `apps/desktop/src-tauri/icons/` with real artwork via `pnpm tauri icon <path-to-png>`.
