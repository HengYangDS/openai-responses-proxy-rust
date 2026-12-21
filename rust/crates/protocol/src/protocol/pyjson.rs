//! Python `json.loads(bytes)` for the two protocol readers: the same encodings, constants,
//! duplicate-key order, integer digit limit, nesting limit and string escapes.

/// A value `json.loads` can produce; strings keep code points so lone surrogates survive.
pub enum JVal {
    Null,
    Bool(bool),
    Int(String),
    Float(f64),
    Str(Vec<u32>),
    Array(Vec<JVal>),
    Object(Vec<(Vec<u32>, JVal)>),
}

struct Parser<'a> {
    chars: &'a [char],
    i: usize,
}

#[expect(
    clippy::result_unit_err,
    reason = "the Python port raises on any invalid JSON, with no payload"
)]
pub fn parse_json(chars: &[char]) -> Result<JVal, ()> {
    let mut parser = Parser { chars, i: 0 };
    let value = parser.value(0)?;
    parser.skip_ws();
    if parser.i != chars.len() {
        Err(())
    } else {
        Ok(value)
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

    fn literal(&mut self, word: &str, value: JVal) -> Result<JVal, ()> {
        for expected in word.chars() {
            if self.bump() != Some(expected) {
                return Err(());
            }
        }
        Ok(value)
    }

    fn value(&mut self, depth: usize) -> Result<JVal, ()> {
        if depth > 1000 {
            return Err(());
        }
        self.skip_ws();
        match self.peek().ok_or(())? {
            '{' => self.object(depth),
            '[' => self.array(depth),
            '"' => self.string().map(JVal::Str),
            't' => self.literal("true", JVal::Bool(true)),
            'f' => self.literal("false", JVal::Bool(false)),
            'n' => self.literal("null", JVal::Null),
            'N' => self.literal("NaN", JVal::Float(f64::NAN)),
            'I' => self.literal("Infinity", JVal::Float(f64::INFINITY)),
            '-' if self.chars.get(self.i..self.i + 9)
                == Some(&"-Infinity".chars().collect::<Vec<_>>()[..]) =>
            {
                self.i += 9;
                Ok(JVal::Float(f64::NEG_INFINITY))
            }
            '-' | '0'..='9' => self.number(),
            _ => Err(()),
        }
    }

    fn number(&mut self) -> Result<JVal, ()> {
        let start = self.i;
        if self.peek() == Some('-') {
            self.i += 1;
        }
        match self.bump() {
            Some('0') => {
                if matches!(self.peek(), Some('0'..='9')) {
                    return Err(());
                }
            }
            Some('1'..='9') => {
                while matches!(self.peek(), Some('0'..='9')) {
                    self.i += 1;
                }
            }
            _ => return Err(()),
        }
        let mut is_float = false;
        if self.peek() == Some('.') {
            is_float = true;
            self.i += 1;
            if !matches!(self.bump(), Some('0'..='9')) {
                return Err(());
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
                return Err(());
            }
            while matches!(self.peek(), Some('0'..='9')) {
                self.i += 1;
            }
        }
        let token: String = self.chars[start..self.i].iter().collect();
        if is_float {
            return token.parse::<f64>().map(JVal::Float).map_err(|_| ());
        }
        if token.trim_start_matches('-').len() > 4300 {
            return Err(());
        }
        Ok(JVal::Int(if token == "-0" {
            "0".to_string()
        } else {
            token
        }))
    }

    fn hex4(&mut self) -> Result<u16, ()> {
        let mut value = 0u16;
        for _ in 0..4 {
            value = value * 16 + self.bump().and_then(|c| c.to_digit(16)).ok_or(())? as u16;
        }
        Ok(value)
    }

    fn string(&mut self) -> Result<Vec<u32>, ()> {
        self.i += 1;
        let mut out = Vec::new();
        loop {
            match self.bump().ok_or(())? {
                '"' => return Ok(out),
                '\\' => match self.bump().ok_or(())? {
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
                        let paired = (0xD800..=0xDBFF).contains(&high) // recorded-literal: UTF-16 surrogate range of RFC 8259 \u escapes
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
                    _ => return Err(()),
                },
                c if (c as u32) < 0x20 => return Err(()),
                c => out.push(c as u32),
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<JVal, ()> {
        self.i += 1;
        let mut entries: Vec<(Vec<u32>, JVal)> = Vec::new();
        self.skip_ws();
        if self.peek() == Some('}') {
            self.i += 1;
            return Ok(JVal::Object(entries));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some('"') {
                return Err(());
            }
            let key = self.string()?;
            self.skip_ws();
            if self.bump() != Some(':') {
                return Err(());
            }
            let value = self.value(depth + 1)?;
            match entries.iter_mut().find(|(k, _)| *k == key) {
                Some(slot) => slot.1 = value,
                None => entries.push((key, value)),
            }
            self.skip_ws();
            match self.bump() {
                Some(',') => continue,
                Some('}') => return Ok(JVal::Object(entries)),
                _ => return Err(()),
            }
        }
    }

    fn array(&mut self, depth: usize) -> Result<JVal, ()> {
        self.i += 1;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(']') {
            self.i += 1;
            return Ok(JVal::Array(items));
        }
        loop {
            items.push(self.value(depth + 1)?);
            self.skip_ws();
            match self.bump() {
                Some(',') => continue,
                Some(']') => return Ok(JVal::Array(items)),
                _ => return Err(()),
            }
        }
    }
}

/// `json.detect_encoding` followed by the strict codec it names.
#[expect(
    clippy::result_unit_err,
    reason = "the Python port raises on any invalid encoding, with no payload"
)]
pub fn decode_json_bytes(bytes: &[u8]) -> Result<Vec<char>, ()> {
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

fn utf8(bytes: &[u8]) -> Result<Vec<char>, ()> {
    std::str::from_utf8(bytes)
        .map(|s| s.chars().collect())
        .map_err(|_| ())
}

fn utf16(bytes: &[u8], big_endian: bool) -> Result<Vec<char>, ()> {
    if !bytes.len().is_multiple_of(2) {
        return Err(());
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
            let low = units.next().ok_or(())?;
            if !(0xDC00..=0xDFFF).contains(&low) {
                return Err(());
            }
            0x10000 + ((u32::from(unit) - 0xD800) << 10) + (u32::from(low) - 0xDC00)
        } else if (0xDC00..=0xDFFF).contains(&unit) {
            return Err(());
        } else {
            u32::from(unit)
        };
        out.push(char::from_u32(point).ok_or(())?);
    }
    Ok(out)
}

fn utf32(bytes: &[u8], big_endian: bool) -> Result<Vec<char>, ()> {
    if !bytes.len().is_multiple_of(4) {
        return Err(());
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
            char::from_u32(point).ok_or(())
        })
        .collect()
}
