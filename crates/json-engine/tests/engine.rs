use std::io::Write;

use json_engine::{get_children, get_value, FileSession, NodeKind};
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
    let children = get_children(session.buffer(), root.node, 0, 100).expect("children");
    assert_eq!(children.len(), 3);
    assert_eq!(children[0].key.as_deref(), Some("a"));
    assert_eq!(children[0].kind, NodeKind::Number);
    assert_eq!(children[1].kind, NodeKind::Array);
    assert_eq!(children[1].child_count, 3);

    let array_items = get_children(session.buffer(), children[1].node, 0, 2).expect("array page");
    assert_eq!(array_items.len(), 2);
    assert_eq!(array_items[0].kind, NodeKind::Number);
    assert_eq!(array_items[0].preview, "10");
}

#[test]
fn reads_nested_scalar_value() {
    let file = temp_json(r#"{"c":{"d":true}}"#);
    let session = FileSession::open(file.path()).expect("open");
    let root = session.root().expect("root");
    let c = &get_children(session.buffer(), root.node, 0, 10).expect("children")[0];
    let d = &get_children(session.buffer(), c.node, 0, 10).expect("children")[0];
    assert_eq!(d.key.as_deref(), Some("d"));
    assert_eq!(d.kind, NodeKind::Bool);
    assert_eq!(get_value(session.buffer(), d.node).expect("value"), "true");
}
