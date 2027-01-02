//! JSON byte decoding for the two protocol readers: the encodings, constants, duplicate-key
//! order, integer digit limit, nesting limit and string escapes of the wire contract.

/// A decoded JSON value; strings keep code points so lone surrogates survive.
#[derive(Debug)]
#[non_exhaustive]
pub enum JVal {
    /// JSON null.
    Null,
    /// A boolean.
    Bool(bool),
    /// An integer token kept as text so large values survive.
    Int(String),
    /// A floating-point number, including non-finite values.
    Float(f64),
    /// A string kept as code points so lone surrogates survive.
    Str(Vec<u32>),
    /// An array of values.
    Array(Vec<JVal>),
    /// An object as key-value entries in first-seen key order.
    Object(Vec<(Vec<u32>, JVal)>),
}

/// Why a bounded JSON parse failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ParseFailure {
    /// The input is not valid JSON within the parser limits.
    Invalid,
    /// The estimated encoded value exceeds the expansion budget.
    ExpansionLimit,
}

/// The parser source: validated UTF-8 text or decoded code points.
enum Source<'a> {
    Text(&'a str),
    Chars(&'a [char]),
}

impl Source<'_> {
    fn len(&self) -> usize {
        match self {
            Self::Text(text) => text.len(),
            Self::Chars(chars) => chars.len(),
        }
    }

    fn peek(&self, at: usize) -> Option<char> {
        match self {
            Self::Text(text) => text.get(at..)?.chars().next(),
            Self::Chars(chars) => chars.get(at).copied(),
        }
    }

    fn peek_nth(&self, at: usize, n: usize) -> Option<char> {
        match self {
            Self::Text(text) => text.get(at..)?.chars().nth(n),
            Self::Chars(chars) => chars.get(at.checked_add(n)?).copied(),
        }
    }

    fn advance(&self, at: usize, c: char) -> usize {
        match self {
            Self::Text(_) => at + c.len_utf8(),
            Self::Chars(_) => at + 1,
        }
    }

    fn starts_with(&self, at: usize, word: &str) -> bool {
        match self {
            Self::Text(text) => text.get(at..).is_some_and(|rest| rest.starts_with(word)),
            Self::Chars(chars) => word
                .chars()
                .enumerate()
                .all(|(n, c)| at.checked_add(n).and_then(|p| chars.get(p)).copied() == Some(c)),
        }
    }

    fn slice(&self, start: usize, end: usize) -> String {
        match self {
            Self::Text(text) => text.get(start..end).unwrap_or_default().to_string(),
            Self::Chars(chars) => chars
                .get(start..end)
                .map(|slice| slice.iter().collect())
                .unwrap_or_default(),
        }
    }
}

mod encoding;

pub use encoding::decode_json_bytes;
use encoding::utf8_payload;

struct Parser<'a> {
    source: Source<'a>,
    i: usize,
    budget: Option<usize>,
    spent: usize,
    exceeded: bool,
}

/// Parse decoded JSON code points.
#[must_use]
pub fn parse_json(chars: &[char]) -> Option<JVal> {
    parse_source(Source::Chars(chars), None).ok()
}

/// Parse decoded JSON while charging the same estimate as [`estimated_value_bytes`] as nodes
/// are built.
///
/// A replaced duplicate key charges its key and value again, so this bound can exceed the
/// final estimate for input with duplicate keys.
pub fn parse_json_bounded(chars: &[char], max_expanded_bytes: usize) -> Result<JVal, ParseFailure> {
    parse_source(Source::Chars(chars), Some(max_expanded_bytes))
}

/// Decode JSON bytes and parse them; UTF-8 is read directly without a character buffer.
#[must_use]
pub fn parse_json_bytes(bytes: &[u8]) -> Option<JVal> {
    parse_bytes(bytes, None).ok()
}

/// Parse JSON bytes while charging the same estimate as [`estimated_value_bytes`] as nodes
/// are built.
///
/// A replaced duplicate key charges its key and value again, so this bound can exceed the
/// final estimate for input with duplicate keys.
pub fn parse_json_bytes_bounded(
    bytes: &[u8],
    max_expanded_bytes: usize,
) -> Result<JVal, ParseFailure> {
    parse_bytes(bytes, Some(max_expanded_bytes))
}

fn parse_bytes(bytes: &[u8], budget: Option<usize>) -> Result<JVal, ParseFailure> {
    if let Some(text) = utf8_payload(bytes) {
        let text = std::str::from_utf8(text).map_err(|_| ParseFailure::Invalid)?;
        return parse_source(Source::Text(text), budget);
    }
    let chars = decode_json_bytes(bytes).ok_or(ParseFailure::Invalid)?;
    parse_source(Source::Chars(&chars), budget)
}

fn parse_source(source: Source<'_>, budget: Option<usize>) -> Result<JVal, ParseFailure> {
    let len = source.len();
    let mut parser = Parser {
        source,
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
    if parser.i == len {
        Ok(value)
    } else {
        Err(ParseFailure::Invalid)
    }
}

const NODE_BYTES: usize = size_of::<serde_json::Value>();

/// Largest estimated `Value` size a parsed request may expand to before rejection.
pub const MAX_EXPANDED_REQUEST_BYTES: usize = 64 * 1024 * 1024;

const MIN_VEC_SLOTS: usize = 4;

/// Bytes held by a `std::vec::Vec` after pushing `len` slots of `slot` bytes.
fn vector_bytes(len: usize, slot: usize) -> usize {
    if len == 0 {
        0
    } else {
        len.max(MIN_VEC_SLOTS)
            .next_power_of_two()
            .saturating_mul(slot)
    }
}

fn is_surrogate(point: u32) -> bool {
    (0xD800..=0xDFFF).contains(&point)
}

/// Bytes held by a `String` built with a zero lower size hint: the minimum capacity is
/// eight bytes and growth doubles.
fn text_bytes(len: usize) -> usize {
    if len == 0 {
        0
    } else {
        len.max(8).next_power_of_two()
    }
}

fn string_payload_bytes(points: &[u32]) -> usize {
    let parsed = vector_bytes(points.len(), size_of::<u32>());
    if points.iter().any(|&p| is_surrogate(p)) {
        let paired = points
            .windows(2)
            .any(|w| (0xD800..0xDC00).contains(&w[0]) && (0xDC00..=0xDFFF).contains(&w[1]));
        if paired {
            // `{"$codepoints": [u32..]}`: object node, key bytes, array node and number slots.
            parsed
                .saturating_add(NODE_BYTES)
                .saturating_add("$codepoints".len())
                .saturating_add(NODE_BYTES)
                .saturating_add(vector_bytes(points.len(), NODE_BYTES))
        } else {
            // `{"$utf16": [u16..]}`: object node, key bytes, array node and unit slots.
            let units: usize = points
                .iter()
                .map(|&p| char::from_u32(p).map_or(1, char::len_utf16))
                .fold(0usize, usize::saturating_add);
            parsed
                .saturating_add(NODE_BYTES)
                .saturating_add("$utf16".len())
                .saturating_add(NODE_BYTES)
                .saturating_add(vector_bytes(units, NODE_BYTES))
        }
    } else {
        let text = points
            .iter()
            .map(|&p| char::from_u32(p).map_or(1, char::len_utf8))
            .fold(0usize, usize::saturating_add);
        parsed.saturating_add(text_bytes(text))
    }
}

/// Wrapper bytes `encode_value` adds for objects with surrogate keys (`$dict`) or
/// marker-shaped keys (`$object`).
fn object_wrapper_bytes(entries: &[(Vec<u32>, JVal)]) -> usize {
    if entries
        .iter()
        .any(|(k, _)| k.iter().any(|&p| is_surrogate(p)))
    {
        let count = entries.len();
        return NODE_BYTES
            .saturating_add("$dict".len())
            .saturating_add(NODE_BYTES)
            .saturating_add(count.saturating_mul(NODE_BYTES))
            .saturating_add(count.saturating_mul(NODE_BYTES.saturating_mul(3)));
    }
    if entries.len() > 2 {
        return 0;
    }
    let names: Vec<String> = entries
        .iter()
        .map(|(k, _)| k.iter().filter_map(|&p| char::from_u32(p)).collect())
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    if super::encode::marker_shaped_names(&names) {
        NODE_BYTES.saturating_add("$object".len())
    } else {
        0
    }
}

/// Wrapper bytes `encode_value` adds for numbers outside the inline form.
fn number_wrapper_bytes(value: &JVal) -> usize {
    let text = match value {
        JVal::Int(token) if token.parse::<i64>().is_err() => {
            return NODE_BYTES
                .saturating_add("$int".len())
                .saturating_add(NODE_BYTES)
                .saturating_add(token.len());
        }
        JVal::Float(x) if x.is_nan() => "NaN",
        JVal::Float(x) if x.is_infinite() => {
            if *x > 0.0 {
                "Infinity"
            } else {
                "-Infinity"
            }
        }
        JVal::Float(x) if *x == 0.0 && x.is_sign_negative() => "-0",
        _ => return 0,
    };
    NODE_BYTES
        .saturating_add("$num".len())
        .saturating_add(NODE_BYTES)
        .saturating_add(text.len())
}

/// Estimate the memory held by the encoded `serde_json::Value` for a parsed tree,
/// including the encoded surrogate-string wrappers and the capacity slack of the
/// parse-time vectors.
#[must_use]
pub fn estimated_value_bytes(value: &JVal) -> usize {
    match value {
        JVal::Null | JVal::Bool(_) => NODE_BYTES,
        JVal::Int(_) | JVal::Float(_) => NODE_BYTES.saturating_add(number_wrapper_bytes(value)),
        JVal::Str(points) => NODE_BYTES.saturating_add(string_payload_bytes(points)),
        JVal::Array(items) => items
            .iter()
            .fold(NODE_BYTES, |total, item| {
                total.saturating_add(estimated_value_bytes(item))
            })
            .saturating_add(vector_bytes(items.len(), size_of::<JVal>())),
        JVal::Object(entries) => entries
            .iter()
            .fold(NODE_BYTES, |total, (key, item)| {
                total
                    .saturating_add(NODE_BYTES)
                    .saturating_add(string_payload_bytes(key))
                    .saturating_add(estimated_value_bytes(item))
            })
            .saturating_add(vector_bytes(entries.len(), size_of::<(Vec<u32>, JVal)>()))
            .saturating_add(object_wrapper_bytes(entries)),
    }
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.source.peek(self.i)
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.i = self.source.advance(self.i, c);
        Some(c)
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.bump();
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
        let value = match first {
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
            '-' if self.source.starts_with(self.i, "-Infinity") => {
                for _ in 0.."-Infinity".len() {
                    self.bump();
                }
                Some(JVal::Float(f64::NEG_INFINITY))
            }
            '-' | '0'..='9' => self.number(),
            _ => None,
        }?;
        self.charge(number_wrapper_bytes(&value))?;
        Some(value)
    }

    fn number(&mut self) -> Option<JVal> {
        let start = self.i;
        if self.peek() == Some('-') {
            self.bump();
        }
        match self.bump() {
            Some('0') => {
                if matches!(self.peek(), Some('0'..='9')) {
                    return None;
                }
            }
            Some('1'..='9') => {
                while matches!(self.peek(), Some('0'..='9')) {
                    self.bump();
                }
            }
            _ => return None,
        }
        let mut is_float = false;
        if self.peek() == Some('.') {
            is_float = true;
            self.bump();
            if !matches!(self.bump(), Some('0'..='9')) {
                return None;
            }
            while matches!(self.peek(), Some('0'..='9')) {
                self.bump();
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            is_float = true;
            self.bump();
            if matches!(self.peek(), Some('+' | '-')) {
                self.bump();
            }
            if !matches!(self.bump(), Some('0'..='9')) {
                return None;
            }
            while matches!(self.peek(), Some('0'..='9')) {
                self.bump();
            }
        }
        let token = self.source.slice(start, self.i);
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
        if self.bump() != Some('"') {
            return None;
        }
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
                            && self.source.peek(self.i) == Some('\\')
                            && self.source.peek_nth(self.i, 1) == Some('u');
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
        self.bump();
        let mut entries: Vec<(Vec<u32>, JVal)> = Vec::new();
        let mut charged = 0usize;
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
                None => {
                    let next = vector_bytes(entries.len() + 1, size_of::<(Vec<u32>, JVal)>());
                    self.charge(next.saturating_sub(charged))?;
                    charged = next;
                    entries.push((key, value));
                }
            }
            self.skip_ws();
            match self.bump() {
                Some(',') => continue,
                Some('}') => {
                    self.charge(object_wrapper_bytes(&entries))?;
                    return Some(JVal::Object(entries));
                }
                _ => return None,
            }
        }
    }

    fn array(&mut self, depth: usize) -> Option<JVal> {
        self.bump();
        let mut items = Vec::new();
        let mut charged = 0usize;
        self.skip_ws();
        if self.peek() == Some(']') {
            self.i += 1;
            return Some(JVal::Array(items));
        }
        loop {
            let value = self.value(depth + 1)?;
            let next = vector_bytes(items.len() + 1, size_of::<JVal>());
            self.charge(next.saturating_sub(charged))?;
            charged = next;
            items.push(value);
            self.skip_ws();
            match self.bump() {
                Some(',') => continue,
                Some(']') => return Some(JVal::Array(items)),
                _ => return None,
            }
        }
    }
}

#[cfg(test)]
mod tests;
