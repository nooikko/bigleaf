use std::io::Write;

use json_engine::*;
use tempfile::NamedTempFile;

fn temp_json(content: &str) -> NamedTempFile {
    let mut file = NamedTempFile::new().expect("create temp file");
    file.write_all(content.as_bytes()).expect("write temp file");
    file.flush().expect("flush temp file");
    file
}

#[test]
fn summarizes_root_object() {
    let file = temp_json(r#"{"a":1,"b":[1,2,3],"c":{"d":true}}"#);
    let session = FileSession::open(file.path()).expect("open");
    let root = session.root().expect("root");
    assert_eq!(root.kind, NodeKind::Object);
    assert_eq!(root.child_count, 3);
}

#[test]
fn paginates_and_types_children() {
    let file = temp_json(r#"{"a":1,"b":[10,20,30],"c":{"d":true}}"#);
    let session = FileSession::open(file.path()).expect("open");
    let root = session.root().expect("root");
    let children = get_children(
        session.buffer(),
        root.node,
        0,
        100,
        &json_engine::RenderOptions::default(),
    )
    .expect("children");
    assert_eq!(children.len(), 3);
    assert_eq!(children[0].key.as_deref(), Some("a"));
    assert_eq!(children[0].kind, NodeKind::Number);
    assert_eq!(children[1].kind, NodeKind::Array);
    assert_eq!(children[1].child_count, 3);

    let array_items = get_children(
        session.buffer(),
        children[1].node,
        0,
        2,
        &json_engine::RenderOptions::default(),
    )
    .expect("array page");
    assert_eq!(array_items.len(), 2);
    assert_eq!(array_items[0].kind, NodeKind::Number);
    assert_eq!(array_items[0].preview, "10");
}

#[test]
fn reads_nested_scalar_value() {
    let file = temp_json(r#"{"c":{"d":true}}"#);
    let session = FileSession::open(file.path()).expect("open");
    let root = session.root().expect("root");
    let c = &get_children(
        session.buffer(),
        root.node,
        0,
        10,
        &json_engine::RenderOptions::default(),
    )
    .expect("children")[0];
    let d = &get_children(
        session.buffer(),
        c.node,
        0,
        10,
        &json_engine::RenderOptions::default(),
    )
    .expect("children")[0];
    assert_eq!(d.key.as_deref(), Some("d"));
    assert_eq!(d.kind, NodeKind::Bool);
    assert_eq!(get_value(session.buffer(), d.node).expect("value"), "true");
}

#[test]
fn paginates_with_offset_and_limit() {
    let file = temp_json("[0,1,2,3,4,5,6,7,8,9]");
    let session = FileSession::open(file.path()).expect("open");
    let root = session.root().expect("root");
    assert_eq!(root.kind, NodeKind::Array);
    assert_eq!(root.child_count, 10);

    let page = get_children(
        session.buffer(),
        root.node,
        3,
        4,
        &json_engine::RenderOptions::default(),
    )
    .expect("page");
    assert_eq!(page.len(), 4);
    assert_eq!(page[0].preview, "3");
    assert_eq!(page[3].preview, "6");

    // An offset past the end yields an empty page rather than erroring.
    let empty = get_children(
        session.buffer(),
        root.node,
        100,
        10,
        &json_engine::RenderOptions::default(),
    )
    .expect("empty page");
    assert!(empty.is_empty());
}

#[test]
fn handles_large_array_lazily() {
    // 10k elements: a small page must not depend on materializing all of them.
    let body = (0..10_000)
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let file = temp_json(&format!("[{body}]"));
    let session = FileSession::open(file.path()).expect("open");
    let root = session.root().expect("root");
    assert_eq!(root.child_count, 10_000);

    let page = get_children(
        session.buffer(),
        root.node,
        0,
        5,
        &json_engine::RenderOptions::default(),
    )
    .expect("page");
    assert_eq!(page.len(), 5);
    assert_eq!(page[0].preview, "0");
    assert_eq!(page[4].preview, "4");
}

#[test]
fn element_boundaries_respect_string_contents() {
    // Strings containing structural characters must not confuse element
    // splitting; boundaries come from the parser, not naive byte scanning.
    let file = temp_json(r#"["a,b","c]d","e"]"#);
    let session = FileSession::open(file.path()).expect("open");
    let root = session.root().expect("root");
    assert_eq!(root.child_count, 3);

    let page = get_children(
        session.buffer(),
        root.node,
        1,
        1,
        &json_engine::RenderOptions::default(),
    )
    .expect("page");
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].kind, NodeKind::String);
    assert_eq!(
        get_value(session.buffer(), page[0].node).expect("value"),
        r#""c]d""#
    );
}

#[test]
fn scans_escaped_quotes_in_strings() {
    // The value contains an escaped quote and escaped backslashes; the memchr2
    // scan must skip the byte after each backslash so an escaped quote isn't
    // mistaken for the closing quote (which would corrupt every later boundary).
    let file = temp_json(r#"{"k":"a\"b\\c","next":1}"#);
    let session = FileSession::open(file.path()).expect("open");
    let root = session.root().expect("root");
    assert_eq!(root.child_count, 2);
    let children = get_children(
        session.buffer(),
        root.node,
        0,
        10,
        &json_engine::RenderOptions::default(),
    )
    .expect("children");
    assert_eq!(children[0].kind, NodeKind::String);
    assert_eq!(
        get_value(session.buffer(), children[0].node).expect("value"),
        r#""a\"b\\c""#
    );
    // The second member is only reachable if the first string ended correctly.
    assert_eq!(children[1].key.as_deref(), Some("next"));
    assert_eq!(children[1].preview, "1");
}

#[test]
fn long_scalar_values_are_not_truncated() {
    // Long values must come back in full — the viewer wraps long text rather
    // than clipping it; only a high safety ceiling guards against pathological
    // multi-megabyte blobs. 500 chars is far past the old 80-char cap.
    let long = "x".repeat(500);
    let file = temp_json(&format!(r#"{{"big":"{long}"}}"#));
    let session = FileSession::open(file.path()).expect("open");
    let root = session.root().expect("root");
    let big = &get_children(
        session.buffer(),
        root.node,
        0,
        10,
        &json_engine::RenderOptions::default(),
    )
    .expect("children")[0];
    assert_eq!(big.kind, NodeKind::String);
    // The preview is the raw JSON token (quoted), returned in full — no ellipsis.
    assert_eq!(big.preview, format!(r#""{long}""#));
    assert!(!big.preview.contains('…'));
}

#[test]
fn empty_and_whitespace_only_files_error_cleanly() {
    // `root_shell` used to hand the static "" literal to `summarize`, whose
    // offset is recovered by pointer math — the subtraction underflowed and
    // panicked in debug, or produced a garbage offset in release.
    for content in ["", "   \n  \t"] {
        let file = temp_json(content);
        let session = FileSession::open(file.path()).expect("open");
        let err = json_engine::root_shell(session.buffer())
            .expect_err("empty document must not be summarized");
        assert!(
            matches!(err, json_engine::EngineError::EmptyDocument),
            "unexpected error for {content:?}: {err}"
        );
        assert!(session.root().is_err(), "root() must agree for {content:?}");
    }
}

#[test]
fn multi_document_input_is_rejected_not_truncated() {
    // Newline-delimited JSON used to scan cleanly as its *first* value: the
    // tree showed one record and the index reported success, silently
    // misrepresenting the file. Both roots (object and array) must refuse it.
    let cases = [
        "{\"a\":1}\n{\"a\":2}\n{\"a\":3}\n",
        "[1,2]\n[3,4]\n",
        "{\"a\":1} trailing junk",
    ];
    for content in cases {
        let file = temp_json(content);
        let session = FileSession::open(file.path()).expect("open");
        let buffer = session.buffer();
        assert!(
            StructuralIndex::build(buffer, |_, _| {}).is_err(),
            "index build accepted multi-document input: {content:?}"
        );
        // The array fast path skips the whole-document walk, so it must never
        // hand back a usable layout here — either it errors, or it declines the
        // root as "not an array" and the serial build above does the rejecting.
        assert!(
            !matches!(json_engine::top_level_array_ranges(buffer), Ok(Some(_))),
            "array fast path accepted multi-document input: {content:?}"
        );
    }
}

#[test]
fn single_document_with_surrounding_whitespace_still_opens() {
    // The trailing-content check must not reject ordinary trailing newlines.
    let file = temp_json("\n  [1, 2, 3]  \n\n");
    let session = FileSession::open(file.path()).expect("open");
    let buffer = session.buffer();
    let index = StructuralIndex::build(buffer, |_, _| {}).expect("build");
    assert_eq!(index.root_child_count(), 3);
    let (_, _, ranges) = json_engine::top_level_array_ranges(buffer)
        .expect("scan")
        .expect("array root");
    assert_eq!(ranges.len(), 3);
}

#[test]
fn child_position_agrees_with_paging() {
    let hidden = vec!["b".to_string()];
    for (text, hidden) in [
        (r#"  [10, {"x":[1]}, "s", null]"#, &[][..]),
        (r#"{"a":1, "b":2, "c":{"b":3}, "d":4}"#, &hidden[..]),
    ] {
        let buf = text.as_bytes();
        let root = root_shell(buf).expect("root").node;
        let options = RenderOptions {
            hidden_fields: hidden,
            ..RenderOptions::default()
        };
        let children = get_children(buf, root, 0, 100, &options).expect("children");
        for (i, child) in children.iter().enumerate() {
            let position = child_position(buf, root, child.node.offset, hidden).expect("position");
            assert_eq!(position, Some(i as u64), "{text}");
        }
        assert_eq!(
            child_position(buf, root, root.offset, hidden).expect("position"),
            None
        );
    }

    let buf = br#"{"a":1,"b":2}"#;
    let root = root_shell(buf).expect("root").node;
    assert_eq!(
        child_position(buf, root, 11, &hidden).expect("position"),
        None,
        "a hidden child has no position"
    );
}
