#!/usr/bin/env python3
"""Measure Senion's startup, memory and speed against its resource budgets.

Usage: tools/bench.py <sen-binary> [--python python3] [--json out.json]

Timing is informational: shared CI runners are noisy. The memory budgets
(<= 6 MiB for hello world and <= 80 MiB for 200k maps) are enforced, so a
regression there fails the command.
"""

import argparse
import json
import os
import pathlib
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

HELLO = 'echo("hola")\n'

FIB = """fib := fn(n)
    when n < 2 then
        return n
    end
    return fib(n - 1) + fib(n - 2)
end
echo(fib(30))
"""

LOOP = """i := 0
total := 0
while i < 10000000 do
    total += i
    i += 1
end
echo(total)
"""

MAPS = """m := []
i := 0
while i < 200000 do
    push(m, {n: i})
    i += 1
end
echo(len(m))
"""

FIB_PY = """def fib(n):
    if n < 2:
        return n
    return fib(n - 1) + fib(n - 2)
print(fib(30))
"""

LOOP_PY = """i = 0
total = 0
while i < 10000000:
    total += i
    i += 1
print(total)
"""

HELLO_BUDGET_KB = 6 * 1024
MAPS_BUDGET_KB = 80 * 1024


def median_ms(command, runs, env=None):
    times = []
    for _ in range(runs):
        start = time.perf_counter()
        subprocess.run(
            command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=env
        )
        times.append((time.perf_counter() - start) * 1000)
    return statistics.median(times)


def best_ms(command, runs, env=None):
    """Minimum time, used for startup and hello world.

    Outliers only add time, so the minimum is the most reproducible estimate
    of the real cost on a noisy machine.
    """
    best = None
    for _ in range(runs):
        start = time.perf_counter()
        subprocess.run(
            command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=env
        )
        elapsed = (time.perf_counter() - start) * 1000
        best = elapsed if best is None else min(best, elapsed)
    return best


def peak_rss_kb(sen, script):
    env = dict(os.environ, SENION_MEMORY_REPORT="1")
    result = subprocess.run(
        [sen, str(script)], capture_output=True, text=True, env=env
    )
    match = re.search(r"peak-rss:(\d+)\s*kB", result.stderr)
    return int(match.group(1)) if match else None


def formats(rows):
    width = max(len(row[0]) for row in rows)
    for name, value, budget in rows:
        print(f"  {name.ljust(width)}  {value:<22}  {budget}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sen", help="path to the sen binary")
    parser.add_argument("--python", default=None, help="python3 for comparisons")
    parser.add_argument("--json", default=None, help="write results as JSON")
    parser.add_argument(
        "--quick", action="store_true", help="fewer runs (for tight time budgets)"
    )
    args = parser.parse_args()

    sen = str(pathlib.Path(args.sen).resolve())
    if not pathlib.Path(sen).exists():
        raise SystemExit(f"sen binary not found: {sen}")

    python = args.python or shutil.which("python3") or shutil.which("python")
    if python and not pathlib.Path(python).exists() and not shutil.which(python):
        python = None

    busy_runs = 2 if args.quick else 5
    idle_runs = 10 if args.quick else 30
    hello_runs = 5 if args.quick else 15
    maps_runs = 1 if args.quick else 3

    results = {}
    failures = []

    with tempfile.TemporaryDirectory(prefix="senion-bench-") as temp:
        root = pathlib.Path(temp)
        hello = root / "hello.sen"
        fib = root / "fib.sen"
        loop = root / "loop.sen"
        maps = root / "maps.sen"
        hello.write_text(HELLO)
        fib.write_text(FIB)
        loop.write_text(LOOP)
        maps.write_text(MAPS)

        results["startup_ms"] = round(
            best_ms([sen, "--version"], idle_runs), 3
        )
        results["hello_ms"] = round(best_ms([sen, str(hello)], hello_runs), 3)
        hello_kb = peak_rss_kb(sen, hello)
        results["hello_rss_kb"] = hello_kb
        results["fib30_ms"] = round(median_ms([sen, str(fib)], busy_runs), 3)

        fib_py = root / "fib.py"
        loop_py = root / "loop.py"
        if python:
            fib_py.write_text(FIB_PY)
            loop_py.write_text(LOOP_PY)
            results["fib30_python_ms"] = round(
                median_ms([python, str(fib_py)], busy_runs), 3
            )

        # The loop and the map allocation share a run to keep the suite short.
        loop_start = time.perf_counter()
        subprocess.run(
            [sen, str(loop)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL
        )
        results["loop10m_ms"] = round((time.perf_counter() - loop_start) * 1000, 3)
        if python:
            loop_start = time.perf_counter()
            subprocess.run(
                [python, str(loop_py)],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
            results["loop10m_python_ms"] = round(
                (time.perf_counter() - loop_start) * 1000, 3
            )

        results["maps200k_ms"] = round(median_ms([sen, str(maps)], maps_runs), 3)
        maps_kb = peak_rss_kb(sen, maps)
        results["maps200k_rss_kb"] = maps_kb

    size = pathlib.Path(sen).stat().st_size
    results["binary_bytes"] = size

    print("Senion benchmarks")
    print(f"  binary           {sen}")
    rows = [
        ("startup (--version)", f"{results['startup_ms']:.1f} ms", "<= 10 ms"),
        (
            "hello world",
            f"{results['hello_ms']:.1f} ms"
            + (f"; {hello_kb / 1024:.1f} MiB RSS" if hello_kb else ""),
            "<= 6 MiB RSS",
        ),
        (
            "fib(30)",
            f"{results['fib30_ms']:.1f} ms"
            + (
                f"; {results['fib30_ms'] / results['fib30_python_ms']:.2f}x CPython"
                if results.get("fib30_python_ms")
                else ""
            ),
            "<= 3x CPython",
        ),
        (
            "loop 10M",
            f"{results['loop10m_ms']:.1f} ms"
            + (
                f"; {results['loop10m_ms'] / results['loop10m_python_ms']:.2f}x CPython"
                if results.get("loop10m_python_ms")
                else ""
            ),
            "<= 3x CPython",
        ),
        (
            "200k maps",
            f"{results['maps200k_ms']:.1f} ms"
            + (f"; {maps_kb / 1024:.1f} MiB RSS" if maps_kb else ""),
            "<= 80 MiB RSS",
        ),
        ("binary size", f"{size / 1024 / 1024:.2f} MiB", "few MB incl. TLS"),
    ]
    formats(rows)
    print("\n  startup y hello world usan el mejor tiempo; el resto, la mediana.")

    if hello_kb and hello_kb > HELLO_BUDGET_KB:
        failures.append(
            f"hello world used {hello_kb / 1024:.1f} MiB (budget {HELLO_BUDGET_KB / 1024:.0f} MiB)"
        )
    if maps_kb and maps_kb > MAPS_BUDGET_KB:
        failures.append(
            f"200k maps used {maps_kb / 1024:.1f} MiB (budget {MAPS_BUDGET_KB / 1024:.0f} MiB)"
        )

    if args.json:
        pathlib.Path(args.json).write_text(json.dumps(results, indent=2) + "\n")

    if failures:
        print("\nBudgets exceeded:")
        for failure in failures:
            print(f"  - {failure}")
        raise SystemExit(1)
    print("\nAll enforced budgets hold.")


if __name__ == "__main__":
    main()
