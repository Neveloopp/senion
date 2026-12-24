#!/usr/bin/env python3
"""Stress the cycle collector with live closures created inside natives.

Regression for B-01: closures created by `map`/`filter`/`reduce` (or stored via
arguments) used to have their capture scope cleared by the collector while the
native still held them, producing `undefined name` at random. Every size must
finish with `ok`.
"""

import pathlib
import subprocess
import sys
import tempfile
import time

SIZES = [1000, 5000, 20000]

# 50 × 3000 closures kept alive inside nested map calls. Before the registry
# prune became amortized this took ~10 s (and much longer on slower hosts) due
# to an O(N²) weak-registry scan. Keep a generous limit to catch that bug
# without making CI timing-sensitive.
NESTED = r'''
fn make_adder(n)
    return fn(x) -> x + n
end

fn h()
    return map(range(3000), j -> make_adder(j))
end

r := map(range(50), i -> h())
assert(len(r) == 50)
assert(len(r[0]) == 3000)
assert(r[0][2999](0) == 2999)
echo("ok")
'''

PROGRAM = r'''
fn make_adder(n)
    return fn(x) -> x + n
end

adders := map(range(@N@), i -> make_adder(i))
i := 0
while i < @N@ do
    assert(adders[i](0) == i)
    i += 1
end

pares := filter(range(@N@), i -> make_adder(i)(0) % 2 == 0)
assert(len(pares) == @N@ / 2)

suma := reduce(range(@N@), 0, fn(acc, i)
    f := make_adder(i)
    return acc + f(0)
end)
assert(suma == @N@ * (@N@ - 1) / 2)

ds := map(range(@N@), i -> @N@ - i)
ordenado := sort_by(ds, a -> a)
assert(ordenado[0] == 1)
assert(ordenado[@N@ - 1] == @N@)

fn make_table(n)
    filas := []
    i := 0
    while i < n do
        push(filas, {f: make_adder(i)})
        i += 1
    end
    return filas
end
t := make_table(@N@)
assert(t[0].f(0) == 0)
assert(t[@N@ - 1].f(0) == @N@ - 1)

fn keep(destino, f)
    push(destino, f)
end
guardados := []
i = 0
while i < @N@ do
    keep(guardados, make_adder(i))
    i += 1
end
assert(guardados[0](0) == 0)
assert(guardados[@N@ - 1](0) == @N@ - 1)

# Un literal a medias también es una raíz: heavy() fuerza una recolección
# mientras el primer cierre solo existe en la pila del llamador.
fn heavy()
    temporales := map(range(5000), i -> make_adder(i))
    return temporales[0](0)
end
pair := [make_adder(10), heavy()]
assert(pair[0](1) == 11)
tabla := {a: make_adder(10), b: heavy()}
assert(tabla.a(1) == 11)
fn dentro_de_funcion()
    return [make_adder(10), heavy()]
end
dentro := dentro_de_funcion()
assert(dentro[0](1) == 11)
anidado := [[make_adder(10)], heavy()]
assert(anidado[0][0](1) == 11)

echo("ok")
'''


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: tools/test_gc.py /path/to/sen")
    sen = str(pathlib.Path(sys.argv[1]).resolve())
    with tempfile.TemporaryDirectory(prefix="senion-gc-") as temp:
        root = pathlib.Path(temp)
        for size in SIZES:
            script = root / f"gc-{size}.sen"
            script.write_text(PROGRAM.replace("@N@", str(size)))
            result = subprocess.run(
                [sen, str(script)], capture_output=True, text=True, timeout=120
            )
            if result.returncode or result.stdout.strip() != "ok":
                sys.stdout.write(result.stdout)
                sys.stderr.write(result.stderr)
                raise SystemExit(f"cycle collector stress failed at N={size}")
        nested = root / "gc-nested.sen"
        nested.write_text(NESTED)
        started = time.monotonic()
        result = subprocess.run(
            [sen, str(nested)], capture_output=True, text=True, timeout=15
        )
        elapsed = time.monotonic() - started
        if result.returncode or result.stdout.strip() != "ok":
            sys.stdout.write(result.stdout)
            sys.stderr.write(result.stderr)
            raise SystemExit("nested closure case failed")
        if elapsed > 5.0:
            raise SystemExit(
                f"nested closure case is too slow: {elapsed:.2f}s (limit 5s)"
            )
    print(
        "colector de ciclos: 1000/5000/20000 cierres vivos y "
        f"150000 cierres anidados en {elapsed:.2f}s: ok"
    )


if __name__ == "__main__":
    main()
