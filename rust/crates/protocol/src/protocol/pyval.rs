//! Python values as the bridge encodes them, and the request-id search `failure_diagnostic` runs.

use serde_json::{Map, Value};

/// A Python dict as the bridge encodes it: a plain map, an escaped `$object` map, or `$dict` pairs.
pub(super) enum DictRef<'a> {
    Map(&'a Map<String, Value>),
    Pairs(&'a [Value]),
}

impl<'a> DictRef<'a> {
    pub(super) fn get(&self, key: &str) -> Option<&'a Value> {
        match self {
            DictRef::Map(map) => map.get(key),
            DictRef::Pairs(pairs) => pairs.iter().rev().find_map(|pair| {
                let [k, v] = pair.as_array()?.as_slice() else {
                    return None;
                };
                if py_str_points(k)
                    .is_some_and(|p| p == key.chars().map(u32::from).collect::<Vec<_>>())
                {
                    Some(v)
                } else {
                    None
                }
            }),
        }
    }
}

pub(super) fn as_dict(value: &Value) -> Option<DictRef<'_>> {
    match value {
        Value::Object(o) => {
            if o.len() == 1 {
                if let Some(Value::Object(inner)) = o.get("$object") {
                    return Some(DictRef::Map(inner));
                }
                if let Some(Value::Array(pairs)) = o.get("$dict") {
                    return Some(DictRef::Pairs(pairs));
                }
            }
            Some(DictRef::Map(o))
        }
        _ => None,
    }
}

fn utf16_units_to_points(units: &[u16]) -> Vec<u32> {
    let mut out = Vec::with_capacity(units.len());
    let mut i = 0;
    while i < units.len() {
        let unit = units[i];
        if (0xD800..=0xDBFF).contains(&unit)
            && let Some(&low) = units.get(i + 1)
            && (0xDC00..=0xDFFF).contains(&low)
        {
            out.push(0x10000 + ((u32::from(unit) - 0xD800) << 10) + (u32::from(low) - 0xDC00));
            i += 2;
            continue;
        }
        out.push(u32::from(unit));
        i += 1;
    }
    out
}

/// A Python `str`'s code points, or None when the value is not a string.
pub(super) fn py_str_points(value: &Value) -> Option<Vec<u32>> {
    match value {
        Value::String(s) => Some(s.chars().map(u32::from).collect()),
        Value::Object(o) if o.len() == 1 => {
            let (key, inner) = o.iter().next()?;
            let Value::Array(items) = inner else {
                return None;
            };
            match key.as_str() {
                "$utf16" => {
                    let units: Vec<u16> = items
                        .iter()
                        .map(|x| x.as_u64().map(|u| u as u16))
                        .collect::<Option<_>>()?;
                    Some(utf16_units_to_points(&units))
                }
                "$codepoints" => items.iter().map(|x| x.as_u64().map(|u| u as u32)).collect(),
                _ => None,
            }
        }
        _ => None,
    }
}

fn is_hex(c: u32) -> bool {
    matches!(c, 0x30..=0x39 | 0x41..=0x46 | 0x61..=0x66)
}

fn is_word(c: u32) -> bool {
    char::from_u32(c).is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
}

/// `re.search` for `(?i)\brequest[ _-]id[ :]+([a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12})\b`.
pub(super) fn find_request_id(s: &[u32]) -> Option<String> {
    const REQUEST: [u32; 7] = [0x72, 0x65, 0x71, 0x75, 0x65, 0x73, 0x74];
    let n = s.len();
    for start in 0..n {
        if start > 0 && is_word(s[start - 1]) {
            continue;
        }
        let Some(head) = s.get(start..start + 7) else {
            break;
        };
        let request = head.iter().zip(REQUEST).all(|(&c, lower)| {
            if lower == 0x73 {
                c == 0x73 || c == 0x53 || c == 0x17f
            } else {
                c == lower || c == lower - 0x20
            }
        });
        if !request {
            continue;
        }
        let mut p = start + 7;
        if !matches!(s.get(p), Some(0x20 | 0x5f | 0x2d)) {
            continue;
        }
        p += 1;
        if !matches!(s.get(p), Some(0x69 | 0x49 | 0x130 | 0x131))
            || !matches!(s.get(p + 1), Some(0x64 | 0x44))
        {
            continue;
        }
        p += 2;
        let before_colons = p;
        while matches!(s.get(p), Some(0x20 | 0x3a)) {
            p += 1;
        }
        if p == before_colons {
            continue;
        }
        let Some(uuid) = s.get(p..p + 36) else {
            continue;
        };
        let shape = uuid.iter().enumerate().all(|(k, &c)| {
            if matches!(k, 8 | 13 | 18 | 23) {
                c == 0x2d
            } else {
                is_hex(c)
            }
        });
        if !shape || s.get(p + 36).is_some_and(|&c| is_word(c)) {
            continue;
        }
        return Some(
            uuid.iter()
                .map(|&c| char::from_u32(c).expect("ASCII hex").to_ascii_lowercase())
                .collect(),
        );
    }
    None
}
