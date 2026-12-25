//! Decodes JSON string escapes while remembering where each piece came from, so
//! a match in the decoded text can be highlighted in the raw text on screen.

/// A run of decoded bytes and the raw bytes it was decoded from.
pub(crate) struct Segment {
    decoded: usize,
    raw: usize,
    raw_len: usize,
    is_escape: bool,
}

/// Decodes `raw` (a string's contents, without its quotes) into `out`, recording
/// the origin of each run in `segments` when given. Malformed escapes are copied
/// through unchanged.
pub(crate) fn unescape(raw: &[u8], out: &mut Vec<u8>, mut segments: Option<&mut Vec<Segment>>) {
    out.clear();
    let mut record = |decoded, raw, raw_len, is_escape| {
        if let Some(segments) = segments.as_deref_mut() {
            segments.push(Segment {
                decoded,
                raw,
                raw_len,
                is_escape,
            });
        }
    };
    let mut pos = 0;
    while pos < raw.len() {
        let literal = memchr::memchr(b'\\', &raw[pos..]).unwrap_or(raw.len() - pos);
        if literal > 0 {
            record(out.len(), pos, literal, false);
            out.extend_from_slice(&raw[pos..pos + literal]);
            pos += literal;
            continue;
        }
        let (character, len) = decode_escape(&raw[pos..]).unwrap_or(('\\', 1));
        record(out.len(), pos, len, true);
        out.extend_from_slice(character.encode_utf8(&mut [0; 4]).as_bytes());
        pos += len;
    }
}

/// Maps a non-empty decoded byte range back to the raw range that produced it.
pub(crate) fn raw_range(segments: &[Segment], (start, end): (usize, usize)) -> (usize, usize) {
    let containing = |at: usize| &segments[segments.partition_point(|s| s.decoded <= at) - 1];
    let first = containing(start);
    let last = containing(end - 1);
    let raw_start = if first.is_escape {
        first.raw
    } else {
        first.raw + (start - first.decoded)
    };
    let raw_end = if last.is_escape {
        last.raw + last.raw_len
    } else {
        last.raw + (end - last.decoded)
    };
    (raw_start, raw_end)
}

/// Decodes the escape at the start of `bytes`, returning its length in `bytes`.
fn decode_escape(bytes: &[u8]) -> Option<(char, usize)> {
    let character = match bytes.get(1)? {
        b'"' => '"',
        b'\\' => '\\',
        b'/' => '/',
        b'b' => '\u{8}',
        b'f' => '\u{c}',
        b'n' => '\n',
        b'r' => '\r',
        b't' => '\t',
        b'u' => {
            let first = code_unit(bytes)?;
            let pair = bytes
                .get(6..)
                .and_then(code_unit)
                .and_then(|second| char::decode_utf16([first, second]).next()?.ok())
                .filter(|_| (0xD800..0xDC00).contains(&first));
            return Some(match pair {
                Some(character) => (character, 12),
                None => (
                    char::from_u32(u32::from(first)).unwrap_or(char::REPLACEMENT_CHARACTER),
                    6,
                ),
            });
        }
        _ => return None,
    };
    Some((character, 2))
}

fn code_unit(bytes: &[u8]) -> Option<u16> {
    let digits = bytes.strip_prefix(b"\\u")?.get(..4)?;
    if !digits.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    u16::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()
}
