"""Check that every ```senion block in the documentation compiles.

Usage: python3 tools/check_docs.py <repo> <sen-binary>

Blocks marked ```senion no-check are skipped. The script fails when any block
does not compile, so CI catches documentation that drifts from the language.
"""

import pathlib
import re
import subprocess
import sys

repo = pathlib.Path(sys.argv[1])
sen = sys.argv[2]
files = [repo / "README.md"] + sorted((repo / "docs").glob("*.md"))
total, bad = 0, []
for f in files:
    text = f.read_text(encoding="utf-8")
    for m in re.finditer(r"^```senion([^\n]*)\n(.*?)^```", text, re.M | re.S):
        if "no-check" in m.group(1):
            continue
        total += 1
        line = text[: m.start()].count("\n") + 2
        r = subprocess.run(
            [sen, "check", "-"],
            input=m.group(2),
            capture_output=True,
            text=True,
            timeout=20,
        )
        if r.returncode != 0:
            output = (r.stdout + r.stderr).strip().splitlines()
            bad.append((f.name, line, output[0] if output else "unknown error"))
print(f"{total - len(bad)}/{total} bloques compilan")
for name, line, error in bad:
    print(f"{name}:{line}: {error}")
sys.exit(1 if bad else 0)
