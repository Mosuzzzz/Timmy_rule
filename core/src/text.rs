//! Input validation and normalization, matching the prototype's
//! `thai_ai/validation.py` and `thai_ai/normalization.py` at `ec0c0cc`.
//!
//! All positions are code-point offsets into the slice they describe.

use core::fmt;

use unicode_normalization::UnicodeNormalization;

use crate::unicode;

/// Why a code point was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InvalidReason {
    /// U+D800..=U+DFFF.
    Surrogate,
    /// General_Category Cc other than TAB, LF and CR.
    DisallowedControl,
    /// A bidi control character.
    BidiControl,
    /// A value above U+10FFFF. Python strings cannot hold one, so the prototype
    /// has no equivalent; it only guards callers that pass raw `u32` values.
    NotACodePoint,
}

impl InvalidReason {
    /// The prototype's reason string.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Surrogate => "surrogate",
            Self::DisallowedControl => "disallowed_control",
            Self::BidiControl => "bidi_control",
            Self::NotACodePoint => "not_a_code_point",
        }
    }
}

/// The first invalid code point in the input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InvalidInput {
    pub reason: InvalidReason,
    /// Code-point offset into the raw input.
    pub offset: usize,
    pub code_point: u32,
}

impl fmt::Display for InvalidInput {
    /// Same text as the prototype's `ValueError` message.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} at code-point offset {} (U+{:04X})",
            self.reason.as_str(),
            self.offset,
            self.code_point
        )
    }
}

impl std::error::Error for InvalidInput {}

const TAB: u32 = 0x09;
const LF: u32 = 0x0A;
const CR: u32 = 0x0D;

/// Check one code point in the prototype's order and convert it to `char`.
fn check(offset: usize, cp: u32) -> Result<char, InvalidInput> {
    let reason = if (0xD800..=0xDFFF).contains(&cp) {
        InvalidReason::Surrogate
    } else if cp > 0x10FFFF {
        InvalidReason::NotACodePoint
    } else if unicode::is_control(cp) && cp != TAB && cp != LF && cp != CR {
        InvalidReason::DisallowedControl
    } else if unicode::is_bidi_control(cp) {
        InvalidReason::BidiControl
    } else {
        // Surrogates and values above U+10FFFF were rejected above, so this is
        // always `Some`; the fallback keeps the function panic-free regardless.
        return char::from_u32(cp).ok_or(InvalidInput {
            reason: InvalidReason::NotACodePoint,
            offset,
            code_point: cp,
        });
    };
    Err(InvalidInput {
        reason,
        offset,
        code_point: cp,
    })
}

/// Reject the input at its first invalid code point.
pub fn validate(cps: &[u32]) -> Result<(), InvalidInput> {
    for (offset, &cp) in cps.iter().enumerate() {
        check(offset, cp)?;
    }
    Ok(())
}

/// The shape of the input after stripping, before NFC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextKind {
    /// Nothing left after stripping whitespace.
    Empty,
    /// Only whitespace, Cf and variation selectors.
    FormatOnly,
    Content,
}

impl TextKind {
    /// The prototype's kind string.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::FormatOnly => "format_only",
            Self::Content => "content",
        }
    }
}

/// Validated input, stripped like Python `str.strip()` and then NFC-normalized.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Normalized {
    /// NFC of the stripped input, as code points.
    pub text: Vec<u32>,
    pub kind: TextKind,
}

/// Half-open bounds of `cps` without leading and trailing whitespace;
/// always `start <= end <= cps.len()`.
fn strip_bounds(cps: &[u32]) -> (usize, usize) {
    let start = cps
        .iter()
        .position(|&cp| !unicode::is_whitespace(cp))
        .unwrap_or(cps.len());
    let end = cps
        .iter()
        .rposition(|&cp| !unicode::is_whitespace(cp))
        .map_or(start, |i| i + 1);
    (start, end)
}

/// Remove leading and trailing whitespace exactly as Python `str.strip()` does.
pub fn strip(cps: &[u32]) -> &[u32] {
    let (start, end) = strip_bounds(cps);
    &cps[start..end]
}

fn is_format_only_char(cp: u32) -> bool {
    unicode::is_whitespace(cp) || unicode::is_format(cp) || unicode::is_variation_selector(cp)
}

/// Validate, strip, classify, then NFC-normalize.
pub fn normalize(cps: &[u32]) -> Result<Normalized, InvalidInput> {
    let chars = cps
        .iter()
        .enumerate()
        .map(|(offset, &cp)| check(offset, cp))
        .collect::<Result<Vec<char>, InvalidInput>>()?;
    let (start, end) = strip_bounds(cps);
    let trimmed = &cps[start..end];
    let kind = if trimmed.is_empty() {
        TextKind::Empty
    } else if trimmed.iter().all(|&cp| is_format_only_char(cp)) {
        TextKind::FormatOnly
    } else {
        TextKind::Content
    };
    // `chars` has one entry per code point, so the same bounds apply.
    let text = chars[start..end]
        .iter()
        .copied()
        .nfc()
        .map(u32::from)
        .collect();
    Ok(Normalized { text, kind })
}

/// Code points of a Rust string, for callers that start from `&str`.
pub fn code_points(text: &str) -> Vec<u32> {
    text.chars().map(u32::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cps(s: &str) -> Vec<u32> {
        code_points(s)
    }

    fn norm(s: &str) -> Normalized {
        match normalize(&cps(s)) {
            Ok(n) => n,
            Err(e) => panic!("unexpected error for {s:?}: {e}"),
        }
    }

    #[test]
    fn validate_accepts_thai_and_allowed_controls() {
        assert_eq!(validate(&cps("สวัสดีครับ\t\n\r")), Ok(()));
        assert_eq!(validate(&[]), Ok(()));
    }

    #[test]
    fn validate_reports_first_error_with_prototype_message() {
        let err = validate(&[0x0E01, 0xD800, 0x00]).unwrap_err();
        assert_eq!(err.reason, InvalidReason::Surrogate);
        assert_eq!(err.offset, 1);
        assert_eq!(err.to_string(), "surrogate at code-point offset 1 (U+D800)");

        let err = validate(&cps("ก\u{0}")).unwrap_err();
        assert_eq!(
            err.to_string(),
            "disallowed_control at code-point offset 1 (U+0000)"
        );

        let err = validate(&cps("ab\u{202E}")).unwrap_err();
        assert_eq!(
            err.to_string(),
            "bidi_control at code-point offset 2 (U+202E)"
        );

        let err = validate(&[0x110000]).unwrap_err();
        assert_eq!(
            err.to_string(),
            "not_a_code_point at code-point offset 0 (U+110000)"
        );
    }

    #[test]
    fn strip_matches_python_strip() {
        assert_eq!(
            strip(&cps(" \u{3000}สวัสดี ครับ\u{85}\n")),
            &cps("สวัสดี ครับ")[..]
        );
        assert_eq!(strip(&cps("   ")), &[] as &[u32]);
        // U+200B ZERO WIDTH SPACE is Cf, not whitespace: str.strip() keeps it.
        assert_eq!(strip(&cps("\u{200B} a")), &cps("\u{200B} a")[..]);
    }

    #[test]
    fn kinds() {
        assert_eq!(norm("").kind, TextKind::Empty);
        assert_eq!(norm(" \t\n").kind, TextKind::Empty);
        assert_eq!(norm("\u{200B}\u{FE0F} \u{200D}").kind, TextKind::FormatOnly);
        assert_eq!(norm(" สวัสดี ").kind, TextKind::Content);
        assert_eq!(norm("\u{200B}").text, vec![0x200B]);
    }

    #[test]
    fn nfc_after_strip() {
        let n = norm("  e\u{0301}\u{212B} ");
        assert_eq!(n.text, cps("\u{E9}\u{C5}"));
        assert_eq!(n.kind, TextKind::Content);
        assert_eq!(norm(" สวัสดีครับ\n").text, cps("สวัสดีครับ"));
    }

    #[test]
    fn normalize_rejects_invalid_input() {
        let err = normalize(&[0x20, 0xDFFF]).unwrap_err();
        assert_eq!(err.reason, InvalidReason::Surrogate);
        assert_eq!(err.offset, 1);
    }
}
