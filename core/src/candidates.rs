//! Guarded candidates and pair-role evidence from the prototype's
//! `thai_ai/candidates.py` and `thai_ai/_evidence.py`.

use std::collections::{BTreeMap, BTreeSet};

use crate::guards::{ContextPattern, Scope};
use crate::matching::{ClauseLayer, Match, PairSide, find_matches};
use crate::rules::{Intent, Rule};
use crate::text::code_points;

/// Half-open `[start, end)` code-point range in the matching text.
pub type Span = (usize, usize);

/// One eligible rule and every span where it matched, sorted and unique.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub rule_id: String,
    pub intent: Intent,
    pub priority: i64,
    pub specificity: u8,
    pub spans: Vec<Span>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EvidenceSource {
    /// Greeting followed by a question about the bot.
    C08IntroQuestion,
    /// "ขอบคุณครับ ช่วยเริ่มให้หน่อย".
    R6MixedStartupRequest,
}

impl EvidenceSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::C08IntroQuestion => "C08_INTRO_QUESTION",
            Self::R6MixedStartupRequest => "R6_MIXED_STARTUP_REQUEST",
        }
    }

    fn roles(self) -> [EvidenceRole; 2] {
        match self {
            Self::C08IntroQuestion => [EvidenceRole::Introductory, EvidenceRole::PrimaryQuestion],
            Self::R6MixedStartupRequest => [EvidenceRole::Courtesy, EvidenceRole::PrimaryRequest],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EvidenceRole {
    Introductory,
    PrimaryQuestion,
    Courtesy,
    PrimaryRequest,
}

impl EvidenceRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Introductory => "INTRODUCTORY",
            Self::PrimaryQuestion => "PRIMARY_QUESTION",
            Self::Courtesy => "COURTESY",
            Self::PrimaryRequest => "PRIMARY_REQUEST",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RoleEvidence {
    pub role: EvidenceRole,
    pub rule_id: String,
    pub span: Span,
}

/// An approved pair of whole clauses: the opening role, then the primary role.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ContextEvidence {
    pub source: EvidenceSource,
    pub context_span: Span,
    pub roles: [RoleEvidence; 2],
}

/// Guarded candidates in rule-id order, the eligible matches behind them,
/// and whether the layer found any evidence at all (guarded or not).
pub(crate) fn collect_content(
    text: &[u32],
    rules: &[Rule],
    layer: ClauseLayer<'_>,
    patterns: &[ContextPattern],
) -> (Vec<Candidate>, Vec<Match>, bool) {
    let matches = find_matches(text, rules, layer, patterns);
    let mut eligible: Vec<Match> = matches
        .iter()
        .copied()
        .filter(|m| m.scope == Scope::Direct)
        .collect();
    let guarded_help_continuation = matches.iter().any(|m| {
        m.pair_side == Some(PairSide::Following)
            && rules[m.rule].intent == Intent::Help
            && matches!(m.scope, Scope::Negated | Scope::SpecificRequest)
    });
    if guarded_help_continuation {
        // A negated or specific continuation governs the new generic HELP opener.
        eligible.retain(|m| {
            !(m.pair_side == Some(PairSide::Opening) && rules[m.rule].id == "help.short-request")
        });
    }

    let candidates = candidates_from(&eligible, rules);
    (candidates, eligible, !matches.is_empty())
}

/// One candidate per rule with every span, in rule-id order.
pub(crate) fn candidates_from(eligible: &[Match], rules: &[Rule]) -> Vec<Candidate> {
    let mut spans_by_rule: BTreeMap<&str, (usize, BTreeSet<Span>)> = BTreeMap::new();
    for m in eligible {
        spans_by_rule
            .entry(rules[m.rule].id.as_str())
            .or_insert_with(|| (m.rule, BTreeSet::new()))
            .1
            .insert(m.span);
    }
    spans_by_rule
        .into_values()
        .map(|(i, spans)| Candidate {
            rule_id: rules[i].id.clone(),
            intent: rules[i].intent.clone(),
            priority: rules[i].priority,
            specificity: rules[i].specificity,
            spans: spans.into_iter().collect(),
        })
        .collect()
}

const QUESTION_INTENTS: [Intent; 2] = [Intent::BotIdentity, Intent::BotCapabilities];

/// Roles for eligible matches of an approved pair of whole clauses, sorted
/// and unique like the prototype's `DecisionEvidence`.
pub(crate) fn collect_roles(
    text: &[u32],
    eligible: &[Match],
    rules: &[Rule],
) -> Vec<ContextEvidence> {
    let openings: Vec<&Match> = eligible
        .iter()
        .filter(|m| m.pair_side == Some(PairSide::Opening))
        .collect();
    let following: Vec<&Match> = eligible
        .iter()
        .filter(|m| m.pair_side == Some(PairSide::Following))
        .collect();
    if openings.is_empty() || following.is_empty() {
        return Vec::new();
    }

    let mut pairs: Vec<(EvidenceSource, Intent, &[Intent])> = vec![(
        EvidenceSource::C08IntroQuestion,
        Intent::Greeting,
        &QUESTION_INTENTS,
    )];
    if text == code_points("ขอบคุณครับ ช่วยเริ่มให้หน่อย").as_slice()
    {
        pairs.push((
            EvidenceSource::R6MixedStartupRequest,
            Intent::Thanks,
            &[Intent::Help],
        ));
    }

    let mut evidence = Vec::new();
    for (source, opening_intent, primary_intents) in pairs {
        let [first_role, second_role] = source.roles();
        for opening in openings
            .iter()
            .filter(|m| rules[m.rule].intent == opening_intent)
        {
            for primary in following
                .iter()
                .filter(|m| primary_intents.contains(&rules[m.rule].intent))
            {
                evidence.push(ContextEvidence {
                    source,
                    context_span: (opening.span.0, primary.span.1),
                    roles: [
                        RoleEvidence {
                            role: first_role,
                            rule_id: rules[opening.rule].id.clone(),
                            span: opening.span,
                        },
                        RoleEvidence {
                            role: second_role,
                            rule_id: rules[primary.rule].id.clone(),
                            span: primary.span,
                        },
                    ],
                });
            }
        }
    }
    // Python sorts by (source, context_span, ((role, rule_id, span), ...)),
    // comparing the enum members as their string values.
    evidence.sort_by(|a, b| context_key(a).cmp(&context_key(b)));
    evidence.dedup();
    evidence
}

type RoleKey<'a> = (&'static str, &'a str, Span);

fn role_key(r: &RoleEvidence) -> RoleKey<'_> {
    (r.role.as_str(), r.rule_id.as_str(), r.span)
}

fn context_key(c: &ContextEvidence) -> (&'static str, Span, [RoleKey<'_>; 2]) {
    (
        c.source.as_str(),
        c.context_span,
        [role_key(&c.roles[0]), role_key(&c.roles[1])],
    )
}
