use json_engine::{get_children, root_shell, RenderOptions, StructuralIndex};
use std::time::Instant;

fn main() {
    // Array of records, each wide enough that counting its keys dominates the
    // cost of previewing it — the shape the walk-to-count penalty shows up on.
    let records = 2_000usize;
    let keys_per_record = 300usize;
    let mut doc = String::from("[");
    for r in 0..records {
        if r > 0 {
            doc.push(',');
        }
        doc.push('{');
        for k in 0..keys_per_record {
            if k > 0 {
                doc.push(',');
            }
            doc.push_str(&format!(
                "\"key_{k:04}\":\"value for field {k} of record {r}\""
            ));
        }
        doc.push('}');
    }
    doc.push(']');
    let buf = doc.as_bytes();
    println!(
        "document: {:.1} MB, {} records x {} keys",
        buf.len() as f64 / 1e6,
        records,
        keys_per_record
    );

    let index = StructuralIndex::build(buf, |_, _| {}).expect("build");
    println!("index: {} nodes", index.node_count());
    let root = root_shell(buf).expect("shell");

    let page = 100usize;
    let runs = 20;

    let mut without = f64::MAX;
    for _ in 0..runs {
        let t = Instant::now();
        let out = get_children(buf, root.node, 0, page, &RenderOptions::default()).expect("plain");
        assert_eq!(out.len(), page);
        without = without.min(t.elapsed().as_secs_f64());
    }

    let opts = RenderOptions {
        index: Some(&index),
        ..RenderOptions::default()
    };
    let mut with = f64::MAX;
    for _ in 0..runs {
        let t = Instant::now();
        let out = get_children(buf, root.node, 0, page, &opts).expect("indexed");
        assert_eq!(out.len(), page);
        with = with.min(t.elapsed().as_secs_f64());
    }

    // Same shape, with a display key that sits at the very end of each record.
    let label_opts = RenderOptions {
        display_key: Some("key_0299"),
        index: Some(&index),
        ..RenderOptions::default()
    };
    let mut with_label = f64::MAX;
    for _ in 0..runs {
        let t = Instant::now();
        let out = get_children(buf, root.node, 0, page, &label_opts).expect("labelled");
        assert!(out[0].label.is_some());
        with_label = with_label.min(t.elapsed().as_secs_f64());
    }

    println!(
        "get_children(page=100) without index : {:>8.3} ms",
        without * 1e3
    );
    println!(
        "get_children(page=100) with index    : {:>8.3} ms  ({:.1}x)",
        with * 1e3,
        without / with
    );
    println!(
        "  ...with a last-key display label   : {:>8.3} ms  (walk cannot stop early)",
        with_label * 1e3
    );
}
