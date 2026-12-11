//! M6: the session layer matches the prototype's `thai_ai/session.py` in
//! every recorded field (tests/golden/session.json): status, interpretation,
//! owner, rule id, reason, name and cue spans, prior fact, outcome, next
//! version and name fact, and the delegated decision. Delegated turns are
//! compared with the layer-1 engine, which is the prototype.

use serde_json::Value;
use timmy_rule::{Engine, SessionState, TransitionResult, new_session, reset_session, transition};

const GOLDEN: &str = include_str!("../../tests/golden/session.json");
const SESSION_ID: &str = "S";
const MAX_REPORTED: usize = 20;

fn input(case: &Value) -> Vec<u32> {
    match (&case["input"], &case["input_cps"]) {
        (Value::String(t), _) => t.chars().map(u32::from).collect(),
        (_, Value::Array(a)) => a
            .iter()
            .map(|x| u32::try_from(x.as_u64().expect("u64")).expect("u32"))
            .collect(),
        _ => panic!("case without input: {case}"),
    }
}

fn span(v: &Value) -> Option<(usize, usize)> {
    v.as_array().map(|a| {
        (
            a[0].as_u64().expect("u64") as usize,
            a[1].as_u64().expect("u64") as usize,
        )
    })
}

fn seeded(engine: &Engine, intro: &str) -> SessionState {
    let empty = new_session(SESSION_ID).expect("id");
    let cps: Vec<u32> = intro.chars().map(u32::from).collect();
    transition(engine, &cps, &empty, SESSION_ID, "t0")
        .expect("intro")
        .next_state
}

/// The first field that differs from the golden record `r`.
fn compare(r: &Value, before: &SessionState, got: &TransitionResult) -> Result<(), String> {
    let check = |field: &str, ok: bool| if ok { Ok(()) } else { Err(field.to_owned()) };
    let e = &got.result.evidence;
    check("base", got.base == before.version)?;
    check("status", got.result.status.as_str() == r[0])?;
    check("interpretation", e.interpretation.as_str() == r[1])?;
    check("owner", e.owner.as_str() == r[2])?;
    check("rule_id", e.rule_id.as_deref() == r[3].as_str())?;
    check("reason", e.reason.as_str() == r[4])?;
    check("name_span", e.name_span == span(&r[5]))?;
    check("cue_span", e.cue_span == span(&r[6]))?;
    check("prior", e.prior_fact_turn_id.as_deref() == r[7].as_str())?;
    check("outcome", e.outcome.as_str() == r[8])?;
    let next = &got.next_state;
    if r[9] == "same" {
        check("next.version", next.version == before.version)?;
        check("next.name_fact", next.name_fact == before.name_fact)?;
    } else {
        let n = &r[9];
        check(
            "next.generation",
            Some(next.version.generation) == n[0].as_u64(),
        )?;
        check(
            "next.revision",
            Some(next.version.revision) == n[1].as_u64(),
        )?;
        match (&next.name_fact, &n[2]) {
            (None, Value::Null) => {}
            (Some(f), Value::Array(w)) => {
                check("fact.value", f.value == w[0])?;
                check("fact.turn_id", f.provenance.turn_id == w[1])?;
                check("fact.span", Some(f.provenance.span) == span(&w[2]))?;
                check("fact.rule_id", f.provenance.rule_id == w[3])?;
            }
            _ => return Err("next.name_fact".into()),
        }
    }
    match (&got.result.delegated, &r[10]) {
        (None, Value::Null) => Ok(()),
        (Some(d), Value::Array(w)) => {
            check("delegated.intent", d.intent().as_str() == w[0])?;
            check("delegated.rule_id", d.rule_id() == w[1].as_str())
        }
        _ => Err("delegated".into()),
    }
}

#[test]
fn every_golden_case_matches_the_prototype_session() {
    let golden: Value = serde_json::from_str(GOLDEN).expect("json");
    let engine = Engine::builtin().with_max_layer(1);
    let empty = new_session(SESSION_ID).expect("id");
    let thai = seeded(&engine, "ผมชื่อเมฆ");
    let latin = seeded(&engine, "ฉันชื่อ Anna");
    let cases = golden["cases"].as_array().expect("cases");
    assert!(cases.len() > 5000);
    let mut diffs = Vec::new();
    for case in cases {
        let state = match case["c"].as_str() {
            Some("empty") => &empty,
            Some("thai") => &thai,
            Some("latin") => &latin,
            other => panic!("context {other:?}"),
        };
        let cps = input(case);
        let outcome = match (
            transition(&engine, &cps, state, SESSION_ID, "t1"),
            case.get("r"),
        ) {
            (Ok(got), Some(r)) => compare(r, state, &got),
            (Err(_), None) => Ok(()),
            (Ok(_), None) => Err("expected an error".into()),
            (Err(e), Some(_)) => Err(format!("unexpected error {e}")),
        };
        if let Err(field) = outcome {
            diffs.push(format!("{} {:?}: {field}", case["c"], case["input"]));
        }
    }
    let total = diffs.len();
    diffs.truncate(MAX_REPORTED);
    assert!(
        diffs.is_empty(),
        "{total} of {} differ: {diffs:#?}",
        cases.len()
    );
}

#[test]
fn golden_scripts_match_turn_by_turn() {
    let golden: Value = serde_json::from_str(GOLDEN).expect("json");
    let engine = Engine::builtin().with_max_layer(1);
    for script in golden["scripts"].as_array().expect("scripts") {
        let mut state = new_session(SESSION_ID).expect("id");
        for turn in script.as_array().expect("turns") {
            if let Some(reset) = turn.get("reset") {
                state = reset_session(&state, SESSION_ID).expect("reset");
                assert_eq!(Some(state.version.generation), reset[0].as_u64());
                assert_eq!(Some(state.version.revision), reset[1].as_u64());
                assert!(state.name_fact.is_none());
                continue;
            }
            let turn_id = turn["turn_id"].as_str().expect("turn id");
            let got = transition(&engine, &input(turn), &state, SESSION_ID, turn_id).expect("turn");
            compare(&turn["r"], &state, &got).unwrap_or_else(|f| panic!("{turn}: {f}"));
            state = got.next_state;
        }
    }
}

#[test]
fn every_reply_is_filled_and_in_tims_voice() {
    // Every golden input from every context with the full engine: no reply
    // keeps a `{name}` placeholder, and each one says ครับ.
    let golden: Value = serde_json::from_str(GOLDEN).expect("json");
    let engine = Engine::builtin();
    let states = [
        new_session(SESSION_ID).expect("id"),
        seeded(&engine, "ผมชื่อเมฆ"),
    ];
    for case in golden["cases"].as_array().expect("cases") {
        for state in &states {
            if let Ok(t) = transition(&engine, &input(case), state, SESSION_ID, "t1") {
                let reply = &t.result.response;
                assert!(
                    !reply.contains("{name}") && reply.contains("ครับ"),
                    "{reply}"
                );
            }
        }
    }
}
