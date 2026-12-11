//! The prototype's name grammar (`thai_ai/session.py` at `ec0c0cc`): which
//! sentences are about the user's name, and where the name is.
//!
//! The patterns are the prototype's, with Python's `\Z` written as `\z`.
//! Positions are code-point offsets into the stripped, NFC text.

use regex::Regex;

use crate::candidates::Span;
use crate::text::strip;

pub(crate) const NAME_LIMIT: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Interpretation {
    Introduce,
    Correct,
    Recall,
    Confirm,
    Blocked,
    Withdraw,
    Delegate,
    Affirmation,
    ThirdPartyIntroduction,
}

impl Interpretation {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Introduce => "INTRODUCE",
            Self::Correct => "CORRECT",
            Self::Recall => "RECALL",
            Self::Confirm => "CONFIRM",
            Self::Blocked => "BLOCKED",
            Self::Withdraw => "WITHDRAW",
            Self::Delegate => "DELEGATE",
            Self::Affirmation => "AFFIRMATION",
            Self::ThirdPartyIntroduction => "THIRD_PARTY_INTRODUCTION",
        }
    }

    /// The prototype's `_RULE_IDS`.
    pub fn rule_id(self) -> Option<&'static str> {
        Some(match self {
            Self::Introduce => "name.introduce",
            Self::Correct => "name.correct",
            Self::Recall => "name.recall",
            Self::Confirm => "name.confirm",
            Self::Blocked => "name.clarify",
            Self::Withdraw => "name.withdraw",
            Self::Delegate => return None,
            Self::Affirmation => "conversation.affirmation",
            Self::ThirdPartyIntroduction => "conversation.friend_name",
        })
    }
}

/// Why a name was refused or a reading was blocked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReadingReason {
    EmptyName,
    NameTooLong,
    InvalidNameValue,
    Ambiguous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Reading {
    pub(crate) interpretation: Interpretation,
    pub(crate) name_span: Option<Span>,
    pub(crate) reason: Option<ReadingReason>,
    pub(crate) cue_span: Option<Span>,
}

impl Reading {
    fn plain(interpretation: Interpretation) -> Reading {
        Reading {
            interpretation,
            name_span: None,
            reason: None,
            cue_span: None,
        }
    }

    fn refused(interpretation: Interpretation, reason: ReadingReason) -> Reading {
        Reading {
            reason: Some(reason),
            ..Reading::plain(interpretation)
        }
    }

    fn blocked(cue_span: Option<Span>) -> Reading {
        Reading {
            cue_span,
            ..Reading::refused(Interpretation::Blocked, ReadingReason::Ambiguous)
        }
    }
}

const SPEAKERS: &str = r"(?P<speaker>ผม|ฉัน|ดิฉัน)";
const DP: &str = r"(?:ครับ|ค่ะ)";
const QP: &str = r"(?:นะ|ครับ|คะ|ค่ะ)";
const CASUAL_POLITE: &str = r"(?:คับ+|คร?[้๊]า+บ+|ครับบ+|จ้ะ|จ๊ะ|จ้า+|ฮะ|ฮ่ะ)";
const FINAL_CUES: [&str; 7] = ["เอง", "แหละ", "ไหม", "มั้ย", "นะ", "คะ", "เหรอ"];

/// The compiled patterns. `full_*` match the whole text, `start_*` match at
/// the start, `end_*` match anywhere through the end, `find_*` anywhere.
#[derive(Debug, Clone)]
pub(crate) struct NameGrammar {
    start_intro: Regex,
    start_friend: Regex,
    full_affirmation: Regex,
    full_recall: Regex,
    full_confirm_tail: Regex,
    end_confirm_tail: Regex,
    full_withdraw: Regex,
    start_correction: Regex,
    full_declaration_tail: Regex,
    end_casual_tail: Regex,
    find_clause_cues: Regex,
    end_polite: Regex,
    find_ambiguous_cues: Regex,
    latin_part: Regex,
}

/// Code-point length of a string.
fn cp_len(s: &str) -> usize {
    s.chars().count()
}

impl NameGrammar {
    pub(crate) fn new() -> Result<NameGrammar, regex::Error> {
        let user_name = format!(r"{SPEAKERS} ?ชื่อ ?");
        let question_end = format!(r"(?: ?{QP})?\??");
        let confirm_tail = format!(r" ?ใช่ไหม{question_end}");
        let casual_tail = format!(r"(?:{CASUAL_POLITE}|เนอะ|เนาะ)");
        let full = |p: &str| Regex::new(&format!(r"\A(?:{p})\z"));
        let start = |p: &str| Regex::new(&format!(r"\A(?:{p})"));
        let end = |p: &str| Regex::new(&format!(r"(?:{p})\z"));
        Ok(NameGrammar {
            start_intro: start(&user_name)?,
            start_friend: start(&format!("เพื่อน ?{user_name}"))?,
            full_affirmation: full(&format!("ใช่(?: ?{DP})?"))?,
            full_recall: full(&format!("(?:แล้ว ?)?{user_name}อะไร{question_end}"))?,
            full_confirm_tail: full(&confirm_tail)?,
            end_confirm_tail: end(&confirm_tail)?,
            full_withdraw: full(&format!("ลืมชื่อ{SPEAKERS}ได้ไหม{question_end}"))?,
            start_correction: start(
                "เมื่อกี้(?:บอกชื่อผิด|(?:(?P<male>ผม)บอกชื่อผิดครับ|(?P<female>ฉัน|ดิฉัน)บอกชื่อผิดค่ะ)) จริง ๆ ",
            )?,
            full_declaration_tail: full(&format!("(?: ?(?:{DP}|{CASUAL_POLITE}))?"))?,
            end_casual_tail: end(&casual_tail)?,
            find_clause_cues: Regex::new(
                "(?:วันนี้|เมื่อกี้)(?:จะ)?(?:ไป|มา|ทำ|กิน|อยู่|คุย)|(?:แบบ|อย่าง|ตาม)ที่(?:บอก|พูด|เล่า|คุย)(?:ไว้|ไป|ก่อนหน้า|แล้ว)",
            )?,
            end_polite: end(&format!(" ?{DP}"))?,
            find_ambiguous_cues: Regex::new(
                r"อะไร|ใช่ไหม|หรือ|แต่|ถ้า|ไม่ได้|ไม่ใช่|ไม่ต้อง|บอกว่า|เรียกว่า|ก็ได้|พรุ่งนี้|แล้วคุณล่ะ|\?",
            )?,
            latin_part: full("[A-Za-z]+(?:[-'][A-Za-z]+)*")?,
        })
    }

    /// The prototype's `_interpret` on the stripped, NFC text.
    pub(crate) fn interpret(&self, text: &str) -> Reading {
        if self.full_affirmation.is_match(text) {
            return Reading::plain(Interpretation::Affirmation);
        }
        if let Some(friend) = self.start_friend.find(text) {
            let reading = self.read_payload(
                &text[friend.end()..],
                cp_len(friend.as_str()),
                Interpretation::ThirdPartyIntroduction,
            );
            if reading.name_span.is_some() {
                return reading;
            }
            return Reading::plain(Interpretation::Delegate);
        }
        if self.full_withdraw.is_match(text) {
            return Reading::plain(Interpretation::Withdraw);
        }
        if self.full_recall.is_match(text) {
            return Reading::plain(Interpretation::Recall);
        }
        let correction = self.start_correction.captures(text);
        let start = correction
            .as_ref()
            .and_then(|c| c.get(0))
            .map_or(0, |m| m.end());
        let Some(opener) = self.start_intro.captures(&text[start..]) else {
            return Reading::plain(Interpretation::Delegate);
        };
        if let Some(c) = &correction {
            let said = c.name("male").or_else(|| c.name("female"));
            let speaker = opener.name("speaker");
            if let (Some(said), Some(speaker)) = (said, speaker)
                && said.as_str() != speaker.as_str()
            {
                return Reading::plain(Interpretation::Delegate);
            }
        }
        let kind = if correction.is_some() {
            Interpretation::Correct
        } else {
            Interpretation::Introduce
        };
        let end = start + opener.get(0).map_or(0, |m| m.end());
        self.read_payload(&text[end..], cp_len(&text[..end]), kind)
    }

    fn read_payload(&self, payload: &str, offset: usize, kind: Interpretation) -> Reading {
        let allow_confirmation = kind == Interpretation::Introduce;
        if let Some(rest) = payload.strip_prefix('"') {
            let Some(close) = rest.find('"') else {
                return Reading::blocked(None);
            };
            let tail = &rest[close + 1..];
            let kind = if allow_confirmation && self.full_confirm_tail.is_match(tail) {
                Interpretation::Confirm
            } else if !self.full_declaration_tail.is_match(tail) {
                return Reading::blocked(None);
            } else {
                kind
            };
            return self.read_value(&rest[..close], offset + 1, kind, true);
        }
        if payload.contains('"') {
            return Reading::blocked(None);
        }
        if allow_confirmation && let Some(c) = self.end_confirm_tail.find(payload) {
            return self.read_value(
                &payload[..c.start()],
                offset,
                Interpretation::Confirm,
                false,
            );
        }
        let value = match self.end_polite.find(payload) {
            Some(p) => &payload[..p.start()],
            None => payload,
        };
        self.read_value(value, offset, kind, false)
    }

    fn read_value(
        &self,
        value: &str,
        offset: usize,
        kind: Interpretation,
        quoted: bool,
    ) -> Reading {
        if value.is_empty() {
            return Reading::refused(kind, ReadingReason::EmptyName);
        }
        if !quoted {
            let cue = self.guard_span(value, offset);
            if cue.is_some() || self.end_polite.is_match(value) {
                return Reading::blocked(cue);
            }
            if kind != Interpretation::Confirm
                && !value.starts_with(' ')
                && !value.ends_with(' ')
                && !value.contains("  ")
                && let Some(space) = value.find(' ')
            {
                let at = offset + cp_len(&value[..space]);
                return Reading::blocked(Some((at, at + 1)));
            }
        }
        let len = cp_len(value);
        if len > NAME_LIMIT {
            return Reading::refused(kind, ReadingReason::NameTooLong);
        }
        if !self.valid_name(value) {
            return Reading::refused(kind, ReadingReason::InvalidNameValue);
        }
        Reading {
            name_span: Some((offset, offset + len)),
            ..Reading::plain(kind)
        }
    }

    /// The earliest (then longest) cue that makes an unquoted value unclear.
    fn guard_span(&self, value: &str, offset: usize) -> Option<Span> {
        let cps = |s: &str| -> Vec<u32> { s.chars().map(u32::from).collect() };
        let has_content_before = |byte: usize| !strip(&cps(&value[..byte])).is_empty();
        let mut spans = Vec::new();
        for pattern in [&self.find_ambiguous_cues, &self.find_clause_cues] {
            if let Some(m) = pattern.find(value) {
                spans.push((cp_len(&value[..m.start()]), cp_len(&value[..m.end()])));
            }
        }
        if let Some(m) = self.end_casual_tail.find(value)
            && has_content_before(m.start())
        {
            spans.push((cp_len(&value[..m.start()]), cp_len(value)));
        }
        for cue in FINAL_CUES {
            if value.ends_with(cue) {
                let byte = value.len() - cue.len();
                if has_content_before(byte) {
                    spans.push((cp_len(&value[..byte]), cp_len(value)));
                }
            }
        }
        spans
            .into_iter()
            .min_by_key(|&(start, end)| (start, std::cmp::Reverse(end)))
            .map(|(start, end)| (offset + start, offset + end))
    }

    /// The prototype's `_valid_name`: 1–64 code points, NFC, and every
    /// space-separated part Latin or a well-formed Thai syllable run.
    pub(crate) fn valid_name(&self, value: &str) -> bool {
        let len = cp_len(value);
        (1..=NAME_LIMIT).contains(&len)
            && unicode_normalization::is_nfc(value)
            && value
                .split(' ')
                .all(|part| self.latin_part.is_match(part) || valid_thai_part(part))
    }
}

/// A leading vowel opens a new cluster; following vowels and marks need a base.
fn valid_thai_part(part: &str) -> bool {
    let mut has_base = false;
    for (index, c) in part.chars().enumerate() {
        let code = u32::from(c);
        if (0x0E01..=0x0E2E).contains(&code) {
            has_base = true;
        } else if (0x0E40..=0x0E44).contains(&code) {
            if index > 0 && !has_base {
                return false;
            }
            has_base = false;
        } else if !has_base
            || !((0x0E30..=0x0E39).contains(&code)
                || code == 0x0E45
                || (0x0E47..=0x0E4E).contains(&code))
        {
            return false;
        }
    }
    has_base
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Reading {
        NameGrammar::new()
            .expect("patterns compile")
            .interpret(text)
    }

    #[test]
    fn prototype_examples() {
        let r = read("ผมชื่อเมฆครับ");
        assert_eq!(
            (r.interpretation, r.name_span),
            (Interpretation::Introduce, Some((6, 9)))
        );
        assert_eq!(read("ผมชื่ออะไรนะ").interpretation, Interpretation::Recall);
        let r = read("ผมชื่อเมฆใช่ไหมครับ");
        assert_eq!(
            (r.interpretation, r.name_span),
            (Interpretation::Confirm, Some((6, 9)))
        );
        let r = read("ผมชื่อเมฆ ฟ้า");
        assert_eq!(
            (r.interpretation, r.cue_span),
            (Interpretation::Blocked, Some((9, 10)))
        );
        assert_eq!(read("สวัสดีครับ").interpretation, Interpretation::Delegate);
        assert_eq!(
            read("เพื่อนผมชื่อฝน").interpretation,
            Interpretation::ThirdPartyIntroduction
        );
        assert_eq!(
            read("เมื่อกี้ฉันบอกชื่อผิดค่ะ จริง ๆ ผมชื่อฟ้า").interpretation,
            Interpretation::Delegate
        );
    }

    #[test]
    fn thai_name_shapes() {
        for good in ["เมฆ", "แม่น้ำ", "ก", "เกา"] {
            assert!(valid_thai_part(good), "{good}");
        }
        for bad in ["", "เ", "ก์ ", "\u{0E31}", "เเก"] {
            assert!(!valid_thai_part(bad), "{bad}");
        }
    }
}
