"""Chat with Tim in a terminal through the Python binding.

    python3.14 -B -I tools/build_python.py
    python3.14 -B -I bindings/python/chat.py [--debug] [--rules FILE]... [--actions FILE]

One message per line; /reset starts a new conversation; Ctrl-D quits.
--debug also shows the intent or session status and the rule that decided.
--rules lays a rules file of your own over Tim's (docs/CUSTOM_RULES.md);
give it more than once for several files, later files winning.
--actions loads a Python file of your own functions for the rules files'
actions (rules/examples/shop_actions.py): Tim says which to call with which
values, this program calls it and Tim answers with the result. Only use a
file you trust: it runs as you. An action marked confirm is asked first.
Tim remembers your name only while this program runs. Nothing is saved.
"""

import argparse
import runpy
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import timmy_rule  # noqa: E402

SESSION_ID = "cli"


def main():
    parser = argparse.ArgumentParser(description="คุยกับ Tim")
    parser.add_argument("--debug", action="store_true")
    parser.add_argument("--rules", action="append", default=[], metavar="FILE")
    parser.add_argument("--actions", metavar="FILE")
    args = parser.parse_args()
    try:
        functions = runpy.run_path(args.actions) if args.actions else {}
    except (OSError, SyntaxError) as e:
        sys.exit(f"อ่านไฟล์ฟังก์ชันไม่ได้: {e}")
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
        d = result["delegated"]
        action = d and d["action"]
        if action:
            print(f"Tim: {result['response']}")
            result = dict(result, response=call(tim, action, functions, interactive))
        if debug:
            label = (f"{d['intent']} {d['rule_id'] or '-'} L{d['layer']}" if d
                     else f"{result['status']} {result['evidence']['rule_id']}")
            print(f"Tim: {result['response']}  [{label}]")
        else:
            print(f"Tim: {result['response']}")
    if interactive:
        print()


def call(tim, action, functions, interactive):
    """Run one action Tim asked for and return Tim's reply to its result."""
    name, args = action["name"], action["args"]
    fn = functions.get(name)
    if not callable(fn):
        return f"(ไม่มีฟังก์ชัน {name} ใน --actions จึงไม่ได้เรียก)"
    if action["confirm"]:
        if not interactive:
            return f"(ข้าม {name}: ต้องยืนยันก่อน)"
        try:
            answer = input(f"เรียก {name}({args}) ไหม [y/N] ")
        except EOFError:
            answer = ""
        if answer.strip().lower() != "y":
            return "ไม่ได้ทำให้ครับ"
    try:
        ok, out = True, str(fn(**args))
    except Exception as e:  # the program's own function failed
        ok, out = False, str(e)
    reply = tim.action_reply(name, list(args.items()), ok, out)
    return reply or out


if __name__ == "__main__":
    main()
