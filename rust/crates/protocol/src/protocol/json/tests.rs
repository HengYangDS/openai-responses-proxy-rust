use crate::protocol::encode::encode_value;

use super::*;
use serde_json::json;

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
    let final_estimate = estimated_value_bytes(&parse_json(&chars).unwrap());
    let duplicate_charge = NODE_BYTES + size_of::<u32>() * 4 + 8 + NODE_BYTES;
    assert_eq!(
        parse_json_bounded(&chars, final_estimate).unwrap_err(),
        ParseFailure::ExpansionLimit
    );
    assert!(parse_json_bounded(&chars, final_estimate + duplicate_charge).is_ok());
    assert_eq!(
        parse_json_bounded(&chars, final_estimate + duplicate_charge - 1).unwrap_err(),
        ParseFailure::ExpansionLimit
    );
}

#[test]
fn bounded_parser_charges_surrogate_wrappers_and_vector_growth() {
    let slot = size_of::<JVal>();
    let entry = size_of::<(Vec<u32>, JVal)>();
    let paired = JVal::Str(vec![0xD800, 0xDC00]);
    let paired_estimate = NODE_BYTES
        + size_of::<u32>() * 4
        + NODE_BYTES
        + "$codepoints".len()
        + NODE_BYTES
        + NODE_BYTES * 4;
    assert_eq!(estimated_value_bytes(&paired), paired_estimate);
    let lone = parse_json(&decode_json_bytes(br#""\ud800""#).unwrap()).unwrap();
    let lone_estimate = NODE_BYTES
        + size_of::<u32>() * 4
        + NODE_BYTES
        + "$utf16".len()
        + NODE_BYTES
        + NODE_BYTES * 4;
    assert_eq!(estimated_value_bytes(&lone), lone_estimate);
    assert!(lone_estimate > NODE_BYTES * 2);
    let wide = parse_json(&decode_json_bytes(b"[1,2,3,4,5]").unwrap()).unwrap();
    let wide_estimate = estimated_value_bytes(&wide);
    assert_eq!(wide_estimate, NODE_BYTES * 6 + slot * 8);
    assert!(wide_estimate > NODE_BYTES * 6);
    let nested = parse_json(&decode_json_bytes(br#"{"a":{"b":[1,2]}}"#).unwrap()).unwrap();
    let nested_estimate = estimated_value_bytes(&nested);
    assert_eq!(
        nested_estimate,
        NODE_BYTES
            + entry * 4
            + NODE_BYTES
            + size_of::<u32>() * 4
            + 8
            + NODE_BYTES
            + entry * 4
            + NODE_BYTES
            + size_of::<u32>() * 4
            + 8
            + NODE_BYTES
            + NODE_BYTES * 2
            + slot * 4
    );
    let text = parse_json(&decode_json_bytes(br#""abcde""#).unwrap()).unwrap();
    let point_slot = size_of::<u32>();
    let text_estimate = NODE_BYTES + point_slot * 8 + 8;
    assert_eq!(estimated_value_bytes(&text), text_estimate);
    let long = parse_json(&decode_json_bytes(br#""abcdefghi""#).unwrap()).unwrap();
    let long_estimate = NODE_BYTES + point_slot * 16 + 16;
    assert_eq!(estimated_value_bytes(&long), long_estimate);
    let object =
        parse_json(&decode_json_bytes(br#"{"a":0,"b":0,"c":0,"d":0,"e":0}"#).unwrap()).unwrap();
    let key = NODE_BYTES + size_of::<u32>() * 4 + 8;
    let object_estimate = NODE_BYTES + key * 5 + NODE_BYTES * 5 + entry * 8;
    assert_eq!(estimated_value_bytes(&object), object_estimate);
    let units = parse_json(&decode_json_bytes("\"\\ud800😀😀\"".as_bytes()).unwrap()).unwrap();
    let units_estimate = NODE_BYTES
        + size_of::<u32>() * 4
        + NODE_BYTES
        + "$utf16".len()
        + NODE_BYTES
        + NODE_BYTES * 8;
    assert_eq!(estimated_value_bytes(&units), units_estimate);
    let big = parse_json(&decode_json_bytes(b"123456789012345678901234567890").unwrap()).unwrap();
    let big_estimate = NODE_BYTES + NODE_BYTES + "$int".len() + NODE_BYTES + 30;
    assert_eq!(estimated_value_bytes(&big), big_estimate);
    let nan = parse_json(&decode_json_bytes(b"NaN").unwrap()).unwrap();
    let nan_estimate = NODE_BYTES + NODE_BYTES + "$num".len() + NODE_BYTES + 3;
    assert_eq!(estimated_value_bytes(&nan), nan_estimate);
    let infinity = parse_json(&decode_json_bytes(b"-Infinity").unwrap()).unwrap();
    let infinity_estimate = NODE_BYTES + NODE_BYTES + "$num".len() + NODE_BYTES + 9;
    assert_eq!(estimated_value_bytes(&infinity), infinity_estimate);
    let negative_zero = parse_json(&decode_json_bytes(b"-0.0").unwrap()).unwrap();
    let negative_zero_estimate = NODE_BYTES + NODE_BYTES + "$num".len() + NODE_BYTES + 2;
    assert_eq!(
        estimated_value_bytes(&negative_zero),
        negative_zero_estimate
    );
    let inline = parse_json(&decode_json_bytes(b"-0").unwrap()).unwrap();
    assert_eq!(estimated_value_bytes(&inline), NODE_BYTES);
    let i64_max = parse_json(&decode_json_bytes(b"9223372036854775807").unwrap()).unwrap();
    assert_eq!(estimated_value_bytes(&i64_max), NODE_BYTES);
    let i64_min = parse_json(&decode_json_bytes(b"-9223372036854775808").unwrap()).unwrap();
    assert_eq!(estimated_value_bytes(&i64_min), NODE_BYTES);
    let above_max = parse_json(&decode_json_bytes(b"9223372036854775808").unwrap()).unwrap();
    let above_max_estimate = NODE_BYTES + NODE_BYTES + "$int".len() + NODE_BYTES + 19;
    assert_eq!(estimated_value_bytes(&above_max), above_max_estimate);
    let below_min = parse_json(&decode_json_bytes(b"-9223372036854775809").unwrap()).unwrap();
    let below_min_estimate = NODE_BYTES + NODE_BYTES + "$int".len() + NODE_BYTES + 20;
    assert_eq!(estimated_value_bytes(&below_min), below_min_estimate);
    let u64_range = parse_json(&decode_json_bytes(b"18446744073709551615").unwrap()).unwrap();
    let u64_range_estimate = NODE_BYTES + NODE_BYTES + "$int".len() + NODE_BYTES + 20;
    assert_eq!(estimated_value_bytes(&u64_range), u64_range_estimate);
    let positive_infinity = parse_json(&decode_json_bytes(b"Infinity").unwrap()).unwrap();
    assert_eq!(
        estimated_value_bytes(&positive_infinity),
        NODE_BYTES + NODE_BYTES + "$num".len() + NODE_BYTES + 8
    );
    let overflow = parse_json(&decode_json_bytes(b"1e400").unwrap()).unwrap();
    assert_eq!(
        estimated_value_bytes(&overflow),
        NODE_BYTES + NODE_BYTES + "$num".len() + NODE_BYTES + 8
    );
    let underflow = parse_json(&decode_json_bytes(b"-1e-400").unwrap()).unwrap();
    assert_eq!(
        estimated_value_bytes(&underflow),
        NODE_BYTES + NODE_BYTES + "$num".len() + NODE_BYTES + 2
    );
    let negative_zero_exp = parse_json(&decode_json_bytes(b"-0e0").unwrap()).unwrap();
    assert_eq!(
        estimated_value_bytes(&negative_zero_exp),
        NODE_BYTES + NODE_BYTES + "$num".len() + NODE_BYTES + 2
    );
    assert_eq!(encode_value(&inline), json!(0));
    assert_eq!(encode_value(&i64_max), json!(9223372036854775807i64));
    assert_eq!(encode_value(&i64_min), json!(-9223372036854775808i64));
    assert_eq!(
        encode_value(&big),
        json!({"$int": "123456789012345678901234567890"})
    );
    let marker = parse_json(&decode_json_bytes(br#"{"$tuple":[1]}"#).unwrap()).unwrap();
    let marker_estimate = NODE_BYTES
        + NODE_BYTES
        + point_slot * 8
        + 8
        + NODE_BYTES
        + NODE_BYTES
        + slot * 4
        + entry * 4
        + NODE_BYTES
        + "$object".len();
    assert_eq!(estimated_value_bytes(&marker), marker_estimate);
    let encoded_marker = encode_value(&marker);
    assert!(encoded_marker.get("$object").is_some());
    let dict = parse_json(&decode_json_bytes(br#"{"\ud800":0}"#).unwrap()).unwrap();
    let dict_key = size_of::<u32>() * 4 + NODE_BYTES + "$utf16".len() + NODE_BYTES + NODE_BYTES * 4;
    let dict_estimate = NODE_BYTES
        + NODE_BYTES
        + dict_key
        + NODE_BYTES
        + entry * 4
        + NODE_BYTES
        + "$dict".len()
        + NODE_BYTES
        + NODE_BYTES
        + NODE_BYTES * 3;
    assert_eq!(estimated_value_bytes(&dict), dict_estimate);
    assert!(encode_value(&dict).get("$dict").is_some());
    let two_dict = parse_json(&decode_json_bytes(br#"{"\ud800":0,"\udc00":1}"#).unwrap()).unwrap();
    let two_dict_estimate = NODE_BYTES
        + 2 * (NODE_BYTES + dict_key + NODE_BYTES)
        + entry * 4
        + NODE_BYTES
        + "$dict".len()
        + NODE_BYTES
        + NODE_BYTES * 2
        + NODE_BYTES * 6;
    assert_eq!(estimated_value_bytes(&two_dict), two_dict_estimate);
    let marker_pair_estimate = NODE_BYTES
        + (NODE_BYTES + point_slot * 8 + 8 + NODE_BYTES)
        + (NODE_BYTES + point_slot * 8 + 8 + NODE_BYTES)
        + entry * 4
        + NODE_BYTES
        + "$object".len();
    let marker_pair =
        parse_json(&decode_json_bytes(br#"{"attrs":0,"$object":0}"#).unwrap()).unwrap();
    assert_eq!(estimated_value_bytes(&marker_pair), marker_pair_estimate);
    let repr_pair = parse_json(&decode_json_bytes(br#"{"text":0,"$repr":0}"#).unwrap()).unwrap();
    let repr_pair_estimate = NODE_BYTES
        + (NODE_BYTES + size_of::<u32>() * 4 + 8 + NODE_BYTES)
        + (NODE_BYTES + point_slot * 8 + 8 + NODE_BYTES)
        + entry * 4
        + NODE_BYTES
        + "$object".len();
    assert_eq!(estimated_value_bytes(&repr_pair), repr_pair_estimate);
    let plain_pair = parse_json(&decode_json_bytes(br#"{"a":0,"b":0}"#).unwrap()).unwrap();
    let plain_pair_estimate =
        NODE_BYTES + 2 * (NODE_BYTES + size_of::<u32>() * 4 + 8 + NODE_BYTES) + entry * 4;
    assert_eq!(estimated_value_bytes(&plain_pair), plain_pair_estimate);
    let late_dict = parse_json(&decode_json_bytes(br#"{"a":0,"\ud800":0}"#).unwrap()).unwrap();
    let late_dict_estimate = NODE_BYTES
        + (NODE_BYTES + size_of::<u32>() * 4 + 8 + NODE_BYTES)
        + (NODE_BYTES + dict_key + NODE_BYTES)
        + entry * 4
        + NODE_BYTES
        + "$dict".len()
        + NODE_BYTES
        + NODE_BYTES * 2
        + NODE_BYTES * 6;
    assert_eq!(estimated_value_bytes(&late_dict), late_dict_estimate);
    let nested_marker = parse_json(&decode_json_bytes(b"[{\"$tuple\":[1]}]").unwrap()).unwrap();
    let nested_marker_estimate = NODE_BYTES + marker_estimate + slot * 4;
    assert_eq!(
        estimated_value_bytes(&nested_marker),
        nested_marker_estimate
    );
    for (raw, estimate) in [
        (br#""\ud800""#.as_slice(), lone_estimate),
        (b"[1,2,3,4,5]".as_slice(), wide_estimate),
        (br#"{"a":{"b":[1,2]}}"#.as_slice(), nested_estimate),
        (br#""abcde""#.as_slice(), text_estimate),
        (br#""abcdefghi""#.as_slice(), long_estimate),
        (
            br#"{"a":0,"b":0,"c":0,"d":0,"e":0}"#.as_slice(),
            object_estimate,
        ),
        ("\"\\ud800😀😀\"".as_bytes(), units_estimate),
        (b"123456789012345678901234567890".as_slice(), big_estimate),
        (b"NaN".as_slice(), nan_estimate),
        (b"-Infinity".as_slice(), infinity_estimate),
        (b"-0.0".as_slice(), negative_zero_estimate),
        (b"9223372036854775807".as_slice(), NODE_BYTES),
        (b"-9223372036854775808".as_slice(), NODE_BYTES),
        (b"9223372036854775808".as_slice(), above_max_estimate),
        (b"-9223372036854775809".as_slice(), below_min_estimate),
        (b"18446744073709551615".as_slice(), u64_range_estimate),
        (
            b"Infinity".as_slice(),
            NODE_BYTES + NODE_BYTES + "$num".len() + NODE_BYTES + 8,
        ),
        (
            b"1e400".as_slice(),
            NODE_BYTES + NODE_BYTES + "$num".len() + NODE_BYTES + 8,
        ),
        (
            b"-1e-400".as_slice(),
            NODE_BYTES + NODE_BYTES + "$num".len() + NODE_BYTES + 2,
        ),
        (
            b"-0e0".as_slice(),
            NODE_BYTES + NODE_BYTES + "$num".len() + NODE_BYTES + 2,
        ),
        (br#"{"$tuple":[1]}"#.as_slice(), marker_estimate),
        (br#"{"\ud800":0}"#.as_slice(), dict_estimate),
        (br#"{"\ud800":0,"\udc00":1}"#.as_slice(), two_dict_estimate),
        (
            br#"{"attrs":0,"$object":0}"#.as_slice(),
            marker_pair_estimate,
        ),
        (br#"{"text":0,"$repr":0}"#.as_slice(), repr_pair_estimate),
        (br#"{"a":0,"b":0}"#.as_slice(), plain_pair_estimate),
        (br#"{"a":0,"\ud800":0}"#.as_slice(), late_dict_estimate),
        (b"[{\"$tuple\":[1]}]".as_slice(), nested_marker_estimate),
    ] {
        let chars = decode_json_bytes(raw).unwrap();
        assert!(parse_json_bounded(&chars, estimate).is_ok());
        assert_eq!(
            parse_json_bounded(&chars, estimate - 1).unwrap_err(),
            ParseFailure::ExpansionLimit
        );
    }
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
fn string_capacity_matches_the_estimate_growth() {
    for raw in [
        "\"\"",
        "\"a\"",
        "\"abcdefgh\"",
        "\"abcdefghi\"",
        "\"abcdefghijklmnop\"",
        "\"abcdefghijklmnopq\"",
        "\"café\"",
    ] {
        let parsed = parse_json(&decode_json_bytes(raw.as_bytes()).unwrap()).unwrap();
        let serde_json::Value::String(text) = encode_value(&parsed) else {
            panic!("expected a plain string for {raw}");
        };
        let len = raw.len() - 2;
        assert_eq!(text.capacity(), text_bytes(len), "{raw}");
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

#[test]
fn byte_parser_accepts_utf8_utf16_and_utf32_like_the_decoder() {
    let plain = br#"{"a":[1,"x"]}"#;
    let expected = encode_value(&parse_json_bytes(plain).unwrap());
    let mut utf8_bom = vec![0xEF, 0xBB, 0xBF];
    utf8_bom.extend_from_slice(plain);
    assert_eq!(
        encode_value(&parse_json_bytes(&utf8_bom).unwrap()),
        expected
    );

    let utf16_le: Vec<u8> = plain
        .iter()
        .flat_map(|&b| u16::from(b).to_le_bytes())
        .collect();
    let mut utf16_bom = vec![0xFF, 0xFE];
    utf16_bom.extend_from_slice(&utf16_le);
    assert_eq!(
        encode_value(&parse_json_bytes(&utf16_bom).unwrap()),
        expected
    );
    assert_eq!(
        encode_value(&parse_json_bytes(&utf16_le).unwrap()),
        expected
    );

    let utf32_be: Vec<u8> = plain
        .iter()
        .flat_map(|&b| u32::from(b).to_be_bytes())
        .collect();
    let mut utf32_bom = vec![0x00, 0x00, 0xFE, 0xFF];
    utf32_bom.extend_from_slice(&utf32_be);
    assert_eq!(
        encode_value(&parse_json_bytes(&utf32_bom).unwrap()),
        expected
    );
    assert_eq!(
        encode_value(&parse_json_bytes(&utf32_be).unwrap()),
        expected
    );

    let utf16_be: Vec<u8> = plain
        .iter()
        .flat_map(|&b| u16::from(b).to_be_bytes())
        .collect();
    assert_eq!(
        encode_value(&parse_json_bytes(&utf16_be).unwrap()),
        expected
    );

    let utf32_le: Vec<u8> = plain
        .iter()
        .flat_map(|&b| u32::from(b).to_le_bytes())
        .collect();
    assert_eq!(
        encode_value(&parse_json_bytes(&utf32_le).unwrap()),
        expected
    );
}

#[test]
fn byte_parser_handles_multibyte_utf8_text() {
    let raw = "{\"caf\u{e9}\":\"\u{4e2d}\u{6587} \\ud83d\\ude00\"}";
    let bytes = parse_json_bytes(raw.as_bytes()).unwrap();
    let chars = decode_json_bytes(raw.as_bytes()).unwrap();
    let sliced = parse_json(&chars).unwrap();
    assert_eq!(encode_value(&bytes), encode_value(&sliced));
}

#[test]
fn byte_parser_rejects_invalid_utf8_and_matches_the_slice_parser() {
    assert!(parse_json_bytes(&[0x22, 0xFF, 0x22]).is_none());
    assert_eq!(
        parse_json_bytes_bounded(&[0xC3, 0x28], 1024).unwrap_err(),
        ParseFailure::Invalid
    );
    for raw in [
        br#"0"#.as_slice(),
        br#"-Infinity"#,
        br#"1.5"#,
        br#"true"#,
        br#"null"#,
        br#""\ud800""#,
        br#"{"a":0,"a":1}"#,
        br#"{"a":["bb",true]}"#,
    ] {
        let bytes = parse_json_bytes(raw).unwrap();
        let chars = decode_json_bytes(raw).unwrap();
        let sliced = parse_json(&chars).unwrap();
        assert_eq!(encode_value(&bytes), encode_value(&sliced));
        assert!(parse_json_bytes_bounded(raw, 1 << 20).is_ok());
        assert_eq!(
            parse_json_bytes_bounded(raw, 1).unwrap_err(),
            ParseFailure::ExpansionLimit
        );
        assert_eq!(
            parse_json_bounded(&chars, 1).unwrap_err(),
            ParseFailure::ExpansionLimit
        );
    }
}
