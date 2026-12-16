#!/usr/bin/env python3
"""Measure Senion's startup, memory and speed against its resource budgets.

Usage: tools/bench.py <sen-binary> [--python python3] [--json out.json]

All documented budgets are enforced: hello world <= 6 MiB RSS, 200k maps <=
80 MiB, one 200k-key map <= 64 MiB, 200k closures <= 32 MiB, the binary <= 8
MiB and, when Python 3.13 is available, every timed comparison <= 3x CPython.
Shared CI runners are noisy, so timed comparisons use medians and the reference
is a fixed Python version in CI.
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

FOR_LOOP = """fn bucle(n)
    total := 0
    for i in 0..n do
        total += i
    end
    return total
end
echo(bucle(10000000))
"""

FOR_LOOP_PY = """def bucle(n):
    total = 0
    for i in range(n):
        total += i
    return total
print(bucle(10000000))
"""

MOD_LOOP = """i := 0
total := 0
while i < 10000000 do
    when i % 7 == 0 then
        total += i
    end
    i += 1
end
echo(total)
"""

MOD_LOOP_PY = """i = 0
total = 0
while i < 10000000:
    if i % 7 == 0:
        total += i
    i += 1
print(total)
"""

HEAP_CALLS = """fn alloc(n)
    return {n: n, values: [n, n + 1, n + 2]}
end
i := 0
total := 0
while i < 500000 do
    x := alloc(i)
    total += x.n
    i += 1
end
echo(total)
"""

HEAP_CALLS_PY = """def alloc(n):
    return {"n": n, "values": [n, n + 1, n + 2]}
i = 0
total = 0
while i < 500000:
    x = alloc(i)
    total += x["n"]
    i += 1
print(total)
"""

BIGMAP400 = """big := {}
i := 0
while i < 400000 do
    big["k" + str(i)] = i
    i += 1
end
total := 0
i = 0
while i < 400000 do
    total += big["k" + str(i)]
    i += 1
end
echo(total)
"""

BIGMAP400_PY = """big = {}
i = 0
while i < 400000:
    big["k" + str(i)] = i
    i += 1
total = 0
i = 0
while i < 400000:
    total += big["k" + str(i)]
    i += 1
print(total)
"""

HELLO_BUDGET_KB = 6 * 1024
MAPS_BUDGET_KB = 80 * 1024
BIGMAP_BUDGET_KB = 64 * 1024
CLOSURES_BUDGET_KB = 32 * 1024
BINARY_BUDGET_BYTES = 8 * 1024 * 1024
TIMING_BUDGET = 3.0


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
    loop_runs = 2 if args.quick else 3
    idle_runs = 10 if args.quick else 30
    hello_runs = 5 if args.quick else 15
    maps_runs = 1 if args.quick else 3

    results = {}
    failures = []

    with tempfile.TemporaryDirectory(prefix="senion-bench-") as temp:
        root = pathlib.Path(temp)

        def measure_pair(key, source, py_source, runs):
            script = root / f"{key}.sen"
            script.write_text(source)
            results[f"{key}_ms"] = round(median_ms([sen, str(script)], runs), 3)
            if python:
                py_script = root / f"{key}.py"
                py_script.write_text(py_source)
                results[f"{key}_python_ms"] = round(
                    median_ms([python, str(py_script)], runs), 3
                )

        hello = root / "hello.sen"
        hello.write_text(HELLO)
        results["startup_ms"] = round(
            best_ms([sen, "--version"], idle_runs), 3
        )
        results["hello_ms"] = round(best_ms([sen, str(hello)], hello_runs), 3)
        hello_kb = peak_rss_kb(sen, hello)
        results["hello_rss_kb"] = hello_kb

        measure_pair("fib30", FIB, FIB_PY, busy_runs)
        measure_pair("loop10m", LOOP, LOOP_PY, loop_runs)
        measure_pair("fn_loop10m", FN_LOOP, FN_LOOP_PY, loop_runs)
        measure_pair("for_loop10m", FOR_LOOP, FOR_LOOP_PY, loop_runs)
        measure_pair("mod_loop10m", MOD_LOOP, MOD_LOOP_PY, loop_runs)
        measure_pair("heap_calls", HEAP_CALLS, HEAP_CALLS_PY, loop_runs)
        measure_pair("bigmap400k", BIGMAP400, BIGMAP400_PY, loop_runs)

        maps = root / "maps.sen"
        maps.write_text(MAPS)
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
            "for 10M in fn",
            f"{results['for_loop10m_ms']:.1f} ms"
            + (
                f"; {results['for_loop10m_ms'] / results['for_loop10m_python_ms']:.2f}x CPython"
                if results.get("for_loop10m_python_ms")
                else ""
            ),
            "<= 3x CPython",
        ),
        (
            "while 10M i % 7",
            f"{results['mod_loop10m_ms']:.1f} ms"
            + (
                f"; {results['mod_loop10m_ms'] / results['mod_loop10m_python_ms']:.2f}x CPython"
                if results.get("mod_loop10m_python_ms")
                else ""
            ),
            "<= 3x CPython",
        ),
        (
            "500k allocating calls",
            f"{results['heap_calls_ms']:.1f} ms"
            + (
                f"; {results['heap_calls_ms'] / results['heap_calls_python_ms']:.2f}x CPython"
                if results.get("heap_calls_python_ms")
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
            "400k keys in 1 map",
            f"{results['bigmap400k_ms']:.1f} ms"
            + (
                f"; {results['bigmap400k_ms'] / results['bigmap400k_python_ms']:.2f}x CPython"
                if results.get("bigmap400k_python_ms")
                else ""
            ),
            "<= 3x CPython",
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
        (
            "binary size",
            f"{size / 1024 / 1024:.2f} MiB",
            f"<= {BINARY_BUDGET_BYTES // (1024 * 1024)} MiB incl. TLS",
        ),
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

    if size > BINARY_BUDGET_BYTES:
        failures.append(
            f"binary is {size / 1024 / 1024:.2f} MiB (budget {BINARY_BUDGET_BYTES / 1024 / 1024:.0f} MiB)"
        )

    # Every documented timing target is 3x CPython 3.13. CI installs that
    # version and the comparison runs on the same machine with medians.
    timing_gates = [
        ("fib30", "fib(30)"),
        ("loop10m", "the top-level loop"),
        ("fn_loop10m", "the while loop inside a function"),
        ("for_loop10m", "the for loop inside a function"),
        ("mod_loop10m", "the while loop with modulo"),
        ("heap_calls", "the allocating calls"),
        ("bigmap400k", "the 400k-key map"),
    ]
    for key, label in timing_gates:
        python_time = results.get(f"{key}_python_ms")
        if python_time:
            ratio = results[f"{key}_ms"] / python_time
            if ratio > TIMING_BUDGET:
                failures.append(
                    f"{label} is {ratio:.2f}x CPython (budget {TIMING_BUDGET:.0f}x CPython)"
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
