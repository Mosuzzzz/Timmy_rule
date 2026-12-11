//! The session: one remembered name per conversation, read before the
//! engine, as in the prototype's `thai_ai/session.py` at `ec0c0cc`.
//!
//! State is an immutable snapshot. `transition` never changes the state it is
//! given; it returns the proposed next state, which the caller commits after
//! checking that `base` is still its current version.
//!
//! Added for M6: the state counts how often each reply key was answered, so
//! the n-th answer of a key uses its n-th reply, and a known name fills the
//! `/named` replies. The counts never change `version`, which follows the
//! prototype (revision counts name writes).

use std::collections::BTreeMap;
use std::fmt;

use crate::candidates::Span;
use crate::engine::{Engine, join};
use crate::names::{Interpretation, NameGrammar, ReadingReason};
use crate::resolver::Decision;
use crate::response::Slot;
use crate::text::{InvalidInput, normalize};

/// Said when a reply list is missing, which a checked file never allows.
const LAST_RESORT_REPLY: &str = "ผมยังตอบเรื่องนี้ไม่ได้ครับ";
const ID_LIMIT: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionError {
    /// `session_id` or `turn_id` is malformed, or `session_id` is not the
    /// state's.
    InvalidMetadata,
    /// The snapshot breaks the state contract.
    InvalidState,
    InvalidInput(InvalidInput),
}

impl SessionError {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::InvalidMetadata => "invalid_session_metadata",
            Self::InvalidState => "invalid_session_state",
            Self::InvalidInput(_) => "invalid_input",
        }
    }
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(e) => e.fmt(f),
            other => f.write_str(other.as_str()),
        }
    }
}

impl std::error::Error for SessionError {}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionVersion {
    pub session_id: String,
    /// Reset count.
    pub generation: u64,
    /// Name writes in this generation.
    pub revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NameProvenance {
    pub turn_id: String,
    /// Where the name was, in the stripped, NFC text of that turn.
    pub span: Span,
    /// `name.introduce` or `name.correct`.
    pub rule_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NameFact {
    pub value: String,
    pub provenance: NameProvenance,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionState {
    pub version: SessionVersion,
    pub name_fact: Option<NameFact>,
    /// Answers so far per reply key (`GREETING/matched`, `SESSION/SET`, …).
    pub reply_counts: BTreeMap<String, u32>,
}

impl SessionState {
    /// How often `key` was answered in this generation.
    pub fn reply_count(&self, key: &str) -> u32 {
        self.reply_counts.get(key).copied().unwrap_or(0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Status {
    Set,
    Repeated,
    Conflict,
    Corrected,
    UnknownName,
    Recalled,
    ConfirmedMatch,
    ConfirmedMismatch,
    InvalidName,
    Clarify,
    WithdrawalUnsupported,
    Delegated,
    AffirmationClarification,
    ThirdPartyAcknowledged,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Set => "SET",
            Self::Repeated => "REPEATED",
            Self::Conflict => "CONFLICT",
            Self::Corrected => "CORRECTED",
            Self::UnknownName => "UNKNOWN_NAME",
            Self::Recalled => "RECALLED",
            Self::ConfirmedMatch => "CONFIRMED_MATCH",
            Self::ConfirmedMismatch => "CONFIRMED_MISMATCH",
            Self::InvalidName => "INVALID_NAME",
            Self::Clarify => "CLARIFY",
            Self::WithdrawalUnsupported => "WITHDRAWAL_UNSUPPORTED",
            Self::Delegated => "DELEGATED",
            Self::AffirmationClarification => "AFFIRMATION_CLARIFICATION",
            Self::ThirdPartyAcknowledged => "THIRD_PARTY_ACKNOWLEDGED",
        }
    }

    fn writes(self) -> bool {
        matches!(self, Self::Set | Self::Corrected)
    }

    /// Statuses that read the earlier name (`prior_fact_turn_id`).
    fn reads_prior(self) -> bool {
        matches!(
            self,
            Self::Recalled
                | Self::ConfirmedMatch
                | Self::ConfirmedMismatch
                | Self::Repeated
                | Self::Conflict
                | Self::Corrected
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Owner {
    User,
    Unresolved,
    ThirdParty,
}

impl Owner {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "USER",
            Self::Unresolved => "UNRESOLVED",
            Self::ThirdParty => "THIRD_PARTY",
        }
    }

    fn of(kind: Interpretation) -> Owner {
        match kind {
            Interpretation::Delegate | Interpretation::Affirmation => Owner::Unresolved,
            Interpretation::ThirdPartyIntroduction => Owner::ThirdParty,
            _ => Owner::User,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Reason {
    FirstName,
    SameValue,
    ExplicitCorrectionRequired,
    ExplicitCorrection,
    NoPriorName,
    Found,
    ValueMatch,
    ValueMismatch,
    EmptyName,
    NameTooLong,
    InvalidNameValue,
    Ambiguous,
    DeferredWithdrawal,
    LegacyPath,
    MissingContext,
    ThirdPartyStatement,
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FirstName => "FIRST_NAME",
            Self::SameValue => "SAME_VALUE",
            Self::ExplicitCorrectionRequired => "EXPLICIT_CORRECTION_REQUIRED",
            Self::ExplicitCorrection => "EXPLICIT_CORRECTION",
            Self::NoPriorName => "NO_PRIOR_NAME",
            Self::Found => "FOUND",
            Self::ValueMatch => "VALUE_MATCH",
            Self::ValueMismatch => "VALUE_MISMATCH",
            Self::EmptyName => "EMPTY_NAME",
            Self::NameTooLong => "NAME_TOO_LONG",
            Self::InvalidNameValue => "INVALID_NAME_VALUE",
            Self::Ambiguous => "AMBIGUOUS",
            Self::DeferredWithdrawal => "DEFERRED_WITHDRAWAL",
            Self::LegacyPath => "LEGACY_PATH",
            Self::MissingContext => "MISSING_CONTEXT",
            Self::ThirdPartyStatement => "THIRD_PARTY_STATEMENT",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Outcome {
    Write,
    Keep,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Write => "WRITE",
            Self::Keep => "KEEP",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionEvidence {
    pub turn_id: String,
    pub interpretation: Interpretation,
    pub owner: Owner,
    pub rule_id: Option<String>,
    pub reason: Reason,
    pub name_span: Option<Span>,
    pub cue_span: Option<Span>,
    pub prior_fact_turn_id: Option<String>,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionResult {
    pub status: Status,
    /// Tim's reply.
    pub response: String,
    pub evidence: DecisionEvidence,
    /// The engine's decision for a `DELEGATED` turn.
    pub delegated: Option<Decision>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransitionResult {
    /// The version this result was computed from.
    pub base: SessionVersion,
    pub result: SessionResult,
    pub next_state: SessionState,
}

fn valid_id(value: &str) -> bool {
    (1..=ID_LIMIT).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn require_id(value: &str) -> Result<(), SessionError> {
    if valid_id(value) {
        Ok(())
    } else {
        Err(SessionError::InvalidMetadata)
    }
}

fn valid_fact(grammar: &NameGrammar, fact: &NameFact) -> bool {
    let p = &fact.provenance;
    let (start, end) = p.span;
    grammar.valid_name(&fact.value)
        && valid_id(&p.turn_id)
        && matches!(p.rule_id.as_str(), "name.introduce" | "name.correct")
        && end.checked_sub(start) == Some(fact.value.chars().count())
}

fn validate_state(
    grammar: &NameGrammar,
    state: &SessionState,
    session_id: &str,
) -> Result<(), SessionError> {
    let v = &state.version;
    let fact_ok = match (&state.name_fact, v.revision) {
        (None, 0) => true,
        (Some(fact), r) if r > 0 => valid_fact(grammar, fact),
        _ => false,
    };
    if !valid_id(&v.session_id) || !fact_ok {
        return Err(SessionError::InvalidState);
    }
    if v.session_id != session_id {
        return Err(SessionError::InvalidMetadata);
    }
    Ok(())
}

/// An empty snapshot for a caller-provided identifier.
pub fn new_session(session_id: &str) -> Result<SessionState, SessionError> {
    require_id(session_id)?;
    Ok(SessionState {
        version: SessionVersion {
            session_id: session_id.to_owned(),
            generation: 0,
            revision: 0,
        },
        name_fact: None,
        reply_counts: BTreeMap::new(),
    })
}

/// The next empty generation: no name and no reply counts.
pub fn reset_session(state: &SessionState, session_id: &str) -> Result<SessionState, SessionError> {
    require_id(session_id)?;
    let grammar = NameGrammar::new().map_err(|_| SessionError::InvalidState)?;
    validate_state(&grammar, state, session_id)?;
    Ok(SessionState {
        version: SessionVersion {
            session_id: session_id.to_owned(),
            generation: state.version.generation.saturating_add(1),
            revision: 0,
        },
        name_fact: None,
        reply_counts: BTreeMap::new(),
    })
}

/// The prototype's `_decide`.
fn decide_status(
    kind: Interpretation,
    reason: Option<ReadingReason>,
    name: Option<&str>,
    fact: Option<&NameFact>,
) -> (Status, Reason) {
    match kind {
        Interpretation::Delegate => return (Status::Delegated, Reason::LegacyPath),
        Interpretation::Affirmation => {
            return (Status::AffirmationClarification, Reason::MissingContext);
        }
        Interpretation::ThirdPartyIntroduction => {
            return (Status::ThirdPartyAcknowledged, Reason::ThirdPartyStatement);
        }
        Interpretation::Withdraw => {
            return (Status::WithdrawalUnsupported, Reason::DeferredWithdrawal);
        }
        Interpretation::Blocked => return (Status::Clarify, Reason::Ambiguous),
        _ => {}
    }
    match reason {
        Some(ReadingReason::EmptyName) => return (Status::InvalidName, Reason::EmptyName),
        Some(ReadingReason::NameTooLong) => return (Status::InvalidName, Reason::NameTooLong),
        Some(ReadingReason::InvalidNameValue) => {
            return (Status::InvalidName, Reason::InvalidNameValue);
        }
        Some(ReadingReason::Ambiguous) => return (Status::Clarify, Reason::Ambiguous),
        None => {}
    }
    let Some(fact) = fact else {
        return if kind == Interpretation::Introduce {
            (Status::Set, Reason::FirstName)
        } else {
            (Status::UnknownName, Reason::NoPriorName)
        };
    };
    let same = name == Some(fact.value.as_str());
    match kind {
        Interpretation::Recall => (Status::Recalled, Reason::Found),
        Interpretation::Confirm if same => (Status::ConfirmedMatch, Reason::ValueMatch),
        Interpretation::Confirm => (Status::ConfirmedMismatch, Reason::ValueMismatch),
        _ if same => (Status::Repeated, Reason::SameValue),
        Interpretation::Correct => (Status::Corrected, Reason::ExplicitCorrection),
        _ => (Status::Conflict, Reason::ExplicitCorrectionRequired),
    }
}

fn session_slot(status: Status, reason: Reason) -> &'static str {
    match status {
        Status::InvalidName => match reason {
            Reason::EmptyName => "INVALID_NAME/EMPTY_NAME",
            Reason::NameTooLong => "INVALID_NAME/NAME_TOO_LONG",
            _ => "INVALID_NAME/INVALID_NAME_VALUE",
        },
        other => other.as_str(),
    }
}

/// One turn: read `cps` as a name sentence or hand it to `engine`, and
/// return the reply with the proposed next state.
pub fn transition(
    engine: &Engine,
    cps: &[u32],
    state: &SessionState,
    session_id: &str,
    turn_id: &str,
) -> Result<TransitionResult, SessionError> {
    require_id(session_id)?;
    require_id(turn_id)?;
    let grammar = engine.names().ok_or(SessionError::InvalidState)?;
    validate_state(grammar, state, session_id)?;
    let normalized = normalize(cps).map_err(SessionError::InvalidInput)?;
    // After validation every code point is a scalar value.
    let text: String = normalized
        .text
        .iter()
        .filter_map(|&c| char::from_u32(c))
        .collect();

    let reading = grammar.interpret(&text);
    let kind = reading.interpretation;
    let name: Option<String> = reading
        .name_span
        .map(|(start, end)| text.chars().skip(start).take(end - start).collect());
    let fact = state.name_fact.as_ref();
    let (status, reason) = decide_status(kind, reading.reason, name.as_deref(), fact);
    let rule_id = kind.rule_id();

    let mut next_state = state.clone();
    if status.writes()
        && let (Some(value), Some(span), Some(rule_id)) = (&name, reading.name_span, rule_id)
    {
        next_state.version.revision = state.version.revision.saturating_add(1);
        next_state.name_fact = Some(NameFact {
            value: value.clone(),
            provenance: NameProvenance {
                turn_id: turn_id.to_owned(),
                span,
                rule_id: rule_id.to_owned(),
            },
        });
    }
    let prior_fact_turn_id = fact
        .filter(|_| status.reads_prior())
        .map(|f| f.provenance.turn_id.clone());

    let (slot, delegated) = if status == Status::Delegated {
        let decision = engine.decide(cps).map_err(SessionError::InvalidInput)?;
        (
            Slot::Engine(decision.intent(), decision.path()),
            Some(decision),
        )
    } else {
        (Slot::Session(session_slot(status, reason)), None)
    };
    // The friend's name for a third party; otherwise the remembered name.
    let fill = match status {
        Status::ThirdPartyAcknowledged => name.clone(),
        _ => next_state.name_fact.as_ref().map(|f| f.value.clone()),
    };
    let key = slot.key();
    let count = next_state.reply_count(&key);
    let action = delegated.as_ref().and_then(|d| d.action.as_ref());
    let mut response = engine
        .reply_with(&slot, fill.as_deref(), count, action)
        .unwrap_or_else(|| LAST_RESORT_REPLY.to_owned());
    next_state.reply_counts.insert(key, count.saturating_add(1));
    // A courtesy beside the topic: its short reply, without the name.
    if let Some(c) = delegated.as_ref().and_then(|d| d.courtesy.as_ref()) {
        let slot = Slot::Courtesy(c.intent.clone());
        let key = slot.key();
        let count = next_state.reply_count(&key);
        if let Some(said) = engine.reply(&slot, None, count) {
            response = join(&said, &response, c.first);
            next_state.reply_counts.insert(key, count.saturating_add(1));
        }
    }

    let evidence = DecisionEvidence {
        turn_id: turn_id.to_owned(),
        interpretation: kind,
        owner: Owner::of(kind),
        rule_id: rule_id.map(str::to_owned),
        reason,
        name_span: reading.name_span,
        cue_span: reading.cue_span,
        prior_fact_turn_id,
        outcome: if status.writes() {
            Outcome::Write
        } else {
            Outcome::Keep
        },
    };
    Ok(TransitionResult {
        base: state.version.clone(),
        result: SessionResult {
            status,
            response,
            evidence,
            delegated,
        },
        next_state,
    })
}

/// `transition` for a Rust string.
pub fn transition_str(
    engine: &Engine,
    text: &str,
    state: &SessionState,
    session_id: &str,
    turn_id: &str,
) -> Result<TransitionResult, SessionError> {
    let cps: Vec<u32> = text.chars().map(u32::from).collect();
    transition(engine, &cps, state, session_id, turn_id)
}
