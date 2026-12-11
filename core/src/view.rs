//! The matching view for layers 2–3 (docs/SPEC.md, "มุมมองสำหรับจับคู่").
//!
//! The normalized text is transformed only for matching; every view code
//! point remembers the range of the normalized text it came from, so
//! evidence spans always point back into the normalized text.

use crate::candidates::Span;

const LAUGH: u32 = '5' as u32;
const PLUS: u32 = '+' as u32;
/// Three or more of the same code point collapse to one.
const REPEAT_RUN: usize = 3;

/// Transformed text and, for each code point, its source range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct View {
    pub(crate) text: Vec<u32>,
    source: Vec<Span>,
}

impl View {
    /// The normalized-text range behind view range `[start, end)`.
    pub(crate) fn source_span(&self, (start, end): Span) -> Span {
        match (
            self.source.get(start),
            end.checked_sub(1).and_then(|e| self.source.get(e)),
        ) {
            (Some(first), Some(last)) if start < end => (first.0, last.1),
            // An empty range maps to the point before `start`.
            _ => {
                let at = self
                    .source
                    .get(start)
                    .map(|s| s.0)
                    .or_else(|| self.source.last().map(|s| s.1))
                    .unwrap_or(0);
                (at, at)
            }
        }
    }
}

fn is_digit(cp: u32) -> bool {
    // ASCII and Thai digits keep their repeats: 1000, ๑๐๐.
    matches!(cp, 0x30..=0x39 | 0x0E50..=0x0E59)
}

fn lower(cp: u32) -> u32 {
    // Latin A–Z only, so nothing else changes length or meaning.
    if (0x41..=0x5A).contains(&cp) {
        cp + 0x20
    } else {
        cp
    }
}

/// Lowercase A–Z, laughter (`555`, `55555+`) as the unit `555`, and runs of
/// three or more of the same non-digit code point as one.
pub(crate) fn view(text: &[u32]) -> View {
    let mut out = View {
        text: Vec::with_capacity(text.len()),
        source: Vec::with_capacity(text.len()),
    };
    let mut i = 0;
    while i < text.len() {
        let cp = lower(text[i]);
        let mut end = i + 1;
        while end < text.len() && lower(text[end]) == cp {
            end += 1;
        }
        if cp == LAUGH && end - i >= REPEAT_RUN {
            while end < text.len() && text[end] == PLUS {
                end += 1;
            }
            for _ in 0..REPEAT_RUN {
                out.text.push(LAUGH);
                out.source.push((i, end));
            }
        } else if end - i >= REPEAT_RUN && !is_digit(cp) {
            out.text.push(cp);
            out.source.push((i, end));
        } else {
            for at in i..end {
                out.text.push(cp);
                out.source.push((at, at + 1));
            }
        }
        i = end;
    }
    out
}

/// Length of `clause` once trailing endings (and the spaces between them)
/// are cut, keeping at least one code point. Longest ending first.
pub(crate) fn without_endings(clause: &[u32], endings: &[Vec<u32>]) -> usize {
    let mut len = clause.len();
    loop {
        let rest = &clause[..len];
        let cut = endings
            .iter()
            .filter(|e| !e.is_empty() && e.len() < rest.len() && rest.ends_with(e))
            .map(Vec::len)
            .max();
        match cut {
            Some(n) => {
                len -= n;
                while len > 1 && clause[len - 1] == 0x20 {
                    len -= 1;
                }
            }
            None => return len,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::code_points;

    fn s(text: &str) -> Vec<u32> {
        code_points(text)
    }

    fn shown(text: &str) -> String {
        view(&s(text))
            .text
            .iter()
            .filter_map(|&c| char::from_u32(c))
            .collect()
    }

    #[test]
    fn transforms() {
        assert_eq!(shown("ค้าบบบ"), "ค้าบ");
        assert_eq!(shown("hiii"), "hi");
        assert_eq!(shown("Hi THX"), "hi thx");
        assert_eq!(shown("ค่าา"), "ค่าา", "two of a kind stay");
        assert_eq!(shown("1000 ๑๐๐๐"), "1000 ๑๐๐๐");
        assert_eq!(shown("55"), "55");
        assert_eq!(shown("555"), "555");
        assert_eq!(shown("5555555+++"), "555");
        assert_eq!(shown("ฮ่าๆๆๆ"), "ฮ่าๆ");
        assert_eq!(shown("ÄÄÄ"), "Ä", "non-ASCII letters keep their case");
    }

    #[test]
    fn spans_map_back() {
        let v = view(&s("สวัสดีค้าบบบ 5555+"));
        // "สวัสดี" is view [0,6) and source [0,6); "ค้าบ" covers the whole run.
        assert_eq!(v.source_span((0, 6)), (0, 6));
        assert_eq!(v.source_span((6, 10)), (6, 12));
        assert_eq!(v.source_span((11, 14)), (13, 18));
        assert_eq!(v.source_span((3, 3)), (3, 3));
        assert_eq!(v.source_span((14, 14)), (18, 18));
    }

    #[test]
    fn endings_are_cut_from_the_end_only() {
        let endings = vec![s("ครับ"), s("นะ"), s("ผม"), s("นะครับ")];
        let cut = |t: &str| {
            let c = s(t);
            c[..without_endings(&c, &endings)]
                .iter()
                .filter_map(|&x| char::from_u32(x))
                .collect::<String>()
        };
        assert_eq!(cut("ขอบคุณนะครับ"), "ขอบคุณ");
        assert_eq!(cut("หวัดดีครับผม"), "หวัดดี");
        assert_eq!(cut("ขอบคุณ นะ ครับ"), "ขอบคุณ");
        assert_eq!(cut("ครับ"), "ครับ", "keeps at least one code point");
        assert_eq!(cut("ครับครับ"), "ครับ");
        assert_eq!(cut("นะครับผม"), "นะ");
        assert_eq!(cut("ครับผมไป"), "ครับผมไป");
    }
}
