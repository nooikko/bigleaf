use crate::error::{EngineError, Result};
use crate::index::{NodeKind, NodeRef, NodeSummary};
use crate::scan::{classify, kind_of, skip_ws, ChildScanner};

/// Upper bound on a scalar preview's length, in characters. This is a safety
/// valve against pathological multi-megabyte string values (which would bloat
/// IPC payloads and the DOM) — **not** a display choice. Ordinary long text is
/// returned in full and wraps in the tree; only a value past this limit is
/// clipped (with an ellipsis), and its complete text stays available via
/// [`get_value`].
const PREVIEW_SAFETY_LIMIT: usize = 100_000;

/// How many of a container's immediate children to peek into when composing a
/// content-bearing preview. Past this we emit a `+N` continuation marker.
const INLINE_PREVIEW_ITEMS: usize = 3;

/// Maximum characters per inlined child value in a container preview. Strings
/// past this get clipped with an ellipsis; the full value remains reachable by
/// expanding the row.
const INLINE_PREVIEW_VALUE_CHARS: usize = 24;

/// Total character budget for a container preview, including punctuation. We
/// stop appending children once this is reached even if `INLINE_PREVIEW_ITEMS`
/// hasn't been hit, so very wide first children don't push the preview off
/// screen.
const INLINE_PREVIEW_TOTAL_CHARS: usize = 80;

/// Per-file render preferences applied when summarizing children: hides
/// specific object keys entirely, pins a `display_key` as each record's label,
/// and lets the user choose which keys appear in object previews.
///
/// `index`, when supplied, is only an accelerator: it answers "how many
/// children does this container have" without walking the container. Counts are
/// **structural** — they describe the document, not the filtered view — which is
/// precisely why the index can answer them at all. See [`container_preview`].
#[derive(Default, Clone)]
pub struct RenderOptions<'a> {
    pub display_key: Option<&'a str>,
    pub hidden_fields: &'a [String],
    pub preview_fields: &'a [String],
    pub index: Option<&'a crate::index::StructuralIndex>,
}

/// Returns the immediate children of `node`, paginated by `offset`/`limit`.
///
/// The container is walked with a structural scan that finds each child's byte
/// range without parsing its contents, so we can **stop as soon as the page is
/// full**. Expanding the root of a multi-gigabyte array therefore touches only
/// the bytes up to `offset + limit`, never the whole document. Scalars have no
/// children and yield an empty list. Keys listed in `options.hidden_fields` are
/// dropped before they count against `limit`.
pub fn get_children(
    buffer: &[u8],
    node: NodeRef,
    offset: usize,
    limit: usize,
    options: &RenderOptions<'_>,
) -> Result<Vec<NodeSummary>> {
    let slice = slice_of(buffer, node)?;
    let kind = kind_of(slice);
    if !matches!(kind, NodeKind::Object | NodeKind::Array) {
        return Ok(Vec::new());
    }

    let mut scanner = ChildScanner::new(slice, kind)?;
    // Offset is over post-filter children, so we have to peek + skip hidden
    // ones while honoring the offset cursor.
    let mut skipped = 0usize;
    let mut out = Vec::new();
    while out.len() < limit {
        let Some(child) = scanner.next_child()? else {
            break;
        };
        let text = std::str::from_utf8(&slice[child.start..child.end])?;
        let key = match child.key {
            Some((start, end)) => Some(decode_key(&slice[start..end])?),
            None => None,
        };
        if let Some(k) = key.as_deref() {
            if options.hidden_fields.iter().any(|h| h == k) {
                continue;
            }
        }
        if skipped < offset {
            skipped += 1;
            continue;
        }
        out.push(summarize_with_options(buffer, key, text, options)?);
    }
    Ok(out)
}

/// The position of the child starting at absolute byte `target` among `node`'s
/// children, counted the way [`get_children`] counts its `offset`: hidden fields
/// are skipped. `None` when no visible child starts there.
///
/// This is what lets a match deep in a huge array be shown by loading only the
/// page around it instead of every page before it.
pub fn child_position(
    buffer: &[u8],
    node: NodeRef,
    target: u64,
    hidden_fields: &[String],
) -> Result<Option<u64>> {
    let slice = slice_of(buffer, node)?;
    let kind = kind_of(slice);
    if !matches!(kind, NodeKind::Object | NodeKind::Array) {
        return Ok(None);
    }
    let mut scanner = ChildScanner::new(slice, kind)?;
    let mut position = 0;
    while let Some(child) = scanner.next_child()? {
        let start = node.offset + child.start as u64;
        if start > target {
            break;
        }
        let is_hidden = match child.key {
            Some((from, to)) if !hidden_fields.is_empty() => {
                hidden_fields.contains(&decode_key(&slice[from..to])?)
            }
            _ => false,
        };
        if start == target {
            return Ok((!is_hidden).then_some(position));
        }
        if !is_hidden {
            position += 1;
        }
    }
    Ok(None)
}

/// A root summary built **without scanning the document**, so the tree renders
/// the instant a file opens. For the common non-empty array/object root this
/// touches only the leading/trailing whitespace and the opening bracket: the
/// child count is left unknown (`count_pending`) with a placeholder preview until
/// the background index reports it. Empty containers, scalars, and empty
/// documents fall back to an exact (still cheap) summary.
pub fn root_shell(buffer: &[u8]) -> Result<NodeSummary> {
    let start = skip_ws(buffer, 0);
    let Some(&lead) = buffer.get(start) else {
        // Empty or whitespace-only: there is no root value to summarize. This
        // must not fall through to `summarize`, whose offset is recovered by
        // pointer math and requires a genuine subslice of `buffer`.
        return Err(EngineError::EmptyDocument);
    };
    let kind = classify(lead);
    if matches!(kind, NodeKind::Object | NodeKind::Array) {
        // Cheap emptiness peek: the first non-whitespace byte after the bracket.
        let close = if kind == NodeKind::Object { b'}' } else { b']' };
        if buffer.get(skip_ws(buffer, start + 1)) != Some(&close) {
            // Trim trailing whitespace by bytes — no whole-document UTF-8 scan.
            let mut end = buffer.len();
            while end > start && buffer[end - 1].is_ascii_whitespace() {
                end -= 1;
            }
            let placeholder = if kind == NodeKind::Object {
                "{ … }"
            } else {
                "[ … ]"
            };
            return Ok(NodeSummary {
                node: NodeRef {
                    offset: start as u64,
                    len: (end - start) as u64,
                },
                key: None,
                kind,
                child_count: 0,
                preview: placeholder.to_string(),
                label: None,
                count_pending: true,
            });
        }
    }
    // Empty container / scalar root: exact, and cheap (the value is small).
    summarize(buffer, None, std::str::from_utf8(buffer)?.trim())
}

/// Ceiling on a single materialized value, in bytes.
///
/// [`get_value`] copies the node's whole text into an owned `String` that then
/// crosses the IPC boundary, so an unbounded call on a large container would
/// mean holding the document twice over. Generous enough for any value a person
/// would copy, small enough that no single call can exhaust memory.
const VALUE_SIZE_LIMIT: usize = 32 * 1024 * 1024;

/// Returns the raw JSON text of a node, used to display leaf/scalar values.
///
/// Errors rather than truncating: a silently shortened value would be worse
/// than none, because the caller copies it expecting the whole thing.
pub fn get_value(buffer: &[u8], node: NodeRef) -> Result<String> {
    let slice = slice_of(buffer, node)?;
    if slice.len() > VALUE_SIZE_LIMIT {
        return Err(EngineError::ValueTooLarge {
            size: slice.len(),
            limit: VALUE_SIZE_LIMIT,
        });
    }
    Ok(std::str::from_utf8(slice)?.trim().to_string())
}

/// Builds a [`NodeSummary`] for the raw JSON `text`, which must be a subslice
/// of `buffer` so its absolute byte offset can be recovered by pointer math.
pub(crate) fn summarize(buffer: &[u8], key: Option<String>, text: &str) -> Result<NodeSummary> {
    summarize_with_options(buffer, key, text, &RenderOptions::default())
}

/// Same as [`summarize`] but threads render options through so object previews
/// can use the configured `preview_fields` (and honor hidden fields when
/// counting/inlining children).
pub(crate) fn summarize_with_options(
    buffer: &[u8],
    key: Option<String>,
    text: &str,
    options: &RenderOptions<'_>,
) -> Result<NodeSummary> {
    let kind = kind_of(text.as_bytes());
    let offset = offset_in(buffer, text);
    let (child_count, preview, label) = match kind {
        NodeKind::Object | NodeKind::Array => {
            container_preview(text.as_bytes(), kind, options, offset)?
        }
        _ => (0, preview_scalar(text), None),
    };

    Ok(NodeSummary {
        node: NodeRef {
            offset,
            len: text.len() as u64,
        },
        key,
        kind,
        child_count,
        preview,
        label,
        count_pending: false,
    })
}

/// Builds a content-bearing preview for a container by peeking at its
/// children — `{ uuid: "1780…", name: "Caffeine timing", +5 }` rather than a
/// generic `{ 7 keys }`. Objects respect `options.preview_fields` (specific
/// keys, in the order given) when set; otherwise the first few children get
/// inlined. Hidden fields never appear in the preview.
///
/// **`child_count` is structural**: it counts what the document contains, not
/// what survives `hidden_fields`. Hiding a key removes its row, it does not
/// change how many children the node has. That rule is what makes the count
/// answerable from the structural index — which is render-agnostic and cannot
/// know about per-file view settings — and it is what lets this walk stop early
/// instead of visiting every child just to arrive at a total.
///
/// Paging does **not** derive from this number; a short page is what proves the
/// end of a container (see `useFlatTree`), and that stays correct under
/// filtering because a short page means the scanner was exhausted.
fn container_preview(
    bytes: &[u8],
    kind: NodeKind,
    options: &RenderOptions<'_>,
    offset: u64,
) -> Result<(u64, String, Option<String>)> {
    let (open, close, item_word) = match kind {
        NodeKind::Object => ('{', '}', "key"),
        NodeKind::Array => ('[', ']', "item"),
        _ => return Err(EngineError::InvalidNode),
    };
    // An indexed count lets the walk stop as soon as the preview (and label)
    // are settled, rather than running to the end purely to count.
    let indexed_count = options.index.and_then(|index| {
        index
            .slot_for_offset(offset)
            .and_then(|s| index.child_count_at(s))
    });
    // The display-key label is picked up during this same walk. It used to be a
    // second full scan of the object (`extract_label`), so every record was
    // walked twice whenever a primary display key was configured.
    let display_key = match kind {
        NodeKind::Object => options.display_key,
        _ => None,
    };
    let mut label: Option<String> = None;

    // Walk once: count post-filter children, and either remember keyed entries
    // for a preview_fields lookup (objects with config) or eagerly inline up to
    // the first few (everything else).
    let use_preview_fields = kind == NodeKind::Object && !options.preview_fields.is_empty();
    let mut scanner = ChildScanner::new(bytes, kind)?;
    let mut count: u64 = 0;
    let mut inlined: Vec<String> = Vec::with_capacity(INLINE_PREVIEW_ITEMS);
    let mut budget_exhausted = false;
    let mut keyed: Vec<(String, String)> = Vec::new();

    while let Some(child) = scanner.next_child()? {
        let key_text = match child.key {
            Some((ks, ke)) => Some(decode_key(&bytes[ks..ke])?),
            None => None,
        };
        let value_bytes = &bytes[child.start..child.end];
        // Captured before the hidden-field filter: hiding a key removes it from
        // the child list, but it can still be the record's label.
        if let (Some(wanted), Some(k)) = (display_key, key_text.as_deref()) {
            if label.is_none() && k == wanted {
                label = label_for_value(value_bytes);
            }
        }
        // Structural: counted before the hidden-field filter (see the doc note).
        count += 1;
        if let Some(k) = key_text.as_deref() {
            if options.hidden_fields.iter().any(|h| h == k) {
                continue;
            }
        }

        if use_preview_fields {
            if let Some(k) = key_text {
                if options.preview_fields.iter().any(|p| p == &k) {
                    keyed.push((k, render_value_short(value_bytes)));
                }
            }
            continue;
        }

        if budget_exhausted || inlined.len() >= INLINE_PREVIEW_ITEMS {
            // Nothing further can change the preview. If the count is already
            // known and any label has been found, the rest of the walk is pure
            // waste — this is the early exit the indexed count buys.
            if indexed_count.is_some() && (display_key.is_none() || label.is_some()) {
                break;
            }
            continue;
        }
        let rendered = render_child_inline(value_bytes, key_text.as_deref());
        let projected: usize = inlined.iter().map(String::len).sum::<usize>() + rendered.len() + 4;
        if projected > INLINE_PREVIEW_TOTAL_CHARS && !inlined.is_empty() {
            budget_exhausted = true;
            continue;
        }
        inlined.push(rendered);
    }

    if use_preview_fields {
        // Render selected keys in the order the user configured (sorted by the
        // position in `preview_fields`), regardless of document order.
        let mut ordered: Vec<String> = Vec::with_capacity(keyed.len());
        for wanted in options.preview_fields {
            if let Some(idx) = keyed.iter().position(|(k, _)| k == wanted) {
                let (k, v) = keyed.remove(idx);
                ordered.push(format!("{}: {}", k, v));
            }
        }
        inlined = ordered;
    }

    // The index is authoritative when present: the walk above may have stopped
    // early, so its running tally is a lower bound rather than a total.
    let count = indexed_count.unwrap_or(count);

    if count == 0 {
        return Ok((0, format!("{}{}", open, close), label));
    }

    let remaining = (count as usize).saturating_sub(inlined.len());
    let mut body = inlined.join(", ");
    if remaining > 0 {
        if !body.is_empty() {
            body.push_str(", ");
        }
        body.push_str(&format!("+{} {}", remaining, item_word));
        if remaining != 1 {
            body.push('s');
        }
    }
    Ok((count, format!("{} {} {}", open, body, close), label))
}

/// Renders one child of a container in the inline preview. Object members are
/// `key: value`; array elements are just `value`. Containers stay opaque
/// (`{…}` / `[…]`) so a deep tree doesn't blow the budget recursively.
fn render_child_inline(value_bytes: &[u8], key: Option<&str>) -> String {
    let value = render_value_short(value_bytes);
    match key {
        Some(k) => format!("{}: {}", k, value),
        None => value,
    }
}

/// Renders a single JSON value as a short, single-line preview suitable for
/// inlining into a parent container's preview. Strings stay quoted; nested
/// containers are summarized opaquely.
fn render_value_short(value_bytes: &[u8]) -> String {
    match kind_of(value_bytes) {
        NodeKind::String => {
            // A value that fails to decode is malformed, not empty. Falling
            // back to the raw bytes shows the user what is actually in the
            // file; rendering `""` would claim it holds an empty string.
            let decoded = serde_json::from_slice::<String>(value_bytes).unwrap_or_else(|_| {
                String::from_utf8_lossy(value_bytes)
                    .trim_matches('"')
                    .to_string()
            });
            let clipped = clip_chars(&decoded, INLINE_PREVIEW_VALUE_CHARS);
            format!("\"{}\"", clipped)
        }
        NodeKind::Number | NodeKind::Bool | NodeKind::Null => std::str::from_utf8(value_bytes)
            .map(|s| clip_chars(s.trim(), INLINE_PREVIEW_VALUE_CHARS))
            .unwrap_or_default(),
        NodeKind::Object => "{…}".to_string(),
        NodeKind::Array => "[…]".to_string(),
    }
}

/// Clips `text` to at most `max` characters, appending an ellipsis when the
/// original was longer.
fn clip_chars(text: &str, max: usize) -> String {
    let mut iter = text.chars();
    let prefix: String = iter.by_ref().take(max).collect();
    if iter.next().is_some() {
        format!("{}…", prefix)
    } else {
        prefix
    }
}

/// Renders a scalar value's bytes as a label (strings are unescaped); container
/// values yield `None`.
fn label_for_value(value: &[u8]) -> Option<String> {
    match kind_of(value) {
        NodeKind::String => {
            let decoded: String = serde_json::from_slice(value).ok()?;
            Some(preview_scalar(&decoded))
        }
        NodeKind::Number | NodeKind::Bool | NodeKind::Null => {
            Some(preview_scalar(std::str::from_utf8(value).ok()?))
        }
        NodeKind::Object | NodeKind::Array => None,
    }
}

fn slice_of(buffer: &[u8], node: NodeRef) -> Result<&[u8]> {
    let start = node.offset as usize;
    let end = start
        .checked_add(node.len as usize)
        .ok_or(EngineError::InvalidNode)?;
    buffer.get(start..end).ok_or(EngineError::InvalidNode)
}

/// Decodes an object key from its raw (quoted) JSON span, honoring escapes.
pub(crate) fn decode_key(raw: &[u8]) -> Result<String> {
    Ok(serde_json::from_slice::<String>(raw)?)
}

fn offset_in(buffer: &[u8], text: &str) -> u64 {
    // `text` is a subslice of `buffer`; recover its absolute byte offset.
    // A caller passing a string from anywhere else (a literal, an owned
    // `String`) yields a meaningless difference, so assert it in debug and
    // saturate in release rather than underflowing into a huge offset.
    let base = buffer.as_ptr() as usize;
    let here = text.as_ptr() as usize;
    debug_assert!(
        here >= base && here + text.len() <= base + buffer.len(),
        "offset_in requires `text` to be a subslice of `buffer`"
    );
    here.saturating_sub(base) as u64
}

/// Trims raw scalar text into a display-ready preview. The full value is
/// returned so the UI can show it in its entirety (the tree wraps long text);
/// only pathologically long values are clipped at [`PREVIEW_SAFETY_LIMIT`],
/// with an ellipsis to signal the elision.
pub(crate) fn preview_scalar(text: &str) -> String {
    let trimmed = text.trim();
    let mut chars = trimmed.chars();
    let prefix: String = chars.by_ref().take(PREVIEW_SAFETY_LIMIT).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}
