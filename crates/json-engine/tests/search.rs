use json_engine::{
    search, CharSpan, NodeRef, SearchHit, SearchMode, SearchQuery, SearchScope, StructuralIndex,
};

fn query(pattern: &str, scope: SearchScope, mode: SearchMode, case_sensitive: bool) -> SearchQuery {
    SearchQuery {
        pattern: pattern.to_string(),
        scope,
        mode,
        case_sensitive,
        max_results: 1000,
    }
}

fn run(buf: &[u8], q: &SearchQuery) -> Vec<SearchHit> {
    let index = StructuralIndex::build(buf, |_, _| {}).expect("build");
    search(buf, &index, q).expect("search")
}

fn slice(buf: &[u8], node: NodeRef) -> &[u8] {
    &buf[node.offset as usize..(node.offset + node.len) as usize]
}

#[test]
fn finds_plain_text_in_values() {
    let buf = br#"[{"name":"Alice"},{"name":"Bob"}]"#;
    let hits = run(
        buf,
        &query("Alice", SearchScope::Values, SearchMode::Plain, true),
    );
    assert_eq!(hits.len(), 1);
    assert_eq!(slice(buf, hits[0].node), br#""Alice""#);
    assert!(!hits[0].preview_spans.is_empty());
    assert!(hits[0].key_spans.is_empty());
}

#[test]
fn finds_plain_text_in_keys() {
    let buf = br#"[{"name":"Alice"},{"name":"Bob"}]"#;
    let hits = run(
        buf,
        &query("name", SearchScope::Keys, SearchMode::Plain, true),
    );
    assert_eq!(hits.len(), 2);
    assert!(hits.iter().all(|h| !h.key_spans.is_empty()));
}

#[test]
fn case_sensitivity_is_honored() {
    let buf = br#"["Alice"]"#;
    let insensitive = run(
        buf,
        &query("alice", SearchScope::Values, SearchMode::Plain, false),
    );
    assert_eq!(insensitive.len(), 1);
    let sensitive = run(
        buf,
        &query("alice", SearchScope::Values, SearchMode::Plain, true),
    );
    assert!(sensitive.is_empty());
}

#[test]
fn regex_matches_values() {
    let buf = br#"["Alice","Bob","alice"]"#;
    let hits = run(
        buf,
        &query("[Aa]lice", SearchScope::Values, SearchMode::Regex, true),
    );
    assert_eq!(hits.len(), 2); // "Alice" and "alice"
}

#[test]
fn invalid_regex_is_an_error() {
    let buf = br#"["x"]"#;
    let index = StructuralIndex::build(buf, |_, _| {}).expect("build");
    let q = query("[unclosed", SearchScope::Values, SearchMode::Regex, true);
    assert!(search(buf, &index, &q).is_err());
}

#[test]
fn ancestor_path_is_root_to_parent() {
    let buf = br#"{"a":{"b":{"c":"deep"}}}"#;
    let hits = run(
        buf,
        &query("deep", SearchScope::Values, SearchMode::Plain, true),
    );
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].ancestor_path.len(), 3); // root, a-object, b-object
}

#[test]
fn both_scope_matches_key_and_value() {
    let buf = br#"[{"id":"id"}]"#;
    let hits = run(
        buf,
        &query("id", SearchScope::Both, SearchMode::Plain, true),
    );
    assert_eq!(hits.len(), 1);
    assert!(!hits[0].key_spans.is_empty());
    assert!(!hits[0].preview_spans.is_empty());
}

#[test]
fn respects_max_results_cap() {
    let buf = br#"[1,1,1,1,1]"#;
    let q = SearchQuery {
        pattern: "1".to_string(),
        scope: SearchScope::Values,
        mode: SearchMode::Plain,
        case_sensitive: true,
        max_results: 3,
    };
    let index = StructuralIndex::build(buf, |_, _| {}).expect("build");
    assert_eq!(search(buf, &index, &q).expect("search").len(), 3);
}

#[test]
fn case_insensitive_plain_matches_regex_path() {
    // The case-insensitive plain branch now uses aho-corasick (SIMD) instead
    // of the regex DFA. Its hits and spans must match the equivalent regex
    // query (which is what we used to route the case-insensitive plain path
    // through) on the same document.
    let buf = br#"{"NAME":"Alice","name":"alice","note":"contains TEST and test"}"#;
    let plain = run(
        buf,
        &query("test", SearchScope::Both, SearchMode::Plain, false),
    );
    let regex = run(
        buf,
        &query("test", SearchScope::Both, SearchMode::Regex, false),
    );
    assert_eq!(plain.len(), regex.len());
    for (a, b) in plain.iter().zip(regex.iter()) {
        assert_eq!((a.node.offset, a.node.len), (b.node.offset, b.node.len));
        assert_eq!(a.key_spans, b.key_spans);
        assert_eq!(a.preview_spans, b.preview_spans);
    }
}

#[test]
fn escaped_keys_still_match_after_decode() {
    // The key is `\u006e\u0061\u006d\u0065` (an escaped "name"): the raw
    // bytes contain no literal "name" substring, so the matcher must detect the
    // backslash and fall back to decode_key for search to find it.
    let buf = br#"[{"\u006e\u0061\u006d\u0065":"x"}]"#;
    let hits = run(
        buf,
        &query("name", SearchScope::Keys, SearchMode::Plain, true),
    );
    assert_eq!(hits.len(), 1);
    assert!(!hits[0].key_spans.is_empty());
}

#[test]
fn spans_are_utf16_offsets() {
    // Preview is `"😀ab"`; the emoji is one char but two UTF-16 units.
    // In the displayed string, "ab" sits at UTF-16 indices 3..5.
    let buf = "[\"\u{1F600}ab\"]".as_bytes();
    let hits = run(
        buf,
        &query("ab", SearchScope::Values, SearchMode::Plain, true),
    );
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].preview_spans, vec![CharSpan { start: 3, end: 5 }]);
}
