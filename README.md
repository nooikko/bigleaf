# NOK JSON Viewer

A high-performance desktop JSON viewer built with **Tauri 2**, **React**, **TypeScript**,
and a **Rust** engine — aimed at opening and navigating very large JSON files quickly
(competing with tools like Dadroit).

This repository is a Turborepo-style monorepo (pnpm workspaces + a Cargo workspace).

## Architecture

The performance approach is **memory-map + lazy materialization**:

- The Rust engine (`crates/json-engine`) memory-maps the file (`memmap2`) — only
  OS-paged bytes are resident, never a full in-memory parse.
- A node's identity is its **byte range** (`offset`+`len`) in the mapping, so navigation
  needs no mutable server-side index. Each `get_children` re-slices the mapping and parses
  exactly one level on demand (`serde_json::RawValue`), returning small summaries.
- The React frontend keeps a **flattened array of visible nodes** and renders it with
  `@tanstack/react-virtual`, so the DOM only holds the rows in view regardless of document
  size. Children are fetched lazily over Tauri IPC as nodes are expanded.

> The first iteration proves this loop end to end. Dadroit-class extras — streaming index
> progress, SIMD (sonic-rs / `memchr`) search, JSONPath (`rsonpath`), NDJSON parallelism,
> binary IPC — are designed for but not yet implemented.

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
