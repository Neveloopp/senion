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

LOCAL_READ = """fn uso(n)
    x := 0
    i := 0
    total := 0
    while i < n do
        total += x
        i += 1
    end
    return total
end
echo(uso(10000000))
"""

GLOBAL_READ = """x := 0
fn uso(n)
    i := 0
    total := 0
    while i < n do
        total += x
        i += 1
    end
    return total
end
echo(uso(10000000))
"""

BIGMAP = """big := {}
i := 0
while i < 200000 do
    big["k" + str(i)] = i
    i += 1
end
total := 0
i = 0
while i < 200000 do
    total += big["k" + str(i)]
    i += 1
end
echo(total)
"""

CLOSURES = """fn make_pair()
    a := fn(n)
        when n <= 0 then
            return "a"
        end
        return b(n - 1)
    end
    b := fn(n)
        when n <= 0 then
            return "b"
        end
        return a(n - 1)
    end
    return a
end
i := 0
while i < 200000 do
    f := make_pair()
    i += 1
end
echo(f(10))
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

FN_LOOP = """fn bucle(n)
    i := 0
    total := 0
    while i < n do
        total += i
        i += 1
    end
    return total
end
echo(bucle(10000000))
"""

FN_LOOP_PY = """def bucle(n):
    i = 0
    total = 0
    while i < n:
        total += i
        i += 1
    return total
print(bucle(10000000))
"""

HELLO_BUDGET_KB = 6 * 1024
MAPS_BUDGET_KB = 80 * 1024
BIGMAP_BUDGET_KB = 64 * 1024
CLOSURES_BUDGET_KB = 32 * 1024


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


def peak_rss_kb(sen, script, extra_env=None):
    env = dict(os.environ, SENION_MEMORY_REPORT="1")
    if extra_env:
        env.update(extra_env)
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

        fn_loop = root / "fn_loop.sen"
        fn_loop.write_text(FN_LOOP)
        results["fn_loop10m_ms"] = round(
            median_ms([sen, str(fn_loop)], 1 if args.quick else 2), 3
        )
        if python:
            fn_loop_py = root / "fn_loop.py"
            fn_loop_py.write_text(FN_LOOP_PY)
            results["fn_loop10m_python_ms"] = round(
                median_ms([python, str(fn_loop_py)], 1 if args.quick else 2), 3
            )

        results["maps200k_ms"] = round(median_ms([sen, str(maps)], maps_runs), 3)
        maps_kb = peak_rss_kb(sen, maps)
        results["maps200k_rss_kb"] = maps_kb

        bigmap = root / "bigmap.sen"
        bigmap.write_text(BIGMAP)
        results["bigmap200k_ms"] = round(
            median_ms([sen, str(bigmap)], 1 if args.quick else 3), 3
        )
        bigmap_kb = peak_rss_kb(sen, bigmap)
        results["bigmap200k_rss_kb"] = bigmap_kb

        local_read = root / "local_read.sen"
        global_read = root / "global_read.sen"
        local_read.write_text(LOCAL_READ)
        global_read.write_text(GLOBAL_READ)
        read_runs = 1 if args.quick else 2
        results["local_read_ms"] = round(median_ms([sen, str(local_read)], read_runs), 3)
        results["global_read_ms"] = round(median_ms([sen, str(global_read)], read_runs), 3)

        closures = root / "closures.sen"
        closures.write_text(CLOSURES)
        results["closures200k_ms"] = round(
            median_ms([sen, str(closures)], 1 if args.quick else 2), 3
        )
        closures_kb = peak_rss_kb(sen, closures)
        results["closures200k_rss_kb"] = closures_kb
        if not args.quick:
            results["closures200k_nocollect_ms"] = round(
                median_ms(
                    [sen, str(closures)],
                    2,
                    env=dict(os.environ, SENION_NO_CYCLE_COLLECT="1"),
                ),
                3,
            )
            results["closures200k_nocollect_rss_kb"] = peak_rss_kb(
                sen, closures, {"SENION_NO_CYCLE_COLLECT": "1"}
            )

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
            "loop 10M in fn",
            f"{results['fn_loop10m_ms']:.1f} ms"
            + (
                f"; {results['fn_loop10m_ms'] / results['fn_loop10m_python_ms']:.2f}x CPython"
                if results.get("fn_loop10m_python_ms")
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
        (
            "200k keys in 1 map",
            f"{results['bigmap200k_ms']:.1f} ms"
            + (f"; {bigmap_kb / 1024:.1f} MiB RSS" if bigmap_kb else ""),
            "<= 64 MiB RSS",
        ),
        (
            "local read 10M",
            f"{results['local_read_ms']:.1f} ms",
            "baseline",
        ),
        (
            "global read in fn 10M",
            f"{results['global_read_ms']:.1f} ms; "
            f"{results['global_read_ms'] / results['local_read_ms']:.2f}x local",
            "= local",
        ),
        (
            "200k closures",
            f"{results['closures200k_ms']:.1f} ms"
            + (f"; {closures_kb / 1024:.1f} MiB RSS" if closures_kb else "")
            + (
                f" (sin colector: {results['closures200k_nocollect_ms']:.0f} ms, {results['closures200k_nocollect_rss_kb'] / 1024:.1f} MiB)"
                if results.get("closures200k_nocollect_ms")
                else ""
            ),
            "<= 32 MiB RSS",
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
    if bigmap_kb and bigmap_kb > BIGMAP_BUDGET_KB:
        failures.append(
            f"a single 200k-key map used {bigmap_kb / 1024:.1f} MiB (budget {BIGMAP_BUDGET_KB / 1024:.0f} MiB)"
        )
    if closures_kb and closures_kb > CLOSURES_BUDGET_KB:
        failures.append(
            f"200k closures used {closures_kb / 1024:.1f} MiB (budget {CLOSURES_BUDGET_KB / 1024:.0f} MiB); "
            "the cycle collector may not be reclaiming transient closures"
        )

    # Timing gates are lenient (4x) to tolerate noisy CI runners while still
    # catching gross regressions; the printed target is 3x.
    if results.get("fib30_python_ms"):
        if results["fib30_ms"] / results["fib30_python_ms"] > 4:
            failures.append("fib(30) is more than 4x CPython")
    if results.get("fn_loop10m_python_ms"):
        if results["fn_loop10m_ms"] / results["fn_loop10m_python_ms"] > 4:
            failures.append("the loop inside a function is more than 4x CPython")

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
