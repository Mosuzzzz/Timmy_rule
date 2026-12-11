"""Show the Rust core's mistakes on the dev set (never the test set).

Usage:
    python3.14 -B -I tools/dev_report.py [--set data/dev.jsonl] [--all]

Prints the three totals, a confusion table, every wrong answer and (with
--all) every missed one, with the deciding layer and rule. Refuses any file
that is not inside the repo's data/ folder, so it cannot read the test set.
"""

import argparse
import collections
import json
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--set", type=Path, default=REPO / "data" / "dev.jsonl", dest="path")
    parser.add_argument("--all", action="store_true", help="also list missed messages")
    args = parser.parse_args(argv[1:])
    path = args.path.expanduser().resolve()
    if path.parent != (REPO / "data").resolve() or path.name == "test.jsonl":
        sys.exit("error: dev_report reads data/*.jsonl in the repo only")
    rows = [json.loads(l) for l in path.read_text(encoding="utf-8").splitlines() if l.strip()]
    build = subprocess.run(["cargo", "build", "-q", "--release", "--example", "classify"],
                           cwd=REPO, capture_output=True, text=True)
    if build.returncode != 0:
        sys.exit(build.stderr)
    feed = "".join(json.dumps(r["text"], ensure_ascii=False) + "\n" for r in rows)
    out = subprocess.run([str(REPO / "target/release/examples/classify")], input=feed,
                         capture_output=True, text=True, encoding="utf-8", check=True).stdout.splitlines()
    total = len(rows)
    labeled = sum(r["intent"] != "UNKNOWN" for r in rows)
    correct = wrong = not_known = 0
    confusion = collections.Counter()
    by_layer = collections.Counter()
    wrong_rows, missed_rows = [], []
    for r, line in zip(rows, out):
        got, layer, rule = line.split("\t")
        got = "UNKNOWN" if got == "EMPTY_INPUT" else got
        confusion[(r["intent"], got)] += 1
        if got != "UNKNOWN":
            by_layer[layer] += 1
        if r["intent"] != "UNKNOWN" and got == r["intent"]:
            correct += 1
        if got == "UNKNOWN":
            not_known += 1
            if r["intent"] != "UNKNOWN":
                missed_rows.append(r)
        elif got != r["intent"]:
            wrong += 1
            wrong_rows.append((r, got, layer, rule))
    print(f"correct: {correct / labeled:.4f} ({correct}/{labeled})")
    print(f"wrong: {wrong / total:.4f} ({wrong}/{total})")
    print(f"not_known: {not_known / total:.4f} ({not_known}/{total})")
    print("answered by layer:", dict(sorted(by_layer.items())))
    print("\nlabel -> answer")
    for (label, got), n in sorted(confusion.items()):
        print(f"  {label:17} -> {got:17} {n}")
    print(f"\nwrong ({len(wrong_rows)}):")
    for r, got, layer, rule in wrong_rows:
        print(f"  {r['id']} {r['intent']} -> {got} (layer {layer}, {rule}): {r['text'][:80]!r}")
    if args.all:
        print(f"\nmissed ({len(missed_rows)}):")
        for r in missed_rows:
            print(f"  {r['id']} {r['intent']} [{r['source']}]: {r['text'][:80]!r}")


if __name__ == "__main__":
    main(sys.argv)
