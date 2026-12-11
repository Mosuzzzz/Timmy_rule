//! Select one intent from guarded candidates, from the prototype's
//! `thai_ai/resolver.py` at `ec0c0cc`.

use std::cmp::Reverse;

use crate::candidates::{Candidate, ContextEvidence, EvidenceSource, Span};
use crate::rules::Intent;
use crate::text::TextKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DecisionState {
    Resolved,
    Ambiguous,
    NoMatch,
    Empty,
    FormatOnly,
}

impl DecisionState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Resolved => "RESOLVED",
            Self::Ambiguous => "AMBIGUOUS",
            Self::NoMatch => "NO_MATCH",
            Self::Empty => "EMPTY",
            Self::FormatOnly => "FORMAT_ONLY",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReasonCode {
    Matched,
    ExplicitUnknown,
    Ambiguous,
    NoMatch,
    Empty,
    FormatOnly,
}

impl ReasonCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Matched => "MATCHED",
            Self::ExplicitUnknown => "EXPLICIT_UNKNOWN",
            Self::Ambiguous => "AMBIGUOUS",
            Self::NoMatch => "NO_MATCH",
            Self::Empty => "EMPTY",
            Self::FormatOnly => "FORMAT_ONLY",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SelectionBasis {
    SingleCandidate,
    SameIntentPriority,
    SameIntentSpecificity,
    SameIntentAsciiRuleId,
    C08IntroQuestion,
    R6MixedStartupRequest,
}

impl SelectionBasis {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SingleCandidate => "SINGLE_CANDIDATE",
            Self::SameIntentPriority => "SAME_INTENT_PRIORITY",
            Self::SameIntentSpecificity => "SAME_INTENT_SPECIFICITY",
            Self::SameIntentAsciiRuleId => "SAME_INTENT_ASCII_RULE_ID",
            Self::C08IntroQuestion => "C08_INTRO_QUESTION",
            Self::R6MixedStartupRequest => "R6_MIXED_STARTUP_REQUEST",
        }
    }

    fn from_source(source: EvidenceSource) -> Self {
        match source {
            EvidenceSource::C08IntroQuestion => Self::C08IntroQuestion,
            EvidenceSource::R6MixedStartupRequest => Self::R6MixedStartupRequest,
        }
    }
}

/// Which response path a decision takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Path {
    Matched,
    NoMatch,
    Ambiguity,
    FormatOnly,
    Empty,
}

impl Path {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Matched => "matched",
            Self::NoMatch => "no_match",
            Self::Ambiguity => "ambiguity",
            Self::FormatOnly => "format_only",
            Self::Empty => "empty",
        }
    }
}

/// A decision and all of its evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub kind: TextKind,
    /// Stripped, NFC-normalized input. Every span points into this text.
    pub matching_text: Vec<u32>,
    /// Eligible candidates in rule-id order.
    pub candidates: Vec<Candidate>,
    /// Approved pair evidence, sorted and unique.
    pub context: Vec<ContextEvidence>,
    pub state: DecisionState,
    pub reason: ReasonCode,
    pub selection_basis: Option<SelectionBasis>,
    /// Index of the winner in `candidates`.
    pub winner: Option<usize>,
    /// The layer whose evidence decided (1 exact, 2 endings, 3 keywords), or
    /// 0 when no layer found any.
    pub layer: u8,
}

impl Decision {
    pub fn winner(&self) -> Option<&Candidate> {
        self.winner.and_then(|i| self.candidates.get(i))
    }

    pub fn intent(&self) -> Intent {
        match self.winner() {
            Some(w) => w.intent,
            None if self.state == DecisionState::Empty => Intent::EmptyInput,
            None => Intent::Unknown,
        }
    }

    pub fn rule_id(&self) -> Option<&str> {
        self.winner().map(|w| w.rule_id.as_str())
    }

    pub fn path(&self) -> Path {
        match self.state {
            DecisionState::Resolved => Path::Matched,
            DecisionState::Ambiguous => Path::Ambiguity,
            DecisionState::NoMatch => Path::NoMatch,
            DecisionState::Empty => Path::Empty,
            DecisionState::FormatOnly => Path::FormatOnly,
        }
    }
}

/// Better candidates sort first: higher priority, higher specificity, then
/// rule id in ASCII order.
fn rank(c: &Candidate) -> (Reverse<i64>, Reverse<u8>, &str) {
    (
        Reverse(c.priority),
        Reverse(c.specificity),
        c.rule_id.as_str(),
    )
}

fn selection_basis(winner: usize, peers: &[Candidate]) -> SelectionBasis {
    if peers.len() == 1 {
        return SelectionBasis::SingleCandidate;
    }
    let w = &peers[winner];
    let tied: Vec<&Candidate> = peers
        .iter()
        .enumerate()
        .filter(|&(i, c)| i != winner && c.priority == w.priority)
        .map(|(_, c)| c)
        .collect();
    if tied.is_empty() {
        SelectionBasis::SameIntentPriority
    } else if tied.iter().any(|c| c.specificity == w.specificity) {
        SelectionBasis::SameIntentAsciiRuleId
    } else {
        SelectionBasis::SameIntentSpecificity
    }
}

/// Opening evidence (rule id, span) that a primary candidate's pairs cover,
/// keyed by (primary candidate index, source) in first-seen order.
type Coverage<'a> = ((usize, EvidenceSource), Vec<(&'a str, Span)>);

/// The winner's index and why, or `(None, None)`.
pub(crate) fn select(
    candidates: &[Candidate],
    context: &[ContextEvidence],
) -> (Option<usize>, Option<SelectionBasis>) {
    // One representative per intent, in first-seen order like a Python dict.
    let mut representatives: Vec<(Intent, usize)> = Vec::new();
    for (i, c) in candidates.iter().enumerate() {
        match representatives
            .iter_mut()
            .find(|(intent, _)| *intent == c.intent)
        {
            None => representatives.push((c.intent, i)),
            Some(entry) => {
                if rank(c) < rank(&candidates[entry.1]) {
                    entry.1 = i;
                }
            }
        }
    }
    if let [(_, winner)] = representatives[..] {
        return (Some(winner), Some(selection_basis(winner, candidates)));
    }
    if representatives.len() != 2 {
        return (None, None);
    }

    // Both approved precedence rules concern exactly two intents.
    let index_of = |rule_id: &str| candidates.iter().position(|c| c.rule_id == rule_id);
    let mut coverage: Vec<Coverage<'_>> = Vec::new();
    for pair in context {
        let [opening, primary] = &pair.roles;
        let Some(p) = index_of(&primary.rule_id) else {
            continue;
        };
        let is_representative = representatives
            .iter()
            .any(|&(intent, i)| intent == candidates[p].intent && i == p);
        if !is_representative {
            continue;
        }
        let key = (p, pair.source);
        let item = (opening.rule_id.as_str(), opening.span);
        match coverage.iter_mut().find(|(k, _)| *k == key) {
            Some((_, spans)) => spans.push(item),
            None => coverage.push((key, vec![item])),
        }
    }
    for ((winner, source), spans) in &coverage {
        let winner_intent = candidates[*winner].intent;
        let covered = candidates
            .iter()
            .filter(|c| c.intent != winner_intent)
            .all(|c| {
                c.spans
                    .iter()
                    .all(|&s| spans.contains(&(c.rule_id.as_str(), s)))
            });
        if covered {
            return (Some(*winner), Some(SelectionBasis::from_source(*source)));
        }
    }
    (None, None)
}

pub(crate) fn content_state(
    candidates: &[Candidate],
    winner: Option<usize>,
) -> (DecisionState, ReasonCode) {
    match winner.and_then(|i| candidates.get(i)) {
        Some(w) if w.intent == Intent::Unknown => {
            (DecisionState::Resolved, ReasonCode::ExplicitUnknown)
        }
        Some(_) => (DecisionState::Resolved, ReasonCode::Matched),
        None if !candidates.is_empty() => (DecisionState::Ambiguous, ReasonCode::Ambiguous),
        None => (DecisionState::NoMatch, ReasonCode::NoMatch),
    }
}
