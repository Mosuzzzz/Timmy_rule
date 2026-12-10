//! Layer 1 (exact) matching from the prototype's `thai_ai/matching.py`.

use crate::candidates::Span;
use crate::guards::{ContextPattern, Scope, contextual_evidence};
use crate::rules::{Intent, Rule};

const SPACE: u32 = 0x20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PairSide {
    Opening,
    Following,
}

/// Evidence that one rule matched: an index into the rule list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Match {
    pub(crate) rule: usize,
    pub(crate) span: Span,
    pub(crate) scope: Scope,
    pub(crate) pair_side: Option<PairSide>,
}

fn match_clause(
    clause: &[u32],
    offset: usize,
    rules: &[Rule],
    patterns: &[ContextPattern],
) -> Vec<Match> {
    let whole = (offset, offset + clause.len());
    let direct = |rule: usize| Match {
        rule,
        span: whole,
        scope: Scope::Direct,
        pair_side: None,
    };
    let Some(((start, end), scope)) = contextual_evidence(patterns, clause) else {
        return (0..rules.len())
            .filter(|&i| rules[i].has_phrase(clause))
            .map(direct)
            .collect();
    };

    let phrase = &clause[start..end];
    let mut out: Vec<Match> = (0..rules.len())
        .filter(|&i| rules[i].has_phrase(phrase) || rules[i].has_signal(phrase))
        .map(|rule| Match {
            rule,
            span: (offset + start, offset + end),
            scope,
            pair_side: None,
        })
        .collect();
    if scope == Scope::SpecificRequest {
        // A rule may explicitly identify the whole request as out of scope.
        out.extend(
            (0..rules.len())
                .filter(|&i| rules[i].intent == Intent::Unknown && rules[i].has_phrase(clause))
                .map(direct),
        );
    }
    out
}

/// Whole-clause matches, or matches in a pair of clauses split at the first
/// U+0020 when both sides have evidence.
pub(crate) fn find_matches(
    text: &[u32],
    rules: &[Rule],
    patterns: &[ContextPattern],
) -> Vec<Match> {
    let whole = match_clause(text, 0, rules, patterns);
    if whole.iter().any(|m| m.scope != Scope::Direct) {
        return whole;
    }
    let Some(split) = text.iter().position(|&cp| cp == SPACE) else {
        return whole;
    };
    let (first, second) = (&text[..split], &text[split + 1..]);
    let left = match_clause(first, 0, rules, patterns);
    if left.is_empty() {
        return whole;
    }
    let right = match_clause(second, split + 1, rules, patterns);
    if right.is_empty() {
        return whole;
    }
    let side = |m: Match, side: PairSide| Match {
        pair_side: Some(side),
        ..m
    };
    whole
        .into_iter()
        .chain(left.into_iter().map(|m| side(m, PairSide::Opening)))
        .chain(right.into_iter().map(|m| side(m, PairSide::Following)))
        .collect()
}
