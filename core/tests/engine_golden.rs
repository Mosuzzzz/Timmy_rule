//! M2 criterion: layer-1 golden. With layers 2–3 off, every case in
//! tests/golden/engine.json must match the prototype in every recorded
//! field, spans included.

use serde_json::Value;
use timmy_rule::{Decision, Engine, InvalidInput, Path, code_points};

const GOLDEN: &str = include_str!("../../tests/golden/engine.json");
const MAX_REPORTED: usize = 20;

fn golden() -> Value {
    serde_json::from_str(GOLDEN).expect("tests/golden/engine.json is valid JSON")
}

fn s(v: &Value) -> &str {
    v.as_str().expect("string")
}

fn n(v: &Value) -> u64 {
    v.as_u64().expect("number")
}

fn span(v: &Value) -> (usize, usize) {
    let to = |x: &Value| usize::try_from(n(x)).expect("fits usize");
    (to(&v[0]), to(&v[1]))
}

fn input(case: &Value) -> Vec<u32> {
    match (&case["input"], &case["input_cps"]) {
        (Value::String(text), _) => code_points(text),
        (_, Value::Array(cps)) => cps
            .iter()
            .map(|x| u32::try_from(n(x)).expect("fits u32"))
            .collect(),
        _ => panic!("case without input: {case}"),
    }
}

fn opt_str(v: &Value) -> Option<&str> {
    v.as_str()
}

/// Compare one decision with the golden record; describe the first difference.
fn compare(case: &Value, input: &[u32], d: &Decision) -> Result<(), String> {
    let check = |field: &str, ok: bool| if ok { Ok(()) } else { Err(field.to_owned()) };
    check("kind", d.kind.as_str() == s(&case["kind"]))?;
    let want_text = match &case["matching_text"] {
        Value::String(t) => code_points(t),
        _ => input.to_vec(),
    };
    check("matching_text", d.matching_text == want_text)?;

    let want = case["candidates"].as_array().expect("candidates");
    check("candidates.len", d.candidates.len() == want.len())?;
    for (got, want) in d.candidates.iter().zip(want) {
        check("candidate.rule_id", got.rule_id == s(&want[0]))?;
        let spans: Vec<_> = want[1]
            .as_array()
            .expect("spans")
            .iter()
            .map(span)
            .collect();
        check("candidate.spans", got.spans == spans)?;
    }

    let want = case["context"].as_array().expect("context");
    check("context.len", d.context.len() == want.len())?;
    for (got, want) in d.context.iter().zip(want) {
        check("context.source", got.source.as_str() == s(&want[0]))?;
        check("context.span", got.context_span == span(&want[1]))?;
        for (role, w) in got.roles.iter().zip(want[2].as_array().expect("roles")) {
            check("role.role", role.role.as_str() == s(&w[0]))?;
            check("role.rule_id", role.rule_id == s(&w[1]))?;
            check("role.span", role.span == span(&w[2]))?;
        }
    }

    check("state", d.state.as_str() == s(&case["state"]))?;
    check("reason", d.reason.as_str() == s(&case["reason"]))?;
    check(
        "basis",
        d.selection_basis.map(|b| b.as_str()) == opt_str(&case["basis"]),
    )?;
    check("intent", d.intent().as_str() == s(&case["intent"]))?;
    check("path", d.path().as_str() == s(&case["path"]))?;
    check("rule_id", d.rule_id() == opt_str(&case["rule_id"]))?;
    Ok(())
}

fn compare_error(case: &Value, err: &InvalidInput) -> Result<(), String> {
    let e = &case["error"];
    if err.reason.as_str() != s(&e["reason"]) {
        return Err("error.reason".into());
    }
    if u64::try_from(err.offset).ok() != e["offset"].as_u64() {
        return Err("error.offset".into());
    }
    if err.to_string() != s(&e["message"]) {
        return Err("error.message".into());
    }
    Ok(())
}

#[test]
fn builtin_rules_equal_prototype_rules() {
    let g = golden();
    let engine = Engine::builtin();
    let want = g["rules"].as_array().expect("rules");
    // Layer-1 rules are the prototype's; rules added from M5 are layer 2.
    let layer_one: Vec<_> = engine.rules().iter().filter(|r| r.layer == 1).collect();
    assert_eq!(layer_one.len(), want.len());
    for (got, w) in layer_one.into_iter().zip(want) {
        assert_eq!(got.id, s(&w["id"]));
        assert_eq!(got.intent.as_str(), s(&w["intent"]), "{}", got.id);
        assert_eq!(i64::try_from(n(&w["priority"])).ok(), Some(got.priority));
        assert_eq!(
            u64::from(got.specificity),
            n(&w["specificity"]),
            "{}",
            got.id
        );
        let lits = |v: &Value| -> Vec<Vec<u32>> {
            v.as_array()
                .expect("list")
                .iter()
                .map(|p| code_points(s(p)))
                .collect()
        };
        assert_eq!(got.phrases, lits(&w["phrases"]), "{} phrases", got.id);
        assert_eq!(got.signals, lits(&w["signals"]), "{} signals", got.id);
    }
}

#[test]
fn every_prototype_response_path_has_a_tim_reply() {
    let g = golden();
    let engine = Engine::builtin().with_max_layer(1);
    for row in g["responses"].as_array().expect("responses") {
        let (intent, path) = (s(&row[0]), s(&row[1]));
        // Reach each path through a real decision where the rules allow it.
        let probe = match (intent, path) {
            ("EMPTY_INPUT", "empty") => Some(""),
            ("UNKNOWN", "format_only") => Some("\u{200B}"),
            ("UNKNOWN", "no_match") => Some("abc"),
            ("UNKNOWN", "ambiguity") => Some("ขอบคุณ ลาก่อน"),
            ("UNKNOWN", "matched") => None, // no built-in UNKNOWN rule exists
            ("GREETING", _) => Some("สวัสดีครับ"),
            ("BOT_IDENTITY", _) => Some("คุณคือใคร"),
            ("BOT_CAPABILITIES", _) => Some("ทำอะไรได้บ้าง"),
            ("THANKS", _) => Some("ขอบคุณ"),
            ("FAREWELL", _) => Some("ลาก่อน"),
            ("HELP", _) => Some("ช่วยด้วยครับ"),
            other => panic!("unexpected response path {other:?}"),
        };
        if let Some(text) = probe {
            let d = engine.decide_str(text).expect("valid");
            assert_eq!((d.intent().as_str(), d.path().as_str()), (intent, path));
            let r = engine.process_str(text).expect("valid");
            assert!(!r.response.trim().is_empty());
        }
    }
    assert!(Path::Matched.as_str() == "matched");
}

#[test]
fn every_golden_case_matches_prototype_layer1() {
    let g = golden();
    let engine = Engine::builtin().with_max_layer(1);
    let cases = g["cases"].as_array().expect("cases");
    assert!(cases.len() > 10_000);
    let mut mismatches = Vec::new();
    let (mut decided, mut errors) = (0usize, 0usize);
    for case in cases {
        let cps = input(case);
        let outcome = match (case.get("error"), engine.decide(&cps)) {
            (Some(_), Err(e)) => {
                errors += 1;
                compare_error(case, &e)
            }
            (None, Ok(d)) => {
                decided += 1;
                compare(case, &cps, &d).and_then(|()| {
                    let r = engine.process(&cps).map_err(|e| e.to_string())?;
                    let same = r.intent == d.intent() && r.rule_id.as_deref() == d.rule_id();
                    if same { Ok(()) } else { Err("process".into()) }
                })
            }
            (Some(_), Ok(_)) => Err("expected an error".into()),
            (None, Err(e)) => Err(format!("unexpected error {e}")),
        };
        if let Err(field) = outcome {
            mismatches.push(format!(
                "{} {:?}: {field}",
                s(&case["source"]),
                case["input"]
            ));
        }
    }
    let total = mismatches.len();
    mismatches.truncate(MAX_REPORTED);
    assert!(
        mismatches.is_empty(),
        "{total} of {} cases differ: {mismatches:#?}",
        cases.len()
    );
    assert_eq!(decided + errors, cases.len());
}
