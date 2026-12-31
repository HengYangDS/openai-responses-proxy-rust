use proptest::prelude::*;

use super::pop_event;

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
        buffer in prop::collection::vec(any::<u8>(), 0..128),
        start in any::<prop::sample::Index>(),
    ) {
        let start = start.index(buffer.len().max(1)).min(buffer.len());
        let found = pop_event(&buffer, start).ok().unwrap();
        prop_assert_eq!(found, reference_boundary(&buffer, start));
    }

    #[test]
    fn frame_boundary_never_exceeds_the_buffer(buffer in prop::collection::vec(any::<u8>(), 0..128)) {
        if let Some(boundary) = pop_event(&buffer, 0).ok().unwrap() {
            prop_assert!(boundary <= buffer.len());
            let tail = &buffer[..boundary];
            prop_assert!(
                tail.ends_with(b"\n\n") || tail.ends_with(b"\r\n\r\n") || tail.ends_with(b"\r\r")
            );
        }
    }
}
