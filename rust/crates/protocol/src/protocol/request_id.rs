//! Request-id search over encoded strings; value views come from the replay module.

pub(super) use crate::replay::values::{DictRef, as_dict, string_points};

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
