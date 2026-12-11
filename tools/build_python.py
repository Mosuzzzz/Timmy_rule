"""Build the Python binding and place it next to bindings/python/chat.py.

    python3.14 -B -I tools/build_python.py [--debug]

Runs `cargo build -p timmy_rule_py` (release unless --debug) and copies the
library to bindings/python/timmy_rule<EXT_SUFFIX>, the name Python imports as
`timmy_rule`. Scripts that use it put bindings/python on sys.path themselves,
because `-I` ignores PYTHONPATH.
"""

import shutil
import subprocess
import sys
import sysconfig
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT_DIR = ROOT / "bindings" / "python"
LIB_NAMES = {"darwin": "libtimmy_rule_py.dylib", "win32": "timmy_rule_py.dll"}


def main():
    debug = "--debug" in sys.argv[1:]
    profile = "debug" if debug else "release"
    cmd = ["cargo", "build", "-p", "timmy_rule_py"] + ([] if debug else ["--release"])
    subprocess.run(cmd, cwd=ROOT, check=True)
    built = ROOT / "target" / profile / LIB_NAMES.get(sys.platform, "libtimmy_rule_py.so")
    target = OUT_DIR / ("timmy_rule" + sysconfig.get_config_var("EXT_SUFFIX"))
    for old in OUT_DIR.glob("timmy_rule.*.so"):
        old.unlink()
    shutil.copyfile(built, target)
    print(f"built {target.relative_to(ROOT)} ({profile})")


if __name__ == "__main__":
    main()
