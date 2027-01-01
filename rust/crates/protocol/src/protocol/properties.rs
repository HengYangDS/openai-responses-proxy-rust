//! Randomized properties for the JSON and SSE readers.

use proptest::prelude::*;
use serde_json::{Value, json};

use super::json::{decode_json_bytes, estimated_value_bytes, parse_json};
use super::*;

fn json_alphabet_char() -> impl Strategy<Value = char> {
    prop::sample::select(vec![
        '{', '}', '[', ']', '"', ',', ':', '0', '1', '9', 'e', '.', '-', '+', 'a', 'n', 't', 'f',
        'u', 'l', 'r', 's', ' ', '\\', '/', '\n', '\r', '\t',
    ])
}

fn leaf_value() -> impl Strategy<Value = Value> {
    prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        any::<i64>().prop_map(|value| json!(value)),
        "[ -~]{0,16}".prop_map(Value::String),
    ]
}

fn json_value() -> impl Strategy<Value = Value> {
    leaf_value().prop_recursive(4, 32, 2, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(Value::Array),
            prop::collection::vec(("[a-z]{1,4}", inner), 0..4)
                .prop_map(|entries| Value::Object(entries.into_iter().collect())),
        ]
    })
}

fn value_nodes(value: &Value) -> usize {
    match value {
        Value::Array(items) => 1 + items.iter().map(value_nodes).sum::<usize>(),
        Value::Object(entries) => {
            1 + entries
                .values()
                .map(|item| 1 + value_nodes(item))
                .sum::<usize>()
        }
        _ => 1,
    }
}

proptest! {
    #[test]
    fn arbitrary_bytes_never_panic_the_json_reader(bytes in prop::collection::vec(any::<u8>(), 0..128)) {
        let _ = parse_json_bytes(&bytes);
        if let Some(chars) = decode_json_bytes(&bytes) {
            let _ = parse_json(&chars);
        }
    }

    #[test]
    fn json_shaped_characters_never_panic_the_parser(chars in prop::collection::vec(json_alphabet_char(), 0..64)) {
        let _ = parse_json(&chars);
    }

    #[test]
    fn arbitrary_bytes_never_panic_the_sse_reader(raw in prop::collection::vec(any::<u8>(), 0..128)) {
        let _ = sse_event_data(&raw);
    }

    #[test]
    fn sse_data_lines_never_panic_the_parser(chars in prop::collection::vec(json_alphabet_char(), 0..64)) {
        let text: String = chars.into_iter().collect();
        let raw = format!("data: {text}");
        let _ = sse_event_data(raw.as_bytes());
    }

    #[test]
    fn sse_data_json_strings_round_trip(points in prop::collection::vec(any::<char>(), 0..32)) {
        let text: String = points.into_iter().collect();
        let raw = format!("data: {}", serde_json::to_string(&text).unwrap());
        prop_assert_eq!(sse_event_data(raw.as_bytes()).unwrap(), Value::String(text));
    }

    #[test]
    fn generated_json_round_trips_and_bounds_the_estimate(value in json_value()) {
        let bytes = serde_json::to_vec(&value).unwrap();
        let parsed = parse_json_bytes(&bytes).unwrap();
        prop_assert_eq!(encode_value(&parsed), value.clone());
        let floor = size_of::<Value>().saturating_mul(value_nodes(&value));
        prop_assert!(estimated_value_bytes(&parsed) >= floor);
    }
}
