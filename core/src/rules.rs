//! Intents and rules. The rule content lives in `rules/th.json` and is
//! checked by `config`.

/// The eight V0.1 intents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Intent {
    Greeting,
    BotIdentity,
    BotCapabilities,
    Thanks,
    Farewell,
    Help,
    Unknown,
    EmptyInput,
}

impl Intent {
    pub const ALL: [Intent; 8] = [
        Self::Greeting,
        Self::BotIdentity,
        Self::BotCapabilities,
        Self::Thanks,
        Self::Farewell,
        Self::Help,
        Self::Unknown,
        Self::EmptyInput,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Greeting => "GREETING",
            Self::BotIdentity => "BOT_IDENTITY",
            Self::BotCapabilities => "BOT_CAPABILITIES",
            Self::Thanks => "THANKS",
            Self::Farewell => "FAREWELL",
            Self::Help => "HELP",
            Self::Unknown => "UNKNOWN",
            Self::EmptyInput => "EMPTY_INPUT",
        }
    }

    /// The intent named `name`, as `as_str` spells it.
    pub fn from_name(name: &str) -> Option<Intent> {
        Self::ALL.into_iter().find(|i| i.as_str() == name)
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
    /// Literals that must equal a whole clause.
    pub phrases: Vec<Vec<u32>>,
    /// Literals that count only as the evidence captured by a context pattern.
    pub signals: Vec<Vec<u32>>,
    /// Safe keywords found anywhere in a clause (layer 3). Loaded and checked
    /// since M4; matching uses them from M5.
    pub keywords: Vec<Vec<u32>>,
}

impl Rule {
    pub(crate) fn has_phrase(&self, clause: &[u32]) -> bool {
        self.phrases.iter().any(|p| p == clause)
    }

    pub(crate) fn has_signal(&self, clause: &[u32]) -> bool {
        self.signals.iter().any(|p| p == clause)
    }
}
