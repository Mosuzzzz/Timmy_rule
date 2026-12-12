//! Context patterns (the prototype's `thai_ai/guards.py` at `ec0c0cc`,
//! now loaded from `rules/th.json`).
//!
//! Each pattern must match an entire clause; capture group 1 is the evidence
//! span and the rest of the clause sets its scope. Regex is used only here,
//! never for rule phrases, and every span is returned in code points.

use regex::Regex;

use crate::candidates::Span;

/// Who or what the evidence in a clause is directed at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scope {
    /// Said directly to the bot; the only scope that passes the guard.
    Direct,
    Negated,
    Reported,
    OtherRecipient,
    SpecificRequest,
}

impl Scope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::Negated => "negated",
            Self::Reported => "reported",
            Self::OtherRecipient => "other_recipient",
            Self::SpecificRequest => "specific_request",
        }
    }

    pub const ALL: [Scope; 5] = [
        Self::Direct,
        Self::Negated,
        Self::Reported,
        Self::OtherRecipient,
        Self::SpecificRequest,
    ];

    /// The scope named `name`, as `as_str` spells it.
    pub fn from_name(name: &str) -> Option<Scope> {
        Self::ALL.into_iter().find(|s| s.as_str() == name)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ContextPattern {
    pub(crate) scope: Scope,
    /// Anchored with `\A(?:...)\z`, the equivalent of Python `re.fullmatch`.
    regex: Regex,
}

pub(crate) fn compile(scope: Scope, pattern: &str) -> Result<ContextPattern, regex::Error> {
    Ok(ContextPattern {
        scope,
        regex: Regex::new(&format!(r"\A(?:{pattern})\z"))?,
    })
}

impl ContextPattern {
    /// Whether every match fills capture group 1, the evidence span. All
    /// groups must take part in every match: `ไม่ต้อง(x)|อย่าx` or `(x)?` could
    /// match with no evidence, and the sentence would pass unguarded.
    pub(crate) fn has_evidence_group(&self) -> bool {
        let groups = self.regex.captures_len();
        groups >= 2 && self.regex.static_captures_len() == Some(groups)
    }
}

/// Evidence span (relative to the clause) and scope of the first pattern that
/// matches the whole clause.
pub(crate) fn contextual_evidence(
    patterns: &[ContextPattern],
    clause: &[u32],
) -> Option<(Span, Scope)> {
    if patterns.is_empty() {
        return None;
    }
    // Input is validated, so every value is a scalar; U+FFFD keeps the
    // conversion one-to-one and panic-free regardless.
    let text: String = clause
        .iter()
        .map(|&cp| char::from_u32(cp).unwrap_or('\u{FFFD}'))
        .collect();
    for pattern in patterns {
        if let Some(found) = pattern.regex.captures(&text) {
            // The loader requires group 1 in every match. Were it missing,
            // the whole clause is the evidence, so the guard still holds.
            let Some(group) = found.get(1) else {
                return Some(((0, clause.len()), pattern.scope));
            };
            let start = text[..group.start()].chars().count();
            let end = start + group.as_str().chars().count();
            return Some(((start, end), pattern.scope));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::code_points;

    const PATTERNS: [(Scope, &str); 6] = [
        (Scope::Negated, r"(?:แต่ยัง)?ไม่ต้อง(ช่วย)(?:ครับ)?"),
        (Scope::Negated, r"ไม่ได้(ขอบคุณครับ)"),
        (Scope::Reported, r"เขาบอกว่า(สวัสดี)"),
        (Scope::Reported, r"เขาพูดว่า “([^”\r\n]+)”"),
        (Scope::OtherRecipient, r"กรุณา(ทักทาย)เพื่อนให้หน่อย"),
        (Scope::SpecificRequest, r"(ช่วย)บอกสูตร[^\r\n]+"),
    ];

    fn evidence(s: &str) -> Option<(Span, Scope)> {
        let patterns: Vec<_> = PATTERNS
            .iter()
            .map(|&(scope, p)| compile(scope, p).expect("test pattern compiles"))
            .collect();
        contextual_evidence(&patterns, &code_points(s))
    }

    #[test]
    fn scope_names_round_trip() {
        for scope in Scope::ALL {
            assert_eq!(Scope::from_name(scope.as_str()), Some(scope));
        }
        assert_eq!(Scope::from_name("Direct"), None);
    }

    #[test]
    fn spans_are_code_points_and_match_whole_clause() {
        assert_eq!(evidence("ไม่ต้องช่วย"), Some(((7, 11), Scope::Negated)));
        assert_eq!(
            evidence("แต่ยังไม่ต้องช่วยครับ"),
            Some(((13, 17), Scope::Negated))
        );
        assert_eq!(
            evidence("เขาพูดว่า “สวัสดีครับ”"),
            Some(((11, 21), Scope::Reported))
        );
        assert_eq!(evidence("ไม่ต้องช่วยนะ"), None);
        assert_eq!(evidence("xไม่ต้องช่วย"), None);
        assert_eq!(evidence("ช่วยบอกสูตร"), None);
        assert_eq!(
            evidence("ช่วยบอกสูตรต้มยำ"),
            Some(((0, 4), Scope::SpecificRequest))
        );
        assert_eq!(evidence("ช่วยบอกสูตร\nต้มยำ"), None);
    }
}
