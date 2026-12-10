//! Lookups over the generated Unicode 16.0.0 tables.

use crate::unicode_tables::{BIDI_CONTROL, CONTROL, FORMAT, VARIATION_SELECTOR, WHITESPACE};

/// Binary search a sorted table of inclusive, non-overlapping ranges.
fn in_ranges(table: &[(u32, u32)], cp: u32) -> bool {
    table
        .binary_search_by(|&(start, end)| {
            if end < cp {
                core::cmp::Ordering::Less
            } else if start > cp {
                core::cmp::Ordering::Greater
            } else {
                core::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

/// Same as Python's `str.isspace()`; these are the code points `str.strip()` removes.
pub(crate) fn is_whitespace(cp: u32) -> bool {
    in_ranges(WHITESPACE, cp)
}

/// General_Category Cc.
pub(crate) fn is_control(cp: u32) -> bool {
    in_ranges(CONTROL, cp)
}

/// General_Category Cf.
pub(crate) fn is_format(cp: u32) -> bool {
    in_ranges(FORMAT, cp)
}

pub(crate) fn is_bidi_control(cp: u32) -> bool {
    in_ranges(BIDI_CONTROL, cp)
}

pub(crate) fn is_variation_selector(cp: u32) -> bool {
    in_ranges(VARIATION_SELECTOR, cp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unicode_tables::UNICODE_VERSION;

    const TABLES: [&[(u32, u32)]; 5] = [
        WHITESPACE,
        CONTROL,
        FORMAT,
        BIDI_CONTROL,
        VARIATION_SELECTOR,
    ];

    #[test]
    fn tables_are_sorted_non_overlapping_and_in_range() {
        for table in TABLES {
            assert!(!table.is_empty());
            for &(start, end) in table {
                assert!(start <= end && end <= 0x10FFFF);
            }
            for pair in table.windows(2) {
                assert!(pair[0].1 < pair[1].0, "{pair:?}");
            }
        }
    }

    #[test]
    fn tables_and_nfc_crate_share_unicode_version() {
        assert_eq!(UNICODE_VERSION, (16, 0, 0));
        assert_eq!(unicode_normalization::UNICODE_VERSION, UNICODE_VERSION);
    }

    #[test]
    fn lookups_hit_range_edges() {
        assert!(is_whitespace(0x09) && is_whitespace(0x0D) && is_whitespace(0x20));
        assert!(is_whitespace(0x3000) && !is_whitespace(0x200B));
        assert!(is_control(0x00) && is_control(0x9F) && !is_control(0xA0));
        assert!(is_format(0x200B) && is_format(0x200D) && !is_format(0x0E01));
        assert!(is_bidi_control(0x061C) && is_bidi_control(0x2069) && !is_bidi_control(0x206A));
        assert!(is_variation_selector(0xFE0F) && is_variation_selector(0xE01EF));
        assert!(!is_variation_selector(0x180E));
        assert!(!is_whitespace(0x10FFFF) && !is_whitespace(0x110000));
    }
}
