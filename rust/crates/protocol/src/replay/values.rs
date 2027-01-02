//! Encoded values: dict views, strings, truthiness and equality.

use serde_json::{Map, Value, json};

mod cmp;

pub use cmp::{dict_eq, json_dumps_compact, value_eq};

/// The keys the value encoding uses as markers.
const MARKERS: &[&str] = &[
    "$bytes",
    "$codepoints",
    "$complex",
    "$cycle",
    "$date",
    "$datetime",
    "$decimal",
    "$dict",
    "$float",
    "$fraction",
    "$int",
    "$num",
    "$numpy",
    "$object",
    "$path",
    "$range",
    "$repr",
    "$set",
    "$time",
    "$timedelta",
    "$tuple",
    "$undefined",
    "$utf16",
    "$uuid",
];

fn is_marker(key: &str) -> bool {
    MARKERS.contains(&key)
}

/// A dict in encoded form: a plain map, an escaped `$object` map, or `$dict` pairs.
#[derive(Debug)]
#[non_exhaustive]
pub enum DictRef<'a> {
    /// A plain or `$object`-escaped JSON object map.
    Map(&'a Map<String, Value>),
    /// A `$dict` list of `[key, value]` pairs.
    Pairs(&'a [Value]),
}

impl<'a> DictRef<'a> {
    /// The value stored for `key`, or `None`.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&'a Value> {
        match self {
            DictRef::Map(map) => map.get(key),
            DictRef::Pairs(pairs) => pairs.iter().rev().find_map(|pair| {
                let [k, v] = pair.as_array()?.as_slice() else {
                    return None;
                };
                if str_equals(k, key) { Some(v) } else { None }
            }),
        }
    }

    /// Whether the dict contains `key`.
    #[must_use]
    pub fn contains(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// Number of entries; pair form counts duplicate keys.
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            DictRef::Map(map) => map.len(),
            DictRef::Pairs(pairs) => pairs.len(),
        }
    }

    /// Whether the dict has no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        match self {
            DictRef::Map(map) => map.is_empty(),
            DictRef::Pairs(pairs) => pairs.is_empty(),
        }
    }

    /// Whether every key of this dict is in `allowed`.
    #[must_use]
    pub fn keys_within(&self, allowed: &[&str]) -> bool {
        match self {
            DictRef::Map(map) => map.keys().all(|k| allowed.contains(&k.as_str())),
            DictRef::Pairs(pairs) => pairs.iter().all(|pair| {
                pair.as_array()
                    .and_then(|p| p.first())
                    .is_some_and(|k| allowed.iter().any(|a| str_equals(k, a)))
            }),
        }
    }

    /// Whether this dict has exactly the keys in `keys`.
    #[must_use]
    pub fn keys_equal(&self, keys: &[&str]) -> bool {
        self.len() == keys.len() && keys.iter().all(|k| self.contains(k))
    }

    /// The entries as `(key, value)` pairs in stored order.
    #[must_use]
    pub fn entries(&self) -> Vec<(Value, &'a Value)> {
        match self {
            DictRef::Map(map) => map
                .iter()
                .map(|(k, v)| (Value::String(k.clone()), v))
                .collect(),
            DictRef::Pairs(pairs) => pairs
                .iter()
                .filter_map(|pair| {
                    let [k, v] = pair.as_array()?.as_slice() else {
                        return None;
                    };
                    Some((k.clone(), v))
                })
                .collect(),
        }
    }
}

/// A dict in encoded form, or None for any other value.
#[must_use]
pub fn as_dict(value: &Value) -> Option<DictRef<'_>> {
    let Value::Object(o) = value else {
        return None;
    };
    if o.len() == 1 {
        let (k, inner) = o.iter().next()?;
        if k == "$object" {
            return match inner {
                Value::Object(inner) => Some(DictRef::Map(inner)),
                _ => None,
            };
        }
        if k == "$dict" {
            return match inner {
                Value::Array(pairs) => Some(DictRef::Pairs(pairs)),
                _ => None,
            };
        }
        if is_marker(k) {
            return None;
        }
    }
    if o.len() == 2
        && ((o.contains_key("$object") && o.contains_key("attrs"))
            || (o.contains_key("$repr") && o.contains_key("text")))
    {
        return None;
    }
    Some(DictRef::Map(o))
}

/// A list in encoded form.
#[must_use]
pub fn as_list(value: &Value) -> Option<&[Value]> {
    match value {
        Value::Array(items) => Some(items),
        _ => None,
    }
}

/// `{"$object": plain}` when the dict's keys read like a marker, else the plain dict.
#[must_use]
pub fn dict_from_map(map: Map<String, Value>) -> Value {
    let shaped = match map.len() {
        1 => map.keys().all(|k| is_marker(k)),
        2 => {
            (map.contains_key("$object") && map.contains_key("attrs"))
                || (map.contains_key("$repr") && map.contains_key("text"))
        }
        _ => false,
    };
    if shaped {
        json!({"$object": map})
    } else {
        Value::Object(map)
    }
}

/// The encoded form of a dict.
#[must_use]
pub fn dict_value(dict: &DictRef<'_>) -> Value {
    match dict {
        DictRef::Map(map) => dict_from_map((*map).clone()),
        DictRef::Pairs(pairs) => json!({"$dict": pairs}),
    }
}

/// An integer in encoded form: a JSON number inside ±2**53, else `$int`.
#[must_use]
pub fn int_value(value: i128) -> Value {
    const BIG: i128 = 1 << 53;
    if (-BIG..=BIG).contains(&value) {
        json!(value)
    } else {
        json!({"$int": value.to_string()})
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

/// The code points of an encoded string, or None when the value is not a string.
pub fn string_points(value: &Value) -> Option<Vec<u32>> {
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

/// Whether a value is a string or a string marker.
#[must_use]
pub fn is_str_value(value: &Value) -> bool {
    string_points(value).is_some()
}

/// Whether a value is a non-empty string or string marker.
#[must_use]
pub fn is_nonempty_str(value: &Value) -> bool {
    string_points(value).is_some_and(|p| !p.is_empty())
}

/// Whether a value is a string equal to `text`.
#[must_use]
pub fn str_equals(value: &Value, text: &str) -> bool {
    string_points(value).is_some_and(|p| p == text.chars().map(u32::from).collect::<Vec<_>>())
}

/// Encode code points as a tagged string: a plain string, or `$utf16`/`$codepoints` when the
/// points include lone surrogates.
#[must_use]
pub fn str_to_value(points: &[u32]) -> Value {
    let mut text = String::new();
    for &point in points {
        match char::from_u32(point) {
            Some(c) => text.push(c),
            None => {
                let paired = points
                    .windows(2)
                    .any(|w| (0xD800..0xDC00).contains(&w[0]) && (0xDC00..0xE000).contains(&w[1]));
                if paired {
                    return json!({"$codepoints": points});
                }
                let mut units: Vec<u16> = Vec::with_capacity(points.len());
                for &p in points {
                    match char::from_u32(p) {
                        Some(c) => units.extend(c.encode_utf16(&mut [0; 2]).iter().copied()),
                        None => units.push(p as u16),
                    }
                }
                return json!({"$utf16": units});
            }
        }
    }
    Value::String(text)
}

/// Whether a code point counts as whitespace, including the 0x1c..=0x1f separators.
pub fn isspace_point(c: u32) -> bool {
    if (0x1c..=0x1f).contains(&c) {
        return true;
    }
    char::from_u32(c).is_some_and(char::is_whitespace)
}

/// Lowercase a list of code points.
pub fn lower_points(points: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(points.len());
    for &c in points {
        match char::from_u32(c) {
            Some(ch) => out.extend(ch.to_lowercase().map(u32::from)),
            None => out.push(c),
        }
    }
    out
}

/// Whether the lowercased code points equal `target`.
pub fn lower_equals(points: &[u32], target: &str) -> bool {
    lower_points(points) == target.chars().map(u32::from).collect::<Vec<_>>()
}

/// The product truthiness of an encoded value.
#[must_use]
pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(o) if o.len() == 1 => {
            let Some((k, inner)) = o.iter().next() else {
                return false;
            };
            match k.as_str() {
                "$int" => inner
                    .as_str()
                    .is_some_and(|s| !s.trim_start_matches(['-', '+']).chars().all(|c| c == '0')),
                "$num" => inner.as_str().is_some_and(|s| s != "-0"),
                "$float" => inner
                    .as_str()
                    .and_then(|s| s.parse::<f64>().ok())
                    .is_some_and(|x| x != 0.0),
                "$utf16" | "$codepoints" | "$tuple" | "$set" | "$bytes" | "$dict" => {
                    inner.as_array().is_some_and(|a| !a.is_empty())
                }
                "$object" => match inner {
                    Value::Object(dict) => !dict.is_empty(),
                    _ => true,
                },
                _ => true,
            }
        }
        Value::Object(o) => {
            if o.len() == 2 && o.contains_key("$object") && o.contains_key("attrs") {
                true
            } else {
                !o.is_empty()
            }
        }
    }
}
