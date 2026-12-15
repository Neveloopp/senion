# Fuzzing de Senion

Dos objetivos de [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz):

- `fuzz_compile` carga, expande y compila fuente arbitraria. Es el objetivo
  principal: cubre lexer, parser, resolución de módulos y compilador.
- `fuzz_run` ejecuta el bytecode con un presupuesto de 5.000 instrucciones y
  profundidad de llamadas limitada. Omite programas que pueden bloquearse o
  tocar el exterior (`sleep`, `input`, red, sistema de archivos, ...). Al
  terminar rompe el ciclo del entorno global (`Vm::clear_globals`) para que
  cada iteración libere su VM.

El corpus semilla está en `fuzz/seeds/`; las entradas generadas quedan en `fuzz/corpus/` (ignorado). Los artefactos y el directorio
`fuzz/target/` no se versionan.

## Campaña

```bash
rustup toolchain install nightly --profile minimal
cargo install cargo-fuzz --locked

cargo +nightly fuzz run fuzz_compile fuzz/seeds/fuzz_compile -- \
    -max_total_time=300 -rss_limit_mb=2048 -timeout=10
cargo +nightly fuzz run fuzz_run fuzz/seeds/fuzz_run -- \
    -max_total_time=300 -rss_limit_mb=2048 -timeout=10
```

Un fallo queda en `fuzz/artifacts/<objetivo>/`. Para reproducirlo:

```bash
cargo +nightly fuzz run fuzz_run fuzz/artifacts/fuzz_run/<archivo> -- -runs=1
cargo +nightly fuzz tmin fuzz_run fuzz/artifacts/fuzz_run/<archivo>
```

La campaña de la versión 1.0.0-beta.6 ejecutó 1.729.144 entradas en
`fuzz_compile` y 251.175 en `fuzz_run` sin caídas. Encontró y corrigió dos
problemas: el desbordamiento de pila por recursión con la pila por defecto del
proceso de fuzzing (el CLI usa 64 MiB; el objetivo limita la profundidad) y
operaciones BigInt sin cota de tamaño. `Vm::set_step_limit` y
`Vm::clear_globals` existen para anfitriones que ejecutan código no confiable
o crean VMs en bucle.

## Entorno sin compilador C

`libfuzzer-sys` necesita un compilador de C++. Si el contenedor no lo trae,
instala un sysroot local y exporta `CC`, `CXX`, `CFLAGS` y `CXXFLAGS` con
`--sysroot`; el resto lo resuelve `cargo fuzz`.
