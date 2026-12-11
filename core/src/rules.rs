//! Intents and rules. The rule content lives in `rules/th.json` and is
//! checked by `config`.

use std::sync::Arc;

/// The prototype's eight intents, which the code knows by name, and intents
/// a rules file declares in `intents` (the small talk of M8, or anyone's own
/// topics), which only the data knows.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Intent {
    Greeting,
    BotIdentity,
    BotCapabilities,
    Thanks,
    Farewell,
    Help,
    Unknown,
    EmptyInput,
    /// Declared in a rules file; the name passed [`Intent::is_custom_name`].
    Custom(Arc<str>),
}

/// Longest name a rules file may declare.
pub const MAX_INTENT_NAME: usize = 48;

impl Intent {
    /// The intents the code knows.
    pub const BUILTIN: [Intent; 8] = [
        Self::Greeting,
        Self::BotIdentity,
        Self::BotCapabilities,
        Self::Thanks,
        Self::Farewell,
        Self::Help,
        Self::Unknown,
        Self::EmptyInput,
    ];

    pub fn as_str(&self) -> &str {
        match self {
            Self::Greeting => "GREETING",
            Self::BotIdentity => "BOT_IDENTITY",
            Self::BotCapabilities => "BOT_CAPABILITIES",
            Self::Thanks => "THANKS",
            Self::Farewell => "FAREWELL",
            Self::Help => "HELP",
            Self::Unknown => "UNKNOWN",
            Self::EmptyInput => "EMPTY_INPUT",
            Self::Custom(name) => name,
        }
    }

    /// The built-in intent named `name`, as `as_str` spells it. Declared
    /// intents are found with `Engine::intent`.
    pub fn from_name(name: &str) -> Option<Intent> {
        Self::BUILTIN.into_iter().find(|i| i.as_str() == name)
    }

    /// Whether a rules file may declare `name`: `[A-Z][A-Z0-9_]*`, at most
    /// `MAX_INTENT_NAME` long, and not a built-in name or `SESSION` (the
    /// prefix of the session's reply keys).
    pub fn is_custom_name(name: &str) -> bool {
        let mut chars = name.chars();
        name.len() <= MAX_INTENT_NAME
            && chars.next().is_some_and(|c| c.is_ascii_uppercase())
            && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
            && name != "SESSION"
            && Self::from_name(name).is_none()
    }

    /// Never the winning topic of a rule-declared courtesy, a courtesy
    /// itself, or a declared name.
    pub(crate) fn is_reserved(&self) -> bool {
        matches!(self, Self::Unknown | Self::EmptyInput)
    }
}

/// An authored rule: whole-clause literal phrases and contextual signals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub id: String,
    pub intent: Intent,
    /// Higher wins within an intent.
    pub priority: i64,
    /// 0, 1 or 2; higher wins within an intent at equal priority.
    pub specificity: u8,
    /// 1: phrases also match exactly in layer 1 (the prototype's rules).
    /// 2: phrases match only in the layer-2 view (rules added from M5).
    pub layer: u8,
    /// Literals that must equal a whole clause.
    pub phrases: Vec<Vec<u32>>,
    /// Literals that count only as the evidence captured by a context pattern.
    pub signals: Vec<Vec<u32>>,
    /// Safe keywords found anywhere in the text (layer 3), subject to the
    /// file's keyword filters.
    pub keywords: Vec<Vec<u32>>,
}

/// The literals one layer compares against, per rule (same order as rules).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Literals {
    pub(crate) phrases: Vec<Vec<u32>>,
    pub(crate) signals: Vec<Vec<u32>>,
}
