//! What `FileSession` accepts, and how each format reaches the engine.

use std::io::Write;

use json_engine::*;

fn session(suffix: &str, content: &[u8]) -> Result<FileSession> {
    let mut file = tempfile::Builder::new()
        .suffix(suffix)
        .tempfile()
        .expect("temp file");
    file.write_all(content).expect("write");
    FileSession::open(file.path())
}

fn root_children(session: &FileSession) -> Vec<NodeSummary> {
    let root = root_shell(session.buffer()).expect("root");
    get_children(
        session.buffer(),
        root.node,
        0,
        100,
        &RenderOptions::default(),
    )
    .expect("children")
}

#[test]
fn newline_delimited_records_open_as_an_array() {
    for suffix in [".jsonl", ".ndjson", ".JSONL"] {
        let session = session(suffix, b"{\"a\":1}\r\n\n[2,3]\n\"x\\ny\"\n").expect("open");
        assert_eq!(session.buffer(), br#"[{"a":1},[2,3],"x\ny"]"#);
        assert_eq!(root_children(&session).len(), 3);

        let (start, end, ranges) = top_level_array_ranges(session.buffer())
            .expect("ranges")
            .expect("array");
        let index =
            StructuralIndex::build_with_ranges(session.buffer(), start, end, &ranges, |_, _| {})
                .expect("index");
        assert_eq!(index.root_child_count(), 3);
    }
}

#[test]
fn a_record_file_with_no_records_is_empty() {
    assert!(matches!(
        session(".jsonl", b"\n \n"),
        Err(EngineError::EmptyDocument)
    ));
}

#[test]
fn a_byte_order_mark_is_not_part_of_the_document() {
    let plain = session(".json", b"\xEF\xBB\xBF{\"a\":1}").expect("open");
    assert_eq!(plain.buffer(), br#"{"a":1}"#);
    assert_eq!(root_children(&plain).len(), 1);

    let records = session(".jsonl", b"\xEF\xBB\xBF1\n2").expect("open");
    assert_eq!(records.buffer(), b"[1,2]");
}

#[test]
fn a_missing_value_is_malformed() {
    for text in ["[1,]", "{\"a\":}", "[1,,2]"] {
        assert!(
            matches!(
                StructuralIndex::build(text.as_bytes(), |_, _| {}),
                Err(EngineError::Malformed)
            ),
            "{text}"
        );
    }
    assert!(matches!(
        top_level_array_ranges(b"[1,]"),
        Err(EngineError::Malformed)
    ));
}
