"""Generate tests/golden/ from the prototype (siwakon8285/thai-anti-scam-ai @ ec0c0cc).

Usage:
    python3.14 -B -I tools/make_golden.py PROTOTYPE_DIR OUTPUT_DIR unicode

Sections:
    unicode  -> OUTPUT_DIR/unicode.json: the prototype's validate_input and
                normalize_text on every code point, plus multi-code-point strings.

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


def dump(meta, sections):
    """Stable JSON: one array item per line so diffs show what changed."""
    out = ["{"]
    for key, value in meta.items():
        out.append(f"  {json.dumps(key)}: {json.dumps(value)},")
    items = list(sections.items())
    for i, (key, rows) in enumerate(items):
        out.append(f"  {json.dumps(key)}: [")
        for j, row in enumerate(rows):
            comma = "," if j < len(rows) - 1 else ""
            out.append("    " + json.dumps(row, ensure_ascii=True, separators=(",", ":")) + comma)
        out.append("  ]" + ("," if i < len(items) - 1 else ""))
    out.append("}")
    return "\n".join(out) + "\n"


def main(argv):
    if len(argv) != 4 or argv[3] != "unicode":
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

    meta = {
        "generator": "tools/make_golden.py unicode",
        "prototype_commit": PROTOTYPE_COMMIT,
        "python": sys.version.split()[0],
        "unicode": unicodedata.unidata_version,
    }
    sections = unicode_section()
    path = f"{output_dir}/unicode.json"
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(dump(meta, sections))
    for key, rows in sections.items():
        print(f"{key}: {len(rows)}")


if __name__ == "__main__":
    main(sys.argv)
