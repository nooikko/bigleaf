//! Full-document search over a [`StructuralIndex`].
//!
//! Search iterates the indexed nodes and tests each node's key and/or value
//! bytes against a matcher (a SIMD substring finder for plain text, or a
//! linear-time `regex` automaton). Every hit carries its ancestor path (for
//! jump-to-match reveal) and the match spans **as UTF-16 code-unit offsets into
//! the exact string the UI renders** (the decoded key / the scalar preview), so
//! the frontend can highlight with `String.slice` and no byte/char drift.

use aho_corasick::{AhoCorasick, AhoCorasickBuilder, MatchKind};
use memchr::memmem;
use serde::{Deserialize, Serialize};

use crate::error::{EngineError, Result};
use crate::index::{NodeKind, NodeRef, StructuralIndex};
use crate::materialize::{decode_key, preview_scalar};

/// Which parts of each node to match against.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchScope {
    Keys,
    Values,
    Both,
}

/// How to interpret the query pattern.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchMode {
    Plain,
    Regex,
}

/// A search request issued from the UI.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchQuery {
    pub pattern: String,
    pub scope: SearchScope,
    pub mode: SearchMode,
    pub case_sensitive: bool,
    pub max_results: usize,
}

/// A highlight range expressed in **UTF-16 code units** of the displayed
/// string, so it maps directly onto JavaScript `String.prototype.slice`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CharSpan {
    pub start: u32,
    pub end: u32,
}

/// One matching node plus everything the UI needs to reveal and highlight it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub node: NodeRef,
    /// Root → … → parent (excludes the node itself); expand these to reveal it.
    pub ancestor_path: Vec<NodeRef>,
    /// Highlight ranges within the decoded key (empty if the key didn't match).
    pub key_spans: Vec<CharSpan>,
    /// Highlight ranges within the value preview (empty if value didn't match
    /// or the match lies past the preview's truncation point).
    pub preview_spans: Vec<CharSpan>,
}

/// Searches the indexed document, returning up to `query.max_results` hits in
/// document order. An empty pattern yields no hits.
pub fn search(
    buffer: &[u8],
    index: &StructuralIndex,
    query: &SearchQuery,
) -> Result<Vec<SearchHit>> {
    if query.pattern.is_empty() {
        return Ok(Vec::new());
    }
    let matcher = Matcher::new(query)?;
    let want_keys = matches!(query.scope, SearchScope::Keys | SearchScope::Both);
    let want_values = matches!(query.scope, SearchScope::Values | SearchScope::Both);

    let mut hits = Vec::new();
    for i in 0..index.node_count() {
        if hits.len() >= query.max_results {
            break;
        }

        let mut key_spans = Vec::new();
        let mut preview_spans = Vec::new();
        let mut matched = false;

        if want_keys {
            if let Some(raw) = index.key_span(i).and_then(|span| slice(buffer, span)) {
                // `key_span` covers the *quoted* key. Matching the raw span
                // would let a pattern containing a quote match the delimiter
                // rather than the key's text — a hit with nothing to highlight.
                let unquoted = unquote(raw);
                // Fast path: most JSON keys have no escape sequences, so the
                // unquoted bytes equal the decoded bytes and we can test the
                // matcher directly — saving a per-node `String` allocation for
                // the vast majority of nodes that don't match. Only allocate the
                // decoded string when we need it for UTF-16 span computation, or
                // when the key contains an escape (where the two differ).
                if memchr::memchr(b'\\', unquoted).is_none() {
                    if matcher.is_match(unquoted) {
                        if let Ok(decoded) = decode_key(raw) {
                            matched = true;
                            key_spans = matcher.spans_utf16(&decoded);
                        }
                    }
                } else if let Ok(decoded) = decode_key(raw) {
                    if matcher.is_match(decoded.as_bytes()) {
                        matched = true;
                        key_spans = matcher.spans_utf16(&decoded);
                    }
                }
            }
        }

        if want_values && is_scalar(index.kind_at(i)) {
            if let Some(raw) = slice(buffer, index.node_ref(i)) {
                if matcher.is_match(raw) {
                    matched = true;
                    if let Ok(text) = std::str::from_utf8(raw) {
                        preview_spans = matcher.spans_utf16(&preview_scalar(text));
                    }
                }
            }
        }

        if matched {
            hits.push(SearchHit {
                node: index.node_ref(i),
                ancestor_path: index.ancestors(i),
                key_spans,
                preview_spans,
            });
        }
    }
    Ok(hits)
}

fn is_scalar(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::String | NodeKind::Number | NodeKind::Bool | NodeKind::Null
    )
}

/// The bytes of `node`, or `None` if its range falls outside `buffer`.
///
/// Returning an option rather than slicing directly is deliberate: an index and
/// a buffer that do not belong together would otherwise panic here, taking down
/// the command thread. Callers skip the node instead, so a mismatch degrades to
/// missing results rather than a crash.
fn slice(buffer: &[u8], node: NodeRef) -> Option<&[u8]> {
    let start = usize::try_from(node.offset).ok()?;
    let end = start.checked_add(usize::try_from(node.len).ok()?)?;
    buffer.get(start..end)
}

/// Strips the surrounding quotes from a raw key span.
fn unquote(raw: &[u8]) -> &[u8] {
    raw.strip_prefix(b"\"")
        .and_then(|rest| rest.strip_suffix(b"\""))
        .unwrap_or(raw)
}

/// A compiled query. Plain text — both case modes — uses a SIMD substring
/// search (`memmem` for case-sensitive, `aho-corasick` with ASCII case folding
/// for case-insensitive); regex falls through to the `regex` automaton. The
/// previous fallback for case-insensitive plain text compiled it as a regex,
/// which paid the regex DFA cost on every byte of every node.
enum Matcher {
    Plain(Box<memmem::Finder<'static>>),
    PlainCi { ac: AhoCorasick, needle_len: usize },
    Regex(regex::bytes::Regex),
}

impl Matcher {
    fn new(query: &SearchQuery) -> Result<Self> {
        match query.mode {
            SearchMode::Plain if query.case_sensitive => Ok(Self::Plain(Box::new(
                memmem::Finder::new(query.pattern.as_bytes()).into_owned(),
            ))),
            SearchMode::Plain => {
                // LeftmostFirst + non-overlapping iter so adjacent matches don't
                // overlap, matching the case-sensitive memmem branch's semantics.
                let ac = AhoCorasickBuilder::new()
                    .ascii_case_insensitive(true)
                    .match_kind(MatchKind::LeftmostFirst)
                    .build([query.pattern.as_bytes()])
                    .map_err(|e| EngineError::Regex(e.to_string()))?;
                Ok(Self::PlainCi {
                    ac,
                    needle_len: query.pattern.len(),
                })
            }
            SearchMode::Regex => Self::regex(&query.pattern, query.case_sensitive),
        }
    }

    fn regex(pattern: &str, case_sensitive: bool) -> Result<Self> {
        let regex = regex::bytes::RegexBuilder::new(pattern)
            .case_insensitive(!case_sensitive)
            .size_limit(10 * 1024 * 1024)
            .build()
            .map_err(|e| EngineError::Regex(e.to_string()))?;
        Ok(Self::Regex(regex))
    }

    fn is_match(&self, haystack: &[u8]) -> bool {
        match self {
            Self::Plain(finder) => finder.find(haystack).is_some(),
            Self::PlainCi { ac, .. } => ac.is_match(haystack),
            Self::Regex(regex) => regex.is_match(haystack),
        }
    }

    /// All non-overlapping match ranges in `text`, as UTF-16 spans.
    fn spans_utf16(&self, text: &str) -> Vec<CharSpan> {
        let ranges = self.match_ranges(text.as_bytes());
        let mut walker = Utf16Walker::new(text);
        ranges
            .into_iter()
            .map(|(start, end)| CharSpan {
                start: walker.units_before(start),
                end: walker.units_before(end),
            })
            .collect()
    }

    /// Byte ranges of every non-overlapping match, in ascending order.
    fn match_ranges(&self, bytes: &[u8]) -> Vec<(usize, usize)> {
        let mut ranges = Vec::new();
        match self {
            Self::Plain(finder) => {
                let needle_len = finder.needle().len();
                let mut from = 0;
                while let Some(pos) = finder.find(&bytes[from..]) {
                    let start = from + pos;
                    let end = start + needle_len;
                    ranges.push((start, end));
                    from = end;
                }
            }
            Self::PlainCi { ac, needle_len } => {
                // The case-folded needle still matches the same byte length in
                // the haystack (ASCII-only fold), so we use the configured
                // needle_len directly rather than the match's reported end.
                for m in ac.find_iter(bytes) {
                    ranges.push((m.start(), m.start() + *needle_len));
                }
            }
            Self::Regex(regex) => {
                for m in regex.find_iter(bytes) {
                    ranges.push((m.start(), m.end()));
                }
            }
        }
        ranges
    }
}

/// Converts ascending byte offsets into UTF-16 code-unit counts in a single
/// forward pass over the text.
///
/// Previews are no longer truncated, so a match-heavy multi-kilobyte value used
/// to cost a full rescan of the string *per match* — quadratic in the value's
/// length. Matches arrive in ascending order, so the walk only ever moves
/// forward and the whole set costs one pass.
struct Utf16Walker<'a> {
    chars: std::str::CharIndices<'a>,
    byte: usize,
    units: u32,
}

impl<'a> Utf16Walker<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            chars: text.char_indices(),
            byte: 0,
            units: 0,
        }
    }

    /// UTF-16 units preceding byte offset `target`, which must be greater than
    /// or equal to the previous call's target.
    fn units_before(&mut self, target: usize) -> u32 {
        while self.byte < target {
            let Some((idx, ch)) = self.chars.next() else {
                break;
            };
            self.byte = idx + ch.len_utf8();
            self.units += ch.len_utf16() as u32;
        }
        self.units
    }
}
