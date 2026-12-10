//! M1 criterion: validation, stripping, NFC and text kind agree with the
//! prototype on Python 3.14 for all 1,114,112 code points, plus the
//! multi-code-point strings in tests/golden/unicode.json.

use serde_json::Value;
use timmy_rule::{InvalidInput, Normalized, UNICODE_VERSION, normalize, validate};

const GOLDEN: &str = include_str!("../../tests/golden/unicode.json");
const ALL_CODE_POINTS: u32 = 0x11_0000;
const MAX_REPORTED: usize = 20;

fn golden() -> Value {
    serde_json::from_str(GOLDEN).expect("tests/golden/unicode.json is valid JSON")
}

fn as_u32(v: &Value) -> u32 {
    let n = v.as_u64().expect("number");
    u32::try_from(n).expect("fits u32")
}

fn cps(v: &Value) -> Vec<u32> {
    v.as_array().expect("array").iter().map(as_u32).collect()
}

fn s(v: &Value) -> &str {
    v.as_str().expect("string")
}

/// Rust result in the golden file's shape, for readable mismatch reports.
fn describe(result: &Result<Normalized, InvalidInput>) -> String {
    match result {
        Ok(n) => format!("kind={} text={:X?}", n.kind.as_str(), n.text),
        Err(e) => format!("error {}", e),
    }
}

#[test]
fn golden_metadata_matches_core() {
    let g = golden();
    assert_eq!(s(&g["unicode"]), "16.0.0");
    let (a, b, c) = UNICODE_VERSION;
    assert_eq!(s(&g["unicode"]), format!("{a}.{b}.{c}"));
    assert!(s(&g["python"]).starts_with("3.14."));
    assert_eq!(
        s(&g["prototype_commit"]),
        "ec0c0cca6d2456b5f899c023fadfe1b1a5923f69"
    );
}

#[test]
fn every_code_point_matches_prototype() {
    let g = golden();
    let ranges = g["code_point_ranges"].as_array().expect("ranges");
    let mut nfc_changes = std::collections::HashMap::new();
    for row in g["nfc_changes"].as_array().expect("nfc_changes") {
        nfc_changes.insert(as_u32(&row[0]), cps(&row[1]));
    }

    let mut next = 0u32;
    let mut compared = 0u32;
    let mut mismatches = Vec::new();
    for range in ranges {
        let (first, last) = (as_u32(&range["first"]), as_u32(&range["last"]));
        assert_eq!(first, next, "ranges must be contiguous");
        next = last + 1;

        for cp in first..=last {
            compared += 1;
            let input = [cp];
            let got = normalize(&input);
            let ok = match (&range["error"], &got) {
                (Value::Object(e), Err(err)) => {
                    let reason_ok = err.reason.as_str() == s(&e["reason"]) && err.offset == 0;
                    let message_ok = cp != first || err.to_string() == s(&e["first_message"]);
                    reason_ok && message_ok && validate(&input) == Err(*err)
                }
                (Value::Object(_), Ok(_)) => false,
                (_, Err(_)) => false,
                (_, Ok(n)) => {
                    let kind = s(&range["kind"]);
                    let want_text = if kind == "empty" {
                        Vec::new()
                    } else {
                        nfc_changes.get(&cp).cloned().unwrap_or_else(|| vec![cp])
                    };
                    n.kind.as_str() == kind && n.text == want_text && validate(&input).is_ok()
                }
            };
            if !ok {
                mismatches.push(format!("U+{cp:04X}: got {}", describe(&got)));
            }
        }
    }
    assert_eq!(next, ALL_CODE_POINTS, "ranges must end at U+10FFFF");
    assert_eq!(compared, ALL_CODE_POINTS);
    mismatches.truncate(MAX_REPORTED);
    assert!(mismatches.is_empty(), "mismatches: {mismatches:#?}");
}

#[test]
fn every_golden_string_matches_prototype() {
    let g = golden();
    let cases = g["strings"].as_array().expect("strings");
    assert!(cases.len() > 10_000);
    let mut mismatches = Vec::new();
    for case in cases {
        let input = cps(&case["input"]);
        let got = normalize(&input);
        let ok = match (&case["error"], &got) {
            (Value::Object(e), Err(err)) => {
                err.reason.as_str() == s(&e["reason"])
                    && u64::try_from(err.offset).ok() == e["offset"].as_u64()
                    && err.to_string() == s(&e["message"])
                    && validate(&input) == Err(*err)
            }
            (Value::Object(_), Ok(_)) | (_, Err(_)) => false,
            (_, Ok(n)) => {
                n.kind.as_str() == s(&case["kind"])
                    && n.text == cps(&case["text"])
                    && validate(&input).is_ok()
            }
        };
        if !ok {
            mismatches.push(format!("{input:X?}: got {}", describe(&got)));
        }
    }
    mismatches.truncate(MAX_REPORTED);
    assert!(mismatches.is_empty(), "mismatches: {mismatches:#?}");
}
