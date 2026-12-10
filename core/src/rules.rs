//! Intents, rules and the built-in rule set ported from the prototype's
//! `thai_ai/matching.py` (`_DEFAULT_RULES`) at `ec0c0cc`.
//!
//! M4 moves this content to `rules/th.json`; until then the phrase expansion
//! below mirrors the prototype's `_question_phrases` exactly, in the same order.

use crate::text::code_points;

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
}

impl Rule {
    pub(crate) fn has_phrase(&self, clause: &[u32]) -> bool {
        self.phrases.iter().any(|p| p == clause)
    }

    pub(crate) fn has_signal(&self, clause: &[u32]) -> bool {
        self.signals.iter().any(|p| p == clause)
    }
}

fn rule(id: &str, intent: Intent, specificity: u8, phrases: &[String], signals: &[&str]) -> Rule {
    Rule {
        id: id.to_owned(),
        intent,
        priority: 0,
        specificity,
        phrases: phrases.iter().map(|p| code_points(p)).collect(),
        signals: signals.iter().map(|p| code_points(p)).collect(),
    }
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

const EXPLICIT_ADDRESSEES: [&str; 2] = ["คุณ", "คุณ "];
const QUESTION_ADDRESSEES: [&str; 3] = ["", "คุณ", "คุณ "];
const NAME_QUESTION_CORE: &str = "ชื่ออะไร";
const HELP_CAPABILITY_CORES: [&str; 1] = ["ช่วยอะไรได้บ้าง"];

/// `addressee + core + particle + punctuation` in `itertools.product` order.
fn question_phrases(addressees: &[&str], cores: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for addressee in addressees {
        for core in cores {
            for particle in ["", "ครับ", "คะ"] {
                for punctuation in ["", "?"] {
                    out.push(format!("{addressee}{core}{particle}{punctuation}"));
                }
            }
        }
    }
    out
}

fn indirect_name_questions() -> Vec<String> {
    [("ไม่ทราบว่า", "ครับ"), ("อยากรู้ว่า", "")]
        .iter()
        .map(|(frame, ending)| format!("{frame}คุณ{NAME_QUESTION_CORE}{ending}"))
        .collect()
}

fn action_capability_cores() -> Vec<String> {
    let mut out = Vec::new();
    for question in ["อะไร", "ไร"] {
        for range_suffix in ["", "บ้าง"] {
            out.push(format!("ทำ{question}ได้{range_suffix}"));
        }
    }
    out
}

/// The prototype's `_DEFAULT_RULES`, in order.
pub(crate) fn builtin_rules() -> Vec<Rule> {
    let help_cores = strings(&HELP_CAPABILITY_CORES);
    let identity = [
        strings(&["คุณคือใคร", "คุณเป็นใครครับ"]),
        question_phrases(&QUESTION_ADDRESSEES, &[NAME_QUESTION_CORE.to_owned()]),
        indirect_name_questions(),
    ]
    .concat();
    let capabilities = [
        strings(&[
            "ขอบเขตความสามารถของคุณคืออะไร",
            "คุณช่วยเรื่องอะไรได้บ้าง",
            "คุณทำอะไรไม่ได้บ้าง",
        ]),
        question_phrases(&QUESTION_ADDRESSEES, &action_capability_cores()),
        question_phrases(&EXPLICIT_ADDRESSEES, &help_cores),
    ]
    .concat();
    let short_request: Vec<String> = ["", "ครับ", "ค่ะ"]
        .iter()
        .map(|p| format!("ช่วยหน่อย{p}"))
        .collect();

    vec![
        rule(
            "greeting.direct",
            Intent::Greeting,
            1,
            &strings(&["สวัสดีครับ", "สวัสดีตอนเช้าค่ะ", "หวัดดี", "ทักทายครับ"]),
            &["สวัสดี", "ทักทาย"],
        ),
        rule("identity.direct", Intent::BotIdentity, 1, &identity, &[]),
        rule(
            "identity.bot-reference",
            Intent::BotIdentity,
            2,
            &strings(&["นี่คือบอตอะไร", "คุณเป็นบอตใช่ไหม", "ขอทราบชื่อบอตหน่อยค่ะ"]),
            &[],
        ),
        rule(
            "capabilities.direct",
            Intent::BotCapabilities,
            1,
            &capabilities,
            &[],
        ),
        rule(
            "capabilities.bot-reference",
            Intent::BotCapabilities,
            2,
            &strings(&["ระบบนี้รองรับการสนทนาเรื่องอะไร", "บอตนี้ทำอะไรได้บ้าง"]),
            &[],
        ),
        rule(
            "capabilities.short-question",
            Intent::BotCapabilities,
            1,
            &question_phrases(&[""], &help_cores),
            &[],
        ),
        rule(
            "thanks.direct",
            Intent::Thanks,
            1,
            &strings(&[
                "ขอบคุณครับ",
                "ขอบใจนะ",
                "ขอบคุณมากค่ะ",
                "ขอบคุณสำหรับความช่วยเหลือ",
                "ขอบคุณ",
            ]),
            &[],
        ),
        rule(
            "farewell.direct",
            Intent::Farewell,
            1,
            &strings(&["ลาก่อน", "แล้วพบกันใหม่ครับ", "ขอตัวก่อนนะ", "ไปก่อนนะคะ"]),
            &[],
        ),
        rule(
            "help.general",
            Intent::Help,
            1,
            &strings(&[
                "ช่วยด้วยครับ",
                "ขอความช่วยเหลือหน่อยค่ะ",
                "ช่วยฉันหน่อย",
                "ช่วยแนะนำวิธีเริ่มต้นหน่อย",
                "ช่วยเริ่มให้หน่อย",
            ]),
            &["ช่วย"],
        ),
        rule("help.short-request", Intent::Help, 1, &short_request, &[]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{TextKind, normalize};

    fn is_rule_id(id: &str) -> bool {
        let mut chars = id.chars();
        chars
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-')
    }

    #[test]
    fn builtin_rules_meet_prototype_invariants() {
        let rules = builtin_rules();
        assert_eq!(rules.len(), 10);
        let mut ids: Vec<&str> = rules.iter().map(|r| r.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), rules.len(), "rule ids must be unique");
        for r in &rules {
            assert!(is_rule_id(&r.id), "{}", r.id);
            assert_ne!(r.intent, Intent::EmptyInput);
            assert!(r.specificity <= 2);
            assert!(!r.phrases.is_empty());
            for list in [&r.phrases, &r.signals] {
                let mut sorted = list.clone();
                sorted.sort();
                sorted.dedup();
                assert_eq!(sorted.len(), list.len(), "duplicate literal in {}", r.id);
                for p in list {
                    let n = normalize(p).expect("valid literal");
                    assert_eq!(n.kind, TextKind::Content);
                    assert_eq!(&n.text, p, "literal must already be normalized");
                }
            }
        }
    }
}
