//! The meaning of `child_count`, and the index's ability to answer it.
//!
//! The rule: counts are **structural**. They describe the document, not the
//! filtered view. Hiding a key removes its row without changing how many
//! children a node has — which is what makes the count answerable from a
//! render-agnostic index, and what keeps the index and the scanner in
//! agreement no matter what per-file settings are active.

use json_engine::{get_children, root_shell, NodeKind, RenderOptions, StructuralIndex};

fn hidden(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|k| (*k).to_string()).collect()
}

#[test]
fn hidden_fields_hide_rows_without_changing_the_count() {
    let buf = br#"{"a":1,"b":2,"secret":3,"d":4}"#;
    let hide = hidden(&["secret"]);
    let options = RenderOptions {
        hidden_fields: &hide,
        ..RenderOptions::default()
    };
    let root = root_shell(buf).expect("shell");
    let kids = get_children(buf, root.node, 0, 100, &options).expect("children");

    // The hidden row is gone...
    assert_eq!(kids.len(), 3);
    assert!(kids.iter().all(|k| k.key.as_deref() != Some("secret")));

    // ...but the document still has four keys, and every source must say so.
    let index = StructuralIndex::build(buf, |_, _| {}).expect("build");
    assert_eq!(index.root_child_count(), 4);
    let summarized = get_children(buf, root.node, 0, 100, &RenderOptions::default())
        .expect("children")
        .len();
    assert_eq!(summarized, 4);
}

#[test]
fn index_and_scanner_agree_on_every_container() {
    // The divergence this rule exists to prevent: a count backfilled from the
    // index must equal the one the scanner computes, under any render options.
    let buf = br#"[{"a":1,"skip":2,"c":{"d":4,"skip":5}},{"skip":1},{"x":[1,2,3]}]"#;
    let index = StructuralIndex::build(buf, |_, _| {}).expect("build");
    let hide = hidden(&["skip"]);

    for options in [
        RenderOptions::default(),
        RenderOptions {
            hidden_fields: &hide,
            ..RenderOptions::default()
        },
        RenderOptions {
            display_key: Some("a"),
            hidden_fields: &hide,
            ..RenderOptions::default()
        },
    ] {
        for slot in 0..index.node_count() {
            let node = index.node_ref(slot);
            if !matches!(index.kind_at(slot), NodeKind::Object | NodeKind::Array) {
                continue;
            }
            let scanned = get_children(buf, node, 0, 10_000, &RenderOptions::default())
                .expect("children")
                .len() as u64;
            let from_index = index.child_count_at(slot).expect("indexed count");
            assert_eq!(
                scanned, from_index,
                "slot {slot} disagrees: scanner {scanned}, index {from_index}"
            );

            // And the summarized count under these options matches too.
            let parent = index.parent_of(slot);
            if parent.is_none() {
                continue;
            }
            let summary = get_children(buf, index.node_ref(parent.unwrap()), 0, 10_000, &options)
                .expect("children");
            for child in summary.iter().filter(|c| c.node.offset == node.offset) {
                assert_eq!(
                    child.child_count, from_index,
                    "summary count for slot {slot}"
                );
            }
        }
    }
}

#[test]
fn indexed_count_matches_unindexed_count() {
    // Supplying the index is an accelerator, never a change in result: with it,
    // the preview walk stops early; without it, the walk counts as it goes.
    let buf = br#"[{"a":1,"b":2,"c":3,"d":4,"e":5,"f":6,"g":7,"h":8}]"#;
    let index = StructuralIndex::build(buf, |_, _| {}).expect("build");
    let root = root_shell(buf).expect("shell");

    let without = get_children(buf, root.node, 0, 10, &RenderOptions::default()).expect("plain");
    let with = get_children(
        buf,
        root.node,
        0,
        10,
        &RenderOptions {
            index: Some(&index),
            ..RenderOptions::default()
        },
    )
    .expect("indexed");

    assert_eq!(without.len(), with.len());
    for (a, b) in without.iter().zip(with.iter()) {
        assert_eq!(a.child_count, b.child_count);
        assert_eq!(a.preview, b.preview);
        assert_eq!(a.label, b.label);
    }
    assert_eq!(with[0].child_count, 8);
}

#[test]
fn early_exit_still_finds_a_late_display_key() {
    // The walk may stop once the preview is full, but not before the label is
    // found — the display key is often not among the first few children.
    let buf = br#"[{"a":1,"b":2,"c":3,"d":4,"name":"Zoe"}]"#;
    let index = StructuralIndex::build(buf, |_, _| {}).expect("build");
    let root = root_shell(buf).expect("shell");
    let kids = get_children(
        buf,
        root.node,
        0,
        10,
        &RenderOptions {
            display_key: Some("name"),
            index: Some(&index),
            ..RenderOptions::default()
        },
    )
    .expect("children");

    assert_eq!(kids[0].label.as_deref(), Some("Zoe"));
    assert_eq!(kids[0].child_count, 5);
}

#[test]
fn a_hidden_key_can_still_label_the_record() {
    let buf = br#"[{"name":"Ada","v":1}]"#;
    let hide = hidden(&["name"]);
    let root = root_shell(buf).expect("shell");
    let kids = get_children(
        buf,
        root.node,
        0,
        10,
        &RenderOptions {
            display_key: Some("name"),
            hidden_fields: &hide,
            ..RenderOptions::default()
        },
    )
    .expect("children");

    assert_eq!(kids[0].label.as_deref(), Some("Ada"));
    assert_eq!(kids[0].child_count, 2);
}

#[test]
fn parallel_build_counts_match_serial() {
    let buf = br#"[{"a":1,"b":{"c":2}},{"d":[1,2,3]},42,{"e":{"f":{"g":1}}}]"#;
    let serial = StructuralIndex::build(buf, |_, _| {}).expect("serial");
    let (start, end, ranges) = json_engine::top_level_array_ranges(buf)
        .expect("scan")
        .expect("array root");
    let parallel =
        StructuralIndex::build_with_ranges(buf, start, end, &ranges, |_, _| {}).expect("parallel");

    assert_eq!(serial.node_count(), parallel.node_count());
    assert_eq!(serial.root_child_count(), 4);
    assert_eq!(parallel.root_child_count(), 4);
    for slot in 0..serial.node_count() {
        assert_eq!(
            serial.child_count_at(slot),
            parallel.child_count_at(slot),
            "child count differs at slot {slot}"
        );
    }
}

#[test]
fn slot_lookup_is_exact_and_declines_unknown_offsets() {
    let buf = br#"{"a":[1,2],"b":3}"#;
    let index = StructuralIndex::build(buf, |_, _| {}).expect("build");
    for slot in 0..index.node_count() {
        let offset = index.node_ref(slot).offset;
        assert_eq!(index.slot_for_offset(offset), Some(slot));
    }
    // An offset that starts no node must not resolve to a neighbour, or a
    // container would report some other node's child count.
    assert_eq!(index.slot_for_offset(u64::from(u32::MAX) + 1), None);
    let interior = index.node_ref(0).offset + 2;
    if index.slot_for_offset(interior).is_some() {
        assert_eq!(
            index
                .node_ref(index.slot_for_offset(interior).unwrap())
                .offset,
            interior
        );
    }
}
