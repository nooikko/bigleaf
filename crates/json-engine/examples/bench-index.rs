//! Microbenchmark for `StructuralIndex::build`.
//!
//! Synthesizes a representative "array of records" document in memory (so the
//! cost measured is pure CPU scanning, not disk I/O or page faults) and times
//! the index build. Run in both profiles to compare:
//!
//! ```bash
//! cargo run --example bench-index            # debug (opt-level 0)
//! cargo run --example bench-index --release  # optimized
//! ```
//!
//! An optional first argument sets the target document size in megabytes.

use std::io::Write;
use std::time::Instant;

use json_engine::{
    top_level_array_ranges, FileSession, SearchMode, SearchQuery, SearchScope, StructuralIndex,
};

fn main() {
    let arg = std::env::args().nth(1);

    // If the argument is a real file, benchmark open/build/search against it.
    if let Some(path) = arg.as_deref().filter(|a| std::path::Path::new(a).is_file()) {
        bench_file(path);
        return;
    }

    let target_mb: usize = arg.and_then(|a| a.parse().ok()).unwrap_or(256);
    let target_bytes = target_mb * 1024 * 1024;

    // "dense" = many tiny nodes (hits the node cap early); "sparse" = larger
    // leaf strings so the whole document is scanned without capping — the case
    // that scales to the full file size.
    let dense = synth_records(target_bytes, 0);
    let sparse = synth_records(target_bytes, 400);

    println!("======== StructuralIndex::build (background) ========");
    bench("dense  (16 nodes/record)", &dense);
    bench("sparse (long leaf values)", &sparse);

    println!();
    println!("======== FileSession::root() (blocks initial render) ========");
    bench_open("dense  (16 nodes/record)", &dense);
    bench_open("sparse (long leaf values)", &sparse);
}

/// Benchmarks the full pipeline against a real file: the cold open+root count,
/// the (warm) index build, and several searches — including a full key scan,
/// which exercises the per-node key decode.
fn bench_file(path: &str) {
    println!("======== real file ========");
    println!("path: {path}");

    // Cold: mmap + root count, which faults the document in.
    let cold = Instant::now();
    let session = FileSession::open(path).expect("open");
    let root = session.root().expect("root");
    let cold = cold.elapsed().as_secs_f64();
    let buffer = session.buffer();
    let mb = buffer.len() as f64 / (1024.0 * 1024.0);

    println!("size       : {mb:.1} MB");
    println!(
        "root       : {:?}, {} children",
        root.kind, root.child_count
    );
    println!("open+root  : {cold:.3} s  (cold — old path: full count before render)");

    // The deferred-count open path: a root shell with no document scan.
    let mut shell = f64::MAX;
    for _ in 0..5 {
        let t = Instant::now();
        let r = json_engine::root_shell(buffer).expect("shell");
        std::hint::black_box(r.child_count);
        shell = shell.min(t.elapsed().as_secs_f64());
    }
    println!("root_shell : {shell:.6} s  (deferred-count open path → instant render)");

    // Build is warm here (root already faulted everything), as it is in the app.
    let t = Instant::now();
    let index = StructuralIndex::build(buffer, |_, _| {}).expect("build");
    let build = t.elapsed().as_secs_f64();
    println!(
        "serial build       : {build:.3} s  ({} nodes, partial {}, {:.1} M nodes/s)",
        index.node_count(),
        index.is_partial(),
        index.node_count() as f64 / build / 1e6,
    );

    // The app path for an array root: one scan produces the root child-count AND
    // the element ranges (replacing the old count pass), then the background build
    // reuses those ranges and runs in parallel — so the open path is unchanged and
    // the background build drops to just the parallel per-element work.
    if let Some((start, end, ranges)) = top_level_array_ranges(buffer).expect("scan") {
        let mut scan = f64::MAX;
        for _ in 0..3 {
            let t = Instant::now();
            let r = top_level_array_ranges(buffer)
                .expect("scan")
                .expect("array");
            std::hint::black_box(r.2.len());
            scan = scan.min(t.elapsed().as_secs_f64());
        }
        let t = Instant::now();
        let par = StructuralIndex::build_with_ranges(buffer, start, end, &ranges, |_, _| {})
            .expect("par");
        let par_secs = t.elapsed().as_secs_f64();
        println!(
            "  app open scan      : {scan:.3} s  (root count + {} element ranges, one pass)",
            ranges.len()
        );
        println!(
            "  app bg build (par) : {par_secs:.3} s  ({} nodes, parallel from ranges)",
            par.node_count()
        );
    }

    println!("-- search (warm) --");
    // Absent term ⇒ the loop scans every node (no early stop), isolating the
    // per-node cost. Keys-scope decodes every key; values-scope matches raw.
    let absent = "zqxj_no_such_token_42";
    time_search(
        buffer,
        &index,
        "values: scan all (no match, cs)",
        absent,
        SearchScope::Values,
        usize::MAX,
        true,
    );
    time_search(
        buffer,
        &index,
        "keys:   scan all (no match, cs)",
        absent,
        SearchScope::Keys,
        usize::MAX,
        true,
    );
    time_search(
        buffer,
        &index,
        "both:   scan all (no match, cs)",
        absent,
        SearchScope::Both,
        usize::MAX,
        true,
    );
    time_search(
        buffer,
        &index,
        "both:   scan all (no match, ci)",
        absent,
        SearchScope::Both,
        usize::MAX,
        false,
    );
    // Realistic queries that stop at the first 1000 hits (UI default).
    time_search(
        buffer,
        &index,
        "values: 'Claude' (1k, cs)",
        "Claude",
        SearchScope::Values,
        1000,
        true,
    );
    time_search(
        buffer,
        &index,
        "keys:   'created_at' (1k, cs)",
        "created_at",
        SearchScope::Keys,
        1000,
        true,
    );
    // The UI default: scope=both, ci, max_results=5000. These two queries are
    // what the user reports as ~3s / ~5-6s respectively in dev mode.
    time_search(
        buffer,
        &index,
        "ui default: 'test' (5k, ci, both)",
        "test",
        SearchScope::Both,
        5000,
        false,
    );
    time_search(
        buffer,
        &index,
        "ui default: 'hello' (5k, ci, both)",
        "hello",
        SearchScope::Both,
        5000,
        false,
    );
}

/// Runs `search` three times and reports the fastest, to damp noise.
fn time_search(
    buffer: &[u8],
    index: &StructuralIndex,
    label: &str,
    pattern: &str,
    scope: SearchScope,
    max_results: usize,
    case_sensitive: bool,
) {
    let query = SearchQuery {
        pattern: pattern.to_string(),
        scope,
        mode: SearchMode::Plain,
        case_sensitive,
        max_results,
    };
    let mut best = f64::MAX;
    let mut hits = 0;
    for _ in 0..3 {
        let start = Instant::now();
        let result = json_engine::search(buffer, index, &query).expect("search");
        best = best.min(start.elapsed().as_secs_f64());
        hits = result.len();
    }
    println!("  {label:<38}: {hits:>8} hits in {best:.3} s");
}

/// Times the synchronous open path: mmap the bytes from a temp file and
/// summarize the root (which counts the root's children). This is what
/// `open_file` runs before the tree can render.
fn bench_open(label: &str, buffer: &[u8]) {
    let mut file = tempfile::NamedTempFile::new().expect("temp file");
    file.write_all(buffer).expect("write");
    file.flush().expect("flush");

    // Cold: mmap + first root summary, which includes paging the file in.
    let cold = Instant::now();
    let session = FileSession::open(file.path()).expect("open");
    let root = session.root().expect("root");
    let cold = cold.elapsed().as_secs_f64();

    // Warm: re-summarize on resident pages to isolate the root child-count CPU
    // cost — the part A changes (structural scan vs a full serde_json parse).
    let mut warm = f64::MAX;
    for _ in 0..5 {
        let start = Instant::now();
        session.root().expect("root");
        warm = warm.min(start.elapsed().as_secs_f64());
    }

    // The pre-A approach for comparison: a full serde_json parse that counts
    // top-level elements (IgnoredAny is zero-sized, so this allocates nothing).
    let mut serde = f64::MAX;
    for _ in 0..5 {
        let start = Instant::now();
        let n = serde_json::from_slice::<Vec<serde::de::IgnoredAny>>(buffer)
            .map(|v| v.len())
            .unwrap_or(0);
        std::hint::black_box(n);
        serde = serde.min(start.elapsed().as_secs_f64());
    }

    let mb = buffer.len() as f64 / (1024.0 * 1024.0);
    println!("--- {label} ---");
    println!(
        "  root kind  : {:?}, children: {}",
        root.kind, root.child_count
    );
    println!("  cold open+root      : {cold:.3} s");
    println!(
        "  warm root count (A) : {warm:.3} s  ({:.1} MB/s)",
        mb / warm
    );
    println!(
        "  serde_json count    : {serde:.3} s  ({:.1} MB/s)",
        mb / serde
    );
}

fn bench(label: &str, buffer: &[u8]) {
    let doc_mb = buffer.len() as f64 / (1024.0 * 1024.0);

    let start = Instant::now();
    let index = StructuralIndex::build(buffer, |_, _| {}).expect("build");
    let secs = start.elapsed().as_secs_f64();

    // Bytes actually scanned = end of the last indexed node (the build stops
    // here when the node cap is reached), so throughput reflects real work.
    let nodes = index.node_count();
    let scanned = if nodes > 0 {
        let last = index.node_ref(nodes - 1);
        (last.offset + last.len) as f64 / (1024.0 * 1024.0)
    } else {
        0.0
    };

    println!("--- {label} ---");
    println!("  document  : {doc_mb:.1} MB");
    println!("  nodes     : {nodes}  (partial: {})", index.is_partial());
    println!("  scanned   : {scanned:.1} MB");
    println!("  build     : {secs:.3} s");
    println!(
        "  throughput: {:.1} MB/s, {:.2} M nodes/s",
        scanned / secs,
        nodes as f64 / secs / 1e6
    );
}

/// Builds `[ {record}, {record}, … ]` until the byte budget is reached. Each
/// record is depth-3 (nested object + array), the shape that exercises the
/// scanner's re-descent the most. `filler` pads each record with a long string
/// leaf to lower node density (simulating value-heavy documents).
fn synth_records(target_bytes: usize, filler: usize) -> Vec<u8> {
    let pad = "x".repeat(filler);
    let mut buf = Vec::with_capacity(target_bytes + 1024);
    buf.push(b'[');
    let mut i: u64 = 0;
    while buf.len() < target_bytes {
        if i > 0 {
            buf.push(b',');
        }
        let record = format!(
            r#"{{"id":{i},"name":"item-{i}","value":{}.{},"active":{},"tags":["alpha","beta","gamma"],"meta":{{"created":"2024-01-01T00:00:00Z","score":{},"nested":{{"a":1,"b":2,"c":3}}}},"blob":"{pad}"}}"#,
            i % 1000,
            i % 100,
            i.is_multiple_of(2),
            i % 256,
        );
        buf.extend_from_slice(record.as_bytes());
        i += 1;
    }
    buf.push(b']');
    buf
}
