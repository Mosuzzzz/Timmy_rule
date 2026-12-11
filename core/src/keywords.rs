//! Layer 3: safe keywords found anywhere in the matching view, behind each
//! rule's keyword filters (its own, else the rules file's). A keyword counts only if the message is
//! short enough, no blocking word (negation, reporting, a question or a
//! request) appears before or after it, and what directly follows it (after
//! spaces) is nothing, an ending, or a word from `allow_after`, so an
//! unknown recipient ("ขอบคุณเมีย") is not taken as thanks to Tim. One
//! blocked occurrence blocks the rule for the whole message.

use crate::guards::Scope;
use crate::matching::Match;
use crate::rules::Rule;

/// Checked filters from `keyword_filters`, in view form.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct KeywordFilters {
    /// Longest view text (code points) where keywords count.
    pub(crate) max_length: usize,
    pub(crate) block_before: Vec<Vec<u32>>,
    pub(crate) block_after: Vec<Vec<u32>>,
    /// What may directly follow a keyword; empty means anything may.
    pub(crate) allow_after: Vec<Vec<u32>>,
}

fn contains(haystack: &[u32], needle: &[u32]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

fn occurrences<'a>(text: &'a [u32], keyword: &'a [u32]) -> impl Iterator<Item = usize> + 'a {
    let n = keyword.len();
    (0..text.len().saturating_sub(n.saturating_sub(1)))
        .filter(move |&at| n > 0 && text[at..at + n] == *keyword)
}

/// Matches for every rule whose keywords occur unblocked; spans are in the
/// view text.
pub(crate) fn keyword_matches(
    text: &[u32],
    rules: &[Rule],
    keywords: &[Vec<Vec<u32>>],
    filters: &[KeywordFilters],
    endings: &[Vec<u32>],
) -> Vec<Match> {
    let follows_well = |filters: &KeywordFilters, after: &[u32]| {
        let next = &after[after.iter().take_while(|&&c| c == 0x20).count()..];
        filters.allow_after.is_empty()
            || next.is_empty()
            || filters
                .allow_after
                .iter()
                .chain(endings)
                .any(|a| !a.is_empty() && next.starts_with(a))
    };
    let blocked = |filters: &KeywordFilters, at: usize, len: usize| {
        let (before, after) = (&text[..at], &text[at + len..]);
        filters.block_before.iter().any(|b| contains(before, b))
            || filters.block_after.iter().any(|b| contains(after, b))
            || !follows_well(filters, after)
    };
    let mut out = Vec::new();
    for (rule, (list, filters)) in keywords.iter().zip(filters).enumerate().take(rules.len()) {
        if text.len() > filters.max_length {
            continue;
        }
        let found: Vec<(usize, usize)> = list
            .iter()
            .flat_map(|k| occurrences(text, k).map(move |at| (at, k.len())))
            .collect();
        if found.is_empty() || found.iter().any(|&(at, len)| blocked(filters, at, len)) {
            continue;
        }
        out.extend(found.into_iter().map(|(at, len)| Match {
            rule,
            span: (at, at + len),
            scope: Scope::Direct,
            pair_side: None,
        }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::Intent;
    use crate::text::code_points;

    fn rule(id: &str) -> Rule {
        Rule {
            id: id.into(),
            intent: Intent::Thanks,
            priority: 0,
            specificity: 1,
            layer: 2,
            phrases: vec![code_points("ขอบคุณ")],
            signals: vec![],
            keywords: vec![code_points("ขอบคุณ")],
        }
    }

    fn spans(text: &str, filters: &KeywordFilters) -> Vec<(usize, usize)> {
        let rules = [rule("thanks.chat")];
        let kw = vec![rules[0].keywords.clone()];
        keyword_matches(
            &code_points(text),
            &rules,
            &kw,
            std::slice::from_ref(filters),
            &[code_points("นะ")],
        )
        .into_iter()
        .map(|m| m.span)
        .collect()
    }

    #[test]
    fn filters_block_before_after_and_length() {
        let f = KeywordFilters {
            max_length: 30,
            block_before: vec![code_points("ไม่"), code_points("เขา")],
            block_after: vec![code_points("ไหม")],
            allow_after: vec![],
        };
        assert_eq!(spans("โอเค ขอบคุณสำหรับข้าวมันไก่", &f), vec![(5, 11)]);
        assert!(spans("เขาไม่ขอบคุณผมเลย", &f).is_empty());
        assert!(spans("ขอบคุณนะ ช่วยได้ไหม", &f).is_empty());
        assert!(
            spans("ขอบคุณ ไม่ ขอบคุณ", &f).is_empty(),
            "one blocked occurrence blocks all"
        );
        assert!(
            spans(&format!("ขอบคุณ{}", "ก".repeat(30)), &f).is_empty(),
            "too long"
        );
        assert_eq!(spans("ขอบคุณขอบคุณ", &f), vec![(0, 6), (6, 12)]);
    }

    #[test]
    fn allow_after_rejects_unknown_recipients() {
        let f = KeywordFilters {
            max_length: 60,
            block_before: vec![],
            block_after: vec![],
            allow_after: vec![code_points("มาก"), code_points("สำหรับ")],
        };
        assert_eq!(spans("ขอบคุณ", &f), vec![(0, 6)]);
        assert_eq!(spans("โอเค ขอบคุณมาก", &f), vec![(5, 11)]);
        assert_eq!(spans("ขอบคุณสำหรับข้าวมันไก่", &f), vec![(0, 6)]);
        assert_eq!(spans("ขอบคุณนะ", &f), vec![(0, 6)], "an ending may follow");
        assert_eq!(spans("ขอบคุณ   มาก", &f), vec![(0, 6)], "spaces are skipped");
        assert!(spans("ขอบคุณเมียมาก", &f).is_empty());
        assert!(spans("ขอบคุณ เบียร์สิงห์", &f).is_empty());
    }

    #[test]
    fn each_rule_uses_its_own_filters() {
        let rules = [rule("a"), rule("b")];
        let kw = vec![rules[0].keywords.clone(), rules[1].keywords.clone()];
        let open = KeywordFilters {
            max_length: 60,
            ..KeywordFilters::default()
        };
        let strict = KeywordFilters {
            block_before: vec![code_points("ไม่")],
            ..open.clone()
        };
        let got: Vec<usize> =
            keyword_matches(&code_points("ไม่ขอบคุณ"), &rules, &kw, &[open, strict], &[])
                .into_iter()
                .map(|m| m.rule)
                .collect();
        assert_eq!(got, vec![0], "only the strict rule is blocked");
    }
}
