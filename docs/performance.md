# Performance

Measured on a 14-core Apple M4 Max with a generated 300 MB file: an array of 755,097 order
records, 17.7 million values in all. The file was already in the system's page cache, except
where noted.

| Step | Time |
|---|---|
| Show the root of the tree | under a millisecond |
| Count the root's children and find where each one starts (first read from disk) | 0.60 s |
| The same, once cached | 0.25 s |
| Build the search index, in the background | 0.36 s |
| Search every value, no match | 0.09 s |
| Search every key and value, ignoring case, no match | 0.30 s |

A search with no match is the slowest kind, because it has to look at the whole index. Times
depend on your processor, your disk and the shape of the file.

## Measure it yourself

```bash
cargo run --release --example bench-index -- path/to/file.json   # your own file
cargo run --release --example bench-index -- 256                 # a generated 256 MB document
cargo run --release --example bench-children                     # listing wide records
```

## What makes it fast

- **The file is never parsed whole.** Opening looks only at the first and last bytes to find
  the root. Everything else is read when it is shown.
- **The index is built in one pass.** One cursor and a stack of open containers walk the
  document once. When the root is an array, its elements are indexed in parallel.
- **Strings are skipped with SIMD.** `memchr` jumps to the next quote or backslash, which
  matters most in text-heavy files.
- **Listing a page costs the size of the page.** Child counts come from the index, so a wide
  record does not have to be walked to its end to be summarized.
- **The engine is optimized in development builds too.** The root `Cargo.toml` sets
  `opt-level = 3` for the engine and its scanning dependencies. Without it, `pnpm dev` scans
  about seven times slower.

## Rules to keep

- `child_count` is what the document contains. Hiding a field removes its row but does not
  change the count.
- The index only speeds things up. Summaries are the same with and without it, and tests
  check that.
- The 30-million-node limit is where indexing stops, not memory reserved up front. The index
  takes about 25 bytes per node.
