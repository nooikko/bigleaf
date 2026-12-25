//! Search must find what the user can see, and nothing they cannot reach.

use json_engine::*;

fn query(pattern: &str, mode: SearchMode, case_sensitive: bool) -> SearchQuery {
    SearchQuery {
        pattern: pattern.into(),
        scope: SearchScope::Both,
        mode,
        case_sensitive,
        max_results: 100,
    }
}

/// The highlighted text of every value hit, taken from the row as displayed.
fn highlights(text: &str, query: &SearchQuery) -> Vec<String> {
    let buf = text.as_bytes();
    let index = StructuralIndex::build(buf, |_, _| {}).expect("index");
    search(buf, &index, query)
        .expect("search")
        .iter()
        .flat_map(|hit| {
            let shown: Vec<u16> = get_value(buf, hit.node)
                .expect("value")
                .encode_utf16()
                .collect();
            hit.preview_spans
                .iter()
                .map(|s| String::from_utf16_lossy(&shown[s.start as usize..s.end as usize]))
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn regex_anchors_refer_to_the_text_not_its_quotes() {
    let text = r#"["found", "not found", 12]"#;
    let regex = |pattern| highlights(text, &query(pattern, SearchMode::Regex, true));
    assert_eq!(regex("^found$"), ["found"]);
    assert_eq!(regex("^not"), ["not"]);
    assert_eq!(regex(r"^\d+$"), ["12"]);
}

#[test]
fn escaped_text_is_found_by_its_real_characters() {
    let text = r#"["caf\u00e9 au lait", "say \"hi\" now", "a\/b", "\ud83e\udd80 crab"]"#;
    let plain = |pattern| highlights(text, &query(pattern, SearchMode::Plain, true));
    assert_eq!(plain("café"), [r"caf\u00e9"]);
    assert_eq!(plain(r#""hi""#), [r#"\"hi\""#]);
    assert_eq!(plain("a/b"), [r"a\/b"]);
    assert_eq!(plain("🦀 c"), [r"\ud83e\udd80 c"]);
    assert_eq!(plain(r"\u00e9"), [r"\u00e9"], "as displayed still matches");
}

#[test]
fn case_is_ignored_beyond_ascii() {
    let ci = |pattern| {
        highlights(
            r#"["ZÜRICH", "École"]"#,
            &query(pattern, SearchMode::Plain, false),
        )
    };
    assert_eq!(ci("zürich"), ["ZÜRICH"]);
    assert_eq!(ci("école"), ["École"]);
}

#[test]
fn quoted_patterns_still_match_whole_values() {
    let text = r#"["found", "not found"]"#;
    let hits = highlights(text, &query(r#""found""#, SearchMode::Plain, true));
    assert_eq!(hits, [r#""found""#]);
}

#[test]
fn a_regex_that_matches_nothing_visible_yields_no_hits() {
    for pattern in ["x*", "^", "$"] {
        let hits = highlights(r#"["abc", 1]"#, &query(pattern, SearchMode::Regex, true));
        assert!(hits.is_empty(), "{pattern}: {hits:?}");
        let buf = br#"["abc", 1]"#;
        let index = StructuralIndex::build(buf, |_, _| {}).expect("index");
        assert!(
            search(buf, &index, &query(pattern, SearchMode::Regex, true))
                .expect("search")
                .is_empty()
        );
    }
}

#[test]
fn nodes_under_a_hidden_field_are_not_hits() {
    let buf = br#"[{"secret":{"note":"apple"},"note":"apple"}]"#;
    let index = StructuralIndex::build(buf, |_, _| {}).expect("index");
    let apple = query("apple", SearchMode::Plain, true);
    let count = |hidden: &[String]| {
        search_visible(buf, &index, &apple, hidden)
            .expect("search")
            .len()
    };
    assert_eq!(count(&[]), 2);
    assert_eq!(count(&["secret".into()]), 1);
    assert_eq!(count(&["note".into()]), 0);
}

#[test]
fn malformed_escapes_do_not_break_highlighting() {
    let text = r#"["\ud83e tail", "\u12", "\q tail"]"#;
    let hits = highlights(text, &query("tail", SearchMode::Regex, true));
    assert_eq!(hits, ["tail", "tail"]);
}
