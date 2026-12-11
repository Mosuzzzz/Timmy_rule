//! The engine: normalize, match, guard, collect, resolve and reply.

use crate::candidates::{collect_content, collect_roles};
use crate::config::{ConfigError, load};
use crate::guards::ContextPattern;
use crate::resolver::{Decision, DecisionState, Path, ReasonCode, content_state, select};
use crate::response::Responses;
use crate::rules::{Intent, Rule};
use crate::text::{InvalidInput, TextKind, code_points, normalize};

/// `rules/th.json`, embedded at compile time.
pub const BUILTIN_RULES_JSON: &str = include_str!("../../rules/th.json");

/// Said when a reply list is missing, which a checked file never allows.
const LAST_RESORT_REPLY: &str = "ผมยังตอบเรื่องนี้ไม่ได้ครับ";

/// A reply: the intent, Tim's text, and the rule that decided it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub intent: Intent,
    pub response: String,
    /// `None` for EMPTY_INPUT and for UNKNOWN without a winning rule.
    pub rule_id: Option<String>,
}

/// Checked rules, context patterns and replies. Immutable and `Sync`, so one
/// engine can serve many threads.
#[derive(Debug, Clone)]
pub struct Engine {
    endings: Vec<Vec<u32>>,
    rules: Vec<Rule>,
    patterns: Vec<ContextPattern>,
    responses: Responses,
}

impl Engine {
    /// The embedded `rules/th.json`.
    pub fn builtin() -> Engine {
        // The embedded file is checked by unit tests, so it always loads; an
        // engine without rules keeps this panic-free if it ever did not.
        Engine::from_json(BUILTIN_RULES_JSON).unwrap_or_else(|_| Engine {
            endings: Vec::new(),
            rules: Vec::new(),
            patterns: Vec::new(),
            responses: Responses::default(),
        })
    }

    /// An engine from the text of a rules file; refused whole if any field
    /// fails its check.
    pub fn from_json(text: &str) -> Result<Engine, ConfigError> {
        let config = load(text)?;
        Ok(Engine {
            endings: config.endings,
            rules: config.rules,
            patterns: config.patterns,
            responses: config.responses,
        })
    }

    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    /// Endings that layer 2 may cut (used from M5).
    pub fn endings(&self) -> &[Vec<u32>] {
        &self.endings
    }

    /// The decision with all of its evidence.
    pub fn decide(&self, cps: &[u32]) -> Result<Decision, InvalidInput> {
        let view = normalize(cps)?;
        let state = match view.kind {
            TextKind::Empty => Some((DecisionState::Empty, ReasonCode::Empty)),
            TextKind::FormatOnly => Some((DecisionState::FormatOnly, ReasonCode::FormatOnly)),
            TextKind::Content => None,
        };
        if let Some((state, reason)) = state {
            return Ok(Decision {
                kind: view.kind,
                matching_text: view.text,
                candidates: Vec::new(),
                context: Vec::new(),
                state,
                reason,
                selection_basis: None,
                winner: None,
            });
        }
        let (candidates, eligible) = collect_content(&view.text, &self.rules, &self.patterns);
        let context = collect_roles(&view.text, &eligible, &self.rules);
        let (winner, selection_basis) = select(&candidates, &context);
        let (state, reason) = content_state(&candidates, winner);
        Ok(Decision {
            kind: view.kind,
            matching_text: view.text,
            candidates,
            context,
            state,
            reason,
            selection_basis,
            winner,
        })
    }

    /// Intent, reply text and rule id.
    pub fn process(&self, cps: &[u32]) -> Result<Reply, InvalidInput> {
        let decision = self.decide(cps)?;
        let intent = decision.intent();
        let path = decision.path();
        Ok(Reply {
            intent,
            response: self.reply_text(intent, path).to_owned(),
            rule_id: decision.rule_id().map(str::to_owned),
        })
    }

    /// `decide` for a Rust string.
    pub fn decide_str(&self, text: &str) -> Result<Decision, InvalidInput> {
        self.decide(&code_points(text))
    }

    /// `process` for a Rust string.
    pub fn process_str(&self, text: &str) -> Result<Reply, InvalidInput> {
        self.process(&code_points(text))
    }

    /// The loader requires a reply for every intent/path a decision can
    /// produce; the fallbacks keep this panic-free regardless.
    fn reply_text(&self, intent: Intent, path: Path) -> &str {
        self.responses
            .first(intent, path)
            .or_else(|| self.responses.first(Intent::Unknown, Path::NoMatch))
            .unwrap_or(LAST_RESORT_REPLY)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resolver::SelectionBasis;

    fn reply(text: &str) -> Reply {
        Engine::builtin().process_str(text).expect("valid input")
    }

    #[test]
    fn builtin_rules_file_loads() {
        let engine = Engine::from_json(BUILTIN_RULES_JSON).expect("rules/th.json loads");
        assert_eq!(engine.rules().len(), 10);
        assert_eq!(engine.patterns.len(), 6);
    }

    #[test]
    fn spec_examples() {
        let r = reply("สวัสดีครับ");
        assert_eq!(
            (r.intent, r.rule_id.as_deref()),
            (Intent::Greeting, Some("greeting.direct"))
        );
        let d = Engine::builtin()
            .decide_str("สวัสดีครับ คุณคือใคร")
            .expect("valid");
        assert_eq!(d.intent(), Intent::BotIdentity);
        assert_eq!(d.selection_basis, Some(SelectionBasis::C08IntroQuestion));
        assert_eq!(reply("ไม่ต้องช่วยครับ").intent, Intent::Unknown);
        assert_eq!(reply("").intent, Intent::EmptyInput);
        assert_eq!(reply("").rule_id, None);
        assert_eq!(reply("\u{200B}").intent, Intent::Unknown);
    }

    #[test]
    fn every_reachable_intent_path_has_a_reply() {
        for intent in Intent::ALL {
            for path in [
                Path::Matched,
                Path::NoMatch,
                Path::Ambiguity,
                Path::FormatOnly,
                Path::Empty,
            ] {
                let reachable = match path {
                    Path::Matched => intent != Intent::EmptyInput,
                    Path::Empty => intent == Intent::EmptyInput,
                    _ => intent == Intent::Unknown,
                };
                assert_eq!(
                    Engine::builtin().responses.first(intent, path).is_some(),
                    reachable,
                    "{intent:?}/{path:?}"
                );
            }
        }
    }
}
