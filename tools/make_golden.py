"""Generate tests/golden/ from the prototype (siwakon8285/thai-anti-scam-ai @ ec0c0cc).

Usage:
    python3.14 -B -I tools/make_golden.py PROTOTYPE_DIR OUTPUT_DIR SECTION...

Sections:
    unicode  -> OUTPUT_DIR/unicode.json: the prototype's validate_input and
                normalize_text on every code point, plus multi-code-point strings.
    engine   -> OUTPUT_DIR/engine.json: the prototype's rules, approved responses
                and every decision stage (kind, matching text, candidates with
                spans, context evidence, state, reason, selection basis, intent,
                rule_id, path, response) for inputs from datasets/, every rule
                phrase, whitespace variants, clause pairs, context patterns and
                malformed text.
    session  -> OUTPUT_DIR/session.json: the prototype's session transition
                (status, every evidence field, next state, and the delegated
                decision) for name sentences from the prototype's tests and a
                generated grid, each from an empty, a Thai-named and a
                Latin-named state, plus multi-turn scripts with resets.

Do not edit the output by hand: rerun this script.
"""

import json
import subprocess
import sys
import unicodedata

EXPECTED_PYTHON = (3, 14)
EXPECTED_UNICODE = "16.0.0"
PROTOTYPE_COMMIT = "ec0c0cca6d2456b5f899c023fadfe1b1a5923f69"
MAX_CODE_POINT = 0x10FFFF


def cps(text):
    return [ord(c) for c in text]


def run_prototype(text):
    """Return the prototype's result for one input as a JSON-ready dict."""
    from thai_ai.normalization import normalize_text

    try:
        n = normalize_text(text)
    except ValueError as e:
        message = str(e)
        reason, _, rest = message.partition(" at code-point offset ")
        offset = int(rest.split(" ", 1)[0])
        return {"error": {"reason": reason, "offset": offset, "message": message}}
    return {"kind": n.kind, "text": cps(n.matching_text)}


def single_code_point_class(result):
    """The part of a single-code-point result that is shared across a range."""
    if "error" in result:
        e = result["error"]
        return ("error", e["reason"])
    return ("kind", result["kind"])


def unicode_section():
    ranges = []  # [first, last, class, first result]
    nfc_changes = []
    for cp in range(MAX_CODE_POINT + 1):
        result = run_prototype(chr(cp))
        if "error" in result:
            assert result["error"]["offset"] == 0
        elif result["kind"] == "empty":
            assert result["text"] == []
        elif result["text"] != [cp]:
            nfc_changes.append([cp, result["text"]])
        cls = single_code_point_class(result)
        if ranges and ranges[-1][2] == cls and ranges[-1][1] == cp - 1:
            ranges[-1][1] = cp
        else:
            ranges.append([cp, cp, cls, result])

    code_point_ranges = []
    for first, last, (tag, value), first_result in ranges:
        entry = {"first": first, "last": last}
        if tag == "error":
            # The message of the range's first code point pins the exact text.
            entry["error"] = {"reason": value, "first_message": first_result["error"]["message"]}
        else:
            entry["kind"] = value
        code_point_ranges.append(entry)

    strings = []
    # Every canonical decomposition, including Hangul: NFC must recompose it.
    for cp in range(MAX_CODE_POINT + 1):
        if 0xD800 <= cp <= 0xDFFF:
            continue
        nfd = unicodedata.normalize("NFD", chr(cp))
        if nfd != chr(cp):
            strings.append(nfd)
    from thai_ai.normalization import _VARIATION_SELECTORS

    def is_layout(cp):
        """Whitespace, Cf, variation selectors and the allowed controls."""
        c = chr(cp)
        return (c.isspace() or unicodedata.category(c) == "Cf"
                or cp in _VARIATION_SELECTORS)

    code_points = [cp for cp in range(MAX_CODE_POINT + 1) if not 0xD800 <= cp <= 0xDFFF]
    # Layout characters in context: stripping, inner spaces and format_only.
    for cp in filter(is_layout, code_points):
        c = chr(cp)
        strings.extend([c + c, c + "ก" + c, "ก" + c + "ข", c + "​" + c, "​" + c + "️"])
    # Every combining mark next to another one: NFC must reorder by combining class.
    for cp in code_points:
        if unicodedata.combining(chr(cp)):
            c = chr(cp)
            strings.extend(["a" + c + "́", "á" + c])
    # Invalid code points at a later offset, and only the first error is reported.
    for cp in [0x00, 0x08, 0x0B, 0x1F, 0x7F, 0x9F, 0x061C, 0x200E, 0x202E, 0x2066, 0x2069,
               0xD800, 0xDBFF, 0xDC00, 0xDFFF]:
        strings.extend(["สวัสดี" + chr(cp), " ​" + chr(cp) + "\x00", "é" + chr(cp)])
    # Thai text.
    strings.extend([
        "", " ", "สวัสดีครับ", "  หวัดดีครับผม\n", "　ขอบคุณนะครับ ", "สวัสดีค้าบบบ",
        "กำ", "กำ", "เก", "เเ", "สวัสดี​ครับ", "️", "‍‍",
    ])

    seen = set()
    string_cases = []
    for s in strings:
        if s in seen:
            continue
        seen.add(s)
        string_cases.append({"input": cps(s), **run_prototype(s)})

    return {
        "code_point_ranges": code_point_ranges,
        "nfc_changes": nfc_changes,
        "strings": string_cases,
    }


def has_surrogate(text):
    return any(0xD800 <= ord(c) <= 0xDFFF for c in text)


def encode_input(text):
    """Readable text when JSON can carry it; code points for lone surrogates."""
    return {"input_cps": cps(text)} if has_surrogate(text) else {"input": text}


def span(pair):
    return [pair[0], pair[1]]


def registry_rule(rule_id):
    from thai_ai.matching import _DEFAULT_RULES

    return next(r for r in _DEFAULT_RULES if r.rule_id == rule_id)


def run_engine(text):
    """Every stage of the prototype's decision and reply for one input."""
    from thai_ai.normalization import normalize_text
    from thai_ai.resolver import decide
    from thai_ai.response import _APPROVED_TEXTS, select_response

    try:
        view = normalize_text(text)
        record = decide(text)
    except ValueError as e:
        message = str(e)
        reason, _, rest = message.partition(" at code-point offset ")
        return {"error": {"reason": reason, "offset": int(rest.split(" ", 1)[0]),
                          "message": message}}
    reply = select_response(record)
    assert (reply.intent, reply.rule_id) == (record.intent, record.rule_id)
    # The response is fully determined by intent/path: see "responses".
    assert reply.response == _APPROVED_TEXTS[record.intent, record.path]
    evidence = record.evidence
    out = {"kind": view.kind}
    if view.matching_text != text:
        out["matching_text"] = view.matching_text
    # Candidate intent, priority and specificity are the rule's: see "rules".
    for c in evidence.candidates:
        rule = registry_rule(c.rule_id)
        assert (c.intent, c.priority, c.specificity) == (rule.intent, rule.priority, rule.specificity)
    return out | {
        "candidates": [[c.rule_id, [span(s) for s in c.spans]] for c in evidence.candidates],
        "context": [
            [ctx.source.value, span(ctx.context_span),
             [[r.role.value, r.rule_id, span(r.span)] for r in ctx.roles]]
            for ctx in evidence.context
        ],
        "state": record.state.value,
        "reason": record.reason_code.value,
        "basis": record.selection_basis.value if record.selection_basis else None,
        "intent": record.intent,
        "path": record.path,
        "rule_id": reply.rule_id,
    }


def dataset_inputs(prototype_dir):
    """(source, text) for every text input in the prototype's datasets/."""
    def load(rel):
        with open(f"{prototype_dir}/datasets/{rel}", encoding="utf-8") as f:
            return json.load(f)

    out = []
    for sample in load("development/v0.1.json")["samples"]:
        out.append((f"development/v0.1:{sample['id']}", sample["input"]))
    for case in load("regression/v0.1.json")["cases"]:
        fixture = case["fixture"]
        if fixture["kind"] == "text":
            out.append((f"regression/v0.1:{case['case_id']}", fixture["value"]))
        elif fixture["kind"] == "code_points":
            out.append((f"regression/v0.1:{case['case_id']}",
                        "".join(chr(cp) for cp in fixture["values"])))
    for rel in ("regression/v0.1-task-013-amendment.json",
                "regression/v0.1-task-014-amendment.json",
                "regression/v0.1-task-015-amendment.json"):
        data = load(rel)
        name = rel.removeprefix("regression/").removesuffix(".json")
        for case in data.get("cases", []) + data.get("no_match_cases", []):
            out.append((f"regression/{name}:{case['case_id']}", case["input"]))
    return out


CONTEXT_EXAMPLES = (
    "ไม่ต้องช่วย", "ไม่ต้องช่วยครับ", "แต่ยังไม่ต้องช่วย", "แต่ยังไม่ต้องช่วยครับ", "ไม่ได้ขอบคุณครับ",
    "เขาบอกว่าสวัสดี", "เขาพูดว่า “สวัสดีครับ”", "เขาพูดว่า “”", "เขาพูดว่า “a\nb”",
    "เขาพูดว่า “ช่วย”", "กรุณาทักทายเพื่อนให้หน่อย", "ช่วยบอกสูตรต้มยำ", "ช่วยบอกสูตร",
    "ช่วยบอกสูตร\nต้มยำ", "ช่วยบอกสูตร ต้มยำ",
)
FILLERS = ("abc", "ไม่รู้", "555", "คุณ", "ครับ")
MALFORMED = (
    "", " ", "​", "​ ️", "สวัสดี\x00", "‮สวัสดีครับ", "สวัสดีครับ\ud800",
    "\ud800สวัสดีครับ", "ขอบคุณ\x7f ช่วย", "สวัสดีครับ‎",
)


def engine_section(prototype_dir):
    from thai_ai.matching import _DEFAULT_RULES
    from thai_ai.response import _APPROVED_TEXTS

    rules = _DEFAULT_RULES
    words = [p for r in rules for p in (*r.phrases, *r.contextual_signals)]
    inputs = list(dataset_inputs(prototype_dir))
    for w in words:
        inputs.extend(("phrase", t) for t in (w, " " + w, w + "\n", "　" + w + " ", "​" + w))
    for c in CONTEXT_EXAMPLES:
        inputs.append(("context", c))
    for w in words:
        inputs.extend(("context", t) for t in (
            "เขาบอกว่า" + w, "เขาพูดว่า “" + w + "”", "ไม่ต้อง" + w, "ไม่ได้" + w,
            "กรุณา" + w + "เพื่อนให้หน่อย", w + "บอกสูตรต้มยำ",
        ))
    # Clause pairs: every word on each side against a representative of every
    # group, and every pair of words within the short groups.
    groups = [list(r.phrases) for r in rules]
    groups += [[s for r in rules for s in r.contextual_signals], list(FILLERS),
               list(CONTEXT_EXAMPLES)]
    sides = [w for g in groups for w in g]
    representatives = [g[0] for g in groups] + [g[-1] for g in groups]
    short = [w for g in groups if len(g) <= 15 for w in g]
    pairs = [(a, b) for a in sides for b in representatives]
    pairs += [(a, b) for a in representatives for b in sides]
    pairs += [(a, b) for a in short for b in short]
    inputs.extend(("pair", a + " " + b) for a, b in pairs)
    for a in ("สวัสดีครับ", "ขอบคุณครับ", "abc"):
        for b in ("คุณ", "ช่วยเริ่มให้หน่อย", "ไม่ต้องช่วย"):
            for c in ("ชื่ออะไร", "ช่วยหน่อย", "abc"):
                inputs.append(("triple", f"{a} {b} {c}"))
    inputs.extend(("malformed", t) for t in MALFORMED)

    seen = set()
    cases = []
    for source, text in inputs:
        if text in seen:
            continue
        seen.add(text)
        cases.append({"source": source, **encode_input(text), **run_engine(text)})

    return {
        "rules": [
            {"id": r.rule_id, "intent": r.intent, "priority": r.priority,
             "specificity": r.specificity, "phrases": list(r.phrases),
             "signals": list(r.contextual_signals)}
            for r in rules
        ],
        "responses": [[intent, path, text] for (intent, path), text in sorted(_APPROVED_TEXTS.items())],
        "cases": cases,
    }


def dump(meta, sections, ensure_ascii=True):
    """Stable JSON: one array item per line so diffs show what changed."""
    out = ["{"]
    for key, value in meta.items():
        out.append(f"  {json.dumps(key)}: {json.dumps(value)},")
    items = list(sections.items())
    for i, (key, rows) in enumerate(items):
        out.append(f"  {json.dumps(key)}: [")
        for j, row in enumerate(rows):
            comma = "," if j < len(rows) - 1 else ""
            line = json.dumps(row, ensure_ascii=ensure_ascii, separators=(",", ":"))
            out.append("    " + line + comma)
        out.append("  ]" + ("," if i < len(items) - 1 else ""))
    out.append("}")
    return "\n".join(out) + "\n"


SESSION_ID = "S"
SPEAKERS = ("ผม", "ฉัน", "ดิฉัน")
NAMES = ("เมฆ", "ฟ้า", "Anna", "Anna-Marie", "O'Neil", "เมฆ ฟ้า", "เมฆ  ฟ้า", "", "a1", "ก์", "เก",
         "เ", "แม่น้ำ", "สมชาย ใจดี", "x" * 64, "x" * 65, "ก" * 64, "เมฆฟ้า", "1", "e\u0301")
TAILS = ("", "ครับ", " ครับ", "ค่ะ", " ค่ะ", "คับ", "ค้าบบ", "จ้า", "ฮะ", "นะ", "คะ", "เอง", "แหละ",
         "ไหม", "เหรอ", "ใช่ไหม", " ใช่ไหมครับ?", "ใช่ไหมนะ", "?", "เนอะ", " หรือฟ้า", "แต่")
OPENERS = ("{s}ชื่อ", "{s} ชื่อ ", "{s}ชื่อ ", "{s} ชื่อ", "เพื่อน{s}ชื่อ", "เพื่อน {s}ชื่อ",
           "เมื่อกี้บอกชื่อผิด จริง ๆ {s}ชื่อ", "เมื่อกี้ผมบอกชื่อผิดครับ จริง ๆ {s}ชื่อ",
           "เมื่อกี้ฉันบอกชื่อผิดค่ะ จริง ๆ {s}ชื่อ")
FIXED_SESSION_INPUTS = (
    "ใช่", "ใช่ครับ", "ใช่ ค่ะ", "ใช่ไหม", "ลืมชื่อผมได้ไหม", "ลืมชื่อฉันได้ไหมคะ?", "ลืมชื่อดิฉันได้ไหม นะ",
    "ผมชื่ออะไร", "ผมชื่ออะไรนะ", "แล้วผมชื่ออะไรครับ", "แล้ว ฉันชื่ออะไร ค่ะ?", "ดิฉันชื่ออะไรคะ",
    'ผมชื่อ"เมฆ"', 'ผมชื่อ"เมฆ"ครับ', 'ผมชื่อ"เมฆ" ค่ะ', 'ผมชื่อ"เมฆ"ใช่ไหม', 'ผมชื่อ"เมฆ', 'ผมชื่อเมฆ"',
    'ผมชื่อ"เมฆ ฟ้า"', 'ผมชื่อ""', 'ผมชื่อ"เมฆ"นะ', 'เพื่อนผมชื่อ"ฝน"', "วันนี้ไปกินข้าว", "สวัสดีครับ",
    "คุณชื่ออะไร", "", " ", "\u200b", "ผมชื่อเมฆ\x00", "\u202eผมชื่อเมฆ", "ผมชื่อเมฆ\ud800",
)
SCRIPTS = (
    ("ผมชื่อเมฆ", "ผมชื่ออะไร", "ผมชื่อฟ้า", "เมื่อกี้บอกชื่อผิด จริง ๆ ผมชื่อฟ้า", "ผมชื่อฟ้าใช่ไหม",
     "ผมชื่อเมฆใช่ไหม", "ลืมชื่อผมได้ไหม", "<reset>", "ผมชื่ออะไร", "ฉันชื่อ Anna ค่ะ", "สวัสดีครับ"),
    ("สวัสดีครับ", "ผมชื่อเมฆครับ", "ผมชื่อเมฆครับ", "ใช่", "เพื่อนผมชื่อฝน", "ผมชื่ออะไรนะ", "<reset>",
     "<reset>", "ผมชื่อ\"ฟ้า\"", "ขอบคุณครับ"),
)


SESSION_FIELDS = ("status", "interpretation", "owner", "rule_id", "reason", "name_span",
                  "cue_span", "prior", "outcome", "next", "delegated")


def session_record(result, text, state):
    """`r`: the fields of SESSION_FIELDS in order. `next` is "same" when the
    next state equals the given state, else [generation, revision, name fact
    or null]; `delegated` is [intent, rule_id] or null."""
    from thai_ai.result import Result

    e = result.result.evidence
    st = result.next_state
    fact = st.name_fact
    response = result.result.response
    return {"r": [
        result.result.status.value, e.interpretation.value, e.owner.value, e.rule_id, e.reason.value,
        None if e.name_span is None else span(e.name_span),
        None if e.cue_span is None else span(e.cue_span),
        e.prior_fact_turn_id, e.outcome.value,
        "same" if st == state else
        [st.version.generation, st.version.revision,
         None if fact is None else [fact.value, fact.provenance.turn_id,
                                    span(fact.provenance.span), fact.provenance.rule_id]],
        [response.intent, response.rule_id] if type(response) is Result else None,
    ]}


def run_session_turn(api, text, state, turn_id):
    try:
        result = api.transition(text, state, session_id=SESSION_ID, turn_id=turn_id)
    except ValueError as e:
        return {"error": type(e).__name__}, state
    return session_record(result, text, state), result.next_state


def test_strings(prototype_dir):
    """Every string constant with Thai or a quote in the prototype's session tests."""
    import ast

    out = []
    for rel in ("tests/test_session_name.py", "tests/test_session_foundation.py",
                "tests/test_terminal_session_integration.py", "tests/runtime_fixtures.py"):
        with open(f"{prototype_dir}/{rel}", encoding="utf-8") as f:
            tree = ast.parse(f.read())
        for node in ast.walk(tree):
            if isinstance(node, ast.Constant) and type(node.value) is str and len(node.value) <= 200:
                if any(0x0E00 <= ord(c) <= 0x0E7F for c in node.value) or '"' in node.value:
                    out.append(node.value)
    return out


def session_section(prototype_dir):
    from thai_ai import session as api

    inputs = list(FIXED_SESSION_INPUTS) + test_strings(prototype_dir)
    # Every name with every tail after the plain opener; a cross-section of
    # names and tails after every other opener and speaker.
    for name in NAMES:
        for tail in TAILS:
            inputs.append("ผมชื่อ" + name + tail)
    for opener in OPENERS:
        for speaker in SPEAKERS:
            for name in NAMES[::3]:
                for tail in TAILS[::2]:
                    inputs.append(opener.format(s=speaker) + name + tail)
    empty = api.new_session(session_id=SESSION_ID)
    contexts = {"empty": empty}
    for label, intro in (("thai", "ผมชื่อเมฆ"), ("latin", "ฉันชื่อ Anna")):
        seeded = api.transition(intro, empty, session_id=SESSION_ID, turn_id="t0").next_state
        assert seeded.name_fact is not None
        contexts[label] = seeded

    seen = set()
    cases = []
    for text in inputs:
        if text in seen:
            continue
        seen.add(text)
        for label, state in contexts.items():
            record, _ = run_session_turn(api, text, state, "t1")
            cases.append({"c": label, **encode_input(text), **record})

    scripts = []
    for script in SCRIPTS:
        state = empty
        turns = []
        for n, text in enumerate(script, 1):
            if text == "<reset>":
                state = api.reset_session(state, session_id=SESSION_ID)
                turns.append({"reset": [state.version.generation, state.version.revision]})
                continue
            record, state = run_session_turn(api, text, state, f"t{n}")
            turns.append({**encode_input(text), "turn_id": f"t{n}", **record})
        scripts.append(turns)
    return {"fields": [list(SESSION_FIELDS)], "cases": cases, "scripts": scripts}


SECTIONS = ("unicode", "engine", "session")


def main(argv):
    names = argv[3:]
    if len(argv) < 4 or any(n not in SECTIONS for n in names):
        sys.exit(__doc__)
    prototype_dir, output_dir = argv[1], argv[2]
    if sys.version_info[:2] != EXPECTED_PYTHON:
        sys.exit(f"need Python {EXPECTED_PYTHON}, got {sys.version}")
    if unicodedata.unidata_version != EXPECTED_UNICODE:
        sys.exit(f"need Unicode {EXPECTED_UNICODE}, got {unicodedata.unidata_version}")
    head = subprocess.run(["git", "-C", prototype_dir, "rev-parse", "HEAD"],
                          capture_output=True, text=True, check=True).stdout.strip()
    if head != PROTOTYPE_COMMIT:
        sys.exit(f"prototype must be at {PROTOTYPE_COMMIT}, got {head}")
    sys.path.insert(0, prototype_dir)

    for name in names:
        meta = {
            "generator": f"tools/make_golden.py {name}",
            "prototype_commit": PROTOTYPE_COMMIT,
            "python": sys.version.split()[0],
            "unicode": unicodedata.unidata_version,
        }
        if name == "unicode":
            sections, ensure_ascii = unicode_section(), True
        elif name == "engine":
            sections, ensure_ascii = engine_section(prototype_dir), False
        else:
            sections, ensure_ascii = session_section(prototype_dir), False
        path = f"{output_dir}/{name}.json"
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(dump(meta, sections, ensure_ascii))
        for key, rows in sections.items():
            print(f"{name}.{key}: {len(rows)}")


if __name__ == "__main__":
    main(sys.argv)
