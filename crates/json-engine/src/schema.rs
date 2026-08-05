//! Derives a "common schema" from a document's top-level records.
//!
//! For the typical large-JSON shape — a root array of objects — this tallies
//! how often each key appears across (a sample of) the records, so the UI can
//! offer a "primary display key" to label each record.

use std::collections::HashMap;

use serde::Serialize;

use crate::error::Result;
use crate::index::NodeKind;
use crate::materialize::decode_key;
use crate::scan::{kind_of, skip_ws, ChildScanner};

/// How often a key occurs across the sampled records.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyStat {
    pub key: String,
    pub count: u64,
}

/// The keys observed across a document's top-level object records.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DerivedSchema {
    /// Number of object records examined (the denominator for coverage).
    pub total_records: u64,
    /// Keys sorted by descending frequency, then name.
    pub keys: Vec<KeyStat>,
}

/// Derives the schema from the root array's object elements, examining at most
/// `sample_limit` elements. Returns an empty schema when the root is not an
/// array of objects.
pub fn derive_schema(buffer: &[u8], sample_limit: usize) -> Result<DerivedSchema> {
    let start = skip_ws(buffer, 0);
    if start >= buffer.len() {
        return Ok(DerivedSchema::default());
    }
    if buffer[start] != b'[' {
        return Ok(DerivedSchema::default());
    }
    // The root's extent is the document's, minus surrounding whitespace. Finding
    // it with `scan_value` meant a full pass over the file before sampling could
    // even begin — O(file) work to answer a question about the first few
    // records. A document holds exactly one value (enforced at index time), so
    // trimming from the end is equivalent and touches only the trailing bytes.
    let mut end = buffer.len();
    while end > start && buffer[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    let root = &buffer[start..end];

    let mut counts: HashMap<String, u64> = HashMap::new();
    let mut total_records = 0u64;

    let mut scanner = ChildScanner::new(root, NodeKind::Array)?;
    while let Some(child) = scanner.next_child()? {
        // The limit counts *records*, not elements. Counting every element
        // toward it let a run of leading scalars consume the whole budget and
        // yield a schema derived from almost nothing.
        if total_records as usize >= sample_limit {
            break;
        }

        let element = &root[child.start..child.end];
        if kind_of(element) != NodeKind::Object {
            continue;
        }
        total_records += 1;

        let mut members = ChildScanner::new(element, NodeKind::Object)?;
        while let Some(member) = members.next_child()? {
            if let Some((ks, ke)) = member.key {
                let key = decode_key(&element[ks..ke])?;
                *counts.entry(key).or_insert(0) += 1;
            }
        }
    }

    let mut keys: Vec<KeyStat> = counts
        .into_iter()
        .map(|(key, count)| KeyStat { key, count })
        .collect();
    keys.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.key.cmp(&b.key)));

    Ok(DerivedSchema {
        total_records,
        keys,
    })
}
