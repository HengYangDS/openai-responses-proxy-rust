//! Randomized properties for the JSON and SSE readers.

use proptest::prelude::*;
use serde_json::Value;

use super::json::estimated_value_bytes;
use super::*;

proptest! {
    #[test]
    fn arbitrary_bytes_never_panic_the_json_reader(bytes in prop::collection::vec(any::<u8>(), 0..128)) {
        if let Some(chars) = decode_json_bytes(&bytes) {
            let _ = parse_json(&chars);
        }
    }

    #[test]
    fn arbitrary_bytes_never_panic_the_sse_reader(raw in prop::collection::vec(any::<u8>(), 0..128)) {
        let _ = sse_event_data(&raw);
    }

    #[test]
    fn sse_data_json_strings_round_trip(points in prop::collection::vec(any::<char>(), 0..32)) {
        let text: String = points.into_iter().collect();
        let raw = format!("data: {}", serde_json::to_string(&text).unwrap());
        prop_assert_eq!(sse_event_data(raw.as_bytes()).unwrap(), Value::String(text));
    }

    #[test]
    fn parsed_json_estimates_at_least_one_value_node(raw in prop::collection::vec(any::<u8>(), 0..128)) {
        if let Some(chars) = decode_json_bytes(&raw)
            && let Some(value) = parse_json(&chars)
        {
            prop_assert!(estimated_value_bytes(&value) >= size_of::<Value>());
        }
    }
}
