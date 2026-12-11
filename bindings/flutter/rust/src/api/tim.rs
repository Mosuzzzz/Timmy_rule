//! What Dart sees. Text goes in as code points (`text.runes.toList()`), so a
//! lone surrogate reaches the core and is refused with a reason.

use std::sync::LazyLock;

use flutter_rust_bridge::frb;
use timmy_core::{Action, ActionOutcome, Engine, SessionState, SessionVersion, TransitionResult};

/// Tim's own rules (`rules/th.json`, embedded), built once and never changed.
static BUILTIN: LazyLock<Engine> = LazyLock::new(Engine::builtin);

/// A session version; equal versions mean the state was not changed elsewhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub session_id: String,
    pub generation: u64,
    pub revision: u64,
}

impl From<&SessionVersion> for Version {
    fn from(v: &SessionVersion) -> Version {
        Version {
            session_id: v.session_id.clone(),
            generation: v.generation,
            revision: v.revision,
        }
    }
}

/// One value of an action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionArg {
    pub name: String,
    pub value: String,
}

/// A function for the app to call (docs/CUSTOM_RULES.md).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimAction {
    pub name: String,
    pub args: Vec<ActionArg>,
    /// Ask the user before calling.
    pub confirm: bool,
}

impl From<&Action> for TimAction {
    fn from(a: &Action) -> TimAction {
        TimAction {
            name: a.name.clone(),
            args: a
                .args
                .iter()
                .map(|(name, value)| ActionArg {
                    name: name.clone(),
                    value: value.clone(),
                })
                .collect(),
            confirm: a.confirm,
        }
    }
}

impl From<TimAction> for Action {
    fn from(a: TimAction) -> Action {
        Action {
            name: a.name,
            args: a.args.into_iter().map(|x| (x.name, x.value)).collect(),
            confirm: a.confirm,
        }
    }
}

/// `processText`: like the prototype's `Result`, with the action if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimReply {
    pub intent: String,
    pub response: String,
    pub rule_id: Option<String>,
    pub action: Option<TimAction>,
}

/// A conversation's state, kept in memory by the app; never saved by Tim.
#[frb(opaque)]
#[derive(Debug, Clone)]
pub struct TimSession {
    state: SessionState,
}

impl TimSession {
    #[frb(sync, getter)]
    pub fn version(&self) -> Version {
        Version::from(&self.state.version)
    }

    /// The user's name, once known.
    #[frb(sync, getter)]
    pub fn name(&self) -> Option<String> {
        self.state.name_fact.as_ref().map(|f| f.value.clone())
    }
}

/// One turn of a session.
#[frb(non_opaque)]
#[derive(Debug, Clone)]
pub struct TimTurn {
    /// The version this turn was computed from: keep `next_state` only if it
    /// still equals the version you hold.
    pub base: Version,
    pub status: String,
    pub response: String,
    /// The engine's intent, rule and layer for a `DELEGATED` turn.
    pub intent: Option<String>,
    pub rule_id: Option<String>,
    pub layer: Option<u8>,
    pub action: Option<TimAction>,
    pub next_state: TimSession,
}

fn turn(t: TransitionResult) -> TimTurn {
    let d = t.result.delegated.as_ref();
    TimTurn {
        base: Version::from(&t.base),
        status: t.result.status.as_str().to_owned(),
        response: t.result.response.clone(),
        intent: d.map(|d| d.intent().as_str().to_owned()),
        rule_id: d.and_then(|d| d.rule_id().map(str::to_owned)),
        layer: d.map(|d| d.layer),
        action: d.and_then(|d| d.action.as_ref().map(TimAction::from)),
        next_state: TimSession {
            state: t.next_state,
        },
    }
}

fn process_with(engine: &Engine, code_points: &[u32]) -> Result<TimReply, String> {
    let r = engine.process(code_points).map_err(|e| e.to_string())?;
    Ok(TimReply {
        intent: r.intent.as_str().to_owned(),
        response: r.response,
        rule_id: r.rule_id,
        action: r.action.as_ref().map(TimAction::from),
    })
}

fn transition_with(
    engine: &Engine,
    code_points: &[u32],
    state: &TimSession,
    session_id: &str,
    turn_id: &str,
) -> Result<TimTurn, String> {
    timmy_core::transition(engine, code_points, &state.state, session_id, turn_id)
        .map(turn)
        .map_err(|e| e.to_string())
}

fn action_reply_with(
    engine: &Engine,
    action: TimAction,
    ok: bool,
    result: String,
) -> Option<String> {
    let outcome = if ok {
        ActionOutcome::Done(result)
    } else {
        ActionOutcome::Failed(result)
    };
    engine.action_reply(&Action::from(action), &outcome)
}

/// Intent, reply and rule with Tim's own rules.
#[frb(sync)]
pub fn process_text(code_points: Vec<u32>) -> Result<TimReply, String> {
    process_with(&BUILTIN, &code_points)
}

#[frb(sync)]
pub fn new_session(session_id: String) -> Result<TimSession, String> {
    timmy_core::new_session(&session_id)
        .map(|state| TimSession { state })
        .map_err(|e| e.to_string())
}

#[frb(sync)]
pub fn reset_session(state: &TimSession, session_id: String) -> Result<TimSession, String> {
    timmy_core::reset_session(&state.state, &session_id)
        .map(|state| TimSession { state })
        .map_err(|e| e.to_string())
}

/// One turn with Tim's own rules.
#[frb(sync)]
pub fn transition(
    code_points: Vec<u32>,
    state: &TimSession,
    session_id: String,
    turn_id: String,
) -> Result<TimTurn, String> {
    transition_with(&BUILTIN, &code_points, state, &session_id, &turn_id)
}

/// Tim's rules with rules files of your own laid over them, in order
/// (docs/CUSTOM_RULES.md). The app reads the files and passes their text.
#[frb(opaque)]
#[derive(Debug, Clone)]
pub struct Tim {
    engine: Engine,
}

impl Tim {
    #[frb(sync)]
    pub fn with_rules(overlays: Vec<String>) -> Result<Tim, String> {
        let texts: Vec<&str> = overlays.iter().map(String::as_str).collect();
        Engine::builtin_with(&texts)
            .map(|engine| Tim { engine })
            .map_err(|e| e.to_string())
    }

    /// The intents the rules files declared.
    #[frb(sync, getter)]
    pub fn intents(&self) -> Vec<String> {
        self.engine
            .declared_intents()
            .iter()
            .map(|i| i.as_str().to_owned())
            .collect()
    }

    #[frb(sync)]
    pub fn process_text(&self, code_points: Vec<u32>) -> Result<TimReply, String> {
        process_with(&self.engine, &code_points)
    }

    #[frb(sync)]
    pub fn transition(
        &self,
        code_points: Vec<u32>,
        state: &TimSession,
        session_id: String,
        turn_id: String,
    ) -> Result<TimTurn, String> {
        transition_with(&self.engine, &code_points, state, &session_id, &turn_id)
    }

    /// Tim's reply after the app called `action`: `ok` and its result text.
    /// `None` for a function no rules file declares.
    #[frb(sync)]
    pub fn action_reply(&self, action: TimAction, ok: bool, result: String) -> Option<String> {
        action_reply_with(&self.engine, action, ok, result)
    }
}
