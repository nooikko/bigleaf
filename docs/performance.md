# Engine Performance: Results, Decisions & Roadmap

This document records the JSON engine's performance work: what we changed and why,
the measured numbers on a real file, the state-of-the-art techniques surveyed, and
a staged roadmap toward "blazing fast." It is the durable home for the research and
benchmarks done in this area — keep it updated as the engine evolves.

> Reproduce any number here with the benchmark harness:
> ```bash
> cargo run --release --example bench-index -- <path-to-file.json>   # real file
> cargo run --release --example bench-index -- 256                   # synthetic, 256 MB
> ```
> Source: `crates/json-engine/examples/bench-index.rs`.

---

## TL;DR

- The original engine took **~20–30 s to index a ~300 MB file** (user-observed). It now
  indexes our 275 MB sample in **~0.22 s** — and the work is sub-second end to end.
- Two root causes were fixed: the engine compiled **unoptimized in `tauri dev`**
  (`opt-level = 0`, ~7× penalty) and the structural-index build **re-scanned every byte
  O(depth) times**. We also vectorized scanning with `memchr` and removed the last
  full-document `serde_json` parse from the open path.
- We are now **compute-bound at ~0.6 GB/s**, which is still **~20–60× above the memory
  bandwidth floor**. The state of the art (SIMD structural indexing, multicore, search
  skip-indexes) shows a credible path to **index 275 MB in ~20–40 ms** and **search in
  <10 ms** — the floor for a single pass over 275 MB is **~3–5 ms** on Apple Silicon.

---

## Measured results — real file (`conversations.json`)

- File: **275.3 MB**, top-level **array of 1,517 conversation objects**, nested messages,
  text-heavy values with escapes. Fully indexes to **2.17 M nodes** (~45 MB index, never
  hits the node cap).
- Measured on the development machine via `bench-index.rs`. Times vary with hardware and
  page-cache state; treat as ratios, not absolutes.

| Stage | dev profile | release | Notes |
|---|---|---|---|
| open + root count (cold) | 0.429 s | 0.195 s (warm) | includes paging the file in from disk |
| index build (background) | 0.220 s | 0.183 s | 2.17 M nodes, fully indexed |
| search: values, scan-all (no match) | 0.031 s | 0.021 s | worst case; matches raw bytes |
| search: keys, scan-all (no match) | 0.121 s | 0.121 s | worst case; per-key `serde` decode (see Roadmap B) |
| search: both, scan-all (no match) | 0.140 s | 0.127 s | |
| search: values `"Claude"` (first 1k) | 0.009 s | 0.008 s | realistic; early-stops at 1000 hits |
| search: keys `"created_at"` (first 1k) | 0.001 s | 0.001 s | realistic; early-stops |

**Build-throughput evolution** (synthetic 256 MB, to isolate the algorithm):

| Variant | dev (dense / sparse) | release (dense / sparse) |
|---|---|---|
| Original (O(depth) rescan, opt-level 0 in dev) | 15.5 / 35.3 MB/s | 104 / 274 MB/s |
| + single-pass build | 445 / 931 MB/s | 574 / 1087 MB/s |
| + `memchr`-accelerated scan | ~490 / ~1350 MB/s | ~580 / ~1550 MB/s |

The headline: original dev build **15.5 MB/s → ~490 MB/s** (~30×) on dense data.

---

## What changed this session (shipped; in the working tree)

All changes are in `crates/json-engine` and the root `Cargo.toml`. Verified: `cargo fmt`,
`cargo clippy --all-targets -D warnings`, and 31 tests all clean.

1. **Dev-profile optimization** (root `Cargo.toml`) — `opt-level = 3` for `json-engine`,
   `memchr`, `serde_json` in the `dev` profile. `tauri dev` was compiling the hot scan loop
   unoptimized (~7× penalty). The app shell stays at `opt-level = 0` for fast rebuilds.
   **This is load-bearing — do not remove it.**
2. **Single-pass index build** (`index.rs`) — one cursor + a stack of open containers walks
   the document once; a container's length is back-patched when its closing bracket is
   reached. Replaces the old pattern that called `scan_value`/`scan_container` to find each
   child's end and then re-walked those same bytes to enumerate grandchildren (O(depth) per
   byte). Pre-order order is preserved (offsets ascending, `parent < i`).
3. **`memchr`-accelerated scanning** (`scan.rs`) — `scan_string` uses `memchr2` to jump to
   the next quote/backslash; `scan_container` skips string contents via that fast path.
   Helps string-heavy documents most.
4. **Scanner-based child count** (`materialize.rs`) — `count_children` uses the structural
   scanner instead of a full `serde_json` parse, removing the last whole-document parse from
   the synchronous open path. **Behavior note:** opening no longer fully *validates* every
   value; malformed values surface lazily when materialized (consistent with the lazy
   architecture; structural errors are still caught).
5. **Node cap raised to 30 M, framed as a ceiling** (`index.rs`) — the cap is a *stop
   condition, not a pre-allocation*. The columnar arrays grow on demand and `shrink_to_fit`
   at the end, so resident memory tracks the document's actual node count (~21 B/node), not
   the cap. 30 M ⇒ ~630 MB worst case, paid only by files that need it.

### Key decisions & rationale

- **Dynamic growth, not pre-allocation.** RAM tracks actual nodes; the cap only bounds
  pathological files. Pre-allocating the cap would waste hundreds of MB on normal files for
  a ~15–20% build gain that is already in the noise.
- **Opportunity "A" (scanner count) was a wash until `memchr`.** Scanner-vs-`serde_json`
  counting was shape-dependent (faster on dense, slower on string-heavy) until the scan
  primitives were vectorized; then the scanner won in both shapes (release: dense +22%,
  sparse +29%) **and** string-heavy *build* sped up ~1.4×.
- **GPU is not worth it** for an interactive desktop viewer (PCIe transfer dominates;
  columnar output mismatches a navigable tree). See Roadmap.

---

## The physics ceiling (why the targets are real, not marketing)

A memory-bound single pass over the file is the floor. Measured DRAM bandwidth (STREAM):

| Hardware | Bandwidth | 275 MB pass | 1 GB pass |
|---|---|---|---|
| Apple M1 | 59 GB/s | ~4.7 ms | ~17 ms |
| Apple M3 | 92 GB/s | ~3.0 ms | ~13 ms |
| Apple M4 | 103 GB/s | ~2.7 ms | ~10 ms |
| Desktop DDR5 dual-channel | ~70–90 GB/s (derived) | ~3–4 ms | ~11–14 ms |

Source: arXiv:2502.05317 (peer-reviewed, Apple Silicon STREAM measured; desktop DDR derived).
We're at ~0.6 GB/s — **the floor is ~20–60× faster than where we are.**

---

## State of the art — techniques & numbers

Confidence is HIGH unless noted; all headline numbers were independently re-verified.

| Technique | Key numbers | Source (tier, CRAAP) |
|---|---|---|
| **Structural indexing ≠ parsing** — our build is a structural scan, so its ceiling is the *minify/validation* class | simdjson: minify **12 GB/s**, UTF-8 validation **30 GB/s**, On-Demand **7 GB/s**, full parse ~2–3 GB/s | simdjson.org + VLDB'19 (PRIMARY, 23/25) |
| **SIMD JSON in Rust** (`unsafe` stays inside the dep; our `deny` gates only our source) | `sonic-rs` ~0.87 GB/s struct / ~1.14 GB/s DOM; `simd-json` ~0.58; `serde_json` ~0.27 (twitter.json). Neither exposes Stage-1-only. | crate benches (PRIMARY, 22/25) |
| **Multicore** — our file is array-of-objects, the *easy* split case (no Pison intra-record machinery) | Pison: **9.8×** index build vs Mison, **4.6×** end-to-end vs simdjson (16 cores, the hard single-object case) | Pison VLDB'21 (PRIMARY, 22–24/25) |
| **Search: raw pre-filter** | Sparser: up to **22×** over a parser, **9×** end-to-end | Sparser VLDB'18 (PRIMARY, 23/25) |
| **Search: SIMD substring** | `memchr::memmem` ~**6.3×** faster than std; ~5–20 GB/s | BurntSushi memchr (PRIMARY, 22/25) |
| **Search: skip-index** | per-block trigram Bloom filter; ~2–10 MB for our file; skips ~99% of blocks for rare terms | ClickHouse skip-index docs (PRIMARY, 20/25) |
| **Search: inverted index** | Tantivy: tokenized query **<1 ms**, ~2–4 s build, ~30–60% corpus RAM (n-grams for substring at 3–5× size) | Tantivy (PRIMARY, 20/25) |
| **Search: substring index** | FM-index: O(pattern) query, but **~1.7–2.8 GB** peak build RAM for 275 MB — too heavy on-open | FM-index lit / `fm-index` crate (PRIMARY/SEC) |
| **GPU** | cuDF big on H100, but ~80 ms PCIe transfer for 1 GB + columnar output → **skip for interactive viewer** | NVIDIA RAPIDS blogs (PRIMARY, 21/25) |
| **IO** | `MADV_SEQUENTIAL` + `MADV_WILLNEED` prefetch a cold mmap (~3 lines/platform); magnitude unmeasured | `madvise(2)` (PRIMARY, 25/25) |
| **Grounding** | DuckDB uses **yyjson** (1.7–3.5 GB/s); `jless` uses `serde_json` (~0.3–0.5 GB/s, loads all); Dadroit claims 2 GB/s read / 130 M obj/s (vendor, unverified) | yyjson, jless, dadroit (PRIMARY/VENDOR) |

---

## Roadmap (staged, with targets)

| Stage | Technique | Safe? | Effort | Target on 275 MB |
|---|---|---|---|---|
| **A** ✅ | Parallel build over top-level array elements (`rayon`) + fuse root-count into the scan + `madvise` | ✅ safe | done | background build **0.18–0.22 s → ~0.05–0.06 s (~3.5×)** + redundant pass removed |
| **B** | Search overhaul: single contiguous `memmem` + per-block trigram Bloom skip-index + key raw-prefilter + Teddy multi-pattern | ✅ safe | days | worst-case search **0.12 s → <10 ms** |
| **C** | SIMD Stage-1 structural scan (`core::arch`) | ⚠️ needs a localized `unsafe` exception (like the audited mmap), or nightly `std::simd` | weeks | single-core scan **3–10× more**, approaching bandwidth |
| **D** | Tantivy inverted index at index-time (optional) | ✅ safe (dep) | weeks | tokenized search **<1 ms** |
| — | GPU | — | — | **skip** |

**Stacked, defensible targets:** background index build **~50 ms** (A, done) → ~15 ms with C
(floor ~10 ms); worst-case search **<10 ms** (B), <1 ms tokenized (D); open 1 GB **feels
instant** (deferred root count + `madvise`). **A (done) cut the background build ~3.5× and
removed a redundant full pass; B targets ~12× on worst-case search — both fully safe (no
`unsafe`, no nightly).**

### Stage A — shipped

Implemented: parallel `StructuralIndex::build_with_ranges` over the top-level array elements
(`rayon`); the root child-count **fused** into the same boundary scan that yields those ranges
(`top_level_array_ranges`), so the open path scans once instead of twice; and a
`madvise(Sequential)` prefetch hint in `FileSession::open` (`#[cfg(unix)]`). Standalone
`build()` stays the serial single pass — a standalone boundary scan costs ~as much as the
whole build (it must walk every element's structure), so parallelism only pays off when that
scan is reused, which is exactly what the open path does for its count.

Measured on `conversations.json` (275 MB, 1,517 elements, 2.17 M nodes; 14-core):

| | release | dev (`tauri dev`) |
|---|---|---|
| standalone serial `build()` (unchanged, no regression) | 0.184 s | 0.222 s |
| app open scan (root count + element ranges, one pass) | 0.170 s | 0.207 s |
| **app background build** (parallel, from ranges) | **0.049 s** | **0.063 s** |

Net: the background "time-until-search-ready" build dropped **~3.5×**, and a full redundant
document pass was removed (old flow = count pass ~0.17 s + serial build ~0.18 s ≈ 0.35 s of
scanning; new flow = one scan ~0.17 s + parallel build ~0.05 s ≈ 0.22 s). The open path
(time-to-first-render) is **unchanged** — it's gated by the count scan, which is roadmap #2
(deferred count), not Stage A. `madvise` benefits cold opens; the page cache was warm in this
run, so its delta isn't isolated here. Correctness: a `parallel_build_matches_serial` test
asserts the parallel index is byte-identical to the serial one.

### Deferred count (instant open) — shipped

`open_file` no longer scans the document to count the root's children before returning. It
hands back a **root shell** — kind + byte bounds derived from the first/last bytes only (no
whole-file UTF-8 validation, no count) — so the tree renders the instant the file is mmap'd.
The exact child count is **deferred**: the background index reports it
(`IndexComplete.rootChildCount`) and the UI backfills the root's count and preview in place.
During the gap the root shows `[ … ]`, is fully expandable, and pages via **end-of-page
detection** (a short page pins the exact count). Search is gated until the index is ready, so
it always sees the exact count.

Measured on `conversations.json` (275 MB): the synchronous open path (`root_shell`) is
**~0 ms** (sub-microsecond — it touches ~2 pages), versus the old count-before-render path of
~0.17 s warm / ~0.5 s cold; the count backfills ~0.22 s later from the background scan+build.
**This is the felt win — the tree appears instantly at any file size** (the old path's cost
scaled with file size; this is O(1)). Touches the backend (`root_shell`,
`IndexComplete.rootChildCount`, scan moved fully into the background) and frontend (a
`countPending` flag on `NodeSummary`/`TreeNode`, end-of-page detection in `loadMore`/`expand`,
`patchRootNode` on `indexComplete`).

### Index-backed child counts — shipped

`get_children` had to walk each child **in full** to count it, so summarizing a
page cost the size of the children, not the size of the page. The count was the
only reason the walk could not stop after the few children the preview needs.

The obstacle was never speed, it was **meaning**. The displayed count was
view-dependent (`hidden_fields` reduced it) while the index is render-agnostic by
construction — it takes only bytes. A render-agnostic structure cannot answer a
render-dependent question, so every attempt to source counts from the index
diverged. It had already diverged in shipped code: an object root with a hidden
field backfilled `{ 4 keys }` from the index, listed 3 rows, and then had the
number rewritten to 3 by end-of-page detection.

The rule is now explicit: **`child_count` is structural.** It counts what the
document contains, not what survives filtering. Hiding a key removes its row
without changing how many children a node has. Consequences:

- `StructuralIndex` carries a `child_counts` column (~4 B/node) so a count is an
  O(1) lookup after a binary search on `offsets`, rather than a scan of the
  node's descendant range.
- The preview walk stops once the preview and any display-key label are settled.
  It cannot stop early when the display key sits late in a record — the label
  still has to be found.
- Paging termination moved off `childCount` onto a short-page signal
  (`allLoaded`). A short page means the scanner was exhausted, which stays true
  under filtering; comparing `loadedCount` to a structural total does not.
- Supplying the index is an accelerator, never a change in result. Tests assert
  indexed and unindexed summaries are identical.

Measured with `cargo run --release --example bench-children` (28.3 MB, 2,000
records × 300 keys, 602 K nodes, page of 100):

| | time | vs. baseline |
|---|---|---|
| `get_children` without index | 1.848 ms | — |
| `get_children` with index | 0.614 ms | **3.0×** |
| with a display key on the *last* key of each record | 1.854 ms | 1.0× (walk cannot stop early) |

The gain scales with how wide the children are, since it removes work
proportional to child size. It does nothing for narrow records, where the walk
was already short.

### Open decision
Stage C (true SIMD structural indexing) is the only item requiring a policy call: a localized
`#[allow(unsafe_code)]` for `core::arch` intrinsics (mirroring the existing audited mmap
exception), or waiting for `std::simd` to stabilize. A + B approach the bandwidth wall without
it, so C is optional.

---

## Verification & confidence

- Headline numbers were re-checked by an independent agent with no access to the synthesis:
  **7/7 number-sets corroborated, 0 material contradictions.**
- Confidence downgrades: desktop DDR4/DDR5 STREAM is **derived**, not measured (LOW);
  `madvise` cold-scan magnitude is **unquantified** (would need our own benchmark); Pison's
  per-core breakdown and Mison's absolute GB/s were locked in binary PDFs.
- Vendor claims (Dadroit) are explicitly unverified.

## Source registry (top)

| Source | Tier | CRAAP | URL |
|---|---|---|---|
| simdjson.org + VLDB'19 | PRIMARY | 23–24/25 | https://simdjson.org · https://arxiv.org/abs/1902.08318 |
| sonic-rs / simd-json benches | PRIMARY | 22/25 | https://github.com/cloudwego/sonic-rs · https://github.com/simd-lite/simd-json |
| Pison VLDB'21 | PRIMARY | 22–24/25 | https://vldb.org/pvldb/vol14/p694-zhao.pdf · https://github.com/AutomataLab/Pison |
| Sparser VLDB'18 | PRIMARY | 23/25 | https://people.eecs.berkeley.edu/~matei/papers/2018/vldb_sparser.pdf |
| Apple Silicon STREAM | PRIMARY | 23/25 | https://arxiv.org/html/2502.05317v1 |
| memchr / aho-corasick (Teddy) | PRIMARY | 22/25 | https://github.com/BurntSushi/memchr |
| yyjson + DuckDB JSON | PRIMARY | 21–22/25 | https://ibireme.github.io/yyjson/ · https://duckdb.org/2023/03/03/json |
| Tantivy | PRIMARY | 20/25 | https://github.com/quickwit-oss/tantivy |
| ClickHouse skip-indexes | PRIMARY | 20/25 | https://clickhouse.com/docs/optimize/skipping-indexes/examples |
| Ottaviano semi-index / `vers-vecs` | PRIMARY | 22/25 | https://docs.rs/vers-vecs |
| Dadroit (vendor claim) | VENDOR | 12/25 | https://dadroit.com |
