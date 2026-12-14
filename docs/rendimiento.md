# Rendimiento y recursos

Senion prioriza un arranque rápido y un consumo de memoria bajo sobre la velocidad máxima. Esta página explica qué se mide, cómo repetirlo y qué garantiza la integración continua.

## Objetivos

| Prueba | Presupuesto |
| --- | --- |
| Arranque (`sen --version`) | ≤ 10 ms |
| «Hola mundo» | ≤ 6 MiB de RSS |
| `fib(30)` | ≤ 3× CPython 3.13 |
| Bucle `while` de 10M | ≤ 3× CPython 3.13 |
| Bucle `while` de 10M dentro de una función | ≤ 3× CPython 3.13 |
| 200.000 mapas de una clave | ≤ 80 MiB de RSS |
| 200.000 claves en un solo mapa | ≤ 64 MiB de RSS |
| 200.000 cierres transitorios | ≤ 32 MiB de RSS |
| Binario de release | pocos MiB, TLS incluido |

Los presupuestos de memoria y la compilación se miden; los de tiempo se informan. Los tiempos en runners compartidos son ruidosos, así que no bloquean la integración continua.

La velocidad se evalúa **de extremo a extremo sobre scripts completos** (arranque incluido), no operación a operación. Un microbenchmark aislado puede quedar por debajo del objetivo de 3× CPython aunque un script real sí lo cumpla.

## Cómo repetir las mediciones

```sh
make bench                       # compila en release y mide
python3 tools/bench.py ./target/release/sen
python3 tools/bench.py ./target/release/sen --json bench.json
```

`tools/bench.py` genera los programas temporales, ejecuta cada prueba varias veces y muestra el resultado. Para el arranque y «hola mundo» usa el **mejor** tiempo (el mínimo), porque los factores externos solo añaden tiempo y el mínimo es lo más reproducible; para `fib(30)`, el bucle y los mapas usa la **mediana**. Si existe `python3`, también mide los mismos programas en Python para comparar. Con `--quick` reduce el número de repeticiones.

La memoria se lee con `SENION_MEMORY_REPORT=1`, que imprime el pico de RSS (`VmHWM` de `/proc/self/status`) al terminar. Medirlo dentro del proceso evita heredar el pico del lanzador y describe mejor el coste real del programa. El informe de memoria solo está disponible en Linux; en otras plataformas se omite.

`SENION_NO_CYCLE_COLLECT=1` desactiva el colector de ciclos de entornos. Se usa para medir cuánto aporta (véase la fila de los 200.000 cierres) y como escape si apareciera un problema; a cambio, los ciclos transitorios se acumulan hasta el final del proceso.

## Medición de referencia

Del 2026-12-13, Linux x86_64, binario musl `release` de la versión `1.0.0-beta.6`:

| Prueba | Senion | CPython 3.13.18 | Objetivo |
| --- | ---: | ---: | --- |
| `echo("hola")` | 1,3 ms de mediana; 1,9 MB RSS | — | ≤10 ms; ≤6 MB |
| `sen --version` | 1,1 ms | — | — |
| `fib(30)` | 265,0 ms de mediana | 124,9 ms | ≤3× |
| Bucle `while` de 10M | 980,4 ms de mediana | 903,1 ms | ≤3× |
| 200.000 mapas de una clave | 44,2 MB RSS | — | ≤80 MB |
| 200.000 claves en un solo mapa | ~365 ms; 28 MB RSS | — | ≤64 MB |
| 200.000 cierres transitorios | ~0,54 s; 2,2 MB RSS (22 s y 92 MB sin colector) | — | ≤32 MB |
| Bucle 10M dentro de una función | ~1,2 s; 2,4× CPython | ~0,5 s | ≤3× |
| Global dentro de una función | 1,02× una local | — | = local |
| Binario `sen` | ~3,6 MiB | — | pocos MB con TLS |

Para medir el pico de un programa concreto:

```sh
SENION_MEMORY_REPORT=1 sen archivo.sen
# ... salida ...
# peak-rss:1888 kB
```

## Integración continua

- En `ubuntu-latest`, el job **language** ejecuta `python3 tools/bench.py ./target/release/sen`. Falla si `hola mundo` supera 6 MiB o si 200.000 mapas superan 80 MiB.
- En cada sistema del job **build** se imprime el tamaño del binario compilado.
- La release publica un `SIZES.txt` junto a `SHA256SUMS` con el tamaño de cada archivo descargable.

## Qué evita las regresiones

- **Arranque:** no hay caché en disco ni formatos binarios; el bytecode se compila en memoria en cada ejecución, lo que mantiene el arranque en milisegundos.
- **Memoria:** `Value` mide 24 bytes; listas y mapas se comparten por `Rc`; los marcos sin cierres se reciclan y el colector de entornos se activa cada 512 unidades de trabajo.
- **Velocidad:** cachés de variables por instrucción y superinstrucciones fusionadas para llamadas, retornos y accesos a constantes.
- **Tamaño:** `lto`, `codegen-units = 1` y `strip`. TLS y criptografía usan crates de Rust puro, sin `ring` ni `aws-lc-rs`.

Consulta la sección de rendimiento de [`arquitectura.md`](arquitectura.md#rendimiento-y-recursos) para los detalles internos.
