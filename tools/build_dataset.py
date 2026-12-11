"""Build the M3 development and test sets from Wisesight (see data/sources.md).

Every command prints counts only, never message text. Files with message text
are written under WORK (outside the repo), except the development set, which
goes to data/dev.jsonl. Steps (see tools/dataset.md):

    fetch   download the pinned Wisesight files to WORK/raw and verify them
    pool    clean and deduplicate into WORK/pool.jsonl and WORK/filter/in/
    check   count filter decisions written by the filter session
    split   related + sampled unrelated -> WORK/test.unlabeled.jsonl, data/dev.jsonl
    dev-extra  append unused unrelated messages to data/dev.jsonl as UNKNOWN
    leak-check count dev rows and rule phrases that duplicate a test message
    merge   compare two labeling rounds -> WORK/review/ files for Mosu
    review  Mosu decides each disagreement and spot-check, one key each
            (interactive terminal only: it shows test messages)
    lock    apply Mosu's decisions -> WORK/test.jsonl, data/test.sha256
    dev-merge  (smalltalk) append the labeled data/dev.smalltalk.jsonl to data/dev.jsonl

--set smalltalk builds a second test set for the small-talk intents (M8) the
same way, under WORK/smalltalk/: `pool` takes the M3 pool minus every message
already in the M3 test set or data/dev.jsonl (and their near-duplicates),
`split` writes the leftover development rows to data/dev.smalltalk.jsonl
(unlabeled, for the coding agent), and `lock` writes data/test_smalltalk.sha256.

Usage:
    python3.14 -B -I tools/build_dataset.py COMMAND --work ~/Timmy_test [--set smalltalk] [options]
"""

import argparse
import hashlib
import json
import random
import re
import sys
import unicodedata
import urllib.request
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
SOURCE_COMMIT = "c1d063649abc3a6870b5fd1aae26cd1c64bdde7b"
SOURCE_URL = "https://raw.githubusercontent.com/PyThaiNLP/wisesight-sentiment/{commit}/{name}"
# git blob SHA-1 of each file at SOURCE_COMMIT (data/sources.md).
SOURCE_FILES = {
    "pos.txt": "a1ed029e2da56b2de1204e6457ea2932ed29b48e",
    "neu.txt": "fb61271c3728e8b9457dbbe9a91aaecc5b6e084c",
    "neg.txt": "9c006df59734e6e8d1a11d98e2dc73f6830b3b3c",
    "q.txt": "fa3d3938415e27ea5a0f0cd109be4d4e4e906a11",
}
INTENTS = ("GREETING", "BOT_IDENTITY", "BOT_CAPABILITIES", "THANKS", "FAREWELL", "HELP", "UNKNOWN")
SMALL_TALK = ("HOW_ARE_YOU", "EATEN_YET", "ACKNOWLEDGE", "LAUGH", "FEEL_TIRED", "FEEL_SLEEPY",
              "FEEL_BORED", "FEEL_SAD", "FEEL_HAPPY", "PRAISE", "COMPLAINT")
# Per test set: its labels, its lock file, and where its development rows go.
SETS = {
    "m3": {"intents": INTENTS, "sha": "test.sha256", "dev": "dev.jsonl"},
    "smalltalk": {"intents": INTENTS + SMALL_TALK, "sha": "test_smalltalk.sha256",
                  "dev": "dev.smalltalk.jsonl"},
}
DEFAULT_SEED = 20261210
CHUNK_SIZE = 500

# Same checks as the prototype's thai_ai/validation.py (Unicode 16.0.0 on 3.14).
_BIDI_CONTROLS = frozenset({0x061C, 0x200E, 0x200F, *range(0x202A, 0x202F), *range(0x2066, 0x206A)})
_PRIVATE = re.compile(r"https?://|www\.|\S+@\S+\.\S+|@\w")
_THAI = re.compile(r"[฀-๿]")


def die(message):
    sys.exit(f"error: {message}")


def git_blob_sha1(data):
    return hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest()


def read_jsonl(path):
    with open(path, encoding="utf-8") as f:
        return [json.loads(line) for line in f if line.strip()]


def write_jsonl(path, rows):
    path.parent.mkdir(parents=True, exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        for row in rows:
            f.write(json.dumps(row, ensure_ascii=False, separators=(",", ":")) + "\n")


def valid(text):
    for c in text:
        cp = ord(c)
        if 0xD800 <= cp <= 0xDFFF or cp in _BIDI_CONTROLS:
            return False
        if unicodedata.category(c) == "Cc" and c not in "\t\n\r":
            return False
    return True


def dedup_key(text):
    """Near-duplicate key: lowercase, letters/marks/digits only, runs of 3+ -> 1."""
    kept = "".join(c for c in text.lower() if unicodedata.category(c)[0] in "LMN")
    return re.sub(r"(.)\1{2,}", r"\1", kept)


def message_id(text):
    return "ws-" + hashlib.sha256(text.encode("utf-8")).hexdigest()[:16]


def cmd_fetch(args):
    raw = args.work / "raw"
    raw.mkdir(parents=True, exist_ok=True)
    for name, blob in SOURCE_FILES.items():
        url = SOURCE_URL.format(commit=SOURCE_COMMIT, name=name)
        with urllib.request.urlopen(url, timeout=60) as response:
            data = response.read()
        if git_blob_sha1(data) != blob:
            die(f"{name}: blob hash mismatch, expected {blob}")
        (raw / name).write_bytes(data)
        print(f"{name}: {data.count(b'\n')} lines, hash ok")


def cmd_pool(args):
    if args.set == "smalltalk":
        return smalltalk_pool(args)
    counts = dict.fromkeys(("lines", "invalid", "private", "not_thai", "too_long",
                            "empty", "near_duplicate", "kept"), 0)
    seen_keys = set()
    pool = []
    for name in SOURCE_FILES:
        path = args.work / "raw" / name
        if not path.exists():
            die(f"{path} missing: run fetch first")
        for line in path.read_text(encoding="utf-8").split("\n"):
            if not line:
                continue
            counts["lines"] += 1
            if not valid(line):
                counts["invalid"] += 1
                continue
            text = unicodedata.normalize("NFC", line.strip())
            if not text:
                counts["empty"] += 1
            elif _PRIVATE.search(text):
                counts["private"] += 1
            elif not _THAI.search(text):
                counts["not_thai"] += 1
            elif len(text) > args.max_length:
                counts["too_long"] += 1
            else:
                key = dedup_key(text)
                if not key or key in seen_keys:
                    counts["near_duplicate"] += 1
                    continue
                seen_keys.add(key)
                pool.append({"id": message_id(text), "text": text})
    pool.sort(key=lambda row: row["id"])
    if len({row["id"] for row in pool}) != len(pool):
        die("message id collision")
    counts["kept"] = len(pool)
    write_jsonl(args.work / "pool.jsonl", pool)
    chunks = args.work / "filter" / "in"
    for i in range(0, len(pool), CHUNK_SIZE):
        write_jsonl(chunks / f"chunk-{i // CHUNK_SIZE + 1:03d}.jsonl", pool[i:i + CHUNK_SIZE])
    (args.work / "filter" / "out").mkdir(parents=True, exist_ok=True)
    for key, value in counts.items():
        print(f"{key}: {value}")
    print(f"chunks: {(len(pool) + CHUNK_SIZE - 1) // CHUNK_SIZE}")


def smalltalk_pool(args):
    """The M3 pool minus every message in the M3 test set or the dev set."""
    pool = read_jsonl(args.work / "pool.jsonl")
    m3_test = args.work / "test.unlabeled.jsonl"
    if not m3_test.exists():
        die(f"{m3_test} missing: the small-talk set is built after the M3 set")
    used = read_jsonl(m3_test) + read_jsonl(args.data_dir / "dev.jsonl")
    used_ids = {row["id"] for row in used}
    used_keys = {dedup_key(row["text"]) for row in used}
    kept = [row for row in pool if row["id"] not in used_ids and dedup_key(row["text"]) not in used_keys]
    write_jsonl(args.base / "pool.jsonl", kept)
    chunks = args.base / "filter" / "in"
    for i in range(0, len(kept), CHUNK_SIZE):
        write_jsonl(chunks / f"chunk-{i // CHUNK_SIZE + 1:03d}.jsonl", kept[i:i + CHUNK_SIZE])
    (args.base / "filter" / "out").mkdir(parents=True, exist_ok=True)
    print(f"m3 pool: {len(pool)}")
    print(f"already used (m3 test, dev): {len(pool) - len(kept)}")
    print(f"kept: {len(kept)}")
    print(f"chunks: {(len(kept) + CHUNK_SIZE - 1) // CHUNK_SIZE}")


def filter_decisions(work):
    """Return (pool ids, {id: related}) after checking every decision."""
    pool_ids = {row["id"] for row in read_jsonl(work / "pool.jsonl")}
    decisions = {}
    for path in sorted((work / "filter" / "out").glob("chunk-*.jsonl")):
        for row in read_jsonl(path):
            if set(row) != {"id", "related"} or type(row["related"]) is not bool:
                die(f"{path.name}: each line must be {{\"id\": ..., \"related\": true|false}}")
            if row["id"] not in pool_ids:
                die(f"{path.name}: unknown id {row['id']}")
            if row["id"] in decisions:
                die(f"{path.name}: duplicate id {row['id']}")
            decisions[row["id"]] = row["related"]
    return pool_ids, decisions


def cmd_check(args):
    pool_ids, decisions = filter_decisions(args.base)
    print(f"pool: {len(pool_ids)}")
    print(f"decided: {len(decisions)}")
    print(f"missing: {len(pool_ids - decisions.keys())}")
    print(f"related: {sum(decisions.values())}")


def cmd_split(args):
    pool = {row["id"]: row["text"] for row in read_jsonl(args.base / "pool.jsonl")}
    pool_ids, decisions = filter_decisions(args.base)
    missing = pool_ids - decisions.keys()
    if missing:
        die(f"{len(missing)} pool messages have no filter decision: run check")
    related = sorted(i for i, r in decisions.items() if r)
    unrelated = sorted(i for i, r in decisions.items() if not r)
    rng = random.Random(args.seed)
    wanted = round(len(related) * args.unrelated_ratio / (1 - args.unrelated_ratio))
    chosen = sorted(related + rng.sample(unrelated, min(wanted, len(unrelated))))
    if len(chosen) <= args.test_size:
        die(f"only {len(chosen)} filtered messages, need more than {args.test_size}")
    rng.shuffle(chosen)
    test_ids, dev_ids = chosen[:args.test_size], chosen[args.test_size:]

    test_path = args.base / "test.unlabeled.jsonl"
    if test_path.exists() and not args.force:
        die(f"{test_path} exists: the split is done once (use --force only to redo before labeling)")
    if {dedup_key(pool[i]) for i in test_ids} & {dedup_key(pool[i]) for i in dev_ids}:
        die("a near-duplicate is in both sets")
    write_jsonl(test_path, [{"id": i, "text": pool[i]} for i in sorted(test_ids)])
    source = "wisesight" if args.set == "m3" else "wisesight-smalltalk"
    dev = [{"id": i, "text": pool[i], "source": source, "intent": None, "about_name": None}
           for i in sorted(dev_ids)]
    dev_path = args.data_dir / SETS[args.set]["dev"]
    write_jsonl(dev_path, dev)
    print(f"related: {len(related)}, unrelated sampled: {len(chosen) - len(related)}")
    print(f"test: {len(test_ids)} -> {test_path}")
    print(f"dev: {len(dev_ids)} -> {dev_path}")


def cmd_dev_merge(args):
    """Append the labeled small-talk development rows to data/dev.jsonl."""
    if args.set != "smalltalk":
        die("dev-merge is for --set smalltalk")
    new_path = args.data_dir / SETS["smalltalk"]["dev"]
    new = read_jsonl(new_path)
    for row in new:
        if row.get("intent") not in SETS["smalltalk"]["intents"] or type(row.get("about_name")) is not bool:
            die(f"{new_path.name}: label every row first ({row['id']} has none)")
    dev_path = args.data_dir / "dev.jsonl"
    dev = read_jsonl(dev_path)
    seen = {row["id"] for row in dev}
    added = [row for row in new if row["id"] not in seen]
    write_jsonl(dev_path, dev + added)
    new_path.unlink()
    print(f"added: {len(added)} -> {dev_path}")


def cmd_dev_extra(args):
    """Append unrelated pool messages that are in neither set to data/dev.jsonl.

    They give the development set many more negatives for watching the
    false-understanding rate. The filter marked them unrelated, so they are
    labeled UNKNOWN. Pool-level near-duplicate removal keeps them apart from
    every test message.
    """
    if args.set != "m3":
        die("dev-extra is for the M3 set")
    pool = {row["id"]: row["text"] for row in read_jsonl(args.work / "pool.jsonl")}
    _, decisions = filter_decisions(args.work)
    test_ids = {row["id"] for row in read_jsonl(args.work / "test.unlabeled.jsonl")}
    dev_path = args.data_dir / "dev.jsonl"
    dev = read_jsonl(dev_path)
    if any(row.get("source") == "wisesight-unrelated" for row in dev):
        die("dev.jsonl already has the extra unrelated messages")
    used = test_ids | {row["id"] for row in dev}
    spare = sorted(i for i, related in decisions.items() if not related and i not in used)
    rng = random.Random(args.seed + 1_000_000)
    extra = sorted(rng.sample(spare, min(args.count, len(spare))))
    dev += [{"id": i, "text": pool[i], "source": "wisesight-unrelated", "intent": "UNKNOWN",
             "about_name": False} for i in extra]
    write_jsonl(dev_path, dev)
    print(f"spare unrelated: {len(spare)}")
    print(f"added: {len(extra)} -> {dev_path}")


def cmd_leak_check(args):
    """Count dev messages and rule phrases that match a test message (counts only)."""
    test_path = args.base / "test.jsonl"
    if not test_path.exists():
        test_path = args.base / "test.unlabeled.jsonl"
    test_keys = {dedup_key(row["text"]) for row in read_jsonl(test_path)}
    test_texts = {row["text"] for row in read_jsonl(test_path)}
    dev = read_jsonl(args.data_dir / "dev.jsonl")
    dev_exact = sum(row["text"] in test_texts for row in dev)
    dev_near = sum(dedup_key(row["text"]) in test_keys for row in dev)
    # Prototype phrases were written before this data existed, so a match with
    # them is a coincidence, not a leak; only phrases added here can leak.
    inherited = set()
    golden = REPO / "tests" / "golden" / "engine.json"
    if golden.exists():
        for rule in json.loads(golden.read_text(encoding="utf-8"))["rules"]:
            inherited.update(rule["phrases"] + rule["signals"])
    added = set()
    rules_file = REPO / "rules" / "th.json"
    if rules_file.exists():
        for rule in json.loads(rules_file.read_text(encoding="utf-8")).get("rules", []):
            added.update(rule.get("phrases", []) + rule.get("signals", []) + rule.get("keywords", []))
    added -= inherited
    inherited_near = sum(dedup_key(p) in test_keys for p in inherited)
    added_near = sum(dedup_key(p) in test_keys for p in added)
    print(f"test messages: {len(test_texts)} ({test_path.name})")
    print(f"dev rows identical to a test message: {dev_exact}")
    print(f"dev rows near-duplicate of a test message: {dev_near}")
    print(f"prototype phrases matching a test message: {inherited_near} of {len(inherited)} (written before the data: not a leak)")
    print(f"new rule phrases near-duplicate of a test message: {added_near} of {len(added)}")
    if dev_near or added_near:
        sys.exit(1)


def load_round(path, test_ids, intents):
    rows = {}
    for row in read_jsonl(path):
        if (set(row) != {"id", "intent", "about_name"} or row["intent"] not in intents
                or type(row["about_name"]) is not bool):
            die(f"{path.name}: each line must be {{\"id\", \"intent\" (one of {intents}), \"about_name\": bool}}")
        if row["id"] not in test_ids or row["id"] in rows:
            die(f"{path.name}: unknown or duplicate id {row['id']}")
        rows[row["id"]] = (row["intent"], row["about_name"])
    if rows.keys() != test_ids:
        die(f"{path.name}: {len(test_ids - rows.keys())} test messages have no label")
    return rows


def rounds_fingerprint(labels):
    """Hash of both label files, so a review always matches the rounds it came from."""
    h = hashlib.sha256()
    for name in ("round1.jsonl", "round2.jsonl"):
        h.update((labels / name).read_bytes())
        h.update(b"\0")
    return h.hexdigest()


def earlier_decisions(work):
    """Mosu's decisions from archived reviews: {id: label}, latest archive wins."""
    found = {}
    archive_root = work / "review-archive"
    for folder in sorted(archive_root.glob("*")) if archive_root.exists() else []:
        spot = folder / "spotcheck.jsonl"
        for row in read_jsonl(spot) if spot.exists() else []:
            if row.get("ok") is True:
                found[row["id"]] = row["label"]
            elif row.get("ok") is False and row.get("correction"):
                found[row["id"]] = row["correction"]
        disagree = folder / "disagreements.jsonl"
        for row in read_jsonl(disagree) if disagree.exists() else []:
            if row["decision"].get("intent") is not None:
                found[row["id"]] = row["decision"]
    return found


def cmd_merge(args):
    test = {row["id"]: row["text"] for row in read_jsonl(args.base / "test.unlabeled.jsonl")}
    labels = args.base / "labels"
    intents = SETS[args.set]["intents"]
    r1 = load_round(labels / "round1.jsonl", test.keys(), intents)
    r2 = load_round(labels / "round2.jsonl", test.keys(), intents)
    review = args.base / "review"
    disagree_path, spot_path = review / "disagreements.jsonl", review / "spotcheck.jsonl"
    meta_path = review / "meta.json"
    agreed = sorted(i for i in test if r1[i] == r2[i])
    fingerprint = rounds_fingerprint(labels)

    if review.exists():
        meta = json.loads(meta_path.read_text(encoding="utf-8")) if meta_path.exists() else {}
        if meta.get("rounds") != fingerprint:
            archive_root = args.base / "review-archive"
            archive_root.mkdir(exist_ok=True)
            target = archive_root / f"{len(list(archive_root.iterdir())) + 1:03d}"
            review.rename(target)
            print(f"labels changed since the last merge: old review moved to {target}")
    review.mkdir(parents=True, exist_ok=True)
    meta_path.write_text(json.dumps({"rounds": fingerprint}) + "\n", encoding="utf-8")

    if not disagree_path.exists():
        earlier = earlier_decisions(args.base)
        rows = []
        for i in sorted(test):
            if r1[i] == r2[i]:
                continue
            row = {"id": i, "text": test[i],
                   "round1": {"intent": r1[i][0], "about_name": r1[i][1]},
                   "round2": {"intent": r2[i][0], "about_name": r2[i][1]},
                   "decision": {"intent": None, "about_name": None}}
            if i in earlier:
                row["earlier_decision"] = earlier[i]
            rows.append(row)
        write_jsonl(disagree_path, rows)
    spot = read_jsonl(spot_path) if spot_path.exists() else []
    if not spot or args.more or args.all:
        batch = max((row["batch"] for row in spot), default=0) + 1
        remaining = sorted(set(agreed) - {row["id"] for row in spot})
        rng = random.Random(args.seed + batch)
        size = len(remaining) if args.all else min(args.spot_size, len(remaining))
        for i in sorted(rng.sample(remaining, size)):
            spot.append({"id": i, "text": test[i], "batch": batch,
                         "label": {"intent": r1[i][0], "about_name": r1[i][1]},
                         "ok": None, "correction": None})
        write_jsonl(spot_path, spot)
    print(f"agreed: {len(agreed)}")
    print(f"disagreements: {len(test) - len(agreed)} -> {disagree_path}")
    print(f"spot-check rows: {len(spot)} -> {spot_path}")


def checked_label(value, where, intents):
    if (type(value) is not dict or value.get("intent") not in intents
            or type(value.get("about_name")) is not bool):
        die(f"{where}: needs {{\"intent\": one of {intents}, \"about_name\": true|false}}")
    return value["intent"], value["about_name"]


KEYS = {"g": "GREETING", "i": "BOT_IDENTITY", "c": "BOT_CAPABILITIES", "t": "THANKS",
        "f": "FAREWELL", "h": "HELP", "u": "UNKNOWN"}
KEY_HELP = "  g=GREETING  i=BOT_IDENTITY  c=BOT_CAPABILITIES  t=THANKS  f=FAREWELL  h=HELP  u=UNKNOWN"
# Two letters for the small-talk set, so the M3 keys keep their meaning.
SMALL_TALK_KEYS = {"ha": "HOW_ARE_YOU", "ey": "EATEN_YET", "ok": "ACKNOWLEDGE", "la": "LAUGH",
                   "ti": "FEEL_TIRED", "sl": "FEEL_SLEEPY", "bo": "FEEL_BORED", "sa": "FEEL_SAD",
                   "hp": "FEEL_HAPPY", "pr": "PRAISE", "co": "COMPLAINT"}
SMALL_TALK_HELP = ("  ha=HOW_ARE_YOU  ey=EATEN_YET  ok=ACKNOWLEDGE  la=LAUGH  pr=PRAISE  co=COMPLAINT\n"
                   "  ti=FEEL_TIRED  sl=FEEL_SLEEPY  bo=FEEL_BORED  sa=FEEL_SAD  hp=FEEL_HAPPY")


def show_label(label):
    name = " + เรื่องชื่อ" if label["about_name"] else ""
    return f"{label['intent']}{name}"


def ask(prompt, valid):
    """Read one answer from the keyboard; 'q' saves and quits."""
    while True:
        try:
            answer = input(prompt).strip().lower()
        except EOFError:  # Ctrl-D: save and quit like 'q'
            print()
            return "q"
        if answer == "q" or answer in valid:
            return answer
        print("  พิมพ์ไม่ถูก ลองใหม่")


def ask_about_name(default):
    shown = "y" if default else "n"
    answer = ask(f"  เป็นเรื่องชื่อของผู้ใช้เองไหม? y/n (Enter = {shown}): ", {"", "y", "n"})
    if answer == "q":
        return None
    return default if answer == "" else answer == "y"


def ask_label(default_about_name, ask_name, small_talk=False):
    """Pick an intent by letter; ask about_name only when it is in doubt."""
    keys = {**KEYS, **SMALL_TALK_KEYS} if small_talk else KEYS
    print(KEY_HELP)
    if small_talk:
        print(SMALL_TALK_HELP)
    key = ask("  intent ที่ถูก: ", set(keys))
    if key == "q":
        return None
    about_name = ask_about_name(default_about_name) if ask_name else default_about_name
    if about_name is None:
        return None
    return {"intent": keys[key], "about_name": about_name}


def cmd_review(args):
    """Walk Mosu through every open decision, one key per message."""
    if not (sys.stdin.isatty() and sys.stdout.isatty()):
        die("review shows test messages: run it yourself in an interactive terminal")
    review = args.base / "review"
    small_talk = args.set == "smalltalk"
    disagree_path, spot_path = review / "disagreements.jsonl", review / "spotcheck.jsonl"
    disagree, spot = read_jsonl(disagree_path), read_jsonl(spot_path)

    todo = [row for row in disagree if row["decision"]["intent"] is None]
    print(f"\n== ข้อที่ AI 2 รอบตอบไม่ตรงกัน: เหลือ {len(todo)} จาก {len(disagree)} ข้อ")
    print("   กด 1 หรือ 2 เพื่อเลือกคำตอบของรอบนั้น, กด x เพื่อเลือกเอง, q เพื่อบันทึกแล้วออก")
    for n, row in enumerate(todo, 1):
        r1, r2 = row["round1"], row["round2"]
        print(f"\n[{n}/{len(todo)}] {row['text']}")
        print(f"  1) {show_label(r1)}")
        print(f"  2) {show_label(r2)}")
        earlier = row.get("earlier_decision")
        choices = {"1", "2", "x"}
        if earlier:
            print(f"  3) คำตัดสินเดิมของคุณ: {show_label(earlier)}")
            choices.add("3")
        key = ask(f"  เลือก {' / '.join(sorted(choices - {'x'}))} / x: ", choices)
        if key == "q":
            break
        if key == "3":
            decision = dict(earlier)
        elif key in ("1", "2"):
            decision = dict(r1 if key == "1" else r2)
        else:
            decision = ask_label(r1["about_name"], r1["about_name"] != r2["about_name"], small_talk)
            if decision is None:
                break
        row["decision"] = decision
        write_jsonl(disagree_path, disagree)
    else:
        todo_spot = [row for row in spot if row["ok"] is None]
        print(f"\n== สุ่มตรวจข้อที่ AI ตอบตรงกัน: เหลือ {len(todo_spot)} จาก {len(spot)} ข้อ")
        print("   กด Enter ถ้าป้ายถูก, n ถ้าผิด, q เพื่อบันทึกแล้วออก")
        for n, row in enumerate(todo_spot, 1):
            print(f"\n[{n}/{len(todo_spot)}] {row['text']}")
            print(f"  ป้าย: {show_label(row['label'])}")
            key = ask("  ถูกไหม? Enter = ถูก, n = ผิด: ", {"", "n"})
            if key == "q":
                break
            if key == "":
                row["ok"], row["correction"] = True, None
            else:
                correction = ask_label(row["label"]["about_name"], True, small_talk)
                if correction is None:
                    break
                row["ok"], row["correction"] = False, correction
            write_jsonl(spot_path, spot)

    left = sum(r["decision"]["intent"] is None for r in disagree) + sum(r["ok"] is None for r in spot)
    if left:
        print(f"\nบันทึกแล้ว เหลืออีก {left} ข้อ: รัน review อีกครั้งเพื่อทำต่อ")
    else:
        print("\nครบทุกข้อแล้ว: รัน lock ต่อได้เลย")


def cmd_lock(args):
    test = {row["id"]: row["text"] for row in read_jsonl(args.base / "test.unlabeled.jsonl")}
    labels = args.base / "labels"
    intents = SETS[args.set]["intents"]
    final = load_round(labels / "round1.jsonl", test.keys(), intents)
    r2 = load_round(labels / "round2.jsonl", test.keys(), intents)
    review = args.base / "review"
    meta_path = review / "meta.json"
    meta = json.loads(meta_path.read_text(encoding="utf-8")) if meta_path.exists() else {}
    if meta.get("rounds") != rounds_fingerprint(labels):
        die("the label rounds changed after the last merge: run merge, then review")
    disagreements = read_jsonl(review / "disagreements.jsonl")
    if {row["id"] for row in disagreements} != {i for i in test if final[i] != r2[i]}:
        die("disagreements.jsonl does not match the current rounds: run merge")
    agreed_labels = {i: final[i] for i in test if final[i] == r2[i]}
    for row in disagreements:
        final[row["id"]] = checked_label(row["decision"], f"disagreement {row['id']}", intents)
    spot = read_jsonl(review / "spotcheck.jsonl")
    for row in spot:
        label = (row["label"]["intent"], row["label"]["about_name"])
        if agreed_labels.get(row["id"]) != label:
            die(f"spot-check {row['id']} does not match the current rounds: run merge")
    if not spot:
        die("no spot-check rows: run merge")
    errors_by_batch = {}
    for row in spot:
        if type(row["ok"]) is not bool:
            die(f"spot-check {row['id']}: set \"ok\" to true or false")
        if not row["ok"]:
            final[row["id"]] = checked_label(row["correction"], f"spot-check {row['id']}", intents)
        errors_by_batch[row["batch"]] = errors_by_batch.get(row["batch"], 0) + (not row["ok"])
    last = max(errors_by_batch)
    checked_all = set(agreed_labels) <= {row["id"] for row in spot}
    if errors_by_batch[last] and not checked_all:
        die(f"spot-check batch {last} found {errors_by_batch[last]} wrong labels: run merge --more")

    out = args.base / "test.jsonl"
    write_jsonl(out, [{"id": i, "text": test[i], "intent": final[i][0], "about_name": final[i][1]}
                      for i in sorted(test)])
    digest = hashlib.sha256(out.read_bytes()).hexdigest()
    sha = args.data_dir / SETS[args.set]["sha"]
    sha.write_text(f"{digest}  test.jsonl\n", encoding="utf-8")
    print(f"test: {len(test)} -> {out}")
    print(f"sha256: {digest} -> {sha}")


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", choices=("fetch", "pool", "check", "split", "dev-extra", "leak-check",
                                            "merge", "review", "lock", "dev-merge"))
    parser.add_argument("--work", type=Path, required=True, help="folder outside the repo, e.g. ~/Timmy_test")
    parser.add_argument("--set", choices=tuple(SETS), default="m3",
                        help="which test set: m3 (default) or smalltalk (M8, under WORK/smalltalk/)")
    parser.add_argument("--seed", type=int, default=DEFAULT_SEED)
    parser.add_argument("--max-length", type=int, default=200, help="pool: longest message in code points")
    parser.add_argument("--test-size", type=int, default=400)
    parser.add_argument("--unrelated-ratio", type=float, default=0.3,
                        help="split: share of unrelated messages after filtering")
    parser.add_argument("--spot-size", type=int, default=30)
    parser.add_argument("--more", action="store_true", help="merge: add another spot-check batch")
    parser.add_argument("--all", action="store_true", help="merge: spot-check every remaining agreed row")
    parser.add_argument("--count", type=int, default=1000, help="dev-extra: unrelated messages to add")
    parser.add_argument("--force", action="store_true", help="split: overwrite an unlabeled split")
    parser.add_argument("--data-dir", type=Path, default=REPO / "data",
                        help="where dev.jsonl and test.sha256 go (default: the repo's data/)")
    args = parser.parse_args(argv[1:])
    args.work = args.work.expanduser().resolve()
    if args.work == REPO or REPO in args.work.parents:
        die("--work must be outside the repo")
    args.base = args.work if args.set == "m3" else args.work / "smalltalk"
    if args.set != "m3" and args.command == "fetch":
        die("fetch is shared: run it without --set")
    if sys.version_info[:2] != (3, 14) or unicodedata.unidata_version != "16.0.0":
        die("run with Python 3.14 (Unicode 16.0.0): .tools/python/.../python3.14")
    if not 0 <= args.unrelated_ratio < 1:
        die("--unrelated-ratio must be in [0, 1)")
    globals()[f"cmd_{args.command.replace('-', '_')}"](args)


if __name__ == "__main__":
    main(sys.argv)
