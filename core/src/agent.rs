//! Tim as an agent in a Rust program (Mosu, 11 Dec 2569): tools are written
//! in code, the agent keeps the conversation and calls a tool when the user
//! asks for it, then answers with its result.
//!
//! ```
//! use timmy_rule::{Agent, Tool};
//!
//! let mut agent = Agent::builder()
//!     .tool(
//!         Tool::new("check_order")
//!             .when("เช็กออเดอร์ {order_no:number}")
//!             .when("เช็กออเดอร์")
//!             .ask("ขอเลขออเดอร์ด้วยครับ")
//!             .reply("ออเดอร์ {order_no}: {result}")
//!             .run(|args| Ok(format!("ส่งถึงแล้ว ({})", args.get("order_no").unwrap_or("?")))),
//!     )
//!     .build()?;
//! assert_eq!(agent.chat("เช็กออเดอร์ 1234")?, "ออเดอร์ 1234: ส่งถึงแล้ว (1234)");
//! assert_eq!(agent.chat("สวัสดีครับ")?, "สวัสดีครับ ยินดีที่ได้คุยด้วยครับ");
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! The builder turns the tools into a rules file laid over Tim's (docs/
//! CUSTOM_RULES.md) and checks it like any other, so a tool follows the same
//! rules: no call for a sentence that is negated, reported, unclear or not
//! the whole of a `when`; a missing value is asked for; a tool with
//! `confirm` is asked about in the chat and runs only after a yes
//! (`confirm_words` in `rules/th.json`). The core still does no I/O: it only
//! calls the tools the program gave it. Replies a tool does not set come
//! from `AGENT/…` in `rules/th.json`.

use serde_json::{Value, json};

use crate::actions::{Action, ActionOutcome, SlotKind, is_action_name};
use crate::config::{ConfigError, ConfigErrorKind};
use crate::engine::{BUILTIN_RULES_JSON, Engine};
use crate::session::{SessionError, SessionState, new_session, reset_session, transition};
use crate::text::code_points;

/// Longest tool name: its intent is `TOOL_<NAME>`, at most 48 long.
pub const MAX_TOOL_NAME: usize = 40;

const SESSION_ID: &str = "agent";

/// The values a tool gets, by slot name, in the order the slots first appear
/// in its `when`s.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Args(Vec<(String, String)>);

impl Args {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }
}

/// What a tool runs: its result text, or why it failed.
type Run = Box<dyn FnMut(&Args) -> Result<String, String> + Send>;

/// A tool's name and its code, if it was given.
type NamedRun = (String, Option<Run>);

/// One function the agent may call.
pub struct Tool {
    name: String,
    when: Vec<String>,
    ask: Option<String>,
    confirm: Option<String>,
    reply: Option<String>,
    failed: Option<String>,
    run: Option<Run>,
}

impl std::fmt::Debug for Tool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tool")
            .field("name", &self.name)
            .field("when", &self.when)
            .finish_non_exhaustive()
    }
}

impl Tool {
    /// A tool named `name`: `[a-z][a-z0-9_]*`, at most `MAX_TOOL_NAME` long.
    pub fn new(name: &str) -> Tool {
        Tool {
            name: name.to_owned(),
            when: Vec::new(),
            ask: None,
            confirm: None,
            reply: None,
            failed: None,
            run: None,
        }
    }

    /// A sentence that calls the tool, matched whole after endings such as
    /// "ครับ" are cut. `{name:number}` (Thai or ASCII digits) and `{name}` or
    /// `{name:text}` (one to three words) mark the values. A sentence with no
    /// value makes Tim ask for them (`ask`).
    pub fn when(mut self, sentence: &str) -> Tool {
        self.when.push(sentence.to_owned());
        self
    }

    /// What Tim says when a value is missing.
    pub fn ask(mut self, reply: &str) -> Tool {
        self.ask = Some(reply.to_owned());
        self
    }

    /// Ask this question first (with the values filled) and run only after
    /// the user answers yes: for what cannot be undone.
    pub fn confirm(mut self, question: &str) -> Tool {
        self.confirm = Some(question.to_owned());
        self
    }

    /// Tim's reply after the tool worked: `{result}` and the values filled.
    pub fn reply(mut self, reply: &str) -> Tool {
        self.reply = Some(reply.to_owned());
        self
    }

    /// Tim's reply after the tool failed: `{result}` is the error text.
    pub fn failed(mut self, reply: &str) -> Tool {
        self.failed = Some(reply.to_owned());
        self
    }

    /// The function itself.
    pub fn run(mut self, f: impl FnMut(&Args) -> Result<String, String> + Send + 'static) -> Tool {
        self.run = Some(Box::new(f));
        self
    }
}

/// Builds an [`Agent`].
#[derive(Debug, Default)]
pub struct AgentBuilder {
    tools: Vec<Tool>,
    overlays: Vec<String>,
}

impl AgentBuilder {
    pub fn tool(mut self, tool: Tool) -> AgentBuilder {
        self.tools.push(tool);
        self
    }

    /// A rules file of your own laid over Tim's before the tools.
    pub fn rules(mut self, json: &str) -> AgentBuilder {
        self.overlays.push(json.to_owned());
        self
    }

    /// The agent, or why a tool or rules file was refused. Every tool needs
    /// `run`, and every function a rules file declares needs a tool
    /// ([`AgentCore::check_tools`]). Errors in a tool itself name `tools[n]`; the generated rules
    /// file is checked as the last overlay, `overlay[k]` where k is the
    /// number of `rules` files.
    pub fn build(self) -> Result<Agent, ConfigError> {
        let (core, runs) = self.assemble(true)?;
        core.check_tools()?;
        Ok(Agent {
            core,
            runs: runs
                .into_iter()
                .filter_map(|(name, run)| Some((name, run?)))
                .collect(),
        })
    }

    /// The agent's decisions without the tools' code: for a program that
    /// calls its tools itself (another language, or async code). `run` is
    /// not needed and is ignored.
    pub fn build_core(self) -> Result<AgentCore, ConfigError> {
        Ok(self.assemble(false)?.0)
    }

    fn assemble(self, need_run: bool) -> Result<(AgentCore, Vec<NamedRun>), ConfigError> {
        let texts: Vec<&str> = self.overlays.iter().map(String::as_str).collect();
        let base = Engine::from_json_with(BUILTIN_RULES_JSON, &texts)?;
        let mut runs: Vec<NamedRun> = Vec::with_capacity(self.tools.len());
        let mut lone_numbers: Vec<(String, String)> = Vec::new();
        let mut overlay =
            json!({"format": 1, "intents": [], "actions": [], "rules": [], "responses": {}});
        for (n, tool) in self.tools.into_iter().enumerate() {
            let at = format!("tools[{n}]");
            if need_run && tool.run.is_none() {
                return Err(tool_err(
                    ConfigErrorKind::InvalidAction,
                    format!("{at}.run"),
                    "a tool needs run(...)",
                ));
            }
            let seen: Vec<&str> = runs.iter().map(|(name, _)| name.as_str()).collect();
            let (name, lone, run) = add_tool(&mut overlay, tool, &at, &base, &seen)?;
            if let Some(slot) = lone {
                lone_numbers.push((name.clone(), slot));
            }
            runs.push((name, run));
        }
        let generated = overlay.to_string();
        let mut all = texts;
        all.push(&generated);
        let engine = Engine::from_json_with(BUILTIN_RULES_JSON, &all)?;
        let state = new_session(SESSION_ID).map_err(|e| ConfigError {
            kind: ConfigErrorKind::Json,
            location: "session".into(),
            detail: e.to_string(),
        })?;
        let core = AgentCore {
            engine,
            tools: runs.iter().map(|(name, _)| name.clone()).collect(),
            lone_numbers,
            state,
            turn: 0,
            pending: Pending::Nothing,
        };
        Ok((core, runs))
    }
}

fn tool_err(kind: ConfigErrorKind, at: String, detail: impl Into<String>) -> ConfigError {
    ConfigError {
        kind,
        location: at,
        detail: detail.into(),
    }
}

/// `{name:type}` → `{name}` and the slots found, in order.
fn parse_when(
    text: &str,
    slots: &mut Vec<(String, SlotKind)>,
    at: &str,
) -> Result<(String, bool), ConfigError> {
    let bad = |detail: String| tool_err(ConfigErrorKind::InvalidTemplate, at.to_owned(), detail);
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut any = false;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let tail = &rest[open + 1..];
        let close = tail.find('}').ok_or_else(|| bad("a { without }".into()))?;
        let inner = &tail[..close];
        let (name, kind) = match inner.split_once(':') {
            Some((n, k)) => (
                n,
                SlotKind::from_name(k).ok_or_else(|| bad(format!("{k}: number or text")))?,
            ),
            None => (inner, SlotKind::Text),
        };
        match slots.iter().find(|(n, _)| n == name) {
            Some((_, k)) if *k != kind => {
                return Err(bad(format!("{name} is {} elsewhere", k.as_str())));
            }
            Some(_) => {}
            None => slots.push((name.to_owned(), kind)),
        }
        out.push('{');
        out.push_str(name);
        out.push('}');
        any = true;
        rest = &tail[close + 1..];
    }
    out.push_str(rest);
    Ok((out, any))
}

fn replies(
    own: Option<String>,
    base: &Engine,
    default: &'static str,
) -> Result<Value, ConfigError> {
    match own {
        Some(text) => Ok(json!([text])),
        None => base
            .agent_replies(default)
            .map(|l| json!(l))
            .ok_or_else(|| {
                tool_err(
                    ConfigErrorKind::MissingResponse,
                    "responses".into(),
                    format!("AGENT/{default}"),
                )
            }),
    }
}

fn add_tool(
    overlay: &mut Value,
    tool: Tool,
    at: &str,
    base: &Engine,
    seen: &[&str],
) -> Result<(String, Option<String>, Option<Run>), ConfigError> {
    if !is_action_name(&tool.name) || tool.name.len() > MAX_TOOL_NAME {
        return Err(tool_err(
            ConfigErrorKind::InvalidAction,
            format!("{at}.name"),
            format!(
                "{:?}: a-z, 0-9 and _, start with a letter, at most {MAX_TOOL_NAME} long",
                tool.name
            ),
        ));
    }
    if seen.contains(&tool.name.as_str()) {
        return Err(tool_err(
            ConfigErrorKind::InvalidAction,
            format!("{at}.name"),
            format!("{} twice", tool.name),
        ));
    }
    let mut slots: Vec<(String, SlotKind)> = Vec::new();
    let (mut phrases, mut templates) = (Vec::new(), Vec::new());
    for (m, text) in tool.when.iter().enumerate() {
        let (sentence, has_slot) = parse_when(text, &mut slots, &format!("{at}.when[{m}]"))?;
        if has_slot {
            templates.push(sentence);
        } else {
            phrases.push(sentence);
        }
    }
    let intent = format!("TOOL_{}", tool.name.to_ascii_uppercase());
    let confirm = tool.confirm.is_some();
    let matched = match tool.confirm {
        Some(q) => json!([q]),
        None => replies(None, base, "MATCHED")?,
    };
    let responses = [
        (format!("{intent}/matched"), matched),
        (
            format!("{intent}/missing"),
            replies(tool.ask, base, "MISSING")?,
        ),
        (format!("{intent}/done"), replies(tool.reply, base, "DONE")?),
        (
            format!("{intent}/failed"),
            replies(tool.failed, base, "FAILED")?,
        ),
    ];
    push(overlay, "intents", json!(intent));
    push(
        overlay,
        "actions",
        json!({
            "intent": intent,
            "name": tool.name,
            "slots": slots.iter().map(|(n, k)| json!({"name": n, "type": k.as_str()})).collect::<Vec<_>>(),
            "confirm": confirm,
        }),
    );
    push(
        overlay,
        "rules",
        json!({
            "id": format!("tool.{}", tool.name.replace('_', "-")),
            "intent": intent,
            "priority": 0,
            "specificity": 1,
            "layer": 2,
            "phrases": phrases,
            "templates": templates,
        }),
    );
    if let Some(map) = overlay.get_mut("responses").and_then(Value::as_object_mut) {
        for (key, list) in responses {
            map.insert(key, list);
        }
    }
    let lone_number = match slots.as_slice() {
        [(name, SlotKind::Number)] => Some(name.clone()),
        _ => None,
    };
    Ok((tool.name, lone_number, tool.run))
}

fn push(overlay: &mut Value, key: &str, item: Value) {
    if let Some(list) = overlay.get_mut(key).and_then(Value::as_array_mut) {
        list.push(item);
    }
}

/// What the agent waits for from the next message.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Pending {
    Nothing,
    /// A yes before this action runs.
    Confirm(Action),
    /// The lone number slot of this tool.
    Number {
        tool: String,
        slot: String,
    },
}

/// What the agent does next with a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentStep {
    /// Tim's reply; nothing to call.
    Say(String),
    /// Call this tool, then pass its outcome to [`AgentCore::finish`] for
    /// the reply.
    Call(Action),
}

/// The agent's decisions for one conversation, without the tools' code:
/// what to say, which tool to call with which values, what to ask first.
/// [`Agent`] runs Rust closures on it; other programs (the Dart binding)
/// call their own functions on an [`AgentStep::Call`].
#[derive(Debug, Clone)]
pub struct AgentCore {
    engine: Engine,
    tools: Vec<String>,
    /// Tools whose only slot is a number: (tool, slot).
    lone_numbers: Vec<(String, String)>,
    state: SessionState,
    turn: u64,
    pending: Pending,
}

impl AgentCore {
    /// The engine: Tim's rules, your rules files and tools.
    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// The tool names, in the order they were given.
    pub fn tools(&self) -> &[String] {
        &self.tools
    }

    /// Refused if a rules file declares a function (`actions`) that is not
    /// one of the tools: nothing would run it.
    pub fn check_tools(&self) -> Result<(), ConfigError> {
        match self
            .engine
            .actions()
            .iter()
            .find(|a| !self.tools.contains(&a.name))
        {
            None => Ok(()),
            Some(a) => Err(tool_err(
                ConfigErrorKind::InvalidAction,
                "actions".into(),
                format!("{} is declared in a rules file but no tool runs it", a.name),
            )),
        }
    }

    /// The next step for `text`.
    pub fn chat(&mut self, text: &str) -> Result<AgentStep, SessionError> {
        self.chat_code_points(&code_points(text))
    }

    /// `chat` for code points.
    pub fn chat_code_points(&mut self, cps: &[u32]) -> Result<AgentStep, SessionError> {
        match std::mem::replace(&mut self.pending, Pending::Nothing) {
            Pending::Confirm(action) => {
                match self
                    .engine
                    .confirmation(cps)
                    .map_err(SessionError::InvalidInput)?
                {
                    Some(true) => return Ok(AgentStep::Call(action)),
                    Some(false) => return Ok(AgentStep::Say(self.cancelled())),
                    None => {}
                }
            }
            Pending::Number { tool, slot } => {
                let number = self
                    .engine
                    .number_alone(cps)
                    .map_err(SessionError::InvalidInput)?;
                if let Some(n) = number
                    && let Some(action) = self.engine.action_named(&tool, vec![(slot, n)])
                {
                    return Ok(self.act(action, None));
                }
            }
            Pending::Nothing => {}
        }
        self.turn += 1;
        let turn_id = format!("t{}", self.turn);
        let t = transition(&self.engine, cps, &self.state, SESSION_ID, &turn_id)?;
        if t.base == self.state.version {
            self.state = t.next_state;
        }
        let response = t.result.response;
        let Some(d) = t.result.delegated else {
            return Ok(AgentStep::Say(response));
        };
        if let Some(action) = d.action {
            return Ok(self.act(action, Some(response)));
        }
        let intent = d.intent();
        if let Some(missing) = d.missing
            && let Some((tool, _)) = self.lone_numbers.iter().find(|(tool, slot)| {
                *slot == missing && self.engine.action_intent(tool) == Some(&intent)
            })
        {
            self.pending = Pending::Number {
                tool: tool.clone(),
                slot: missing,
            };
        }
        Ok(AgentStep::Say(response))
    }

    /// Tim's reply once the tool of `action` has run. Call it once per call:
    /// the replies of a list take turns, done and failed apart.
    pub fn finish(&mut self, action: &Action, outcome: &ActionOutcome) -> String {
        let count = self.engine.outcome_slot(action, outcome).map_or(0, |slot| {
            let n = self.state.reply_counts.entry(slot.key()).or_insert(0);
            let before = *n;
            *n = before.saturating_add(1);
            before
        });
        self.engine
            .action_reply_at(action, outcome, count)
            .unwrap_or_else(|| {
                let (ActionOutcome::Done(r) | ActionOutcome::Failed(r)) = outcome;
                r.clone()
            })
    }

    /// Forget the conversation: the name, reply order and anything waiting.
    pub fn reset(&mut self) {
        if let Ok(state) = reset_session(&self.state, SESSION_ID) {
            self.state = state;
        }
        self.pending = Pending::Nothing;
    }

    /// Call now, or ask first if the tool needs a yes. `question` is the
    /// session's reply for the turn, used if the question cannot be built.
    fn act(&mut self, action: Action, question: Option<String>) -> AgentStep {
        if !action.confirm {
            return AgentStep::Call(action);
        }
        let asked = self.engine.action_question(&action).or(question);
        self.pending = Pending::Confirm(action);
        AgentStep::Say(asked.unwrap_or_default())
    }

    fn cancelled(&self) -> String {
        self.engine
            .agent_replies("CANCELLED")
            .and_then(|l| l.first().cloned())
            .unwrap_or_default()
    }
}

/// Tim with tools written as Rust closures, for one conversation. Replies
/// depend only on the messages so far and what the tools return.
pub struct Agent {
    core: AgentCore,
    runs: Vec<(String, Run)>,
}

impl std::fmt::Debug for Agent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Agent")
            .field("core", &self.core)
            .finish_non_exhaustive()
    }
}

impl Agent {
    pub fn builder() -> AgentBuilder {
        AgentBuilder::default()
    }

    /// The engine the agent uses: Tim's rules, your rules files and tools.
    pub fn engine(&self) -> &Engine {
        self.core.engine()
    }

    /// Tim's reply to `text`, after calling a tool if the user asked for one.
    pub fn chat(&mut self, text: &str) -> Result<String, SessionError> {
        Ok(match self.core.chat(text)? {
            AgentStep::Say(reply) => reply,
            AgentStep::Call(action) => {
                let args = Args(action.args.clone());
                let outcome = match self.runs.iter_mut().find(|(n, _)| *n == action.name) {
                    Some((_, run)) => match run(&args) {
                        Ok(r) => ActionOutcome::Done(r),
                        Err(e) => ActionOutcome::Failed(e),
                    },
                    None => ActionOutcome::Failed(String::new()),
                };
                self.core.finish(&action, &outcome)
            }
        })
    }

    /// Forget the conversation: the name, reply order and anything waiting.
    pub fn reset(&mut self) {
        self.core.reset();
    }
}
