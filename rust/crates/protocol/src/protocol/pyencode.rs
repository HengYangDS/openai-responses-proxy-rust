//! The recorder's value encoding for parsed JSON: markers for non-JSON values, and `$object`
//! around a dict whose keys read like a marker.

use serde_json::{Map, Number, Value, json};

use super::pyjson::JVal;

/// The keys the recorder writes as markers; a dict that reads like one crosses under `$object`.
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

fn marked(key: &str, inner: Value) -> Value {
    Value::Object(Map::from_iter([(key.to_string(), inner)]))
}

fn marker_shaped(o: &Map<String, Value>) -> bool {
    match o.len() {
        1 => o.keys().all(|k| MARKERS.contains(&k.as_str())),
        2 => {
            (o.contains_key("$object") && o.contains_key("attrs"))
                || (o.contains_key("$repr") && o.contains_key("text"))
        }
        _ => false,
    }
}

fn encode_string(points: Vec<u32>) -> Value {
    let lo = 0xD800u32; // recorded-literal: UTF-16 surrogate range, as in the recorder's string encoding
    let hi = 0xDFFFu32;
    if !points.iter().any(|&p| (lo..=hi).contains(&p)) {
        let text: String = points.iter().filter_map(|&p| char::from_u32(p)).collect();
        return Value::String(text);
    }
    let paired = points
        .windows(2)
        .any(|w| (lo..lo + 0x400).contains(&w[0]) && (lo + 0x400..=hi).contains(&w[1]));
    if paired {
        return json!({"$codepoints": points});
    }
    let mut units: Vec<u16> = Vec::with_capacity(points.len());
    for point in points {
        match char::from_u32(point) {
            Some(c) => units.extend(c.encode_utf16(&mut [0; 2]).iter()),
            None => units.push(point as u16),
        }
    }
    json!({"$utf16": units})
}

pub fn encode_value(value: &JVal) -> Value {
    match value {
        JVal::Null => Value::Null,
        JVal::Bool(b) => Value::Bool(*b),
        JVal::Int(token) => match token.parse::<i64>() {
            Ok(i) => json!(i),
            Err(_) => json!({"$int": token}),
        },
        JVal::Float(x) => {
            if x.is_nan() {
                json!({"$num": "NaN"})
            } else if x.is_infinite() {
                json!({"$num": if *x > 0.0 { "Infinity" } else { "-Infinity" }})
            } else if *x == 0.0 && x.is_sign_negative() {
                json!({"$num": "-0"})
            } else {
                Number::from_f64(*x).map_or(Value::Null, Value::Number)
            }
        }
        JVal::Str(points) => encode_string(points.clone()),
        JVal::Array(items) => Value::Array(items.iter().map(encode_value).collect()),
        JVal::Object(entries) => {
            if entries
                .iter()
                .any(|(k, _)| k.iter().any(|&p| (0xD800..=0xDFFF).contains(&p)))
            {
                let pairs: Vec<Value> = entries
                    .iter()
                    .map(|(k, v)| Value::Array(vec![encode_string(k.clone()), encode_value(v)]))
                    .collect();
                return marked("$dict", Value::Array(pairs));
            }
            let map: Map<String, Value> = entries
                .iter()
                .map(|(k, v)| {
                    let key: String = k.iter().filter_map(|&p| char::from_u32(p)).collect();
                    (key, encode_value(v))
                })
                .collect();
            if marker_shaped(&map) {
                marked("$object", Value::Object(map))
            } else {
                Value::Object(map)
            }
        }
    }
}
