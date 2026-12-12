//! M9 (Mosu, 11 Dec 2569): Tim says which function to call and with what;
//! the program that uses Tim calls it. Functions and their phrases come from
//! a rules file of one's own (`actions`, rule `templates`). Written before
//! the code (AGENTS.md §4). Spec safety rules: no action for UNKNOWN or
//! AMBIGUOUS, ask back when a value is missing, `confirm` for what cannot be
//! undone, and no action for negated or reported sentences.

use serde_json::{Value, json};
use timmy_rule::{
    Action, ActionOutcome, ConfigErrorKind as K, Engine, new_session, transition_str,
};

const SHOP: &str = include_str!("../../rules/examples/shop.json");

fn shop() -> Engine {
    Engine::builtin_with(&[SHOP]).expect("the example overlay loads")
}

fn action(engine: &Engine, text: &str) -> Option<Action> {
    engine.process_str(text).expect("valid").action
}

fn args(a: &Action) -> Vec<(&str, &str)> {
    a.args
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect()
}

#[test]
fn a_command_gives_the_function_and_its_values() {
    let engine = shop();
    for (text, name, want) in [
        ("เช็กออเดอร์ 1234", "check_order", vec![("order_no", "1234")]),
        (
            "เช็กออเดอร์1234ครับ",
            "check_order",
            vec![("order_no", "1234")],
        ),
        (
            "เช็คออเดอร์ ๑๒๓๔ ค่ะ",
            "check_order",
            vec![("order_no", "1234")],
        ),
        (
            "ออเดอร์ 5678 ถึงไหนแล้ว",
            "check_order",
            vec![("order_no", "5678")],
        ),
        // 555 is an ending (laughter), but here it is the value.
        ("เช็กออเดอร์ 555", "check_order", vec![("order_no", "555")]),
        ("ค้นหาสินค้า เสื้อยืด", "find_product", vec![("product", "เสื้อยืด")]),
        (
            "ร้านมี Nike Air ไหมครับ",
            "find_product",
            vec![("product", "Nike Air")],
        ),
        (
            "ยกเลิกออเดอร์ 1234",
            "cancel_order",
            vec![("order_no", "1234")],
        ),
    ] {
        let a = action(&engine, text).unwrap_or_else(|| panic!("{text}: no action"));
        assert_eq!((a.name.as_str(), args(&a)), (name, want), "{text}");
    }
    let r = engine.process_str("เช็กออเดอร์ 1234").expect("valid");
    assert_eq!(r.intent.as_str(), "CHECK_ORDER");
    assert_eq!(r.response, "ขอเช็กออเดอร์ 1234 ให้นะครับ");
    assert!(!r.action.expect("action").confirm);
    assert!(action(&engine, "ยกเลิกออเดอร์ 1234").expect("action").confirm);
}

#[test]
fn a_missing_value_is_asked_for_not_guessed() {
    let engine = shop();
    let r = engine.process_str("เช็กออเดอร์ครับ").expect("valid");
    assert_eq!(r.intent.as_str(), "CHECK_ORDER");
    assert_eq!(r.action, None);
    assert_eq!(r.response, "ขอเลขออเดอร์ด้วยครับ เช่น เช็กออเดอร์ 1234");
    let d = engine.decide_str("เช็กออเดอร์").expect("valid");
    assert_eq!(d.path().as_str(), "missing");
    assert_eq!(d.missing.as_deref(), Some("order_no"));
    // A value of the wrong kind is not a value.
    assert_eq!(action(&engine, "เช็กออเดอร์ ล่าสุด"), None);
}

#[test]
fn no_action_unless_the_user_asks_for_it() {
    let engine = shop();
    for text in [
        "ไม่ต้องยกเลิกออเดอร์ 1234",
        "เขายกเลิกออเดอร์ 1234 ไปแล้ว",
        "เพื่อนบอกว่าเช็กออเดอร์ 1234",
        "ยกเลิกออเดอร์ 1234 ไม่ได้เหรอ",
        "เช็กออเดอร์ 1234 เหนื่อยจัง",
        "ค้นหาสินค้า",
        "สวัสดีครับ",
    ] {
        assert_eq!(action(&engine, text), None, "{text}");
    }
    // Layer 1 alone is the prototype: it has no actions.
    let one = shop().with_max_layer(1);
    assert_eq!(action(&one, "เช็กออเดอร์ 1234"), None);
    // Tim's own rules have none either.
    assert_eq!(action(&Engine::builtin(), "เช็กออเดอร์ 1234"), None);
}

#[test]
fn a_courtesy_beside_a_command_keeps_the_action() {
    let engine = shop();
    let r = engine.process_str("สวัสดีครับ เช็กออเดอร์ 1234").expect("valid");
    assert_eq!(r.response, "สวัสดีครับ ขอเช็กออเดอร์ 1234 ให้นะครับ");
    assert_eq!(r.action.map(|a| a.name), Some("check_order".to_owned()));
}

#[test]
fn the_reply_after_the_call_uses_its_result() {
    let engine = shop();
    let a = action(&engine, "เช็กออเดอร์ 1234").expect("action");
    assert_eq!(
        engine.action_reply(&a, &ActionOutcome::Done("ส่งถึงแล้ว".into())),
        Some("ออเดอร์ 1234: ส่งถึงแล้ว".to_owned())
    );
    assert_eq!(
        engine.action_reply(&a, &ActionOutcome::Failed("ไม่พบออเดอร์นี้".into())),
        Some("ขอโทษครับ เช็กออเดอร์ 1234 ไม่ได้ (ไม่พบออเดอร์นี้)".to_owned())
    );
    // A value that looks like a placeholder is not filled again.
    let tricky = action(&engine, "ค้นหาสินค้า {result}").expect("action");
    assert_eq!(
        engine.action_reply(&tricky, &ActionOutcome::Failed("x".into())),
        Some("ขอโทษครับ ค้นหา {result} ไม่ได้ (x)".to_owned())
    );
    let unknown = Action {
        name: "launch_rocket".into(),
        args: Vec::new(),
        confirm: false,
    };
    assert_eq!(
        engine.action_reply(&unknown, &ActionOutcome::Done("x".into())),
        None
    );
}

#[test]
fn actions_work_in_a_session() {
    let engine = shop();
    let s = new_session("shop").expect("id");
    let t = transition_str(&engine, "เช็กออเดอร์ 1234", &s, "shop", "t1").expect("turn");
    let d = t.result.delegated.as_ref().expect("engine turn");
    assert_eq!(
        d.action.as_ref().map(|a| a.name.as_str()),
        Some("check_order")
    );
    assert_eq!(t.result.response, "ขอเช็กออเดอร์ 1234 ให้นะครับ");
}

fn with_action(edit: impl FnOnce(&mut Value)) -> Value {
    let mut o = json!({
        "format": 1,
        "intents": ["PING"],
        "actions": [{"intent": "PING", "name": "ping", "slots": [{"name": "n", "type": "number"}]}],
        "rules": [{"id": "x.ping", "intent": "PING", "priority": 0, "specificity": 1,
                   "layer": 2, "phrases": ["ปิง"], "templates": ["ปิง {n}"]}],
        "responses": {"PING/matched": ["ปิง {n}"], "PING/missing": ["ปิงเลขอะไรครับ"],
                      "PING/done": ["{result}"], "PING/failed": ["ไม่ได้ครับ"]}
    });
    edit(&mut o);
    o
}

fn refused(name: &str, kind: K, at: &str, o: Value) {
    match Engine::builtin_with(&[&o.to_string()]) {
        Ok(_) => panic!("{name}: accepted"),
        Err(e) => {
            assert_eq!(e.kind, kind, "{name}: {e}");
            assert!(e.location.starts_with(at), "{name}: {e}");
        }
    }
}

#[test]
fn bad_actions_are_refused() {
    Engine::builtin_with(&[&with_action(|_| {}).to_string()]).expect("the base loads");
    refused(
        "undeclared intent",
        K::InvalidAction,
        "overlay[0].actions[0].intent",
        with_action(|o| o["actions"][0]["intent"] = json!("PONG")),
    );
    refused(
        "built-in intent",
        K::InvalidAction,
        "overlay[0].actions[0].intent",
        with_action(|o| o["actions"][0]["intent"] = json!("GREETING")),
    );
    refused(
        "bad name",
        K::InvalidAction,
        "overlay[0].actions[0].name",
        with_action(|o| o["actions"][0]["name"] = json!("Ping!")),
    );
    refused(
        "two for one intent",
        K::InvalidAction,
        "overlay[0].actions[1]",
        with_action(|o| {
            let again = o["actions"][0].clone();
            o["actions"].as_array_mut().expect("list").push(again);
        }),
    );
    refused(
        "reserved slot",
        K::InvalidAction,
        "overlay[0].actions[0].slots[0].name",
        with_action(|o| o["actions"][0]["slots"][0]["name"] = json!("result")),
    );
    refused(
        "slot type",
        K::InvalidAction,
        "overlay[0].actions[0].slots[0].type",
        with_action(|o| o["actions"][0]["slots"][0]["type"] = json!("time")),
    );
    refused(
        "unknown slot in template",
        K::InvalidTemplate,
        "overlay[0].rules[0].templates[0]",
        with_action(|o| o["rules"][0]["templates"][0] = json!("ปิง {m}")),
    );
    refused(
        "two slots side by side",
        K::InvalidTemplate,
        "overlay[0].rules[0].templates[0]",
        with_action(|o| {
            o["actions"][0]["slots"] =
                json!([{"name": "n", "type": "number"}, {"name": "m", "type": "text"}]);
            o["rules"][0]["templates"][0] = json!("ปิง {n}{m}");
        }),
    );
    refused(
        "template without an action",
        K::InvalidTemplate,
        "overlay[0].rules[0].templates",
        with_action(|o| {
            o.as_object_mut().expect("o").remove("actions");
        }),
    );
    refused(
        "template in layer 1",
        K::InvalidTemplate,
        "overlay[0].rules[0].templates",
        with_action(|o| o["rules"][0]["layer"] = json!(1)),
    );
    refused(
        "missing done",
        K::MissingResponse,
        "responses",
        with_action(|o| {
            o["responses"]
                .as_object_mut()
                .expect("o")
                .remove("PING/done");
        }),
    );
    refused(
        "missing missing",
        K::MissingResponse,
        "responses",
        with_action(|o| {
            o["responses"]
                .as_object_mut()
                .expect("o")
                .remove("PING/missing");
        }),
    );
    refused(
        "unknown placeholder",
        K::InvalidResponse,
        "responses[\"PING/matched\"][0]",
        with_action(|o| o["responses"]["PING/matched"] = json!(["ปิง {m}"])),
    );
    refused(
        "result before the call",
        K::InvalidResponse,
        "responses[\"PING/matched\"][0]",
        with_action(|o| o["responses"]["PING/matched"] = json!(["ปิง {result}"])),
    );
    refused(
        "done for an intent without action",
        K::InvalidResponseKey,
        "responses",
        with_action(|o| o["responses"]["GREETING/done"] = json!(["x"])),
    );
    // A rule of templates only needs no phrases.
    let only = with_action(|o| o["rules"][0]["phrases"] = json!([]));
    Engine::builtin_with(&[&only.to_string()]).expect("templates alone are enough");
}

#[test]
fn layer_one_stays_the_prototype_even_for_an_action_intent() {
    let o = with_action(|o| {
        o["rules"][0]["layer"] = json!(1);
        o["rules"][0]
            .as_object_mut()
            .expect("rule")
            .remove("templates");
    });
    let engine = Engine::builtin_with(&[&o.to_string()]).expect("loads");
    let d = engine.decide_str("ปิง").expect("valid");
    assert_eq!(
        (d.path().as_str(), d.missing.as_deref()),
        ("missing", Some("n"))
    );
    let d = engine.with_max_layer(1).decide_str("ปิง").expect("valid");
    assert_eq!(
        (d.path().as_str(), d.missing, d.action),
        ("matched", None, None)
    );
}

/// A tool-like overlay: one intent, one text slot, these templates.
fn activity(templates: &[&str], extra: Value) -> Engine {
    let mut o = json!({
        "format": 1,
        "intents": ["ADD_ACTIVITY"],
        "actions": [{"intent": "ADD_ACTIVITY", "name": "add_activity",
                     "slots": [{"name": "title", "type": "text"}]}],
        "rules": [{"id": "activity.add", "intent": "ADD_ACTIVITY", "priority": 0,
                   "specificity": 1, "layer": 2,
                   "phrases": ["เพิ่มกิจกรรม"], "templates": templates}],
        "responses": {
            "ADD_ACTIVITY/matched": ["ได้ครับ"], "ADD_ACTIVITY/missing": ["อะไรครับ"],
            "ADD_ACTIVITY/done": ["แล้วครับ"], "ADD_ACTIVITY/failed": ["ไม่ได้ครับ"],
        },
    });
    for (k, v) in extra.as_object().expect("an object") {
        o[k] = v.clone();
    }
    Engine::builtin_with(&[&o.to_string()]).expect("valid overlay")
}

fn title(engine: &Engine, text: &str) -> Option<String> {
    action(engine, text).map(|a| a.args[0].1.clone())
}

#[test]
fn a_text_value_at_the_end_leaves_out_the_polite_ending() {
    let engine = activity(&["เพิ่มกิจกรรม {title}"], json!({}));
    for (text, want) in [
        ("เพิ่มกิจกรรมเดินครับ", "เดิน"),
        ("เพิ่มกิจกรรม เดิน ครับ", "เดิน"),
        ("เพิ่มกิจกรรมเดินนะครับ", "เดิน"),
        ("เพิ่มกิจกรรมเดินนะคะ", "เดิน"),
        ("เพิ่มกิจกรรมเดินค่ะ", "เดิน"),
        ("เพิ่มกิจกรรมเดินค้าบบบ", "เดิน"),
        // Words that only look as if they end politely stay whole.
        ("เพิ่มกิจกรรมโยคะ", "โยคะ"),
        ("เพิ่มกิจกรรมโยคะนะคะ", "โยคะ"),
        ("เพิ่มกิจกรรมแข่งให้ชนะ", "แข่งให้ชนะ"),
        ("เพิ่มกิจกรรมแข่งให้ชนะครับ", "แข่งให้ชนะ"),
        ("เพิ่มกิจกรรมตัดผม", "ตัดผม"),
        ("เพิ่มกิจกรรมเช็กสินค้า", "เช็กสินค้า"),
        ("เพิ่มกิจกรรมไหว้เจ้า", "ไหว้เจ้า"),
    ] {
        assert_eq!(title(&engine, text).as_deref(), Some(want), "{text}");
    }
    // An ending alone is no value: ask.
    for text in ["เพิ่มกิจกรรมครับ", "เพิ่มกิจกรรม นะครับ", "เพิ่มกิจกรรมนะ"]
    {
        let d = engine.decide_str(text).expect("valid");
        assert_eq!(d.action, None, "{text}");
        assert_eq!(d.missing.as_deref(), Some("title"), "{text}");
    }
    // A file of your own adds endings and words to keep.
    let more = activity(
        &["เพิ่มกิจกรรม {title}"],
        json!({"value_endings": {"cut": ["เด้อ"], "keep": ["ซุปค่ะ"]}}),
    );
    assert_eq!(title(&more, "เพิ่มกิจกรรมเดินเด้อ").as_deref(), Some("เดิน"));
    assert_eq!(title(&more, "เพิ่มกิจกรรมซุปค่ะ").as_deref(), Some("ซุปค่ะ"));
    assert_eq!(title(&more, "เพิ่มกิจกรรมเดินครับ").as_deref(), Some("เดิน"));
}

#[test]
fn the_most_specific_template_gives_the_value_in_any_order() {
    let broad_first = [
        "เพิ่ม {title}",
        "เพิ่มกิจกรรม {title}",
        "เพิ่มกิจกรรม {title} ให้หน่อย",
    ];
    let mut specific_first = broad_first;
    specific_first.reverse();
    for templates in [broad_first, specific_first] {
        let engine = activity(&templates, json!({}));
        for text in ["เพิ่มกิจกรรมเดินให้หน่อยครับ", "เพิ่มกิจกรรมเดิน", "เพิ่มเดิน"]
        {
            assert_eq!(title(&engine, text).as_deref(), Some("เดิน"), "{text}");
        }
    }
}

#[test]
fn a_guard_that_may_have_no_evidence_is_refused() {
    let load = |pattern: &str| {
        let o =
            json!({"format": 1, "context_patterns": [{"scope": "negated", "pattern": pattern}]});
        Engine::builtin_with(&[&o.to_string()])
    };
    for bad in [
        "ไม่ต้อง(เปิดร้าน)|อย่าเปิดร้าน",
        "อย่า(เปิดร้าน)?",
        "(?:ไม่(เปิด)|อย่าเปิด)ร้าน",
    ] {
        let e = load(bad).expect_err(bad);
        assert_eq!(e.kind, K::PatternWithoutEvidenceGroup, "{bad}");
    }
    for good in ["(?:ไม่ต้อง|อย่า)(เปิดร้าน)", "(?:แต่)?อย่า(เปิด|ปิด)ร้าน(?:นะ)?"]
    {
        assert!(load(good).is_ok(), "{good}");
    }
}

#[test]
fn action_replies_take_turns() {
    let mut list = json!({});
    list["responses"] = json!({
        "ADD_ACTIVITY/matched": ["ได้ครับ"], "ADD_ACTIVITY/missing": ["อะไรครับ"],
        "ADD_ACTIVITY/done": ["หนึ่งครับ", "สองครับ"], "ADD_ACTIVITY/failed": ["ไม่ได้ครับ"],
    });
    let engine = activity(&["เพิ่มกิจกรรม {title}"], list);
    let a = action(&engine, "เพิ่มกิจกรรมเดิน").expect("action");
    let done = ActionOutcome::Done("x".into());
    let said: Vec<_> = (0..3)
        .filter_map(|n| engine.action_reply_at(&a, &done, n))
        .collect();
    assert_eq!(said, ["หนึ่งครับ", "สองครับ", "หนึ่งครับ"]);
    assert_eq!(engine.action_reply(&a, &done).as_deref(), Some("หนึ่งครับ"));
}
