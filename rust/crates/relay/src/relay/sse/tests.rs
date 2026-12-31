use proptest::prelude::*;

use super::pop_event;

fn marker_biased_byte() -> impl Strategy<Value = u8> {
    prop_oneof![
        3 => Just(b'\r'),
        3 => Just(b'\n'),
        4 => any::<u8>(),
    ]
}

fn reference_boundary(buffer: &[u8], start: usize) -> Option<usize> {
    let markers: [&[u8]; 3] = [b"\n\n", b"\r\n\r\n", b"\r\r"];
    let mut best: Option<usize> = None;
    for marker in markers {
        let mut index = start;
        while index + marker.len() <= buffer.len() {
            if &buffer[index..index + marker.len()] == marker {
                let boundary = index + marker.len();
                best = Some(best.map_or(boundary, |current| current.min(boundary)));
                break;
            }
            index += 1;
        }
    }
    best
}

proptest! {
    #[test]
    fn frame_boundary_matches_a_reference_scan(
        buffer in prop::collection::vec(marker_biased_byte(), 0..96),
        start in any::<prop::sample::Index>(),
    ) {
        let start = start.index(buffer.len().max(1)).min(buffer.len());
        let found = pop_event(&buffer, start).ok().unwrap();
        prop_assert_eq!(found, reference_boundary(&buffer, start));
    }

    #[test]
    fn frame_boundary_never_exceeds_the_buffer(buffer in prop::collection::vec(marker_biased_byte(), 0..96)) {
        if let Some(boundary) = pop_event(&buffer, 0).ok().unwrap() {
            prop_assert!(boundary <= buffer.len());
            let tail = &buffer[..boundary];
            prop_assert!(
                tail.ends_with(b"\n\n") || tail.ends_with(b"\r\n\r\n") || tail.ends_with(b"\r\r")
            );
        }
    }
}

#[test]
fn frame_boundary_reports_the_buffer_budget_when_no_marker_exists() {
    let _guard = crate::relay::settings::CONFIGURE_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut source = std::collections::HashMap::new();
    source.insert(
        openai_responses_proxy_rust_runtime::config::environment_key("sse_buffer_max_bytes"),
        "4096".to_string(),
    );
    crate::relay::settings::configure(source);
    let buffer = vec![b'a'; 4097];
    assert!(pop_event(&buffer, 0).is_err());
    crate::relay::settings::configure(std::collections::HashMap::new());
}
