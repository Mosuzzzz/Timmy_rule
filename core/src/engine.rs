//! The engine: normalize, match, guard, collect, resolve and reply.

use crate::candidates::{collect_content, collect_roles};
use crate::guards::{ContextPattern, builtin_patterns};
use crate::resolver::{Decision, DecisionState, Path, ReasonCode, content_state, select};
use crate::response::response_for;
use crate::rules::{Intent, Rule, builtin_rules};
use crate::text::{InvalidInput, TextKind, code_points, normalize};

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
    rules: Vec<Rule>,
    patterns: Vec<ContextPattern>,
}

impl Engine {
    /// The built-in rules (layer 1, ported from the prototype).
    pub fn builtin() -> Engine {
        // The built-in patterns are constants covered by unit tests, not user
        // data, so they always compile; an empty list keeps this panic-free.
        Engine {
            rules: builtin_rules(),
            patterns: builtin_patterns().unwrap_or_default(),
        }
    }

    pub fn rules(&self) -> &[Rule] {
        &self.rules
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
            response: reply_text(intent, path).to_owned(),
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
}

/// Every intent/path a decision can produce has a reply (unit-tested); the
/// no-match reply is the panic-free fallback.
fn reply_text(intent: Intent, path: Path) -> &'static str {
    response_for(intent, path)
        .or_else(|| response_for(Intent::Unknown, Path::NoMatch))
        .unwrap_or("ผมยังตอบเรื่องนี้ไม่ได้ครับ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guards::builtin_patterns;
    use crate::resolver::SelectionBasis;

    fn reply(text: &str) -> Reply {
        Engine::builtin().process_str(text).expect("valid input")
    }

    #[test]
    fn builtin_patterns_compile() {
        assert_eq!(builtin_patterns().expect("compile").len(), 6);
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
                    response_for(intent, path).is_some(),
                    reachable,
                    "{intent:?}/{path:?}"
                );
            }
        }
    }
}
