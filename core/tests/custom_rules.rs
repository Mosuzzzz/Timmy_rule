//! Rules from other people: a file of their own laid over `rules/th.json`
//! that adds new intents (topics), rules and replies, or replaces a rule or a
//! reply list by its id or key. Written before the code (AGENTS.md §4).

use serde_json::{Value, json};
use timmy_rule::{ConfigErrorKind as K, Engine, new_session, transition_str};

const SHOP: &str = include_str!("../../rules/examples/shop.json");

fn shop() -> Engine {
    Engine::builtin_with(&[SHOP]).expect("the example overlay loads")
}

fn said(engine: &Engine, text: &str) -> (String, String) {
    let r = engine.process_str(text).expect("valid");
    (r.intent.as_str().to_owned(), r.response)
}

fn overlay_refused(name: &str, kind: K, at: &str, overlay: Value) {
    match Engine::builtin_with(&[&overlay.to_string()]) {
        Ok(_) => panic!("{name}: accepted"),
        Err(e) => {
            assert_eq!(e.kind, kind, "{name}: {e}");
            assert!(e.location.starts_with(at), "{name}: {e}");
        }
    }
}

fn one_intent(name: &str) -> Value {
    json!({
        "format": 1,
        "intents": [name],
        "rules": [{"id": "x.a", "intent": name, "priority": 0, "specificity": 1,
                   "layer": 2, "phrases": ["ร้านเปิดกี่โมง"]}],
        "responses": {format!("{name}/matched"): ["เปิด 9 โมงครับ"]}
    })
}

#[test]
fn the_example_adds_new_topics_and_keeps_tim() {
    let engine = shop();
    for (text, intent) in [
        ("ร้านเปิดกี่โมงครับ", "SHOP_HOURS"),
        ("ปิดกี่โมงคะ", "SHOP_HOURS"),
        ("ขอถามหน่อยวันนี้ร้านเปิดกี่โมงครับ", "SHOP_HOURS"),
        ("ร้านอยู่ไหนครับ", "SHOP_LOCATION"),
        ("สวัสดีครับ", "GREETING"),
        ("เหนื่อยจัง", "FEEL_TIRED"),
        // The overlay's own filters still guard its keywords.
        ("เขาถามว่าร้านเปิดกี่โมง", "UNKNOWN"),
        ("ร้านอื่นเปิดกี่โมง", "UNKNOWN"),
    ] {
        assert_eq!(said(&engine, text).0, intent, "{text}");
    }
    assert_eq!(
        said(&engine, "ร้านเปิดกี่โมงครับ").1,
        "ร้านเปิดทุกวัน 9 โมงเช้าถึง 2 ทุ่มครับ"
    );
    // A courtesy beside a new topic works like any other topic.
    assert_eq!(
        said(&engine, "สวัสดีครับ ร้านเปิดกี่โมง"),
        (
            "SHOP_HOURS".to_owned(),
            "สวัสดีครับ ร้านเปิดทุกวัน 9 โมงเช้าถึง 2 ทุ่มครับ".to_owned()
        )
    );
    // Without the overlay Tim does not know the topic.
    assert_eq!(said(&Engine::builtin(), "ร้านเปิดกี่โมงครับ").0, "UNKNOWN");
}

#[test]
fn small_talk_is_declared_in_the_rules_file() {
    let doc: Value = serde_json::from_str(timmy_rule::BUILTIN_RULES_JSON).expect("json");
    let declared: Vec<&str> = doc["intents"]
        .as_array()
        .expect("intents")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(declared.len(), 11);
    assert!(declared.contains(&"FEEL_TIRED"));
    assert!(
        timmy_rule::Intent::from_name("FEEL_TIRED").is_none(),
        "not in code"
    );
    assert!(timmy_rule::Intent::from_name("GREETING").is_some());
}

#[test]
fn an_overlay_replaces_a_reply_list_or_a_rule() {
    let overlay = json!({
        "format": 1,
        "rules": [{"id": "smalltalk.sleepy", "intent": "FEEL_SLEEPY", "priority": 0,
                   "specificity": 1, "layer": 2, "phrases": ["ง่วงนอน", "หาวแล้ว"]}],
        "responses": {"GREETING/matched": ["หวัดดีครับ ร้านเราพร้อมบริการครับ"]}
    });
    let engine = Engine::builtin_with(&[&overlay.to_string()]).expect("loads");
    assert_eq!(said(&engine, "สวัสดีครับ").1, "หวัดดีครับ ร้านเราพร้อมบริการครับ");
    assert_eq!(said(&engine, "หาวแล้ว").0, "FEEL_SLEEPY");
    // The replaced rule keeps its place, so rule count does not change.
    assert_eq!(engine.rules().len(), Engine::builtin().rules().len());
}

#[test]
fn later_overlays_win_and_order_is_fixed() {
    let a = json!({"format": 1, "responses": {"THANKS/matched": ["ก"]}}).to_string();
    let b = json!({"format": 1, "responses": {"THANKS/matched": ["ข"]}}).to_string();
    let ab = Engine::builtin_with(&[&a, &b]).expect("loads");
    let ba = Engine::builtin_with(&[&b, &a]).expect("loads");
    assert_eq!(said(&ab, "ขอบคุณครับ").1, "ข");
    assert_eq!(said(&ba, "ขอบคุณครับ").1, "ก");
    assert_eq!(said(&ab, "ขอบคุณครับ"), said(&ab, "ขอบคุณครับ"));
}

#[test]
fn file_level_filters_in_an_overlay_cover_only_its_own_rules() {
    let overlay = json!({
        "format": 1,
        "intents": ["SHOP_PRICE"],
        "keyword_filters": {"max_length": 30, "block_before": ["ไม่"]},
        "rules": [{"id": "shop.price", "intent": "SHOP_PRICE", "priority": 0,
                   "specificity": 1, "layer": 2, "phrases": ["ราคาเท่าไหร่"],
                   "keywords": ["ราคาเท่าไหร่"]}],
        "responses": {"SHOP_PRICE/matched": ["ดูราคาได้ที่หน้าร้านครับ"]}
    });
    let engine = Engine::builtin_with(&[&overlay.to_string()]).expect("loads");
    assert_eq!(said(&engine, "อันนี้ราคาเท่าไหร่").0, "SHOP_PRICE");
    assert_eq!(said(&engine, "ไม่ราคาเท่าไหร่").0, "UNKNOWN");
    // Tim's own keywords keep the built-in filters (max_length 60, not 30).
    let long = "วันนี้ทำงานทั้งวันเลยตั้งแต่เช้าจนค่ำเหนื่อยมาก";
    assert!(long.chars().count() > 30);
    assert_eq!(said(&engine, long).0, "FEEL_TIRED");
}

#[test]
fn an_overlay_may_add_courtesy_intents_and_endings() {
    let overlay = json!({
        "format": 1,
        "intents": ["WAVE"],
        "endings": ["เจ้า"],
        "courtesy_intents": ["WAVE"],
        "rules": [{"id": "wave.direct", "intent": "WAVE", "priority": 0,
                   "specificity": 1, "layer": 2, "phrases": ["โบกมือ"]}],
        "responses": {"WAVE/matched": ["โบกมือกลับครับ"], "WAVE/courtesy": ["โบกมือครับ"]}
    });
    let engine = Engine::builtin_with(&[&overlay.to_string()]).expect("loads");
    assert_eq!(
        said(&engine, "โบกมือ เหนื่อยจัง").1,
        "โบกมือครับ เหนื่อยก็พักบ้างนะครับ"
    );
    // "เจ้า" is not one of Tim's endings: only the overlay makes it one.
    assert_eq!(said(&engine, "โบกมือเจ้า").0, "WAVE");
    let mut without = overlay.clone();
    without["endings"] = json!([]);
    let engine = Engine::builtin_with(&[&without.to_string()]).expect("loads");
    assert_eq!(said(&engine, "โบกมือเจ้า").0, "UNKNOWN");
}

#[test]
fn a_new_topic_works_in_a_session() {
    let engine = shop();
    let s = new_session("shop").expect("id");
    let s = transition_str(&engine, "ผมชื่อเมฆ", &s, "shop", "t1")
        .expect("intro")
        .next_state;
    let t = transition_str(&engine, "ร้านเปิดกี่โมง", &s, "shop", "t2").expect("turn");
    assert_eq!(t.result.response, "ร้านเปิดทุกวัน 9 โมงเช้าถึง 2 ทุ่มครับ");
    assert_eq!(t.next_state.reply_count("SHOP_HOURS/matched"), 1);
}

#[test]
fn bad_overlays_are_refused_with_where() {
    // An intent used but never declared (a typo stays a mistake, not a topic).
    let mut typo = one_intent("SHOP_HOURS");
    typo["rules"][0]["intent"] = json!("SHOP_HOUR");
    overlay_refused("typo", K::InvalidIntent, "overlay[0].rules[0].intent", typo);
    // Names: upper case ASCII, digits and _; not a built-in or declared one.
    for bad in [
        "shop_hours",
        "SHOP HOURS",
        "_X",
        "GREETING",
        "FEEL_TIRED",
        "SESSION",
        "",
    ] {
        overlay_refused(
            bad,
            K::InvalidIntent,
            "overlay[0].intents[0]",
            one_intent(bad),
        );
    }
    // A declared intent needs its reply list.
    let mut silent = one_intent("SHOP_HOURS");
    silent["responses"] = json!({});
    overlay_refused("no reply", K::MissingResponse, "responses", silent);
    // Fields the format does not have, and other formats.
    let mut extra = one_intent("SHOP_HOURS");
    extra["prompt"] = json!("x");
    overlay_refused("unknown field", K::Json, "overlay[0]", extra);
    let mut format = one_intent("SHOP_HOURS");
    format["format"] = json!(2);
    overlay_refused("format", K::UnsupportedFormat, "overlay[0].format", format);
    overlay_refused("not an object", K::Json, "overlay[0]", json!([1]));
    // A rule's own checks still apply, with the overlay's location.
    let mut empty = one_intent("SHOP_HOURS");
    empty["rules"][0]["phrases"] = json!([]);
    overlay_refused(
        "no phrases",
        K::NoPhrases,
        "overlay[0].rules[0].phrases",
        empty,
    );
    // One overlay may not give the same rule id twice.
    let mut twice = one_intent("SHOP_HOURS");
    let again = twice["rules"][0].clone();
    twice["rules"].as_array_mut().expect("rules").push(again);
    overlay_refused(
        "same id",
        K::DuplicateRuleId,
        "overlay[0].rules[1].id",
        twice,
    );
    // A replaced rule's mistakes point at the overlay, not at Tim's file.
    let replace = json!({"format": 1, "rules": [{"id": "greeting.direct",
        "intent": "GREETING", "priority": 0, "specificity": 1, "phrases": [" สวัสดี"]}]});
    overlay_refused(
        "replaced",
        K::InvalidLiteral,
        "overlay[0].rules[0].phrases[0]",
        replace,
    );
    // Names are at most 48 long.
    let long = "A".repeat(49);
    overlay_refused(
        "49",
        K::InvalidIntent,
        "overlay[0].intents[0]",
        one_intent(&long),
    );
    Engine::builtin_with(&[&one_intent(&"A".repeat(48)).to_string()]).expect("48 is fine");
    // Keywords need filters: the rule's or the overlay's, never Tim's.
    let mut kw = one_intent("SHOP_HOURS");
    kw["rules"][0]["keywords"] = json!(["เปิดกี่โมง"]);
    overlay_refused(
        "keywords",
        K::MissingKeywordFilters,
        "overlay[0].rules[0]",
        kw,
    );
}
