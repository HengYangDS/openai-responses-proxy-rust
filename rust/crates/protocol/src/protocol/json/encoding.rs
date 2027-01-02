/// Decode JSON bytes after detecting UTF-8, UTF-16 or UTF-32 from the BOM or NUL pattern.
#[must_use]
pub fn decode_json_bytes(bytes: &[u8]) -> Option<Vec<char>> {
    if bytes.starts_with(&[0, 0, 0xFE, 0xFF]) {
        return utf32(&bytes[4..], true);
    }
    if bytes.starts_with(&[0xFF, 0xFE, 0, 0]) {
        return utf32(&bytes[4..], false);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return utf16(&bytes[2..], true);
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return utf16(&bytes[2..], false);
    }
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return utf8(&bytes[3..]);
    }
    if bytes.len() >= 4 {
        if bytes[0] == 0 {
            return if bytes[1] != 0 {
                utf16(bytes, true)
            } else {
                utf32(bytes, true)
            };
        }
        if bytes[1] == 0 {
            return if bytes[2] != 0 || bytes[3] != 0 {
                utf16(bytes, false)
            } else {
                utf32(bytes, false)
            };
        }
    } else if bytes.len() == 2 {
        if bytes[0] == 0 {
            return utf16(bytes, true);
        }
        if bytes[1] == 0 {
            return utf16(bytes, false);
        }
    }
    utf8(bytes)
}

fn utf8(bytes: &[u8]) -> Option<Vec<char>> {
    std::str::from_utf8(bytes).ok().map(|s| s.chars().collect())
}

fn utf16(bytes: &[u8], big_endian: bool) -> Option<Vec<char>> {
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let (chunks, _) = bytes.as_chunks::<2>();
    let mut units = chunks.iter().map(|pair| {
        if big_endian {
            u16::from_be_bytes(*pair)
        } else {
            u16::from_le_bytes(*pair)
        }
    });
    let mut out = Vec::with_capacity(chunks.len());
    while let Some(unit) = units.next() {
        let point = if (0xD800..=0xDBFF).contains(&unit) {
            let low = units.next()?;
            if !(0xDC00..=0xDFFF).contains(&low) {
                return None;
            }
            0x10000 + ((u32::from(unit) - 0xD800) << 10) + (u32::from(low) - 0xDC00)
        } else if (0xDC00..=0xDFFF).contains(&unit) {
            return None;
        } else {
            u32::from(unit)
        };
        out.push(char::from_u32(point)?);
    }
    Some(out)
}

fn utf32(bytes: &[u8], big_endian: bool) -> Option<Vec<char>> {
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let (quads, _) = bytes.as_chunks::<4>();
    quads
        .iter()
        .map(|quad| {
            let point = if big_endian {
                u32::from_be_bytes(*quad)
            } else {
                u32::from_le_bytes(*quad)
            };
            char::from_u32(point)
        })
        .collect()
}

/// The UTF-8 payload after the same BOM and NUL-pattern detection as [`decode_json_bytes`];
/// `None` when the input is UTF-16 or UTF-32.
pub(super) fn utf8_payload(bytes: &[u8]) -> Option<&[u8]> {
    if bytes.starts_with(&[0, 0, 0xFE, 0xFF])
        || bytes.starts_with(&[0xFF, 0xFE, 0, 0])
        || bytes.starts_with(&[0xFE, 0xFF])
        || bytes.starts_with(&[0xFF, 0xFE])
    {
        return None;
    }
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Some(&bytes[3..]);
    }
    if bytes.len() >= 4 {
        if bytes[0] == 0 || bytes[1] == 0 {
            return None;
        }
    } else if bytes.len() == 2 && (bytes[0] == 0 || bytes[1] == 0) {
        return None;
    }
    Some(bytes)
}
