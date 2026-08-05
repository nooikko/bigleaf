use std::io::Write;

use json_engine::{derive_schema, get_children, FileSession, NodeKind, RenderOptions};
use tempfile::NamedTempFile;

fn temp_json(content: &str) -> NamedTempFile {
    let mut file = NamedTempFile::new().expect("create temp file");
    file.write_all(content.as_bytes()).expect("write temp file");
    file.flush().expect("flush temp file");
    file
}

#[test]
fn derives_top_level_key_frequencies() {
    let buf = br#"[{"id":1,"name":"A"},{"id":2,"age":30},{"id":3,"name":"C"}]"#;
    let schema = derive_schema(buf, 1000).expect("schema");
    assert_eq!(schema.total_records, 3);
    // id:3, name:2, age:1 — sorted by descending count.
    assert_eq!(schema.keys[0].key, "id");
    assert_eq!(schema.keys[0].count, 3);
    let name = schema.keys.iter().find(|k| k.key == "name").expect("name");
    assert_eq!(name.count, 2);
}

#[test]
fn sample_limit_caps_examined_records() {
    let body = (0..100)
        .map(|i| format!("{{\"k\":{i}}}"))
        .collect::<Vec<_>>()
        .join(",");
    let schema = derive_schema(format!("[{body}]").as_bytes(), 2).expect("schema");
    assert_eq!(schema.total_records, 2);
    assert_eq!(schema.keys[0].key, "k");
    assert_eq!(schema.keys[0].count, 2);
}

#[test]
fn non_array_root_yields_empty_schema() {
    let schema = derive_schema(br#"{"a":1}"#, 1000).expect("schema");
    assert_eq!(schema.total_records, 0);
    assert!(schema.keys.is_empty());
}

#[test]
fn non_object_elements_are_skipped() {
    let schema = derive_schema(br#"[1,{"a":1},"x",{"a":2}]"#, 1000).expect("schema");
    assert_eq!(schema.total_records, 2); // only the two objects
    assert_eq!(schema.keys[0].key, "a");
    assert_eq!(schema.keys[0].count, 2);
}

#[test]
fn display_key_labels_object_records() {
    let file = temp_json(r#"[{"name":"Alice","age":30},{"name":"Bob"}]"#);
    let session = FileSession::open(file.path()).expect("open");
    let root = session.root().expect("root");
    let children = get_children(
        session.buffer(),
        root.node,
        0,
        10,
        &RenderOptions {
            display_key: Some("name"),
            ..RenderOptions::default()
        },
    )
    .expect("children");
    assert_eq!(children.len(), 2);
    assert_eq!(children[0].kind, NodeKind::Object);
    assert_eq!(children[0].label.as_deref(), Some("Alice"));
    assert_eq!(children[1].label.as_deref(), Some("Bob"));
}

#[test]
fn missing_display_key_leaves_label_none() {
    let file = temp_json(r#"[{"name":"Alice"},{"id":7}]"#);
    let session = FileSession::open(file.path()).expect("open");
    let root = session.root().expect("root");
    let children = get_children(
        session.buffer(),
        root.node,
        0,
        10,
        &RenderOptions {
            display_key: Some("name"),
            ..RenderOptions::default()
        },
    )
    .expect("children");
    assert_eq!(children[0].label.as_deref(), Some("Alice"));
    assert_eq!(children[1].label, None);
}
