use json_engine::{NodeKind, NodeRef, StructuralIndex};

fn slice(buf: &[u8], node: NodeRef) -> &[u8] {
    &buf[node.offset as usize..(node.offset + node.len) as usize]
}

#[test]
fn builds_flat_array() {
    let buf = b"[10,20,30]";
    let index = StructuralIndex::build(buf, |_, _| {}).expect("build");

    assert_eq!(index.node_count(), 4); // array + 3 numbers
    assert_eq!(index.kind_at(0), NodeKind::Array);
    assert_eq!(index.parent_of(0), None);
    for i in 1..4 {
        assert_eq!(index.parent_of(i), Some(0));
        assert_eq!(index.kind_at(i), NodeKind::Number);
        assert!(index.key_span(i).is_none());
    }
    assert!(!index.is_partial());
}

#[test]
fn offsets_are_ascending_in_document_order() {
    let buf = br#"{"a":1,"b":[2,3],"c":{"d":4}}"#;
    let index = StructuralIndex::build(buf, |_, _| {}).expect("build");
    let offsets: Vec<u64> = (0..index.node_count())
        .map(|i| index.node_ref(i).offset)
        .collect();
    assert!(offsets.windows(2).all(|w| w[0] < w[1]), "{offsets:?}");
}

#[test]
fn reconstructs_nested_ancestors() {
    let buf = br#"{"a":{"b":{"c":1}}}"#;
    let index = StructuralIndex::build(buf, |_, _| {}).expect("build");

    // Pre-order: 0 = root, 1 = a's object, 2 = b's object, 3 = c's value `1`.
    assert_eq!(index.node_count(), 4);
    assert_eq!(index.kind_at(3), NodeKind::Number);
    assert_eq!(slice(buf, index.node_ref(3)), b"1");

    let ancestors = index.ancestors(3);
    assert_eq!(ancestors.len(), 3); // root, a-object, b-object
    assert_eq!(ancestors[0].offset, index.node_ref(0).offset); // root first
    assert_eq!(ancestors[2].offset, index.node_ref(2).offset); // immediate parent last
}

#[test]
fn records_quoted_key_spans() {
    let buf = br#"{"name":"Alice","age":30}"#;
    let index = StructuralIndex::build(buf, |_, _| {}).expect("build");

    // Slot 1 = value of "name", slot 2 = value of "age".
    assert_eq!(
        slice(buf, index.key_span(1).expect("name key")),
        br#""name""#
    );
    assert_eq!(slice(buf, index.key_span(2).expect("age key")), br#""age""#);
    assert_eq!(index.kind_at(1), NodeKind::String);
    assert_eq!(index.kind_at(2), NodeKind::Number);
}

#[test]
fn handles_empty_container_and_scalar_roots() {
    let array = StructuralIndex::build(b"[]", |_, _| {}).expect("build");
    assert_eq!(array.node_count(), 1);
    assert_eq!(array.kind_at(0), NodeKind::Array);

    let scalar = StructuralIndex::build(b"42", |_, _| {}).expect("build");
    assert_eq!(scalar.node_count(), 1);
    assert_eq!(scalar.kind_at(0), NodeKind::Number);
}

#[test]
fn key_spans_survive_structural_chars_in_strings() {
    // Strings containing braces/commas must not derail element boundaries.
    let buf = br#"[{"k":"a,b}"},{"k":"]c"}]"#;
    let index = StructuralIndex::build(buf, |_, _| {}).expect("build");
    // root array + 2 objects + 2 string values
    assert_eq!(index.node_count(), 5);
    assert_eq!(index.kind_at(2), NodeKind::String);
    assert_eq!(slice(buf, index.node_ref(2)), br#""a,b}""#);
}

#[test]
fn reports_progress_at_least_once() {
    let mut calls = 0u32;
    StructuralIndex::build(br#"{"a":1}"#, |_, _| calls += 1).expect("build");
    assert!(calls >= 1);
}

#[test]
fn container_ranges_cover_full_extent() {
    // The single-pass build back-patches each container's length when its
    // closing bracket is reached. Verify every node's recorded byte range slices
    // back to its exact text, including nested containers — get_children and
    // jump-to-match reveal both re-slice the mapping by these ranges.
    let buf = br#"{"a":{"b":[1,2]},"c":3}"#;
    let index = StructuralIndex::build(buf, |_, _| {}).expect("build");

    // Pre-order: 0=root obj, 1=a's obj, 2=b's array, 3=`1`, 4=`2`, 5=`3`.
    assert_eq!(index.node_count(), 6);
    assert_eq!(slice(buf, index.node_ref(0)), &buf[..]);
    assert_eq!(slice(buf, index.node_ref(1)), br#"{"b":[1,2]}"#);
    assert_eq!(slice(buf, index.node_ref(2)), b"[1,2]");
    assert_eq!(index.kind_at(2), NodeKind::Array);
    assert_eq!(slice(buf, index.node_ref(3)), b"1");
    assert_eq!(slice(buf, index.node_ref(5)), b"3");
}
