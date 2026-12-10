//! Tim's replies, one per intent/path.
//!
//! These are the first replies in docs/SPEC.md ("Intent และคำตอบของรุ่นแรก").
//! M4 moves them to `rules/th.json`; M6 adds multiple replies and `{name}`.
//! The prototype's own wording is not used: layer-1 parity is checked on the
//! intent/path pair, not on the reply text.

use crate::resolver::Path;
use crate::rules::Intent;

/// Every intent/path pair a decision can produce, in the prototype's
/// `_REQUIRED_TEMPLATES`, with Tim's reply.
pub(crate) const RESPONSES: [(Intent, Path, &str); 11] = [
    (Intent::Greeting, Path::Matched, "สวัสดีครับ ยินดีที่ได้คุยด้วยครับ"),
    (
        Intent::BotIdentity,
        Path::Matched,
        "ผมชื่อ Tim เป็นผู้ช่วยคุยภาษาไทย ทำงานในเครื่องของคุณครับ",
    ),
    (
        Intent::BotCapabilities,
        Path::Matched,
        "ตอนนี้ผมทักทาย แนะนำตัว จำชื่อของคุณ และคุยภาษาไทยพื้นฐานได้ครับ",
    ),
    (Intent::Thanks, Path::Matched, "ยินดีครับ"),
    (Intent::Farewell, Path::Matched, "แล้วพบกันใหม่ครับ"),
    (Intent::Help, Path::Matched, "อยากให้ผมช่วยเรื่องอะไรครับ?"),
    (
        Intent::Unknown,
        Path::Matched,
        "ผมยังตอบเรื่องนี้ไม่ได้ครับ ลองบอกได้ไหมว่าต้องการให้ช่วยเรื่องอะไร",
    ),
    (
        Intent::Unknown,
        Path::NoMatch,
        "ผมยังตอบเรื่องนี้ไม่ได้ครับ ลองถามอีกแบบหรือเล่าเพิ่มเติมได้ไหมครับ?",
    ),
    (
        Intent::Unknown,
        Path::Ambiguity,
        "อยากให้ผมตอบเรื่องไหนก่อนครับ?",
    ),
    (
        Intent::Unknown,
        Path::FormatOnly,
        "ข้อความนี้ยังตีความไม่ได้ครับ กรุณาพิมพ์รายละเอียดเพิ่มเติมครับ",
    ),
    (Intent::EmptyInput, Path::Empty, "กรุณาพิมพ์ข้อความก่อนครับ"),
];

pub(crate) fn response_for(intent: Intent, path: Path) -> Option<&'static str> {
    RESPONSES
        .iter()
        .find(|&&(i, p, _)| i == intent && p == path)
        .map(|&(_, _, text)| text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pair_is_unique_and_nonblank() {
        for (n, &(intent, path, text)) in RESPONSES.iter().enumerate() {
            assert!(!text.trim().is_empty());
            assert!(
                RESPONSES[n + 1..]
                    .iter()
                    .all(|&(i, p, _)| (i, p) != (intent, path))
            );
        }
        // Every rule intent has a matched reply.
        for intent in Intent::ALL {
            if intent != Intent::EmptyInput {
                assert!(response_for(intent, Path::Matched).is_some());
            }
        }
    }
}
