#!/usr/bin/env python3
"""Smoke fuzzing: random sources must never panic or crash the interpreter.

It feeds deterministic pseudo-random byte strings to `sen check -` and fails if
any run panics, aborts or dies by signal. This is a lightweight stand-in for
cargo-fuzz that runs on every CI build without a nightly toolchain.
"""

import pathlib
import random
import string
import subprocess
import sys
import tempfile

ALPHABET = string.ascii_letters + string.digits + " \t\n(){}[]:=+-*/%<>&|^~!?.,'\"`_#$\\;"
TOKENS = [
    "fn",
    "end",
    "when",
    "then",
    "otherwise",
    "for",
    "while",
    "do",
    "return",
    "use",
    "shape",
    "match",
    ":=",
    "|>",
    "??",
    "?.",
    "...",
    "->",
    "<<",
    ">>",
]


def random_source(rng):
    style = rng.random()
    if style < 0.4:
        return "".join(rng.choice(ALPHABET) for _ in range(rng.randint(0, 400)))
    if style < 0.8:
        return " ".join(rng.choice(TOKENS + ["x", "1", '"a"']) for _ in range(rng.randint(0, 60)))
    # Random bytes, including invalid UTF-8.
    return bytes(rng.randrange(256) for _ in range(rng.randint(0, 200)))


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: tools/fuzz_smoke.py /path/to/sen")
    sen = str(pathlib.Path(sys.argv[1]).resolve())
    rng = random.Random(20261213)
    iterations = 300
    with tempfile.TemporaryDirectory(prefix="senion-fuzz-") as temp:
        root = pathlib.Path(temp)
        for index in range(iterations):
            data = random_source(rng)
            if isinstance(data, str):
                data = data.encode("utf-8")
            path = root / f"fuzz-{index}.sen"
            path.write_bytes(data)
            result = subprocess.run(
                [sen, "check", str(path)],
                capture_output=True,
                text=True,
                timeout=20,
            )
            if result.returncode < 0:
                raise SystemExit(f"crashed with signal {-result.returncode} at case {index}")
            if "panicked" in result.stderr or "internal error" in result.stderr:
                sys.stderr.write(result.stderr)
                raise SystemExit(f"panic at case {index}")
    print(f"fuzzing de humo: {iterations} entradas sin panico ni caida")


if __name__ == "__main__":
    main()
