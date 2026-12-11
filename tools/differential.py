"""Differential test: the Rust core through the Python binding (layer 1)
against the prototype, on the same texts. Prints counts and the first
differences; exit status 1 if any differ.

    python3.14 -B -I tools/build_python.py
    python3.14 -B -I tools/differential.py [PROTOTYPE_DIR] [--random N]

Texts: every input of tests/golden/engine.json and session.json, plus N
random strings (default 200000) from a fixed-seed generator over Thai,
Latin, digits, spaces, punctuation, format characters, controls and
surrogates. Each text goes through decide, process_text and a session
transition from an empty and a named state, compared field by field.

Replies are compared by intent and rule_id, not text (docs/SPEC.md: Tim's
replies are his own, and /named replies use the remembered name), except the
session's own replies about names, whose first reply is the prototype's
text and is compared exactly.
"""

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SESSION_ID = "S"
ALPHABET = (
    [chr(c) for c in range(0x0E01, 0x0E5C)]
    + list("abcxyzABCZ019 ?!\"'-.,")
    + ["　", "​", "‍", "️", "\n", "\t", "\x00", "\x7f", "‮", "\ud800",
       "\U0001F600", "é"]
    + ["ครับ", "ค่ะ", "ผม", "ชื่อ", "สวัสดี", "ขอบคุณ", "ช่วย", "ไม่ต้อง", "เพื่อน", "ใช่ไหม",
       "เมื่อกี้บอกชื่อผิด จริง ๆ ", "คุณ", "อะไร", "บาย", "เขาบอกว่า", "“", "”", "นะ", "555"]
)


def random_texts(n, seed=20261211):
    state = seed
    out = []
    for _ in range(n):
        state = (state * 6364136223846793005 + 1442695040888963407) % 2**64
        length = (state >> 33) % 9
        parts = []
        for _ in range(length):
            state = (state * 6364136223846793005 + 1442695040888963407) % 2**64
            parts.append(ALPHABET[(state >> 33) % len(ALPHABET)])
        out.append("".join(parts))
    return out


def golden_texts():
    texts = []
    for name in ("engine", "session"):
        with open(ROOT / "tests" / "golden" / f"{name}.json", encoding="utf-8") as f:
            data = json.load(f)
        for case in data["cases"]:
            if "input" in case:
                texts.append(case["input"])
            else:
                texts.append("".join(chr(c) for c in case["input_cps"]))
    return texts


def span(pair):
    return None if pair is None else (pair[0], pair[1])


def proto_decision(text):
    from thai_ai.normalization import normalize_text
    from thai_ai.resolver import decide

    try:
        view = normalize_text(text)
        r = decide(text)
    except ValueError as e:
        return ("error", str(e))
    ev = r.evidence
    return (view.kind, view.matching_text,
            [(c.rule_id, c.intent, c.priority, c.specificity, tuple(span(s) for s in c.spans))
             for c in ev.candidates],
            [(c.source.value, span(c.context_span),
              [(x.role.value, x.rule_id, span(x.span)) for x in c.roles]) for c in ev.context],
            r.state.value, r.reason_code.value,
            r.selection_basis.value if r.selection_basis else None,
            r.intent, r.path, r.rule_id)


def rust_decision(t, text):
    try:
        d = t.decide(text, max_layer=1)
    except ValueError as e:
        return ("error", str(e))
    return (d["kind"], d["matching_text"],
            [(c["rule_id"], c["intent"], c["priority"], c["specificity"], tuple(c["spans"]))
             for c in d["candidates"]],
            [(c["source"], c["context_span"], [(x["role"], x["rule_id"], x["span"]) for x in c["roles"]])
             for c in d["context"]],
            d["state"], d["reason_code"], d["selection_basis"], d["intent"], d["path"], d["rule_id"])


def proto_reply(text):
    from thai_ai.engine import process_text
    try:
        r = process_text(text)
    except ValueError as e:
        return ("error", str(e))
    return (r.intent, r.rule_id)


def rust_reply(t, text):
    try:
        r = t.process_text(text, max_layer=1)
    except ValueError as e:
        return ("error", str(e))
    return (r["intent"], r["rule_id"])


def proto_turn(api, text, state):
    from thai_ai.result import Result
    try:
        r = api.transition(text, state, session_id=SESSION_ID, turn_id="t1")
    except ValueError as e:
        return ("error", type(e).__name__)
    e = r.result.evidence
    fact = r.next_state.name_fact
    response = r.result.response
    if type(response) is Result:
        response = (response.intent, response.rule_id)
    return (r.result.status.value, e.interpretation.value, e.owner.value, e.rule_id, e.reason.value,
            span(e.name_span), span(e.cue_span), e.prior_fact_turn_id, e.outcome.value,
            (r.next_state.version.generation, r.next_state.version.revision),
            None if fact is None else (fact.value, fact.provenance.turn_id,
                                       span(fact.provenance.span), fact.provenance.rule_id),
            response)


def rust_turn(t, text, state):
    try:
        r = t.transition(text, state, session_id=SESSION_ID, turn_id="t1", max_layer=1)
    except ValueError as e:
        return ("error", "ValueError")
    res = r["result"]
    e = res["evidence"]
    nxt = r["next_state"]
    fact = nxt["name_fact"]
    response = res["response"]
    if res["delegated"] is not None:
        d = res["delegated"]
        response = (d["intent"], d["rule_id"])
    return (res["status"], e["interpretation"], e["owner"], e["rule_id"], e["reason"],
            e["name_span"], e["cue_span"], e["prior_fact_turn_id"], e["outcome"],
            (nxt["version"]["generation"], nxt["version"]["revision"]),
            None if fact is None else (fact["value"], fact["provenance"]["turn_id"],
                                       fact["provenance"]["span"], fact["provenance"]["rule_id"]),
            response)


def main():
    args = sys.argv[1:]
    n_random = 200000
    if "--random" in args:
        i = args.index("--random")
        n_random = int(args[i + 1])
        del args[i:i + 2]
    prototype = Path(args[0]) if args else ROOT / ".tools" / "thai-anti-scam-ai"
    sys.path.insert(0, str(prototype))
    sys.path.insert(0, str(ROOT / "bindings" / "python"))
    import timmy_rule as t
    from thai_ai import session as api

    texts = list(dict.fromkeys(golden_texts() + random_texts(n_random)))
    p_empty = api.new_session(session_id=SESSION_ID)
    p_named = api.transition("ผมชื่อเมฆ", p_empty, session_id=SESSION_ID, turn_id="t0").next_state
    r_empty = t.new_session(session_id=SESSION_ID)
    r_named = t.transition("ผมชื่อเมฆ", r_empty, session_id=SESSION_ID, turn_id="t0",
                           max_layer=1)["next_state"]
    checks = {
        "decide": lambda x: (proto_decision(x), rust_decision(t, x)),
        "process_text": lambda x: (proto_reply(x), rust_reply(t, x)),
        "transition/empty": lambda x: (proto_turn(api, x, p_empty), rust_turn(t, x, r_empty)),
        "transition/named": lambda x: (proto_turn(api, x, p_named), rust_turn(t, x, r_named)),
    }
    failed = False
    for name, check in checks.items():
        diffs = []
        for text in texts:
            want, got = check(text)
            if want != got:
                diffs.append((text, want, got))
        print(f"{name}: {len(texts)} texts, {len(diffs)} differ")
        for text, want, got in diffs[:5]:
            print(f"  {text!r}\n    prototype: {want}\n    rust:      {got}")
        failed |= bool(diffs)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
