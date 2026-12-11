"""Chat with Tim in a terminal through the Python binding.

    python3.14 -B -I tools/build_python.py
    python3.14 -B -I bindings/python/chat.py [--debug] [--rules FILE]...

One message per line; /reset starts a new conversation; Ctrl-D quits.
--debug also shows the intent or session status and the rule that decided.
--rules lays a rules file of your own over Tim's (docs/CUSTOM_RULES.md);
give it more than once for several files, later files winning.
Tim remembers your name only while this program runs. Nothing is saved.
"""

import argparse
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import timmy_rule  # noqa: E402

SESSION_ID = "cli"


def main():
    parser = argparse.ArgumentParser(description="คุยกับ Tim")
    parser.add_argument("--debug", action="store_true")
    parser.add_argument("--rules", action="append", default=[], metavar="FILE")
    args = parser.parse_args()
    debug = args.debug
    try:
        tim = timmy_rule.Rules([Path(f).read_text(encoding="utf-8") for f in args.rules])
    except OSError as e:
        sys.exit(f"อ่านไฟล์กฎไม่ได้: {e}")
    except timmy_rule.InvalidRulesError as e:
        sys.exit(f"ไฟล์กฎใช้ไม่ได้: {e}")
    # Bytes that are not UTF-8 become lone surrogates, which the core refuses
    # with a reason instead of the program stopping.
    sys.stdin.reconfigure(encoding="utf-8", errors="surrogateescape")
    sys.stdout.reconfigure(encoding="utf-8")
    interactive = sys.stdin.isatty()
    state = timmy_rule.new_session(session_id=SESSION_ID)
    if interactive:
        print("คุยกับ Tim: พิมพ์ข้อความแล้วกด Enter, /reset เริ่มใหม่, Ctrl-D เพื่อออก")
    turn = 0
    while True:
        try:
            line = input("> " if interactive else "")
        except EOFError:
            break
        if line == "/reset":
            state = timmy_rule.reset_session(state, session_id=SESSION_ID)
            print("(เริ่มบทสนทนาใหม่)")
            continue
        turn += 1
        try:
            t = tim.transition(line, state, session_id=SESSION_ID, turn_id=f"t{turn}")
        except ValueError as e:
            print(f"ข้อความใช้ไม่ได้: {e}")
            continue
        if t["base"] == state["version"]:
            state = t["next_state"]
        result = t["result"]
        if debug:
            d = result["delegated"]
            label = (f"{d['intent']} {d['rule_id'] or '-'} L{d['layer']}" if d
                     else f"{result['status']} {result['evidence']['rule_id']}")
            print(f"Tim: {result['response']}  [{label}]")
        else:
            print(f"Tim: {result['response']}")
    if interactive:
        print()


if __name__ == "__main__":
    main()
