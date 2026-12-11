"""Rewrite rules/th.json in the repo's stable layout (one item per line).

Usage:
    python3.14 -B -I tools/rules_layout.py [rules/th.json]

Hand edits may use any JSON formatting; run this before committing so diffs
stay one line per phrase. The content is unchanged: only whitespace moves.
"""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from make_rules import layout  # noqa: E402


def main(argv):
    path = Path(argv[1] if len(argv) > 1 else Path(__file__).resolve().parent.parent / "rules" / "th.json")
    doc = json.loads(path.read_text(encoding="utf-8"))
    for rule in doc["rules"]:
        rule.setdefault("signals", [])
        rule.setdefault("keywords", [])
    doc.setdefault("endings", [])
    text = layout(doc)
    if json.loads(text) != doc:
        sys.exit("layout changed the content: not written")
    path.write_text(text, encoding="utf-8", newline="\n")
    print(f"{path}: {len(doc['rules'])} rules")


if __name__ == "__main__":
    main(sys.argv)
