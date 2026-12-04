//! Windows' virtual desktops as Explorer records them in the registry: the
//! desktops' ids, 16 bytes each, and the current one's id. Reading them
//! needs no undocumented interface, whose layout changes between builds.

/// A desktop's id, as the registry stores a GUID.
pub type Id = [u8; 16];

/// The ids in `blob`, in Task View's order. A trailing partial id is
/// ignored.
#[must_use]
pub fn ids(blob: &[u8]) -> Vec<Id> {
    blob.chunks_exact(16)
        .filter_map(|chunk| Id::try_from(chunk).ok())
        .collect()
}

/// The current desktop's place among `ids`.
#[must_use]
pub fn current(ids: &[Id], current: &[u8]) -> Option<usize> {
    let current = Id::try_from(current).ok()?;
    ids.iter().position(|id| *id == current)
}

/// The registry key name of a GUID stored as 16 bytes: the first three
/// fields are little-endian, `{01234567-89AB-CDEF-0123-456789ABCDEF}`.
#[must_use]
pub fn key_name(id: &Id) -> String {
    let data1 = u32::from_le_bytes([id[0], id[1], id[2], id[3]]);
    let data2 = u16::from_le_bytes([id[4], id[5]]);
    let data3 = u16::from_le_bytes([id[6], id[7]]);
    let tail: String = id[10..].iter().map(|byte| format!("{byte:02X}")).collect();
    format!(
        "{{{data1:08X}-{data2:04X}-{data3:04X}-{:02X}{:02X}-{tail}}}",
        id[8], id[9]
    )
}

/// The name Task View shows: the one the user gave, or "Desktop N".
#[must_use]
pub fn name(given: Option<&str>, index: usize) -> String {
    match given.map(str::trim) {
        Some(given) if !given.is_empty() => given.to_owned(),
        _ => format!("Desktop {}", index + 1),
    }
}

/// How to go from desktop `from` to `to` with Ctrl+Win+Arrow: right or
/// left, and how many times.
#[must_use]
pub const fn moves(from: usize, to: usize) -> (bool, usize) {
    if to >= from {
        (true, to - from)
    } else {
        (false, from - to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(seed: u8) -> Id {
        std::array::from_fn(|index| seed.wrapping_add(index as u8))
    }

    #[test]
    fn ids_come_sixteen_bytes_at_a_time() {
        let mut blob = Vec::new();
        for seed in [1, 40, 90] {
            blob.extend_from_slice(&id(seed));
        }
        blob.extend_from_slice(&[7, 7, 7]);
        let found = ids(&blob);
        assert_eq!(found, [id(1), id(40), id(90)]);
        assert_eq!(current(&found, &id(40)), Some(1));
        assert_eq!(current(&found, &id(200)), None);
        assert_eq!(current(&found, &[1, 2, 3]), None);
        assert!(ids(&[]).is_empty());
    }

    #[test]
    fn key_names_follow_the_guid_layout() {
        let id: Id = [
            0x67, 0x45, 0x23, 0x01, 0xAB, 0x89, 0xEF, 0xCD, 0x01, 0x23, 0x45, 0x67, 0x89, 0xAB,
            0xCD, 0xEF,
        ];
        assert_eq!(key_name(&id), "{01234567-89AB-CDEF-0123-456789ABCDEF}");
    }

    #[test]
    fn names_fall_back_to_their_number() {
        assert_eq!(name(Some("Work"), 0), "Work");
        assert_eq!(name(Some("  "), 1), "Desktop 2");
        assert_eq!(name(None, 2), "Desktop 3");
    }

    #[test]
    fn moves_go_the_short_way() {
        assert_eq!(moves(0, 2), (true, 2));
        assert_eq!(moves(3, 1), (false, 2));
        assert_eq!(moves(1, 1), (true, 0));
    }
}
