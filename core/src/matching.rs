//! Whole-clause matching from the prototype's `thai_ai/matching.py`, for
//! layer 1 (exact) and layer 2 (the matching view with endings cut).

use crate::actions::Template;
use crate::candidates::Span;
use crate::guards::{ContextPattern, Scope, contextual_evidence};
use crate::rules::{Intent, Literals, Rule};
use crate::view::without_endings;

/// What one whole-clause layer compares: literals per rule, and the endings
/// cut from each clause first (none in layer 1).
#[derive(Debug, Clone, Copy)]
pub(crate) struct ClauseLayer<'a> {
    pub(crate) literals: &'a [Literals],
    pub(crate) endings: &'a [Vec<u32>],
    /// Each rule's templates (none in layer 1).
    pub(crate) templates: &'a [Vec<Template>],
}

impl ClauseLayer<'_> {
    fn phrase(&self, rule: usize, text: &[u32]) -> bool {
        self.literals
            .get(rule)
            .is_some_and(|l| l.phrases.iter().any(|p| p == text))
    }

    fn template(&self, rule: usize, clause: &[u32]) -> bool {
        self.templates
            .get(rule)
            .is_some_and(|ts| ts.iter().any(|t| t.find(clause, self.endings).is_some()))
    }

    fn signal(&self, rule: usize, text: &[u32]) -> bool {
        self.literals
            .get(rule)
            .is_some_and(|l| l.signals.iter().any(|p| p == text))
    }
}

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
    layer: ClauseLayer<'_>,
    patterns: &[ContextPattern],
) -> Vec<Match> {
    let full = clause;
    let clause = &clause[..without_endings(clause, layer.endings)];
    let whole = (offset, offset + clause.len());
    let direct = |rule: usize| Match {
        rule,
        span: whole,
        scope: Scope::Direct,
        pair_side: None,
    };
    let Some(((start, end), scope)) = contextual_evidence(patterns, clause) else {
        // A template keeps its value even where the value looks like an
        // ending ("เช็กออเดอร์ 555"), so it is tried on the uncut clause.
        return (0..rules.len())
            .filter_map(|i| {
                if layer.template(i, full) {
                    Some(Match {
                        span: (offset, offset + full.len()),
                        ..direct(i)
                    })
                } else {
                    layer.phrase(i, clause).then(|| direct(i))
                }
            })
            .collect();
    };

    let phrase = &clause[start..end];
    let mut out: Vec<Match> = (0..rules.len())
        .filter(|&i| layer.phrase(i, phrase) || layer.signal(i, phrase))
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
                .filter(|&i| rules[i].intent == Intent::Unknown && layer.phrase(i, clause))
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
    layer: ClauseLayer<'_>,
    patterns: &[ContextPattern],
) -> Vec<Match> {
    let whole = match_clause(text, 0, rules, layer, patterns);
    if whole.iter().any(|m| m.scope != Scope::Direct) {
        return whole;
    }
    let Some(split) = text.iter().position(|&cp| cp == SPACE) else {
        return whole;
    };
    let (first, second) = (&text[..split], &text[split + 1..]);
    let left = match_clause(first, 0, rules, layer, patterns);
    if left.is_empty() {
        return whole;
    }
    let right = match_clause(second, split + 1, rules, layer, patterns);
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
