//! JSON byte decoding for the two protocol readers: the encodings, constants, duplicate-key
//! order, integer digit limit, nesting limit and string escapes of the wire contract.

/// A decoded JSON value; strings keep code points so lone surrogates survive.
#[derive(Debug)]
pub enum JVal {
    Null,
    Bool(bool),
    Int(String),
    Float(f64),
    Str(Vec<u32>),
    Array(Vec<JVal>),
    Object(Vec<(Vec<u32>, JVal)>),
}

/// Why a bounded JSON parse failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseFailure {
    Invalid,
    ExpansionLimit,
}

struct Parser<'a> {
    chars: &'a [char],
    i: usize,
    budget: Option<usize>,
    spent: usize,
    exceeded: bool,
}

pub fn parse_json(chars: &[char]) -> Option<JVal> {
    parse_with_budget(chars, None).ok()
}

/// Parse JSON while charging the same estimate as [`estimated_value_bytes`] as nodes are built.
pub fn parse_json_bounded(chars: &[char], max_expanded_bytes: usize) -> Result<JVal, ParseFailure> {
    parse_with_budget(chars, Some(max_expanded_bytes))
}

fn parse_with_budget(chars: &[char], budget: Option<usize>) -> Result<JVal, ParseFailure> {
    let mut parser = Parser {
        chars,
        i: 0,
        budget,
        spent: 0,
        exceeded: false,
    };
    let value = match parser.value(0) {
        Some(value) => value,
        None if parser.exceeded => return Err(ParseFailure::ExpansionLimit),
        None => return Err(ParseFailure::Invalid),
    };
    parser.skip_ws();
    if parser.i == chars.len() {
        Ok(value)
    } else {
        Err(ParseFailure::Invalid)
    }
}

const NODE_BYTES: usize = size_of::<serde_json::Value>();

/// Largest estimated `Value` size a parsed request may expand to before rejection.
pub const MAX_EXPANDED_REQUEST_BYTES: usize = 64 * 1024 * 1024;

fn string_payload_bytes(points: &[u32]) -> usize {
    let surrogate = points.iter().any(|&p| (0xD800..=0xDFFF).contains(&p));
    if surrogate {
        // Lone or paired surrogates encode into an array of numeric `Value`s.
        points.len().saturating_mul(size_of::<serde_json::Value>())
    } else {
        points
            .iter()
            .map(|&p| char::from_u32(p).map_or(1, char::len_utf8))
            .fold(0usize, usize::saturating_add)
    }
}

/// Estimate the memory held by the encoded `serde_json::Value` for a parsed tree.
pub fn estimated_value_bytes(value: &JVal) -> usize {
    match value {
        JVal::Null | JVal::Bool(_) | JVal::Int(_) | JVal::Float(_) => NODE_BYTES,
        JVal::Str(points) => NODE_BYTES.saturating_add(string_payload_bytes(points)),
        JVal::Array(items) => items.iter().fold(NODE_BYTES, |total, item| {
            total.saturating_add(estimated_value_bytes(item))
        }),
        JVal::Object(entries) => entries.iter().fold(NODE_BYTES, |total, (key, item)| {
            total
                .saturating_add(NODE_BYTES)
                .saturating_add(string_payload_bytes(key))
                .saturating_add(estimated_value_bytes(item))
        }),
    }
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.i).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.i += 1;
        Some(c)
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.i += 1;
        }
    }

    fn literal(&mut self, word: &str, value: JVal) -> Option<JVal> {
        for expected in word.chars() {
            if self.bump() != Some(expected) {
                return None;
            }
        }
        Some(value)
    }

    fn charge(&mut self, amount: usize) -> Option<()> {
        let spent = self.spent.saturating_add(amount);
        if let Some(budget) = self.budget
            && spent > budget
        {
            self.exceeded = true;
            return None;
        }
        self.spent = spent;
        Some(())
    }

    fn value(&mut self, depth: usize) -> Option<JVal> {
        if depth > 1000 {
            return None;
        }
        self.skip_ws();
        let first = self.peek()?;
        if matches!(
            first,
            '{' | '[' | '"' | 't' | 'f' | 'n' | 'N' | 'I' | '-' | '0'..='9'
        ) {
            self.charge(NODE_BYTES)?;
        }
        match first {
            '{' => self.object(depth),
            '[' => self.array(depth),
            '"' => {
                let points = self.string()?;
                self.charge(string_payload_bytes(&points))?;
                Some(JVal::Str(points))
            }
            't' => self.literal("true", JVal::Bool(true)),
            'f' => self.literal("false", JVal::Bool(false)),
            'n' => self.literal("null", JVal::Null),
            'N' => self.literal("NaN", JVal::Float(f64::NAN)),
            'I' => self.literal("Infinity", JVal::Float(f64::INFINITY)),
            '-' if self.chars.get(self.i..self.i + 9)
                == Some(&"-Infinity".chars().collect::<Vec<_>>()[..]) =>
            {
                self.i += 9;
                Some(JVal::Float(f64::NEG_INFINITY))
            }
            '-' | '0'..='9' => self.number(),
            _ => None,
        }
    }

    fn number(&mut self) -> Option<JVal> {
        let start = self.i;
        if self.peek() == Some('-') {
            self.i += 1;
        }
        match self.bump() {
            Some('0') => {
                if matches!(self.peek(), Some('0'..='9')) {
                    return None;
                }
            }
            Some('1'..='9') => {
                while matches!(self.peek(), Some('0'..='9')) {
                    self.i += 1;
                }
            }
            _ => return None,
        }
        let mut is_float = false;
        if self.peek() == Some('.') {
            is_float = true;
            self.i += 1;
            if !matches!(self.bump(), Some('0'..='9')) {
                return None;
            }
            while matches!(self.peek(), Some('0'..='9')) {
                self.i += 1;
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            is_float = true;
            self.i += 1;
            if matches!(self.peek(), Some('+' | '-')) {
                self.i += 1;
            }
            if !matches!(self.bump(), Some('0'..='9')) {
                return None;
            }
            while matches!(self.peek(), Some('0'..='9')) {
                self.i += 1;
            }
        }
        let token: String = self.chars[start..self.i].iter().collect();
        if is_float {
            return token.parse::<f64>().ok().map(JVal::Float);
        }
        if token.trim_start_matches('-').len() > 4300 {
            return None;
        }
        Some(JVal::Int(if token == "-0" {
            "0".to_string()
        } else {
            token
        }))
    }

    fn hex4(&mut self) -> Option<u16> {
        let mut value = 0u16;
        for _ in 0..4 {
            value = value * 16 + self.bump().and_then(|c| c.to_digit(16))? as u16;
        }
        Some(value)
    }

    fn string(&mut self) -> Option<Vec<u32>> {
        self.i += 1;
        let mut out = Vec::new();
        loop {
            match self.bump()? {
                '"' => return Some(out),
                '\\' => match self.bump()? {
                    '"' => out.push(0x22),
                    '\\' => out.push(0x5c),
                    '/' => out.push(0x2f),
                    'b' => out.push(8),
                    'f' => out.push(12),
                    'n' => out.push(10),
                    'r' => out.push(13),
                    't' => out.push(9),
                    'u' => {
                        let high = self.hex4()?;
                        let paired = (0xD800..=0xDBFF).contains(&high) // UTF-16 surrogate range of RFC 8259 \u escapes
                            && self.chars.get(self.i) == Some(&'\\')
                            && self.chars.get(self.i + 1) == Some(&'u');
                        if paired {
                            self.i += 2;
                            let low = self.hex4()?;
                            if (0xDC00..=0xDFFF).contains(&low) {
                                out.push(
                                    0x10000
                                        + ((u32::from(high) - 0xD800) << 10)
                                        + (u32::from(low) - 0xDC00),
                                );
                                continue;
                            }
                            out.push(u32::from(high));
                            out.push(u32::from(low));
                        } else {
                            out.push(u32::from(high));
                        }
                    }
                    _ => return None,
                },
                c if (c as u32) < 0x20 => return None,
                c => out.push(c as u32),
            }
        }
    }

    fn object(&mut self, depth: usize) -> Option<JVal> {
        self.i += 1;
        let mut entries: Vec<(Vec<u32>, JVal)> = Vec::new();
        self.skip_ws();
        if self.peek() == Some('}') {
            self.i += 1;
            return Some(JVal::Object(entries));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some('"') {
                return None;
            }
            let key = self.string()?;
            self.charge(NODE_BYTES.saturating_add(string_payload_bytes(&key)))?;
            self.skip_ws();
            if self.bump() != Some(':') {
                return None;
            }
            let value = self.value(depth + 1)?;
            match entries.iter_mut().find(|(k, _)| *k == key) {
                Some(slot) => slot.1 = value,
                None => entries.push((key, value)),
            }
            self.skip_ws();
            match self.bump() {
                Some(',') => continue,
                Some('}') => return Some(JVal::Object(entries)),
                _ => return None,
            }
        }
    }

    fn array(&mut self, depth: usize) -> Option<JVal> {
        self.i += 1;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(']') {
            self.i += 1;
            return Some(JVal::Array(items));
        }
        loop {
            items.push(self.value(depth + 1)?);
            self.skip_ws();
            match self.bump() {
                Some(',') => continue,
                Some(']') => return Some(JVal::Array(items)),
                _ => return None,
            }
        }
    }
}

/// Decode JSON bytes after detecting UTF-8, UTF-16 or UTF-32 from the BOM or NUL pattern.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_parser_accepts_exactly_the_limit() {
        let chars = decode_json_bytes(br#"{"a":["bb",true]}"#).unwrap();
        let estimate = estimated_value_bytes(&parse_json(&chars).unwrap());
        assert!(parse_json_bounded(&chars, estimate).is_ok());
        assert_eq!(
            parse_json_bounded(&chars, estimate - 1).unwrap_err(),
            ParseFailure::ExpansionLimit
        );
    }

    #[test]
    fn bounded_parser_stops_over_budget_arrays_during_parsing() {
        let raw = format!("[{}]x", "0,".repeat(10_000).trim_end_matches(','));
        let chars = decode_json_bytes(raw.as_bytes()).unwrap();
        assert_eq!(
            parse_json_bounded(&chars, 1024).unwrap_err(),
            ParseFailure::ExpansionLimit
        );
    }

    #[test]
    fn bounded_parser_charges_replaced_duplicate_keys() {
        let chars = decode_json_bytes(br#"{"a":0,"a":1}"#).unwrap();
        let final_estimate = NODE_BYTES * 3 + 1;
        let spent = NODE_BYTES * 5 + 2;
        assert_eq!(
            parse_json_bounded(&chars, final_estimate).unwrap_err(),
            ParseFailure::ExpansionLimit
        );
        assert!(parse_json_bounded(&chars, spent).is_ok());
    }

    #[test]
    fn bounded_parser_matches_the_estimate_for_every_shape() {
        for raw in [
            "0",
            "-Infinity",
            "1.5",
            "true",
            "null",
            "\"\\ud800\"",
            "\"caf\\u00e9\"",
            "[]",
            "{}",
            "{\"a\":[true,false,null]}",
        ] {
            let chars = decode_json_bytes(raw.as_bytes()).unwrap();
            let estimate = estimated_value_bytes(&parse_json(&chars).unwrap());
            assert!(parse_json_bounded(&chars, estimate).is_ok(), "{raw}");
            assert_eq!(
                parse_json_bounded(&chars, estimate - 1).unwrap_err(),
                ParseFailure::ExpansionLimit,
                "{raw}"
            );
        }
    }

    #[test]
    fn bounded_parser_reports_invalid_syntax() {
        let chars = decode_json_bytes(br#"{"a":}"#).unwrap();
        assert_eq!(
            parse_json_bounded(&chars, MAX_EXPANDED_REQUEST_BYTES).unwrap_err(),
            ParseFailure::Invalid
        );
    }
}
