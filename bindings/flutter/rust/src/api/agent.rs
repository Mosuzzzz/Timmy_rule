//! The agent for Dart: the core decides (`AgentCore`); Dart's `TimAgent`
//! (lib/src/agent.dart) only calls the function the core names and passes
//! its result back. Conversion only.

use flutter_rust_bridge::frb;
use timmy_core::{Action, ActionOutcome, Agent, AgentCore, AgentStep, Tool};

use super::tim::TimAction;

/// A tool as Dart declares it, without its function.
#[derive(Debug, Clone)]
pub struct TimToolSpec {
    pub name: String,
    pub when: Vec<String>,
    pub ask: Option<String>,
    pub confirm: Option<String>,
    pub reply: Option<String>,
    pub failed: Option<String>,
}

/// One step: either `say` (Tim's reply) or `call` (run this tool, then
/// `finish`).
#[derive(Debug, Clone)]
pub struct TimStep {
    pub say: Option<String>,
    pub call: Option<TimAction>,
}

/// The agent's decisions for one conversation.
#[frb(opaque)]
#[derive(Debug, Clone)]
pub struct TimAgentCore {
    core: AgentCore,
}

impl TimAgentCore {
    /// Tim with these tools and rules files of your own (their text).
    #[frb(sync)]
    pub fn create(tools: Vec<TimToolSpec>, overlays: Vec<String>) -> Result<TimAgentCore, String> {
        let mut builder = Agent::builder();
        for json in &overlays {
            builder = builder.rules(json);
        }
        for spec in tools {
            let mut tool = Tool::new(&spec.name);
            for sentence in &spec.when {
                tool = tool.when(sentence);
            }
            if let Some(t) = &spec.ask {
                tool = tool.ask(t);
            }
            if let Some(t) = &spec.confirm {
                tool = tool.confirm(t);
            }
            if let Some(t) = &spec.reply {
                tool = tool.reply(t);
            }
            if let Some(t) = &spec.failed {
                tool = tool.failed(t);
            }
            builder = builder.tool(tool);
        }
        let core = builder.build_core().map_err(|e| e.to_string())?;
        core.check_tools().map_err(|e| e.to_string())?;
        Ok(TimAgentCore { core })
    }

    #[frb(sync, getter)]
    pub fn tools(&self) -> Vec<String> {
        self.core.tools().to_vec()
    }

    #[frb(sync)]
    pub fn chat(&mut self, code_points: Vec<u32>) -> Result<TimStep, String> {
        let step = self
            .core
            .chat_code_points(&code_points)
            .map_err(|e| e.to_string())?;
        Ok(match step {
            AgentStep::Say(text) => TimStep {
                say: Some(text),
                call: None,
            },
            AgentStep::Call(action) => TimStep {
                say: None,
                call: Some(TimAction::from(&action)),
            },
        })
    }

    /// Tim's reply after the tool ran: `ok` and its result or error text.
    #[frb(sync)]
    pub fn finish(&mut self, action: TimAction, ok: bool, result: String) -> String {
        let outcome = if ok {
            ActionOutcome::Done(result)
        } else {
            ActionOutcome::Failed(result)
        };
        self.core.finish(&Action::from(action), &outcome)
    }

    #[frb(sync)]
    pub fn reset(&mut self) {
        self.core.reset();
    }
}
