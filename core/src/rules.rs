//! Intents and rules. The rule content lives in `rules/th.json` and is
//! checked by `config`.

/// The eight V0.1 intents, then the small-talk intents (M8, first set
/// chosen 11 Dec 2569).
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
    HowAreYou,
    EatenYet,
    Acknowledge,
    Laugh,
    FeelTired,
    FeelSleepy,
    FeelBored,
    FeelSad,
    FeelHappy,
    Praise,
    Complaint,
}

impl Intent {
    pub const ALL: [Intent; 19] = [
        Self::Greeting,
        Self::BotIdentity,
        Self::BotCapabilities,
        Self::Thanks,
        Self::Farewell,
        Self::Help,
        Self::Unknown,
        Self::EmptyInput,
        Self::HowAreYou,
        Self::EatenYet,
        Self::Acknowledge,
        Self::Laugh,
        Self::FeelTired,
        Self::FeelSleepy,
        Self::FeelBored,
        Self::FeelSad,
        Self::FeelHappy,
        Self::Praise,
        Self::Complaint,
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
            Self::HowAreYou => "HOW_ARE_YOU",
            Self::EatenYet => "EATEN_YET",
            Self::Acknowledge => "ACKNOWLEDGE",
            Self::Laugh => "LAUGH",
            Self::FeelTired => "FEEL_TIRED",
            Self::FeelSleepy => "FEEL_SLEEPY",
            Self::FeelBored => "FEEL_BORED",
            Self::FeelSad => "FEEL_SAD",
            Self::FeelHappy => "FEEL_HAPPY",
            Self::Praise => "PRAISE",
            Self::Complaint => "COMPLAINT",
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
