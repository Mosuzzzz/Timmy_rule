"""Create the first rules/th.json from the prototype (siwakon8285/thai-anti-scam-ai @ ec0c0cc).

Usage:
    python3.14 -B -I tools/make_rules.py PROTOTYPE_DIR OUTPUT_JSON

One-time bootstrap for M4 (docs/SPEC.md, "รูปแบบไฟล์กฎ"): rules and context
patterns come from the prototype's _DEFAULT_RULES and _CONTEXT_PATTERNS with
every question pattern already expanded into real phrases, so the file can be
reviewed without running code. Replies are Tim's first replies from the spec
table, not the prototype's wording. Endings and keywords start empty: M5 adds
them test-first from data/dev.jsonl.

After M4 the file is edited by hand, so this script refuses to overwrite it.
"""

import json
import os
import subprocess
import sys
import unicodedata

EXPECTED_PYTHON = (3, 14)
EXPECTED_UNICODE = "16.0.0"
PROTOTYPE_COMMIT = "ec0c0cca6d2456b5f899c023fadfe1b1a5923f69"

# docs/SPEC.md "Intent และคำตอบของรุ่นแรก": the first reply of each intent/path.
RESPONSES = {
    "GREETING/matched": ["สวัสดีครับ ยินดีที่ได้คุยด้วยครับ"],
    "BOT_IDENTITY/matched": ["ผมชื่อ Tim เป็นผู้ช่วยคุยภาษาไทย ทำงานในเครื่องของคุณครับ"],
    "BOT_CAPABILITIES/matched": ["ตอนนี้ผมทักทาย แนะนำตัว จำชื่อของคุณ และคุยภาษาไทยพื้นฐานได้ครับ"],
    "THANKS/matched": ["ยินดีครับ"],
    "FAREWELL/matched": ["แล้วพบกันใหม่ครับ"],
    "HELP/matched": ["อยากให้ผมช่วยเรื่องอะไรครับ?"],
    "UNKNOWN/matched": ["ผมยังตอบเรื่องนี้ไม่ได้ครับ ลองบอกได้ไหมว่าต้องการให้ช่วยเรื่องอะไร"],
    "UNKNOWN/no_match": ["ผมยังตอบเรื่องนี้ไม่ได้ครับ ลองถามอีกแบบหรือเล่าเพิ่มเติมได้ไหมครับ?"],
    "UNKNOWN/ambiguity": ["อยากให้ผมตอบเรื่องไหนก่อนครับ?"],
    "UNKNOWN/format_only": ["ข้อความนี้ยังตีความไม่ได้ครับ กรุณาพิมพ์รายละเอียดเพิ่มเติมครับ"],
    "EMPTY_INPUT/empty": ["กรุณาพิมพ์ข้อความก่อนครับ"],
}


def layout(doc):
    """Readable, stable JSON: one rule field or list item per line."""
    def dumps(v):
        return json.dumps(v, ensure_ascii=False)

    def str_list(items, indent):
        if not items:
            return "[]"
        pad = " " * indent
        return "[\n" + ",\n".join(pad + "  " + dumps(x) for x in items) + "\n" + pad + "]"

    def rule_filters(f):
        # One line per filter list: they are long and read as a unit.
        keys = ("max_length", "block_before", "block_after", "allow_after")
        lines = [f'        {dumps(k)}: {dumps(f[k])}' for k in keys if k in f]
        return '      "keyword_filters": {\n' + ",\n".join(lines) + "\n      }"

    out = ["{", f'  "format": {doc["format"]},']
    if doc.get("intents"):
        out.append(f'  "intents": {dumps(doc["intents"])},')
    out += [f'  "endings": {str_list(doc["endings"], 2)},', '  "rules": [']
    for i, r in enumerate(doc["rules"]):
        fields = [
            f'      "id": {dumps(r["id"])}',
            f'      "intent": {dumps(r["intent"])}',
            f'      "priority": {r["priority"]}',
            f'      "specificity": {r["specificity"]}',
            *([f'      "layer": {r["layer"]}'] if r.get("layer", 1) != 1 else []),
            f'      "phrases": {str_list(r["phrases"], 6)}',
            f'      "signals": {str_list(r["signals"], 6)}',
            f'      "keywords": {str_list(r["keywords"], 6)}',
            *([rule_filters(r["keyword_filters"])] if "keyword_filters" in r else []),
        ]
        out.append("    {\n" + ",\n".join(fields) + "\n    }" + ("," if i < len(doc["rules"]) - 1 else ""))
    out.append("  ],")
    out.append('  "context_patterns": [')
    pats = doc["context_patterns"]
    for i, p in enumerate(pats):
        out.append("    " + dumps(p) + ("," if i < len(pats) - 1 else ""))
    out.append("  ],")
    if "keyword_filters" in doc:
        f = doc["keyword_filters"]
        out.append('  "keyword_filters": {')
        out.append(f'    "max_length": {f["max_length"]},')
        out.append(f'    "block_before": {str_list(f["block_before"], 4)},')
        out.append(f'    "block_after": {str_list(f["block_after"], 4)},')
        out.append(f'    "allow_after": {str_list(f.get("allow_after", []), 4)}')
        out.append("  },")
    if "courtesy_intents" in doc:
        out.append(f'  "courtesy_intents": {dumps(doc["courtesy_intents"])},')
    if "confirm_words" in doc:
        c = doc["confirm_words"]
        out.append('  "confirm_words": {')
        out.append(f'    "yes": {dumps(c["yes"])},')
        out.append(f'    "no": {dumps(c["no"])}')
        out.append("  },")
    if "value_endings" in doc:
        v = doc["value_endings"]
        out.append('  "value_endings": {')
        out.append(f'    "cut": {dumps(v["cut"])},')
        out.append(f'    "keep": {dumps(v["keep"])}')
        out.append("  },")
    out.append('  "responses": {')
    keys = list(doc["responses"])
    for i, k in enumerate(keys):
        out.append(f"    {dumps(k)}: {str_list(doc['responses'][k], 4)}" + ("," if i < len(keys) - 1 else ""))
    out.append("  }")
    out.append("}")
    return "\n".join(out) + "\n"


def main(argv):
    if len(argv) != 3:
        sys.exit(__doc__)
    prototype_dir, output = argv[1], argv[2]
    if sys.version_info[:2] != EXPECTED_PYTHON:
        sys.exit(f"need Python {EXPECTED_PYTHON}, got {sys.version}")
    if unicodedata.unidata_version != EXPECTED_UNICODE:
        sys.exit(f"need Unicode {EXPECTED_UNICODE}, got {unicodedata.unidata_version}")
    if os.path.exists(output):
        sys.exit(f"{output} exists: it is edited by hand after M4, so this script will not overwrite it")
    head = subprocess.run(["git", "-C", prototype_dir, "rev-parse", "HEAD"],
                          capture_output=True, text=True, check=True).stdout.strip()
    if head != PROTOTYPE_COMMIT:
        sys.exit(f"prototype must be at {PROTOTYPE_COMMIT}, got {head}")
    sys.path.insert(0, prototype_dir)
    from thai_ai.guards import _CONTEXT_PATTERNS
    from thai_ai.matching import _DEFAULT_RULES

    doc = {
        "format": 1,
        "endings": [],
        "rules": [
            {"id": r.rule_id, "intent": r.intent, "priority": r.priority,
             "specificity": r.specificity, "phrases": list(r.phrases),
             "signals": list(r.contextual_signals), "keywords": []}
            for r in _DEFAULT_RULES
        ],
        "context_patterns": [{"scope": scope, "pattern": p.pattern} for scope, p in _CONTEXT_PATTERNS],
        "responses": RESPONSES,
    }
    with open(output, "w", encoding="utf-8", newline="\n") as f:
        f.write(layout(doc))
    print(f"rules: {len(doc['rules'])}, phrases: {sum(len(r['phrases']) for r in doc['rules'])}, "
          f"patterns: {len(doc['context_patterns'])}, responses: {len(RESPONSES)} -> {output}")


if __name__ == "__main__":
    main(sys.argv)
