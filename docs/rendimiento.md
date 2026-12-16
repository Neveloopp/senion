# Rendimiento y recursos

Senion prioriza un arranque rápido y un consumo de memoria bajo sin renunciar a la velocidad. Esta página explica qué se mide, cómo repetirlo y qué presupuestos bloquean la integración continua.

## Presupuestos aplicados

Todos los presupuestos de `tools/bench.py` son **gates reales**: si alguno se supera, el script termina con código 1 y la CI falla.

| Prueba | Presupuesto |
| --- | --- |
| Arranque (`sen --version`) | ≤ 10 ms |
| «Hola mundo» | ≤ 6 MiB de RSS |
| `fib(30)` | ≤ 3× CPython 3.13 |
| Bucle `while` de 10M | ≤ 3× CPython 3.13 |
| Bucle `while` de 10M dentro de una función | ≤ 3× CPython 3.13 |
| `for` de 10M dentro de una función | ≤ 3× CPython 3.13 |
| Bucle `while` de 10M con `i % 7` | ≤ 3× CPython 3.13 |
| 500.000 llamadas que reservan mapas y listas | ≤ 3× CPython 3.13 |
| 400.000 claves en un solo mapa | ≤ 3× CPython 3.13 |
| 200.000 mapas de una clave | ≤ 80 MiB de RSS |
| 200.000 claves en un solo mapa | ≤ 64 MiB de RSS |
| 200.000 cierres transitorios | ≤ 32 MiB de RSS |
| Binario de release | ≤ 8 MiB con TLS incluido |

Los presupuestos de tiempo se comparan con **CPython 3.13** en la misma máquina usando medianas y se aplican cuando `bench.py` encuentra un intérprete de Python; la CI instala 3.13 y pasa `--python python3`. El objetivo original es 3×, no 4×: cualquier comparación temporizada por encima de 3× hace fallar el job `Language suite (musl)`. La velocidad se evalúa **de extremo a extremo sobre scripts completos** (arranque incluido), no operación a operación.

El binario que se mide en CI es el mismo que se publica: `x86_64-unknown-linux-musl` estático, enlazado con `rust-lld` y compilado con `mimalloc` como asignador global y Zig como compilador cruzado de C.

## Cómo repetir las mediciones

```sh
make bench                       # compila en release y mide
python3 tools/bench.py ./target/release/sen --python python3.13
python3 tools/bench.py ./target/release/sen --python python3.13 --json bench.json
```

`tools/bench.py` genera los programas temporales, ejecuta cada prueba varias veces y muestra el resultado. Para el arranque y «hola mundo» usa el **mejor** tiempo (el mínimo), porque los factores externos solo añaden tiempo y el mínimo es lo más reproducible; para el resto usa la **mediana**. Con `--quick` reduce el número de repeticiones.

Para medir el binario estático equivalente al publicado:

```sh
ZIG=/ruta/a/zig make static
python3 tools/bench.py ./target/x86_64-unknown-linux-musl/release/sen --python python3.13
```

La memoria se lee con `SENION_MEMORY_REPORT=1`, que imprime el pico de RSS (`VmHWM` de `/proc/self/status`) al terminar. Medirlo dentro del proceso evita heredar el pico del lanzador y describe mejor el coste real del programa. El informe de memoria solo está disponible en Linux; en otras plataformas se omite.

`SENION_NO_CYCLE_COLLECT=1` desactiva el colector de ciclos de entornos. Se usa para medir cuánto aporta (véase la fila de los 200.000 cierres) y como escape si apareciera un problema; a cambio, los ciclos transitorios se acumulan hasta el final del proceso.

## Medición de referencia

Del 2026-12-16, Linux x86_64, binario musl `release` estático de la versión `1.0.0-beta.8` (6.614.552 bytes, 6,31 MiB, el binario publicado; la compilación local del mismo commit midió 6.615.256 bytes) con CPython 3.13.18:

| Prueba | Senion | CPython 3.13.18 | Resultado |
| --- | ---: | ---: | --- |
| `sen --version` | 0,9 ms | — | ≤10 ms |
| `echo("hola")` | 1,3 ms; 2,9 MiB RSS | — | ≤6 MiB |
| `fib(30)` | 197,4 ms | 102,6 ms | 1,92× |
| Bucle `while` de 10M | 868,7 ms | 817,8 ms | 1,06× |
| Bucle `while` de 10M en función | 957,4 ms | 480,8 ms | 1,99× |
| `for` de 10M en función | 504,8 ms | 302,2 ms | 1,67× |
| `while` de 10M con `i % 7` | 1050,7 ms | 826,6 ms | 1,27× |
| 500.000 llamadas con reserva | 279,0 ms | 145,2 ms | 1,92× |
| 400.000 claves en un mapa | 608,8 ms | 240,5 ms | 2,53× |
| 200.000 mapas de una clave | 124,0 ms; 42,9 MiB RSS | — | ≤80 MiB |
| 200.000 claves en un solo mapa | 313,1 ms; 34,4 MiB RSS | — | ≤64 MiB |
| Lectura de local 10M | 929,0 ms | — | línea base |
| Global dentro de una función 10M | 918,8 ms; 0,99× local | — | = local |
| 200.000 cierres transitorios | 91,4 ms; 3,6 MiB RSS (18,9 s y 84,1 MiB sin colector) | — | ≤32 MiB |
| Binario `sen` | 6,31 MiB | — | ≤8 MiB con TLS |

Para medir el pico de un programa concreto:

```sh
SENION_MEMORY_REPORT=1 sen archivo.sen
# ... salida ...
# peak-rss:1888 kB
```

## Integración continua

- En `ubuntu-latest`, el job **Language suite (musl)** instala Python 3.13 y Zig 0.17.1, compila el binario musl estático con `tools/musl-cc.sh` y ejecuta `tools/bench.py "$SEN" --python python3`. Falla si se supera cualquiera de los presupuestos de la tabla: tiempos >3× CPython 3.13, «hola mundo» >6 MiB, mapas >80 MiB, un mapa de 200k claves >64 MiB, cierres >32 MiB o binario >8 MiB.
- En cada sistema del job **build** se imprime el tamaño del binario compilado y se ejecutan `cargo test`.
- La release publica un `SIZES.txt` junto a `SHA256SUMS` con el tamaño de cada archivo descargable.

## Qué evita las regresiones

- **Arranque:** no hay caché en disco ni formatos binarios; el bytecode se compila en memoria en cada ejecución, lo que mantiene el arranque en milisegundos.
- **Memoria:** `Value` mide 24 bytes; listas y mapas se comparten por `Rc`; los marcos sin cierres se reciclan en un pool y el colector de entornos se activa cada 4096 unidades de trabajo. `mimalloc` se compila con `MI_DEFAULT_ARENA_EAGER_COMMIT=0` para confirmar páginas bajo demanda y no inflar el RSS del arranque.
- **Velocidad:** asignador `mimalloc` en lugar del allocador de musl (crítico en programas que reservan memoria), cachés de variables por instrucción, superinstrucciones fusionadas para llamadas, retornos, operaciones y asignaciones, ruta rápida de `%` y `//` en `i64`, iterador de rangos sin recalcular `len()` en cada paso y un único ámbito para los `for` sin cierres.
- **Errores:** el payload de `RuntimeError` va en un `Box`, de modo que `Result<Value, RuntimeError>` no copia un bloque grande en cada operación.
- **Tamaño:** `lto`, `codegen-units = 1`, `strip` y dependencias acotadas. TLS usa `rustls` con `rustls-rustcrypto` (sin `ring` ni `aws-lc-rs`); `mimalloc` añade código C pero el binario musl queda en 6,31 MiB, por debajo de 8 MiB.

Consulta la sección de rendimiento de [`arquitectura.md`](arquitectura.md#rendimiento-y-recursos) para los detalles internos.
