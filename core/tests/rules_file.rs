//! M4 criterion: rules/th.json is the source of rules and replies, and every
//! malformed file is refused with the kind and location of the problem.

use serde_json::{Value, json};
use timmy_rule::{BUILTIN_RULES_JSON, ConfigErrorKind as K, Engine, Intent};

fn builtin() -> Value {
    serde_json::from_str(BUILTIN_RULES_JSON).expect("rules/th.json is JSON")
}

/// Apply `edit` to the built-in file and expect it refused as `kind` at a
/// location that starts with `at`.
fn refused(name: &str, kind: K, at: &str, edit: impl FnOnce(&mut Value)) {
    let mut doc = builtin();
    edit(&mut doc);
    refused_text(name, kind, at, &doc.to_string());
}

fn refused_text(name: &str, kind: K, at: &str, text: &str) {
    match Engine::from_json(text) {
        Ok(_) => panic!("{name}: accepted"),
        Err(e) => {
            assert_eq!(e.kind, kind, "{name}: {e}");
            assert!(e.location.starts_with(at), "{name}: {e}");
            assert!(!e.to_string().is_empty());
        }
    }
}

fn rule(doc: &mut Value, n: usize) -> &mut Value {
    &mut doc["rules"][n]
}

#[test]
fn builtin_file_loads_and_is_the_engine() {
    let engine = Engine::from_json(BUILTIN_RULES_JSON).expect("loads");
    assert_eq!(engine.rules().iter().filter(|r| r.layer == 1).count(), 10);
    assert_eq!(Engine::builtin().rules(), engine.rules());
    assert!(!engine.endings().is_empty());
}

#[test]
fn tim_speaks_as_phom_khrap() {
    // AGENTS.md §3: replies use ผม and ครับ; never a female or other first person.
    let doc = builtin();
    for (key, list) in doc["responses"].as_object().expect("object") {
        for reply in list.as_array().expect("list") {
            let reply = reply.as_str().expect("string");
            assert!(reply.contains("ครับ"), "{key}: {reply}");
            for word in ["ค่ะ", "ฉัน", "ดิฉัน", "หนู", "เรา"] {
                assert!(!reply.contains(word), "{key}: {reply}");
            }
        }
    }
}

#[test]
fn edits_to_the_file_change_the_engine() {
    let mut doc = builtin();
    let phrases = rule(&mut doc, 0)["phrases"].as_array_mut().expect("list");
    phrases.push(json!("สวัสดีชาวไทม์"));
    doc["responses"]["GREETING/matched"] = json!(["หวัดดีครับ"]);
    let engine = Engine::from_json(&doc.to_string()).expect("edited file loads");
    let reply = engine.process_str("สวัสดีชาวไทม์").expect("valid");
    assert_eq!(reply.intent, Intent::Greeting);
    assert_eq!(reply.rule_id.as_deref(), Some("greeting.direct"));
    assert_eq!(reply.response, "หวัดดีครับ");
    // The built-in engine does not know the new phrase.
    let builtin = Engine::builtin().process_str("สวัสดีชาวไทม์").expect("valid");
    assert_eq!(builtin.intent, Intent::Unknown);
}

#[test]
fn optional_lists_may_be_left_out() {
    let mut doc = builtin();
    doc.as_object_mut().expect("object").remove("endings");
    for n in 0..10 {
        let r = rule(&mut doc, n).as_object_mut().expect("object");
        r.remove("signals");
        r.remove("keywords");
    }
    let engine = Engine::from_json(&doc.to_string()).expect("loads");
    assert!(engine.rules().iter().all(|r| r.signals.is_empty()));
}

#[test]
fn json_shape_is_refused() {
    refused_text("not json", K::Json, "file", "{");
    refused_text("empty text", K::Json, "file", "");
    refused_text("array", K::Json, "file", "[]");
    refused_text(
        "trailing data",
        K::Json,
        "file",
        &format!("{BUILTIN_RULES_JSON} {{}}"),
    );
    refused("unknown top field", K::Json, "file", |d| {
        d["extra"] = json!(1)
    });
    refused("missing rules", K::Json, "file", |d| {
        d.as_object_mut().expect("object").remove("rules");
    });
    refused("missing responses", K::Json, "file", |d| {
        d.as_object_mut().expect("object").remove("responses");
    });
    refused("missing patterns", K::Json, "file", |d| {
        d.as_object_mut()
            .expect("object")
            .remove("context_patterns");
    });
    refused("unknown rule field", K::Json, "file", |d| {
        rule(d, 0)["phrase"] = json!(["x"]);
    });
    refused("missing phrases", K::Json, "file", |d| {
        rule(d, 0)
            .as_object_mut()
            .expect("object")
            .remove("phrases");
    });
    refused("unknown pattern field", K::Json, "file", |d| {
        d["context_patterns"][0]["regex"] = json!("x");
    });
    refused("priority not integer", K::Json, "file", |d| {
        rule(d, 0)["priority"] = json!(1.5);
    });
    refused("priority as string", K::Json, "file", |d| {
        rule(d, 0)["priority"] = json!("0");
    });
    refused("phrase not string", K::Json, "file", |d| {
        rule(d, 0)["phrases"][0] = json!(1);
    });
    refused("reply list not list", K::Json, "file", |d| {
        d["responses"]["THANKS/matched"] = json!("ยินดีครับ");
    });
    refused("null endings", K::Json, "file", |d| {
        d["endings"] = Value::Null
    });
    let lone = BUILTIN_RULES_JSON.replacen("\"หวัดดี\"", "\"\\ud800\"", 1);
    refused_text("lone surrogate", K::Json, "file", &lone);
    let dup_field =
        BUILTIN_RULES_JSON.replacen("\"priority\": 0,", "\"priority\": 0, \"priority\": 1,", 1);
    refused_text("duplicate rule field", K::Json, "file", &dup_field);
}

#[test]
fn format_is_checked() {
    refused("format 2", K::UnsupportedFormat, "format", |d| {
        d["format"] = json!(2)
    });
    refused("format 0", K::UnsupportedFormat, "format", |d| {
        d["format"] = json!(0)
    });
}

#[test]
fn literals_are_checked() {
    for (name, bad) in [
        ("empty", ""),
        ("space only", " "),
        ("format only", "\u{200B}"),
        ("leading space", " สวัสดีครับ"),
        ("trailing newline", "สวัสดีครับ\n"),
        ("not NFC", "e\u{301}"),
        ("control char", "a\u{1}b"),
        ("bidi control", "a\u{202E}b"),
    ] {
        refused(name, K::InvalidLiteral, "rules[0].phrases[0]", |d| {
            rule(d, 0)["phrases"][0] = json!(bad);
        });
        refused(name, K::InvalidLiteral, "rules[0].signals[1]", |d| {
            rule(d, 0)["signals"][1] = json!(bad);
        });
        refused(name, K::InvalidLiteral, "rules[0].keywords[0]", |d| {
            rule(d, 0)["keywords"] = json!([bad]);
        });
        refused(name, K::InvalidLiteral, "endings[0]", |d| {
            d["endings"] = json!([bad])
        });
    }
    refused(
        "duplicate phrase",
        K::DuplicateLiteral,
        "rules[0].phrases[1]",
        |d| {
            rule(d, 0)["phrases"][1] = rule(d, 0)["phrases"][0].clone();
        },
    );
    refused(
        "duplicate signal",
        K::DuplicateLiteral,
        "rules[0].signals[1]",
        |d| {
            rule(d, 0)["signals"] = json!(["สวัสดี", "สวัสดี"]);
        },
    );
    refused(
        "duplicate keyword",
        K::DuplicateLiteral,
        "rules[0].keywords[1]",
        |d| {
            rule(d, 0)["keywords"] = json!(["ขอบคุณ", "ขอบคุณ"]);
        },
    );
    refused("duplicate ending", K::DuplicateLiteral, "endings[1]", |d| {
        d["endings"] = json!(["ครับ", "ครับ"]);
    });
}

#[test]
fn rule_fields_are_checked() {
    for bad in [
        "",
        "Greeting.direct",
        "-greeting",
        ".x",
        "greeting_direct",
        "ทักทาย",
        "a b",
    ] {
        refused(bad, K::InvalidRuleId, "rules[0].id", |d| {
            rule(d, 0)["id"] = json!(bad)
        });
    }
    refused("duplicate id", K::DuplicateRuleId, "rules[1].id", |d| {
        rule(d, 1)["id"] = json!("greeting.direct");
    });
    for bad in ["EMPTY_INPUT", "greeting", "HELLO", ""] {
        refused(bad, K::InvalidIntent, "rules[0].intent", |d| {
            rule(d, 0)["intent"] = json!(bad)
        });
    }
    for bad in [-1, 3, 255, 256] {
        refused(
            "specificity",
            K::InvalidSpecificity,
            "rules[0].specificity",
            |d| {
                rule(d, 0)["specificity"] = json!(bad);
            },
        );
    }
    refused("no phrases", K::NoPhrases, "rules[0].phrases", |d| {
        rule(d, 0)["phrases"] = json!([]);
    });
}

#[test]
fn rule_ids_that_are_valid_load() {
    for good in ["0", "a", "a.b-c", "help.short-request2"] {
        let mut doc = builtin();
        rule(&mut doc, 0)["id"] = json!(good);
        Engine::from_json(&doc.to_string()).unwrap_or_else(|e| panic!("{good}: {e}"));
    }
}

#[test]
fn context_patterns_are_checked() {
    for bad in ["direct", "Negated", "", "blocked"] {
        refused(bad, K::InvalidScope, "context_patterns[0].scope", |d| {
            d["context_patterns"][0]["scope"] = json!(bad);
        });
    }
    for bad in ["(ช่วย", "[", "a{2,1}"] {
        refused(bad, K::InvalidPattern, "context_patterns[1].pattern", |d| {
            d["context_patterns"][1]["pattern"] = json!(bad);
        });
    }
    for bad in ["ไม่ต้องช่วย", "(?:ไม่ต้อง)ช่วย"] {
        refused(
            bad,
            K::PatternWithoutEvidenceGroup,
            "context_patterns[0].pattern",
            |d| {
                d["context_patterns"][0]["pattern"] = json!(bad);
            },
        );
    }
}

#[test]
fn responses_are_checked() {
    for bad in [
        "GREETING",
        "GREETING/no_match",
        "EMPTY_INPUT/matched",
        "HELLO/matched",
        "GREETING/matched/other",
        "greeting/matched",
    ] {
        refused(bad, K::InvalidResponseKey, "responses", |d| {
            d["responses"][bad] = json!(["สวัสดีครับ"]);
        });
    }
    let dup = BUILTIN_RULES_JSON.replacen(
        "\"THANKS/matched\": [",
        "\"THANKS/matched\": [\"ยินดีครับ\"],\n    \"THANKS/matched\": [",
        1,
    );
    refused_text("duplicate key", K::DuplicateResponseKey, "responses", &dup);
    for key in [
        "GREETING/matched",
        "UNKNOWN/matched",
        "UNKNOWN/no_match",
        "UNKNOWN/ambiguity",
        "UNKNOWN/format_only",
        "EMPTY_INPUT/empty",
    ] {
        refused(key, K::MissingResponse, "responses", |d| {
            d["responses"].as_object_mut().expect("object").remove(key);
        });
    }
    refused("empty list", K::NoResponses, "responses", |d| {
        d["responses"]["HELP/matched"] = json!([]);
    });
    for bad in ["", "  ", "\n", "a\u{1}b", "\u{202E}ครับ"] {
        refused(bad, K::InvalidResponse, "responses", |d| {
            d["responses"]["HELP/matched"] = json!(["อยากให้ผมช่วยเรื่องอะไรครับ?", bad]);
        });
    }
    refused(
        "name outside named",
        K::NameOutsideNamed,
        "responses",
        |d| {
            d["responses"]["GREETING/matched"] = json!(["สวัสดีครับคุณ{name}"]);
        },
    );
    // A /named list is optional, and {name} is allowed there.
    let mut doc = builtin();
    doc["responses"]["GREETING/matched/named"] = json!(["สวัสดีครับคุณ{name}"]);
    Engine::from_json(&doc.to_string()).expect("named replies load");
    // A /named list alone does not stand in for the plain one.
    refused("named only", K::MissingResponse, "responses", |d| {
        d["responses"]["FAREWELL/matched/named"] = json!(["แล้วพบกันใหม่ครับคุณ{name}"]);
        d["responses"]
            .as_object_mut()
            .expect("object")
            .remove("FAREWELL/matched");
    });
}

#[test]
fn layers_and_keyword_filters_are_checked() {
    for bad in [0, 3, -1] {
        refused("layer", K::InvalidLayer, "rules[0].layer", |d| {
            rule(d, 0)["layer"] = json!(bad);
        });
    }
    refused(
        "keywords without filters",
        K::MissingKeywordFilters,
        "rules[",
        |d| {
            d.as_object_mut().expect("object").remove("keyword_filters");
        },
    );
    for bad in [0, -5] {
        refused(
            "max_length",
            K::InvalidKeywordFilters,
            "keyword_filters.max_length",
            |d| {
                d["keyword_filters"]["max_length"] = json!(bad);
            },
        );
    }
    for field in ["block_before", "block_after", "allow_after"] {
        refused(
            field,
            K::InvalidLiteral,
            &format!("keyword_filters.{field}[0]"),
            |d| {
                d["keyword_filters"][field] = json!([" ไม่"]);
            },
        );
        refused(
            field,
            K::DuplicateLiteral,
            &format!("keyword_filters.{field}[1]"),
            |d| {
                d["keyword_filters"][field] = json!(["ไม่", "ไม่"]);
            },
        );
    }
    refused("unknown filter field", K::Json, "file", |d| {
        d["keyword_filters"]["block"] = json!([]);
    });
    // Without keywords the filters may be left out.
    let mut doc = builtin();
    for r in doc["rules"].as_array_mut().expect("rules") {
        r["keywords"] = json!([]);
    }
    doc.as_object_mut()
        .expect("object")
        .remove("keyword_filters");
    Engine::from_json(&doc.to_string()).expect("loads without filters");
}

#[test]
fn session_replies_are_checked() {
    // M6: every session status needs replies; {name} only where the status
    // always has a name; no /named lists for the session.
    for key in [
        "SESSION/SET",
        "SESSION/CLARIFY",
        "SESSION/INVALID_NAME/EMPTY_NAME",
    ] {
        refused(key, K::MissingResponse, "responses", |d| {
            d["responses"].as_object_mut().expect("object").remove(key);
        });
    }
    for bad in [
        "SESSION/DELEGATED",
        "SESSION/SET/named",
        "SESSION/INVALID_NAME",
    ] {
        refused(bad, K::InvalidResponseKey, "responses", |d| {
            d["responses"][bad] = json!(["ครับ"]);
        });
    }
    refused("name in REPEATED", K::NameOutsideNamed, "responses", |d| {
        d["responses"]["SESSION/REPEATED"] = json!(["ผมจำชื่อ{name}อยู่แล้วครับ"]);
    });
    let mut doc = builtin();
    doc["responses"]["SESSION/RECALLED"] = json!(["คุณชื่อ{name}ครับ"]);
    Engine::from_json(&doc.to_string()).expect("name in RECALLED loads");
}

#[test]
fn a_rule_may_have_its_own_keyword_filters() {
    // A rule's `keyword_filters` replace the file's for that rule only.
    let n = builtin()["rules"]
        .as_array()
        .expect("rules")
        .iter()
        .position(|r| r["id"] == "thanks.chat")
        .expect("thanks.chat");
    let mut doc = builtin();
    // The file's filters, with เมีย also allowed after the keyword.
    let mut own = doc["keyword_filters"].clone();
    own["allow_after"]
        .as_array_mut()
        .expect("allow_after")
        .push(json!("เมีย"));
    rule(&mut doc, n)["keyword_filters"] = own;
    let engine = Engine::from_json(&doc.to_string()).expect("rule filters load");
    // The file's filters refuse this (เมีย is not allowed after ขอบคุณ).
    let text = "ขอบคุณเมียมากที่ทำกับข้าวให้";
    assert_eq!(
        engine.process_str(text).expect("valid").intent,
        Intent::Thanks
    );
    assert_eq!(
        Engine::builtin().process_str(text).expect("valid").intent,
        Intent::Unknown
    );
    // Only that rule's filters changed.
    assert_eq!(
        engine.process_str("เขาไม่ขอบคุณผมเลย").expect("valid").intent,
        Intent::Unknown
    );

    refused(
        "rule max_length",
        K::InvalidKeywordFilters,
        &format!("rules[{n}].keyword_filters.max_length"),
        |d| {
            rule(d, n)["keyword_filters"] = json!({"max_length": 0});
        },
    );
    refused(
        "rule literal",
        K::InvalidLiteral,
        &format!("rules[{n}].keyword_filters.block_before[0]"),
        |d| {
            rule(d, n)["keyword_filters"] = json!({"max_length": 9, "block_before": [" ไม่"]});
        },
    );
    refused("rule unknown field", K::Json, "file", |d| {
        rule(d, n)["keyword_filters"] = json!({"max_length": 9, "x": []});
    });
    // Every rule with keywords has filters of its own: the file's may go.
    let mut doc = builtin();
    doc.as_object_mut()
        .expect("object")
        .remove("keyword_filters");
    for r in doc["rules"].as_array_mut().expect("rules") {
        if !r["keywords"].as_array().is_none_or(|k| k.is_empty())
            && r.get("keyword_filters").is_none()
        {
            r["keyword_filters"] = json!({"max_length": 60});
        }
    }
    Engine::from_json(&doc.to_string()).expect("loads without file filters");
}

#[test]
fn courtesy_intents_are_checked() {
    for (bad, kind) in [
        (json!(["UNKNOWN"]), K::InvalidIntent),
        (json!(["EMPTY_INPUT"]), K::InvalidIntent),
        (json!(["HELLO"]), K::InvalidIntent),
        (json!(["GREETING", "GREETING"]), K::InvalidIntent),
    ] {
        refused("courtesy_intents", kind, "courtesy_intents[", |d| {
            d["courtesy_intents"] = bad.clone();
        });
    }
    // Each courtesy intent needs a short reply list, and only they may have one.
    refused(
        "missing courtesy reply",
        K::MissingResponse,
        "responses",
        |d| {
            d["responses"]
                .as_object_mut()
                .expect("object")
                .remove("GREETING/courtesy");
        },
    );
    refused(
        "courtesy reply for a main intent",
        K::InvalidResponseKey,
        "responses",
        |d| {
            d["responses"]["FEEL_TIRED/courtesy"] = json!(["ครับ"]);
        },
    );
    refused("named courtesy", K::InvalidResponseKey, "responses", |d| {
        d["responses"]["GREETING/courtesy/named"] = json!(["ครับ"]);
    });
    // Without the list, no courtesy pairs: the file still loads.
    let mut doc = builtin();
    doc.as_object_mut()
        .expect("object")
        .remove("courtesy_intents");
    let responses = doc["responses"].as_object_mut().expect("object");
    responses.retain(|k, _| !k.ends_with("/courtesy"));
    let engine = Engine::from_json(&doc.to_string()).expect("loads without courtesy");
    assert_eq!(
        engine.process_str("ขอบคุณนะ ง่วงแล้ว").expect("valid").intent,
        Intent::Unknown
    );
}

#[test]
fn a_reply_list_has_no_repeats() {
    // Replies cycle, so a repeat in a list would be said twice in a row.
    refused(
        "same reply twice",
        K::InvalidResponse,
        "responses[\"THANKS/matched\"][1]",
        |d| {
            d["responses"]["THANKS/matched"] = json!(["ยินดีครับ", "ยินดีครับ"]);
        },
    );
}
