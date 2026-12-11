//! M5: layers 2–3. Written before the rules (AGENTS.md §4).
//!
//! - the spec's examples ("เกณฑ์ว่าเสร็จ", ความเข้าใจ) are understood;
//! - negated and reported sentences never get the intent;
//! - the floor: every golden case the prototype understood keeps its intent
//!   and rule id with every layer on;
//! - the dev set: no wrong answers (the prototype's dev rate is 0.0000, and a
//!   layer may only be added if the dev wrong rate does not rise).

use serde_json::Value;
use timmy_rule::{BUILTIN_RULES_JSON, Engine, Intent};

const GOLDEN: &str = include_str!("../../tests/golden/engine.json");
const DEV: &str = include_str!("../../data/dev.jsonl");

fn intent(text: &str) -> Intent {
    Engine::builtin().process_str(text).expect("valid").intent
}

#[test]
fn spec_examples_are_understood() {
    for (text, want) in [
        ("สวัสดีค่ะ", Intent::Greeting),
        ("หวัดดีครับผม", Intent::Greeting),
        ("คุณชื่ออะไรเหรอ", Intent::BotIdentity),
        ("ขอบคุณนะครับ", Intent::Thanks),
        ("บาย", Intent::Farewell),
        ("hi", Intent::Greeting),
        ("thx", Intent::Thanks),
        ("สวัสดีค้าบบบ", Intent::Greeting),
        ("ขอบคุณสำหรับข้าวมันไก่", Intent::Thanks),
        ("Hi", Intent::Greeting),
        ("THX", Intent::Thanks),
    ] {
        assert_eq!(intent(text), want, "{text}");
    }
}

#[test]
fn negated_and_reported_sentences_are_not_understood_as_the_intent() {
    for (text, not) in [
        ("เขาไม่ขอบคุณผมเลย", Intent::Thanks),
        ("ไม่ต้องช่วยครับ", Intent::Help),
        ("ไม่ต้องช่วยค้าบบ", Intent::Help),
        ("ไม่ต้องขอบคุณหรอก", Intent::Thanks),
        ("เขาบอกว่าสวัสดีค่ะ", Intent::Greeting),
        ("แม่บอกว่าขอบคุณนะ", Intent::Thanks),
        ("เขาพูดว่า “บาย”", Intent::Farewell),
    ] {
        assert_ne!(intent(text), not, "{text}");
    }
}

#[test]
fn layer_one_alone_is_the_prototype() {
    // Layers 2–3 only run when layer 1 finds no evidence at all.
    let one = Engine::builtin().with_max_layer(1);
    for text in ["สวัสดีค่ะ", "hi", "ขอบคุณนะครับ", "บาย"]
    {
        let d = one.decide_str(text).expect("valid");
        assert_eq!(d.intent(), Intent::Unknown, "{text}");
    }
    let d = Engine::builtin().decide_str("สวัสดีค่ะ").expect("valid");
    assert_eq!(d.layer, 2);
    // Evidence spans point into the normalized text, not the matching view.
    let d = Engine::builtin().decide_str("สวัสดีค้าบบบ").expect("valid");
    assert_eq!(d.candidates[0].spans, vec![(0, 6)]);
}

#[test]
fn floor_prototype_understood_cases_keep_intent_and_rule_id() {
    let golden: Value = serde_json::from_str(GOLDEN).expect("json");
    let engine = Engine::builtin();
    let mut checked = 0;
    let mut diffs = Vec::new();
    for case in golden["cases"].as_array().expect("cases") {
        let Some(want) = case["intent"].as_str() else {
            continue;
        };
        if want == "UNKNOWN" || want == "EMPTY_INPUT" {
            continue;
        }
        let cps: Vec<u32> = match (&case["input"], &case["input_cps"]) {
            (Value::String(t), _) => t.chars().map(u32::from).collect(),
            (_, Value::Array(a)) => a.iter().map(|x| x.as_u64().expect("u64") as u32).collect(),
            _ => panic!("case without input"),
        };
        let d = engine.decide(&cps).expect("valid");
        checked += 1;
        if d.intent().as_str() != want || d.rule_id() != case["rule_id"].as_str() {
            diffs.push(format!("{:?}", case["input"]));
        }
    }
    assert!(checked > 1000, "{checked}");
    assert!(
        diffs.is_empty(),
        "{} differ: {:?}",
        diffs.len(),
        &diffs[..diffs.len().min(10)]
    );
}

#[test]
fn dev_set_has_no_wrong_answers() {
    let engine = Engine::builtin();
    let mut wrong = Vec::new();
    for line in DEV.lines().filter(|l| !l.trim().is_empty()) {
        let row: Value = serde_json::from_str(line).expect("json");
        let text = row["text"].as_str().expect("text");
        let label = row["intent"].as_str().expect("intent");
        let got = engine
            .process_str(text)
            .map(|r| r.intent)
            .unwrap_or(Intent::Unknown);
        let got = if got == Intent::EmptyInput {
            Intent::Unknown
        } else {
            got
        };
        if got != Intent::Unknown && got.as_str() != label {
            wrong.push(format!(
                "{} {text:?}: {} (label {label})",
                row["id"],
                got.as_str()
            ));
        }
    }
    assert!(wrong.is_empty(), "{} wrong on dev: {wrong:#?}", wrong.len());
}

#[test]
fn every_keyword_has_negated_and_reported_dev_cases() {
    // AGENTS.md §3: a keyword needs a negated and a reported dev sentence,
    // and the engine must not give the keyword's intent for either.
    let engine = Engine::builtin();
    let rows: Vec<Value> = DEV
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("json"))
        .collect();
    for rule in engine.rules() {
        for keyword in &rule.keywords {
            let keyword: String = keyword.iter().filter_map(|&c| char::from_u32(c)).collect();
            for probe in ["negated", "reported"] {
                let cases: Vec<&str> = rows
                    .iter()
                    .filter(|r| r["probe"] == probe)
                    .map(|r| r["text"].as_str().expect("text"))
                    .filter(|t| t.contains(&keyword))
                    .collect();
                assert!(
                    !cases.is_empty(),
                    "keyword {keyword:?} has no {probe} dev case"
                );
                for text in cases {
                    assert_ne!(
                        engine.process_str(text).expect("valid").intent,
                        rule.intent,
                        "{text}"
                    );
                }
            }
        }
    }
}

#[test]
fn spans_point_into_the_normalized_text() {
    // "ฮัลโหลลล" is 8 code points but 6 in the matching view, so every later
    // span shifts by 2 when mapped back.
    let d = Engine::builtin()
        .decide_str("ฮัลโหลลล คุณชื่ออะไรเหรอ")
        .expect("valid");
    assert_eq!(d.layer, 2);
    assert_eq!(d.intent(), Intent::BotIdentity);
    let winner = d.winner().expect("winner");
    assert_eq!(winner.spans, vec![(9, 20)]);
    let roles: Vec<_> = d.context[0].roles.iter().map(|r| r.span).collect();
    assert_eq!(roles, vec![(0, 8), (9, 20)]);
    assert_eq!(d.context[0].context_span, (0, 20));
}

#[test]
fn guarded_layer_one_evidence_stops_the_search() {
    // "ไม่ได้ขอบคุณครับ" is negated in layer 1. Without the keyword filters,
    // layer 3 alone would read thanks, so only stopping at the first layer
    // with evidence keeps it UNKNOWN.
    let mut doc: Value = serde_json::from_str(BUILTIN_RULES_JSON).expect("json");
    doc["keyword_filters"]["block_before"] = serde_json::json!([]);
    let loose = Engine::from_json(&doc.to_string()).expect("loads");
    let d = loose.decide_str("ไม่ได้ขอบคุณครับ").expect("valid");
    assert_eq!((d.intent(), d.layer), (Intent::Unknown, 1));
    // The same words without the guard reach layer 3.
    let d = loose.decide_str("ไม่ได้ขอบคุณ").expect("valid");
    assert_eq!((d.intent(), d.layer), (Intent::Thanks, 3));
}

/// Wordings the dev set showed Tim missing (11 Dec 2569), and look-alikes
/// that must stay as they are. Written before the rules.
#[test]
fn more_chat_wordings() {
    let name = |text: &str| intent(text).as_str().to_owned();
    for (text, want) in [
        ("อยู่ป่าวว", "GREETING"),
        ("มีใครอยู่มั้ย", "GREETING"),
        ("ว่าไงเพื่อน", "GREETING"),
        ("ไงแกกก", "GREETING"),
        ("หวัดดีตอนดึก 555", "GREETING"),
        ("ไม่ได้คุยกันนานเลย สบายดีไหม", "HOW_ARE_YOU"),
        ("เป็นไงบ้างง", "HOW_ARE_YOU"),
        ("เป็น AI ใช่ปะ", "BOT_IDENTITY"),
        ("เป็นมนุษย์ป่าว 555", "BOT_IDENTITY"),
        ("ใครสร้างแกมา", "BOT_IDENTITY"),
        ("ช่วยแปลภาษาได้มั้ย", "BOT_CAPABILITIES"),
        ("คุยภาษาอังกฤษได้ป่าว", "BOT_CAPABILITIES"),
        ("เขียนโค้ดเป็นปะ", "BOT_CAPABILITIES"),
        ("ซึ้งใจมากก", "THANKS"),
        ("ขอบใจหลายๆ เด้อ", "THANKS"),
        ("Thx มากๆ", "THANKS"),
        ("ช่วยได้เยอะเลยย", "THANKS"),
        ("ใจดีมากกก", "PRAISE"),
        ("บ๊ายบายย", "FAREWELL"),
        ("ออกจากแชทละนะ", "FAREWELL"),
        ("หนีไปนอนดีกว่าาา ฝันดีเด้อ", "FAREWELL"),
        ("ทำยังไงดีอะ", "HELP"),
        ("ช่วยคิดหน่อยดิ", "HELP"),
    ] {
        assert_eq!(name(text), want, "{text}");
    }
    for text in [
        // Asking about someone else, or a specific task (labeling rule 3).
        "เพื่อนเป็นมนุษย์ป่าว",
        "เขาแปลภาษาได้มั้ย",
        "ช่วยตรวจงานให้ที",
        "แม่ใจดีมาก",
        "หนังเรื่องนี้ซึ้งใจมาก",
        "ว่าไงนะ เมื่อกี้ไม่ได้ยิน",
        // A doubled consonant inside a word is not cut.
        "ธรรมดา",
    ] {
        assert_eq!(name(text), "UNKNOWN", "{text}");
    }
}
