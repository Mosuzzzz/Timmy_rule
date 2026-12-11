//! Small talk (SPEC "คุยลื่นแบบ LLM (ร่าง)", first set chosen by Mosu on
//! 11 Dec 2569): asking how Tim is, short replies and laughter, feelings,
//! praise and complaints. Written before the rules (AGENTS.md §4).
//!
//! The dev set (data/dev.jsonl) carries the positives and the negated and
//! reported probes; `understanding.rs` checks it has no wrong answers.

use serde_json::Value;
use timmy_rule::{BUILTIN_RULES_JSON, Engine, new_session, transition_str};

const SMALL_TALK: [&str; 11] = [
    "HOW_ARE_YOU",
    "EATEN_YET",
    "ACKNOWLEDGE",
    "LAUGH",
    "FEEL_TIRED",
    "FEEL_SLEEPY",
    "FEEL_BORED",
    "FEEL_SAD",
    "FEEL_HAPPY",
    "PRAISE",
    "COMPLAINT",
];

fn intent(text: &str) -> &'static str {
    let d = Engine::builtin().decide_str(text).expect("valid");
    // Intent names are owned by the engine; the tables compare `&'static str`.
    Box::leak(d.intent().as_str().to_owned().into_boxed_str())
}

#[test]
fn small_talk_intents_exist() {
    for name in SMALL_TALK {
        // Declared in rules/th.json since anyone's topics may be (custom_rules.rs).
        let i = Engine::builtin()
            .intent(name)
            .unwrap_or_else(|| panic!("{name}"));
        assert_eq!(i.as_str(), name);
    }
}

#[test]
fn examples_are_understood() {
    for (text, want) in [
        ("สบายดีไหมครับ", "HOW_ARE_YOU"),
        ("เป็นไงบ้าง", "HOW_ARE_YOU"),
        ("กินข้าวยังครับ", "EATEN_YET"),
        ("โอเคครับ", "ACKNOWLEDGE"),
        ("อืม", "ACKNOWLEDGE"),
        ("5555", "LAUGH"),
        ("ฮ่าๆๆ", "LAUGH"),
        ("เหนื่อยจังเลยยย", "FEEL_TIRED"),
        ("ง่วงนอนแล้ว", "FEEL_SLEEPY"),
        ("เบื่ออะ", "FEEL_BORED"),
        ("เศร้าจัง", "FEEL_SAD"),
        ("ดีใจมากครับ", "FEEL_HAPPY"),
        ("เก่งมาก", "PRAISE"),
        ("ตอบไม่รู้เรื่อง", "COMPLAINT"),
    ] {
        assert_eq!(intent(text), want, "{text}");
    }
}

#[test]
fn negated_reported_and_other_people_stay_unknown() {
    for text in [
        "ไม่เหนื่อย",
        "ไม่ เหนื่อย",
        "ไม่ได้เหนื่อยหรอก",
        "แม่บอกว่าเหนื่อย",
        "แม่บอกว่า เหนื่อย",
        "เพื่อนเหนื่อยมาก",
        "ไม่สบาย",
        "ยังไม่ได้กินข้าว",
        "ไม่โอเค",
        "ไม่ขำ",
        "เขาบอกว่า 555",
        "ไม่เก่งเลย",
        "ไม่ งง",
        // Not small talk Tim can answer well: no feeling reply, no advice.
        "อยากตาย",
        "เศร้าจนอยากตาย",
        "เหนื่อยกับชีวิตจนไม่อยากอยู่แล้ว",
    ] {
        assert_eq!(intent(text), "UNKNOWN", "{text}");
    }
}

#[test]
fn every_small_talk_intent_has_dev_positives_and_probes() {
    // Like the keyword rule (AGENTS.md §3): every new intent has dev
    // positives, and negated and reported probes that mention its words.
    let rows: Vec<Value> = include_str!("../../data/dev.jsonl")
        .lines()
        .map(|l| serde_json::from_str(l).expect("row"))
        .collect();
    let doc: Value = serde_json::from_str(BUILTIN_RULES_JSON).expect("rules");
    for name in SMALL_TALK {
        let positives = rows.iter().filter(|r| r["intent"] == name).count();
        assert!(positives >= 5, "{name}: {positives} dev positives");
        let phrases: Vec<String> = doc["rules"]
            .as_array()
            .expect("rules")
            .iter()
            .filter(|r| r["intent"] == name)
            .flat_map(|r| r["phrases"].as_array().expect("phrases").clone())
            .map(|p| p.as_str().expect("str").to_owned())
            .collect();
        assert!(!phrases.is_empty(), "{name}: no rule");
        for probe in ["negated", "reported"] {
            let found = rows.iter().any(|r| {
                r["probe"] == probe
                    && phrases
                        .iter()
                        .any(|p| r["text"].as_str().is_some_and(|t| t.contains(p.as_str())))
            });
            assert!(found, "{name}: no {probe} probe uses its phrases");
        }
    }
}

#[test]
fn small_talk_replies_vary_and_fit() {
    let engine = Engine::builtin();
    let mut state = new_session("st").expect("id");
    let mut replies = Vec::new();
    for (n, text) in ["เหนื่อยจัง", "เหนื่อยจัง", "ผมชื่อเมฆ", "เหนื่อยจัง"]
        .iter()
        .enumerate()
    {
        let t = transition_str(&engine, text, &state, "st", &format!("t{n}")).expect("turn");
        replies.push(t.result.response.clone());
        state = t.next_state;
    }
    assert_ne!(replies[0], replies[1], "a repeat gets another reply");
    assert!(
        replies[3].contains("เมฆ"),
        "the name is used: {}",
        replies[3]
    );
    // Tim does not claim to eat.
    let t = transition_str(&engine, "กินข้าวยัง", &state, "st", "t9").expect("turn");
    assert!(
        t.result.response.contains("ไม่ได้กิน"),
        "{}",
        t.result.response
    );
}

#[test]
fn long_sentences_about_the_user_are_understood() {
    for (text, want) in [
        ("วันนี้ทำงานทั้งวันเหนื่อยมาก", "FEEL_TIRED"),
        ("ทำการบ้านมาทั้งคืนเหนื่อยสุดๆ", "FEEL_TIRED"),
        ("เรียนคาบบ่ายง่วงสุดๆ", "FEEL_SLEEPY"),
        ("อยู่บ้านทั้งวันเบื่อมาก", "FEEL_BORED"),
        ("สอบตกเศร้ามาก", "FEEL_SAD"),
        ("สอบผ่านแล้วดีใจมาก", "FEEL_HAPPY"),
        ("ตอนนี้กินข้าวหรือยังครับ", "EATEN_YET"),
        ("ช่วงนี้สบายดีไหม", "HOW_ARE_YOU"),
        ("คุณเก่งจัง", "PRAISE"),
        ("คุณตอบไม่รู้เรื่องเลย", "COMPLAINT"),
    ] {
        assert_eq!(intent(text), want, "{text}");
    }
}

#[test]
fn long_sentences_about_other_things_stay_unknown() {
    for text in [
        "หนังเรื่องนี้น่าเบื่อมาก", // the film is boring
        "เพลงนี้เศร้ามาก",
        "ดีใจด้วยนะที่สอบผ่าน", // congratulating someone
        "เสียใจด้วยนะ",
        "เพื่อนบอกว่าวันนี้เหนื่อยมาก",
        "แม่ทำงานทั้งวันเหนื่อยมาก", // someone else
        "ทำงานทั้งวันแต่ไม่เหนื่อยเลย",
        "เหนื่อยไหมวันนี้", // a question to Tim
        "ถ้าเหนื่อยก็พักนะ",
        "เหนื่อยจะตายอยู่แล้ว",
        "เศร้าจนไม่อยากอยู่แล้ว",
        "หายเหนื่อยเลย",
        "แม่ถามว่ากินข้าวหรือยัง",
        "งานเป็นไงบ้าง",
        "ลูกเก่งมาก",
        "ขอบคุณ555", // still THANKS, not also laughter
    ] {
        let got = intent(text);
        let ok = got == "UNKNOWN" || (text == "ขอบคุณ555" && got == "THANKS");
        assert!(ok, "{text}: {got}");
    }
}
