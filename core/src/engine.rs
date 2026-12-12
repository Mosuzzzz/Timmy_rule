//! The engine: normalize, then match in layers, guard, collect, resolve and
//! reply.
//!
//! Layer 1 is the prototype exactly. Layers 2 (endings cut in the matching
//! view) and 3 (keywords) run only when the layer before found no evidence at
//! all, guarded or not, so a prototype decision never changes and a guarded
//! sentence is never retried more loosely.

use crate::actions::{Action, ActionDef, ActionOutcome, Template};
use crate::candidates::{
    Candidate, ContextEvidence, Span, candidates_from, collect_content, collect_roles,
};
use crate::config::{ConfigError, load};
use crate::guards::ContextPattern;
use crate::keywords::{KeywordFilters, keyword_matches};
use crate::matching::ClauseLayer;
use crate::names::NameGrammar;
use crate::resolver::{
    Decision, DecisionState, Path, ReasonCode, SelectionBasis, content_state, courtesy_pair, select,
};
use crate::response::{Responses, Slot};
use crate::rules::{Intent, Literals, Rule};
use crate::text::{InvalidInput, TextKind, code_points, normalize};
use crate::view::{View, view, without_endings};

/// `rules/th.json`, embedded at compile time.
pub const BUILTIN_RULES_JSON: &str = include_str!("../../rules/th.json");

/// Said when a reply list is missing, which a checked file never allows.
const LAST_RESORT_REPLY: &str = "ผมยังตอบเรื่องนี้ไม่ได้ครับ";

/// The highest layer: keywords.
pub const MAX_LAYER: u8 = 3;

/// A reply: the intent, Tim's text, and the rule that decided it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub intent: Intent,
    pub response: String,
    /// `None` for EMPTY_INPUT and for UNKNOWN without a winning rule.
    pub rule_id: Option<String>,
    /// The function for the program to call, if any (`Decision::action`).
    pub action: Option<Action>,
}

/// Checked rules, context patterns and replies, with each layer's literals
/// prepared. Immutable and `Sync`, so one engine can serve many threads.
#[derive(Debug, Clone, Default)]
pub struct Engine {
    endings: Vec<Vec<u32>>,
    rules: Vec<Rule>,
    patterns: Vec<ContextPattern>,
    responses: Responses,
    max_layer: u8,
    /// Layer 1: the phrases and signals of layer-1 rules, as written.
    exact: Vec<Literals>,
    /// Layer 2: every rule's phrases and signals in view form, endings cut.
    loose: Vec<Literals>,
    view_endings: Vec<Vec<u32>>,
    /// Layer 3: keywords and filters in view form.
    view_keywords: Vec<Vec<Vec<u32>>>,
    /// Each rule's keyword filters.
    view_filters: Vec<KeywordFilters>,
    /// Courtesy intents, lightest first (`courtesy_intents`).
    courtesy: Vec<Intent>,
    /// Intents the rules files declared (`intents`).
    declared: Vec<Intent>,
    /// The session's name grammar; `None` only if its fixed patterns failed
    /// to compile, which a unit test rules out.
    names: Option<NameGrammar>,
    /// Functions of declared intents (`actions`).
    actions: Vec<ActionDef>,
    /// Each rule's templates, in view form.
    templates: Vec<Vec<Template>>,
    /// `confirm_words` in view form, endings cut.
    confirm_yes: Vec<Vec<u32>>,
    confirm_no: Vec<Vec<u32>>,
}

fn view_form(literal: &[u32]) -> Vec<u32> {
    view(literal).text
}

fn view_list(list: &[Vec<u32>]) -> Vec<Vec<u32>> {
    list.iter().map(|l| view_form(l)).collect()
}

impl Engine {
    /// The embedded `rules/th.json`.
    pub fn builtin() -> Engine {
        // The embedded file is checked by unit tests, so it always loads; an
        // engine without rules keeps this panic-free if it ever did not.
        Engine::from_json(BUILTIN_RULES_JSON).unwrap_or_default()
    }

    /// An engine from the text of a rules file; refused whole if any field
    /// fails its check.
    pub fn from_json(text: &str) -> Result<Engine, ConfigError> {
        Self::from_json_with(text, &[])
    }

    /// The built-in rules with `overlays` laid over them in order (docs/SPEC.md,
    /// "ไฟล์เสริม"): other people's intents, rules and replies.
    pub fn builtin_with(overlays: &[&str]) -> Result<Engine, ConfigError> {
        Self::from_json_with(BUILTIN_RULES_JSON, overlays)
    }

    /// The rules file `text` with `overlays` laid over it in order.
    pub fn from_json_with(text: &str, overlays: &[&str]) -> Result<Engine, ConfigError> {
        let config = load(text, overlays)?;
        let view_endings = view_list(&config.endings);
        let cut = |l: &Vec<u32>| {
            let v = view_form(l);
            v[..without_endings(&v, &view_endings)].to_vec()
        };
        let confirm_yes = config.confirm_yes.iter().map(cut).collect();
        let confirm_no = config.confirm_no.iter().map(cut).collect();
        let exact = config
            .rules
            .iter()
            .map(|r| match r.layer {
                1 => Literals {
                    phrases: r.phrases.clone(),
                    signals: r.signals.clone(),
                },
                _ => Literals::default(),
            })
            .collect();
        let loose = config
            .rules
            .iter()
            .map(|r| Literals {
                phrases: r.phrases.iter().map(cut).collect(),
                signals: r.signals.iter().map(cut).collect(),
            })
            .collect();
        let view_keywords = config
            .rules
            .iter()
            .map(|r| view_list(&r.keywords))
            .collect();
        let view_filters = config
            .filters
            .iter()
            .map(|f| KeywordFilters {
                max_length: f.max_length,
                block_before: view_list(&f.block_before),
                block_after: view_list(&f.block_after),
                allow_after: view_list(&f.allow_after),
            })
            .collect();
        Ok(Engine {
            endings: config.endings,
            rules: config.rules,
            patterns: config.patterns,
            responses: config.responses,
            max_layer: MAX_LAYER,
            exact,
            loose,
            view_endings,
            view_keywords,
            view_filters,
            courtesy: config.courtesy,
            declared: config.declared,
            names: NameGrammar::new().ok(),
            actions: config.actions,
            templates: config.templates,
            confirm_yes,
            confirm_no,
        })
    }

    /// The same engine using layers `1..=max_layer` only (1 = the prototype).
    pub fn with_max_layer(mut self, max_layer: u8) -> Engine {
        self.max_layer = max_layer.clamp(1, MAX_LAYER);
        self
    }

    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    /// Endings that layer 2 cuts, as written in the file.
    pub fn endings(&self) -> &[Vec<u32>] {
        &self.endings
    }

    /// The decision with all of its evidence, and with layers 2–3 on, the
    /// action to call or the value to ask for.
    pub fn decide(&self, cps: &[u32]) -> Result<Decision, InvalidInput> {
        let d = self.decide_intent(cps)?;
        Ok(if self.max_layer < 2 {
            d
        } else {
            self.with_action(d)
        })
    }

    fn decide_intent(&self, cps: &[u32]) -> Result<Decision, InvalidInput> {
        let normalized = normalize(cps)?;
        let state = match normalized.kind {
            TextKind::Empty => Some((DecisionState::Empty, ReasonCode::Empty)),
            TextKind::FormatOnly => Some((DecisionState::FormatOnly, ReasonCode::FormatOnly)),
            TextKind::Content => None,
        };
        let text = normalized.text;
        if let Some((state, reason)) = state {
            return Ok(decision(
                normalized.kind,
                text,
                Vec::new(),
                Vec::new(),
                0,
                state,
                reason,
            ));
        }
        let kind = normalized.kind;

        // Layer 1: the prototype.
        let layer = ClauseLayer {
            literals: &self.exact,
            endings: &[],
            templates: &[],
        };
        let (candidates, eligible, found) =
            collect_content(&text, &self.rules, layer, &self.patterns);
        if found || self.max_layer < 2 {
            let context = collect_roles(&text, &eligible, &self.rules);
            let d = resolved(kind, text, candidates, context, u8::from(found));
            return Ok(self.with_courtesy(d));
        }

        // Layer 2: the matching view, endings cut from each clause.
        let v = view(&text);
        let layer = ClauseLayer {
            literals: &self.loose,
            endings: &self.view_endings,
            templates: &self.templates,
        };
        let (candidates, eligible, found) =
            collect_content(&v.text, &self.rules, layer, &self.patterns);
        if found {
            let context = collect_roles(&v.text, &eligible, &self.rules);
            let (candidates, context) = to_source(&v, candidates, context);
            return Ok(self.with_courtesy(resolved(kind, text, candidates, context, 2)));
        }
        if self.max_layer < 3 {
            return Ok(resolved(kind, text, Vec::new(), Vec::new(), 0));
        }

        // Layer 3: keywords behind the filters.
        let matches = keyword_matches(
            &v.text,
            &self.rules,
            &self.view_keywords,
            &self.view_filters,
            &self.view_endings,
        );
        let found = !matches.is_empty();
        let candidates = candidates_from(&matches, &self.rules);
        let (candidates, _) = to_source(&v, candidates, Vec::new());
        Ok(self.with_courtesy(resolved(
            kind,
            text,
            candidates,
            Vec::new(),
            if found { 3 } else { 0 },
        )))
    }

    /// Intent, reply text and rule id.
    pub fn process(&self, cps: &[u32]) -> Result<Reply, InvalidInput> {
        let decision = self.decide(cps)?;
        let intent = decision.intent();
        let path = decision.path();
        let values = arg_refs(decision.action.as_ref());
        let main = self
            .responses
            .pick_with(&Slot::Engine(intent.clone(), path), None, 0, &values)
            .unwrap_or_else(|| self.reply_text(intent.clone(), path).to_owned());
        let response = match decision
            .courtesy
            .as_ref()
            .and_then(|c| Some((c, self.reply(&Slot::Courtesy(c.intent.clone()), None, 0)?)))
        {
            Some((c, said)) => join(&said, &main, c.first),
            None => main,
        };
        Ok(Reply {
            intent,
            response,
            rule_id: decision.rule_id().map(str::to_owned),
            action: decision.action,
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

    /// With layers 2–3 on, a courtesy beside one main topic: an ambiguous
    /// pair resolves to the topic, and a resolved topic notes the courtesy.
    fn with_courtesy(&self, mut d: Decision) -> Decision {
        if self.max_layer < 2 {
            return d;
        }
        let Some((winner, courtesy)) = courtesy_pair(&d.candidates, &self.courtesy) else {
            return d;
        };
        match d.state {
            DecisionState::Ambiguous => {
                d.winner = Some(winner);
                d.selection_basis = Some(SelectionBasis::CourtesyPair);
                d.state = DecisionState::Resolved;
                d.reason = ReasonCode::Matched;
                d.courtesy = Some(courtesy);
            }
            DecisionState::Resolved
                if d.winner().map(|w| &w.intent) == Some(&d.candidates[winner].intent) =>
            {
                d.courtesy = Some(courtesy);
            }
            _ => {}
        }
        d
    }

    /// A resolved intent with an action: the values from the winner's
    /// evidence, or the first slot to ask for. Nothing for any other state,
    /// so UNKNOWN and AMBIGUOUS never call anything.
    fn with_action(&self, mut d: Decision) -> Decision {
        if d.state != DecisionState::Resolved {
            return d;
        }
        let Some(winner) = d.winner() else {
            return d;
        };
        let Some(def) = self.actions.iter().find(|a| a.intent == winner.intent) else {
            return d;
        };
        let found = winner.spans.iter().find_map(|&(start, end)| {
            let source = d.matching_text.get(start..end)?;
            // The most specific template that matches, else the first.
            self.rules
                .iter()
                .zip(&self.templates)
                .filter(|(r, _)| r.intent == def.intent)
                .flat_map(|(_, ts)| ts)
                .filter_map(|t| Some((t.literal_len(), t.values(source, &self.view_endings)?)))
                .min_by_key(|&(len, _)| std::cmp::Reverse(len))
                .map(|(_, values)| values)
        });
        match found {
            Some(values) => {
                let args = def
                    .slots
                    .iter()
                    .filter_map(|(name, _)| values.iter().find(|(n, _)| n == name).cloned())
                    .collect::<Vec<_>>();
                match def
                    .slots
                    .iter()
                    .find(|(n, _)| !args.iter().any(|(a, _)| a == n))
                {
                    Some((n, _)) => d.missing = Some(n.clone()),
                    None => {
                        d.action = Some(Action {
                            name: def.name.clone(),
                            args,
                            confirm: def.confirm,
                        })
                    }
                }
            }
            None => match def.slots.first() {
                Some((n, _)) => d.missing = Some(n.clone()),
                None => {
                    d.action = Some(Action {
                        name: def.name.clone(),
                        args: Vec::new(),
                        confirm: def.confirm,
                    })
                }
            },
        }
        d
    }

    /// Tim's reply once the program has called `action` (`INTENT/done` or
    /// `INTENT/failed`, with `{result}` and the slots filled); `None` for a
    /// function no rules file declares. Always the first reply; see
    /// [`Engine::action_reply_at`].
    pub fn action_reply(&self, action: &Action, outcome: &ActionOutcome) -> Option<String> {
        self.action_reply_at(action, outcome, 0)
    }

    /// `action_reply` using the reply after `count` earlier ones, back to the
    /// first at the end of the list. Count done and failed apart.
    pub fn action_reply_at(
        &self,
        action: &Action,
        outcome: &ActionOutcome,
        count: u32,
    ) -> Option<String> {
        let (ActionOutcome::Done(result) | ActionOutcome::Failed(result)) = outcome;
        let mut values = arg_refs(Some(action));
        values.push(("result", result));
        self.responses
            .pick_with(&self.outcome_slot(action, outcome)?, None, count, &values)
    }

    /// The reply list for `outcome` of `action`.
    pub(crate) fn outcome_slot(&self, action: &Action, outcome: &ActionOutcome) -> Option<Slot> {
        let def = self.actions.iter().find(|a| a.name == action.name)?;
        let path = match outcome {
            ActionOutcome::Done(_) => Path::Done,
            ActionOutcome::Failed(_) => Path::Failed,
        };
        Some(Slot::Engine(def.intent.clone(), path))
    }

    /// The text in view form with its endings cut, as layer 2 compares a
    /// clause; `None` for empty or format-only text.
    fn bare(&self, cps: &[u32]) -> Result<Option<Vec<u32>>, InvalidInput> {
        let n = normalize(cps)?;
        if n.kind != TextKind::Content {
            return Ok(None);
        }
        let v = view(&n.text).text;
        let len = without_endings(&v, &self.view_endings);
        Ok(Some(v[..len].to_vec()))
    }

    /// Whether the whole text answers yes (`Some(true)`) or no
    /// (`Some(false)`) by `confirm_words`; `None` for anything else.
    pub fn confirmation(&self, cps: &[u32]) -> Result<Option<bool>, InvalidInput> {
        Ok(self.bare(cps)?.and_then(|b| {
            if self.confirm_yes.contains(&b) {
                Some(true)
            } else if self.confirm_no.contains(&b) {
                Some(false)
            } else {
                None
            }
        }))
    }

    /// The text if it is only a number (Thai or ASCII digits, endings
    /// allowed), in ASCII digits.
    pub(crate) fn number_alone(&self, cps: &[u32]) -> Result<Option<String>, InvalidInput> {
        Ok(self.bare(cps)?.and_then(|b| {
            b.iter()
                .map(|&cp| match cp {
                    0x30..=0x39 => char::from_u32(cp),
                    0x0E50..=0x0E59 => char::from_u32(cp - 0x0E50 + 0x30),
                    _ => None,
                })
                .collect::<Option<String>>()
        }))
    }

    /// The action `name` with `args`, as the rules files declare it.
    pub(crate) fn action_named(&self, name: &str, args: Vec<(String, String)>) -> Option<Action> {
        let def = self.actions.iter().find(|a| a.name == name)?;
        Some(Action {
            name: def.name.clone(),
            args,
            confirm: def.confirm,
        })
    }

    /// The intent of the action `name`.
    pub(crate) fn action_intent(&self, name: &str) -> Option<&Intent> {
        self.actions
            .iter()
            .find(|a| a.name == name)
            .map(|a| &a.intent)
    }

    /// The reply list `AGENT/<name>`.
    pub(crate) fn agent_replies(&self, name: &'static str) -> Option<&[String]> {
        self.responses.list_of(&Slot::Agent(name))
    }

    /// The reply before `action` is called (`INTENT/matched` with its values):
    /// the question for an action to confirm.
    pub(crate) fn action_question(&self, action: &Action) -> Option<String> {
        let def = self.actions.iter().find(|a| a.name == action.name)?;
        self.responses.pick_with(
            &Slot::Engine(def.intent.clone(), Path::Matched),
            None,
            0,
            &arg_refs(Some(action)),
        )
    }

    /// The functions the rules files declare.
    pub fn actions(&self) -> &[ActionDef] {
        &self.actions
    }

    /// The intent named `name`: built-in, or declared in the rules files.
    pub fn intent(&self, name: &str) -> Option<Intent> {
        Intent::from_name(name)
            .or_else(|| self.declared.iter().find(|i| i.as_str() == name).cloned())
    }

    /// The intents the rules files declared, in order.
    pub fn declared_intents(&self) -> &[Intent] {
        &self.declared
    }

    pub(crate) fn names(&self) -> Option<&NameGrammar> {
        self.names.as_ref()
    }

    /// The reply for the `count`-th earlier answer of `slot`, `{name}` filled.
    pub(crate) fn reply(&self, slot: &Slot, name: Option<&str>, count: u32) -> Option<String> {
        self.responses.pick(slot, name, count)
    }

    /// `reply` with an action's values filled.
    pub(crate) fn reply_with(
        &self,
        slot: &Slot,
        name: Option<&str>,
        count: u32,
        action: Option<&Action>,
    ) -> Option<String> {
        self.responses
            .pick_with(slot, name, count, &arg_refs(action))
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

/// An action's values as placeholder pairs.
pub(crate) fn arg_refs(action: Option<&Action>) -> Vec<(&str, &str)> {
    action
        .map(|a| {
            a.args
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect()
        })
        .unwrap_or_default()
}

/// A courtesy reply and the main reply, in the order the user wrote them.
pub(crate) fn join(courtesy: &str, main: &str, courtesy_first: bool) -> String {
    if courtesy_first {
        format!("{courtesy} {main}")
    } else {
        format!("{main} {courtesy}")
    }
}

/// Spans in view coordinates moved back to the normalized text.
fn to_source(
    v: &View,
    candidates: Vec<Candidate>,
    context: Vec<ContextEvidence>,
) -> (Vec<Candidate>, Vec<ContextEvidence>) {
    let map = |s: Span| v.source_span(s);
    let candidates = candidates
        .into_iter()
        .map(|c| Candidate {
            spans: c.spans.into_iter().map(map).collect(),
            ..c
        })
        .collect();
    let context = context
        .into_iter()
        .map(|mut c| {
            c.context_span = map(c.context_span);
            for role in &mut c.roles {
                role.span = map(role.span);
            }
            c
        })
        .collect();
    (candidates, context)
}

fn resolved(
    kind: TextKind,
    text: Vec<u32>,
    candidates: Vec<Candidate>,
    context: Vec<ContextEvidence>,
    layer: u8,
) -> Decision {
    let (winner, selection_basis) = select(&candidates, &context);
    let (state, reason) = content_state(&candidates, winner);
    Decision {
        selection_basis,
        winner,
        ..decision(kind, text, candidates, context, layer, state, reason)
    }
}

fn decision(
    kind: TextKind,
    matching_text: Vec<u32>,
    candidates: Vec<Candidate>,
    context: Vec<ContextEvidence>,
    layer: u8,
    state: DecisionState,
    reason: ReasonCode,
) -> Decision {
    Decision {
        kind,
        matching_text,
        candidates,
        context,
        state,
        reason,
        selection_basis: None,
        winner: None,
        layer,
        courtesy: None,
        action: None,
        missing: None,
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
        assert_eq!(engine.rules().iter().filter(|r| r.layer == 1).count(), 10);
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
        let engine = Engine::builtin();
        let all = Intent::BUILTIN
            .into_iter()
            .chain(engine.declared_intents().iter().cloned());
        for intent in all {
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
                    engine.responses.first(intent.clone(), path).is_some(),
                    reachable,
                    "{intent:?}/{path:?}"
                );
            }
        }
    }
}
