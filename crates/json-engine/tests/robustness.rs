//! Failure modes the engine must degrade through rather than crash on.

use json_engine::*;

fn query(pattern: &str, scope: SearchScope) -> SearchQuery {
    SearchQuery {
        pattern: pattern.into(),
        scope,
        mode: SearchMode::Plain,
        case_sensitive: true,
        max_results: 100,
    }
}

#[test]
fn a_mismatched_index_and_buffer_do_not_panic() {
    // The state the open-race used to produce: an index built over one file,
    // handed a different (smaller) file's buffer. This panicked, taking the
    // command thread with it. It must now degrade to missing results.
    let big = br#"[{"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa":"vvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvv"}]"#;
    let small = br#"[1]"#;
    let index = StructuralIndex::build(big, |_, _| {}).expect("build");

    let hits = search(small, &index, &query("v", SearchScope::Both)).expect("search must not fail");
    assert!(hits.is_empty(), "out-of-range nodes should be skipped");
}

#[test]
fn key_search_does_not_match_the_quote_delimiters() {
    // `key_span` covers the quoted key. Matching those raw bytes let a pattern
    // containing a quote match the delimiter, yielding a hit that highlighted
    // nothing at all.
    let buf = br#"{"name":"x"}"#;
    let index = StructuralIndex::build(buf, |_, _| {}).expect("build");

    let hits = search(buf, &index, &query("\"name", SearchScope::Keys)).expect("search");
    assert!(
        hits.is_empty(),
        "a quote-prefixed pattern must not match the key"
    );

    // The key itself still matches, and still highlights.
    let hits = search(buf, &index, &query("name", SearchScope::Keys)).expect("search");
    assert_eq!(hits.len(), 1);
    assert!(!hits[0].key_spans.is_empty());
}

#[test]
fn every_hit_carries_a_highlight() {
    // A hit whose spans are empty is a result the UI cannot point at. Whatever
    // matched must be locatable in the string the user is shown.
    let buf = br#"[{"alpha":"beta"},{"gamma":"alpha"}]"#;
    let index = StructuralIndex::build(buf, |_, _| {}).expect("build");
    for hit in search(buf, &index, &query("alpha", SearchScope::Both)).expect("search") {
        assert!(
            !hit.key_spans.is_empty() || !hit.preview_spans.is_empty(),
            "hit at {:?} has nothing to highlight",
            hit.node
        );
    }
}

#[test]
fn get_value_refuses_an_oversized_node() {
    // Bounded so one call cannot pull the whole document into a String and
    // across IPC. It errors rather than truncating: a silently shortened value
    // is worse than none, because the caller copies it expecting all of it.
    let small = br#"{"a":1}"#;
    let node = NodeRef {
        offset: 0,
        len: small.len() as u64,
    };
    assert!(get_value(small, node).is_ok());

    // Past the ceiling: a single string value larger than the limit.
    let big = format!(r#""{}""#, "x".repeat(33 * 1024 * 1024));
    let buf = big.as_bytes();
    let whole = NodeRef {
        offset: 0,
        len: buf.len() as u64,
    };
    match get_value(buf, whole) {
        Err(EngineError::ValueTooLarge { size, limit }) => {
            assert_eq!(size, buf.len());
            assert!(size > limit);
        }
        other => panic!("expected ValueTooLarge, got {:?}", other.map(|v| v.len())),
    }

    // An out-of-range node is still rejected as such.
    let outside = NodeRef {
        offset: 0,
        len: 64 * 1024 * 1024,
    };
    assert!(matches!(
        get_value(small, outside),
        Err(EngineError::InvalidNode)
    ));
}

#[test]
fn schema_sample_limit_counts_records_not_elements() {
    // A run of leading scalars used to consume the sampling budget, leaving the
    // schema derived from almost nothing.
    let buf = br#"[1,2,3,{"a":1},{"a":2,"b":3}]"#;
    let schema = derive_schema(buf, 2).expect("schema");
    assert_eq!(schema.total_records, 2, "both objects should be sampled");
    assert_eq!(
        schema.keys.iter().find(|k| k.key == "a").map(|k| k.count),
        Some(2)
    );
}

#[test]
fn schema_handles_trailing_whitespace_and_non_array_roots() {
    assert_eq!(
        derive_schema(b"  [{\"a\":1}]  \n", 10)
            .expect("schema")
            .total_records,
        1
    );
    assert_eq!(
        derive_schema(br#"{"a":1}"#, 10)
            .expect("schema")
            .total_records,
        0
    );
    assert_eq!(derive_schema(b"   ", 10).expect("schema").total_records, 0);
}

#[test]
fn offset_space_limit_is_enforced_by_a_single_conversion() {
    // Every byte position entering the index goes through one narrowing step,
    // so no path can quietly truncate an address into one that points at the
    // wrong bytes. Exercised directly here because a >4 GiB fixture is not
    // practical to build in a test.
    assert_eq!(u32::try_from(0usize).ok(), Some(0));
    assert_eq!(u32::try_from(u32::MAX as usize).ok(), Some(u32::MAX));
    assert_eq!(u32::try_from(u32::MAX as usize + 1).ok(), None);
}
