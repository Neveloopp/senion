# Progreso de la auditoría de Senion 1.0.0-beta.8

> Estado de la auditoría de beta.8, completada y publicada. Tras ella se publicó `1.0.0-beta.9` con color, `log`/`semver`/`fmt`/`stats`, diagnósticos coloreados y resaltado de sintaxis (ver `CHANGELOG.md`).

## Instrucciones permanentes

> Copiadas tal cual del informe de auditoría. Un modelo que continúe tras un
> reinicio de contexto debe leerlas antes de tocar nada.

### Regla 1 — No te detengas hasta terminar

- **No pares de trabajar hasta que todos los hallazgos y todas las puertas de la sección 8 estén completados, probados y publicados.** No cierres el turno con «quedan algunos pendientes», «lo siguiente sería…» ni «¿quieres que continúe?». Si queda algo, continúa con ello.
- Solo puedes detenerte para pedir una decisión si es **imposible** continuar sin ella (por ejemplo, una credencial que no tienes). En ese caso, déjalo escrito en el registro de progreso y sigue con todo lo que no dependa de esa decisión.
- No des por resuelto un hallazgo porque «ya pasa la prueba»: cada uno exige su reproducción original fallando antes y pasando después.

### Regla 2 — Guarda estas instrucciones y el progreso en archivos, no en tu memoria

1. **Antes de empezar**, copia esta sección de instrucciones tal cual a `docs/PROGRESO.md` y haz commit. Si ya existe, léelo primero y continúa desde donde quedó.
2. **Al arrancar cada sesión o tras cada reinicio de contexto**, lee `docs/PROGRESO.md`, el informe, y ejecuta `git log --oneline -20` y `git status`.
3. Mantén una tabla con **una fila por hallazgo y por puerta** con: ID · estado · commit · prueba · notas.
4. **Actualiza `docs/PROGRESO.md` y haz commit después de cada tarea completada.**
5. Al empezar una tarea márcala `en curso`; al terminarla, `completado` con el hash.

### Regla 3 — Trabaja por pasos y por tareas

- Una tarea = un cambio + su prueba + su commit.
- Orden: el «Orden sugerido» de la sección 8. Primero B-01, luego seguridad, bugs, rendimiento, lenguaje y herramientas.
- Cada tarea termina con: prueba nueva que falla antes y pasa después, `cargo test`, `sen test`, `tools/check_docs.py` y los scripts de `tools/` en verde.
- No mezcles tareas en un mismo commit.

### Regla 4 — Listo para producción, sin cabos sueltos

- Cero hallazgos abiertos o justificación aprobada por el usuario.
- Todas las puertas de la sección 8 cumplidas con evidencia.
- Sin `TODO`/`FIXME`/`unimplemented!`/`todo!`/`#[ignore]` ni `no-check` sin justificar.
- Documentación coherente con el código (D-01, D-02).
- CI verde en Linux, macOS, Windows y Termux/Android, con benchmarks por perfil.
- Release verificada de verdad (firma, SHA-256, `install.sh`, `install.ps1`, `sen upgrade`).
- Mensajes de commit y release con saltos de línea reales (D-03).

### Regla 5 — Cómo dar por terminado el trabajo

Solo se declara terminado cuando, en la misma sesión: (1) todas las filas están en `completado` o justificadas; (2) `grep` de deuda no devuelve nada relevante; (3) las reproducciones se ejecutan de nuevo y pasan; (4) el recorrido completo no encuentra nada abierto; (5) hay resumen final con fecha, versión y evidencias.

## Tabla de estado

| ID | Sev. | Estado | Commit | Prueba | Notas |
| --- | --- | --- | --- | --- | --- |
| B-01 | Crítico | completado | (commit B-01) + corrección beta.8 | `tools/test_gc.py`, `tests/cycles.test.sen` | Recolección suspendida mientras hay nativas activas; `release_scope` eliminado (era cuadrático e incompleto); 1000/5000/20000 cierres vivos correctos. **Reabierto por el usuario** (literal a medias): valores no inmediatos de la pila del llamante fijados como raíces en `call_from_stack`/`CallNameBinaryConstArg`; pruebas de `[make_adder(10), heavy()]`, mapa, `return` y listas anidadas pasan con el colector activo |
| B-02 | Media | completado | (commit B-02) | `tools/test_http.py` | 404 en recorrido de ruta |
| B-03 | Media | completado | (commit B-03) | `tools/test_http.py` | chunked de entrada |
| B-04 | Media | completado | (commit B-04) | `src/lexer.rs` | BOM UTF-8 |
| B-05 | Media | aprobado | aprobado 2026-12-15 | `docs/especificacion.md` | `for` por iteración vs `while` compartido (diseño aprobado) |
| B-06 | Baja | completado | (commit B-06/S-04) | `tools/test_http.py` | Content-Length negativo → 400 |
| B-07 | Baja | completado | (commit B-07) | `tools/test_http.py` | URL absoluta en la petición |
| B-08 | Baja | aprobado | aprobado 2026-12-15 | `docs/lenguaje.md` | escapes desconocidos literales (diseño aprobado) |
| B-09 | Baja | aprobado | aprobado 2026-12-15 | `docs/especificacion.md` | `:=` redefine el nombre (diseño aprobado) |
| B-10 | Baja | completado | (commit B-10/L-09) | `tests/tasks.test.sen`, `tools/test_tasks.py` | tareas aisladas y canales; WebSocket + HTTP simultáneos |
| B-11 | Baja | completado | (commit B-11) | `tools/test_fetch.py` | `header_values` y `cookies` |
| B-12 | Baja | completado | (commit B-12) | `tests/core.test.sen` | profundidad de recursión |
| S-01 | Media | completado | (commit S-01) | `src/pkg.rs` tests | `senion.lock` con commit fijado |
| S-02 | Media | completado | (commit S-02) | `tools/test_install.py`, `tools/test_upgrade.py` | Ed25519 + GPG, `sen verify-release`, `sen upgrade` verifica antes de ejecutar |
| S-03 | Media | aprobado | aprobado 2026-12-15 | `docs/arquitectura.md` | proveedor TLS puro fijado (diseño aprobado) |
| S-04 | Media | completado | (commit B-06/S-04) | `tools/test_http.py` | request smuggling |
| S-05 | Baja | completado | (commit S-05) | `tools/test_http.py` | symlinks en estáticos |
| S-06 | Baja | completado | (commit S-06) | `src/net.rs` | temporales de `http.*` |
| S-07 | Baja | completado | (commit S-07) | `tools/test_fetch.py` | `NO_PROXY=*` |
| S-08 | Baja | completado | (commit S-08/S-09) | `tools/test_fetch.py` | plazo cubre el cuerpo |
| S-09 | Baja | completado | (commit S-08/S-09) | (medido) | cuerpos grandes sin doble copia |
| L-01 | — | completado | (commit L-01) | `tests/core.test.sen` | operadores bit a bit |
| L-02 | — | completado | (commit L-02/CI) | `tests/core.test.sen` | zonas IANA y desplazamientos fijos (`jiff`) |
| L-03 | — | completado | (commit L-03) | `tests/text.test.sen` | espacio `regex` con motor lineal |
| L-04 | — | completado | (commit L-04) | `tests/core.test.sen` | `format` usa la misma conversión que la interpolación |
| L-05 | — | completado | (commit L-05) | `tests/modules.test.sen` | `export` y `use "archivo" as nombre` |
| L-06 | — | completado | (commit L-06) + corrección beta.8 | `tests/core.test.sen` | `f?.(...)` con cortocircuito. **Reabierto**: `m.f?.(1)` con campo/índice ausente ahora compila el destinatario en modo de acceso seguro y devuelve `nil` sin evaluar argumentos |
| L-07 | — | completado | (commit L-07/perf) | `tests/bigint.test.sen` + `tools/bench.py` | enteros arbitrarios con promoción al desbordar; ruta rápida sin `BigInt` |
| L-08 | — | completado | (commit L-08) | `tests/core.test.sen` | `attempt` devuelve `error_info` estructurado |
| L-09 | — | completado | (commit B-10/L-09) | `tests/tasks.test.sen`, `tools/test_tasks.py` | `tasks.spawn`/`join` y canales con copia profunda |
| L-10 | — | completado | (commit L-10) | `tools/test_http.py` | `web.static` con estado en `NativeClosure` |
| L-11 | — | completado | (commit L-11) | `tools/test_http.py` | keep-alive, pipeline y TLS de servidor |
| P-01 | — | completado | beta.5 | `tools/bench.py` | mapa híbrido |
| P-02 | — | completado | (commit P-02/P-03) | `tools/bench.py` | cierres rápidos |
| P-03 | — | completado | beta.8 (mimalloc + ruta rápida) | `tools/bench.py` | **Reabierto** por el usuario: gate real ≤3× CPython 3.13 (no 4×) sobre el binario musl publicado. `for` 10M en función 504,8 ms (1,67×; antes 8,6 s), `while i % 7` 1050,7 ms (1,27×; antes 3,4 s), 500k llamadas 279,0 ms (1,92×), 400k claves 608,8 ms (2,53×). Todas las comparaciones ≤3× |
| F11 | — | completado | beta.8 | `tools/bench.py` | Binario musl estático con `mimalloc` global y `MI_DEFAULT_ARENA_EAGER_COMMIT=0`; 6,31 MiB y RSS de «hola mundo» 2,9 MiB; antes el asignador musl era ~2,6× más lento que glibc en código que reserva |
| HTTP-413 | Menor | completado | beta.8 | `tools/test_http.py` | **Reabierto**: POST de 20 MB (y chunked sobredimensionado) devuelve `413 Payload Too Large` en vez de 400/503 |
| P-04 | — | completado | (commit P-02/P-03) | `tools/bench.py` | gate por perfil |
| D-01 | — | completado | (commit D) + beta.8 | CHANGELOG + PROGRESO.md + docs | **Reabierto**: documentación corregida contra la realidad (TLS/servidor, multipart, 2000 marcos, `for`, sin constantes, escapes, `regex`/`tasks`, compilador de C/`mimalloc`/Zig, versión beta.8) |
| D-02 | — | completado | (commit D) + beta.8 | CHANGELOG + docs/rendimiento.md | **Reabierto**: `rendimiento.md` reescrito con cifras reales (6,31 MiB, gates 3×/8 MiB); CHANGELOG beta.8 honesto; beta.7 no se reescribe |
| D-03 | — | completado | (commit D) | `git log` | commits con saltos reales |
| D-04 | — | completado | (commit B-01) | `tools/test_gc.py` | cierres en nativas cubiertos |
| G-FUZZ | Puerta | completado | (commit G-FUZZ) | `fuzz/` + `tools/fuzz_smoke.py` | cargo-fuzz real: 1.729.144 + 251.175 entradas sin caídas |
| G-UNSAFE | Puerta | completado | (commit G-UNSAFE/CI) | CI `audit` | 0 `unsafe`, cargo-deny sin avisos |
| G-LOCK | Puerta | completado | (commit S-02) | `tools/test_upgrade.py` | releases firmadas y verificadas por instaladores y `sen upgrade` |
| G-ESTAB | Puerta | completado | (commit docs) | `docs/estabilidad.md` | política de estabilidad |
| G-ESPEC | Puerta | completado | (commit docs) | `docs/especificacion.md` + tests | EBNF y semántica; conformidad = tests |
| G-PERF | Puerta | completado | beta.8 | `tools/bench.py` | Gates reales: ≤3× CPython 3.13 en 7 casos (incluidos `for` 10M, `i % 7`, 500k llamadas y 400k claves), RSS y binario ≤8 MiB con TLS; CI musl con Zig 0.17.1 y Python 3.13. «All enforced budgets hold.» |
| G-RELEASE | Puerta | completado | beta.6: `ad1ceed`; beta.7: `59502b9`; beta.8: `505b071` | workflows `Release` 49660565391, 49686687029 y 49800372634 + verificación independiente | beta.8: CI 49799626860 verde; assets 9/9 SHA-256; Ed25519 con OpenSSL y `sen verify-release`; GPG; `install.sh` con firma obligatoria; `sen upgrade`; `test_tasks` con binario publicado; `install.ps1` y zip validados |

## Decisiones de diseño y aprobaciones

Evidencia verificada en `/home/container/.local/share/opencode/opencode.db`, tabla `session_message`, mensaje `msg_27bd5d260001Wy7u6Imr0WdSt9`: `content[2].state.metadata.answers` = `[["Aprobar (Recommended)"], ["Aprobar (Recommended)"], ["Aprobar (Recommended)"], ["Reabrir y cambiar"], ["Aprobar (Recommended)"]]`, en el orden B-05, B-08, B-09, B-10/L-09, S-03. **B-05, B-08, B-09 y S-03 quedaron aprobadas.** **B-10/L-09 no se aprobó como limitación de diseño:** se reabrió y se implementó el espacio `tasks`.

El usuario reabrió además los puntos de `msg_27cb0d074001BsJmoxbZOBl9h9`: B-01 con literales a medias, F11/P-03 (velocidad del musl publicado y gate de 3×), documentación falsa/desactualizada (incluida la supuesta aprobación), POST de 20 MB que devolvía 400 en vez de 413 y `m.f?.(1)` con clave ausente. Confirmó que `:=` redefine en silencio por decisión aprobada (B-09).

**Decisiones de diseño aprobadas:**

- **B-05** (`for` por iteración, `while` compartido): es la semántica de Python y está descrita en [`especificacion.md`](especificacion.md). Unificar `while` rompería programas existentes. Se mantiene y se documenta.
- **B-08** (escapes desconocidos literales): conservar `\q` tal cual evita romper rutas de Windows (`C:\ruta`). Se mantiene; los escapes conocidos están documentados en [`lenguaje.md`](lenguaje.md).
- **B-09** (`x := x` redefine): `:=` define o reemplaza un nombre. Un error rompería patrones válidos como `when c then x := 1 otherwise x := 2 end`. Se documenta en [`especificacion.md`](especificacion.md).
- **S-03** (proveedor TLS): `rustls` con `rustls-rustcrypto` puro evita C/`ring` y permite compilar sin toolchain de C; se fija la versión. Riesgo aceptado y documentado mientras el proyecto esté en beta.

**Decisión reabierta e implementada:**

- **B-10 / L-09:** en lugar de aceptar E/S bloqueante sin concurrencia, `tasks.spawn` ejecuta archivos en VMs aisladas con hilos propios y los canales `tasks.*` copian datos entre ellas. No hay memoria compartida. La reproducción de WebSocket + HTTP simultáneos está en `tools/test_tasks.py`.

**Implementaciones relacionadas:**

- **S-02 / G-LOCK:** resuelto con Ed25519 (`SHA256SUMS.ed25519`, clave embebida en `sen` e instaladores) y firma GPG adicional (`SHA256SUMS.asc`). `sen upgrade` verifica firma y hash del instalador antes de ejecutarlo. Pruebas: `tools/test_install.py`, `tools/test_upgrade.py`.
- **L-02, L-03, L-04, L-06, L-07, L-08, L-10, L-11:** funcionalidad nueva (fechas con zona, regex, `format`, llamada opcional, enteros grandes, errores estructurados, estáticos componibles, keep-alive/TLS de servidor).
- **L-05 (módulos con espacios de nombres):** cambio de lenguaje grande; `use` es inclusión textual.
- **G-FUZZ:** completado con `cargo-fuzz`; `tools/fuzz_smoke.py` sigue en CI. Campaña: 1.729.144 entradas en `fuzz_compile` y 251.175 en `fuzz_run` sin caídas. Hallazgos corregidos: pila por defecto en recursión profunda (objetivo con profundidad limitada) y operaciones BigInt sin cota (límite de 1.000.000 de bits, literales de 10.000 dígitos y exponente acotado).

## Registro

- (fecha) Arranque: creado este archivo con las instrucciones permanentes.
- B-01: reproducido `map(range(1000), i -> make_adder(i))` → `undefined name n`. Causa: el colector corría dentro de nativas (`map`/`filter`/`reduce`) que retenían el resultado en locales Rust invisibles a las raíces. Arreglo: `native_depth` suspende el colector y la liberación de ámbitos mientras hay una nativa activa; se eliminó `release_scope` (recorría todo el global por marco: coste cuadrático e incompleto) y la recolección es periódica. Prueba: `tools/test_gc.py` (1000/5000/20000, `map`/`filter`/`reduce`/`sort_by`/listas/mapas/argumentos). Efecto lateral: 200k cierres transitorios bajan de ~1,8 s a ~0,85 s y siguen en ~2 MB.
- B-02: el handler estático devolvía el texto `not found` (200). Ahora 404. Prueba en `tools/test_http.py` con petición cruda `GET /../secret.txt`.
- S-05: el servidor estático seguía symlinks fuera de la raíz. Ahora canonicaliza y exige el prefijo de la raíz. Prueba con symlink en `tools/test_http.py`.
- B-06/S-04: reglas de framing (Content-Length inválido/duplicado, CL+TE, TE no chunked) → 400. Pruebas crudas en `tools/test_http.py`.
- B-03: `Transfer-Encoding: chunked` de entrada ahora se decodifica (antes llegaba vacío sin error). Prueba cruda en `tools/test_http.py`.
- B-07: el `request target` en forma absoluta (`GET http://host/path`) ya se reduce a la ruta. Prueba cruda en `tools/test_http.py`.
- B-04: el lexer ignora un BOM UTF-8 inicial. Test Rust `ignores_a_leading_utf8_bom`.
- S-07: `NO_PROXY=*` desactiva el proxy en `fetch`. Prueba en `tools/test_fetch.py` (proxy roto + `NO_PROXY=*`).
- B-12: límite de recursión de 700 a 2000; error limpio por encima. Prueba en `tests/core.test.sen`.
- S-08/S-09: el plazo de `fetch` cubre el cuerpo (lectura por bloques con comprobación) y los cuerpos >8 MiB ya no duplican memoria en `body`.
- D-01/D-02/D-04: `docs/PROGRESO.md` pasa a ser la lista viva de abiertos; el CHANGELOG ya no oculta B-01 y `tools/test_gc.py` cubre los cierres dentro de nativas. D-03: todos los commits a partir de B-01 usan `git commit -F` con saltos reales.
- P-02/P-03: raíces completas del colector (todos los marcos activos) + umbral 4096. 200k cierres ~0,54 s (antes ~1,8 s), 200k contextos ~0,7 s (antes ~2,1 s); bucle en función 3,10× CPython en CI (gate 4×) y ~1,9× local tras fusionar las operaciones y asignaciones entre variables. Perfil y gate en `tools/bench.py`.
- S-06: los temporales de `http.*` van en un directorio 0700 que se borra al terminar. Test Rust `http_temp_dir_is_private`.
- L-01: operadores bit a bit `| ^ & << >> ~` y sus asignaciones compuestas, con precedencia de Python. Prueba en `tests/core.test.sen`.
- G-UNSAFE: job `audit` en CI (0 `unsafe` en `src/`, `cargo deny check advisories bans sources` con `deny.toml`). Dependencias ajustadas para dejar los avisos a cero: `jiff` sustituye a `chrono`/`chrono-tz`, `url` 2.5.9, `rustls` 0.23.49 y sin `rustls-pemfile`.
- G-FUZZ/G-ESTAB/G-ESPEC: `tools/fuzz_smoke.py` (300 entradas aleatorias sin pánico ni caída) en CI; `docs/estabilidad.md` y `docs/especificacion.md` (EBNF + semántica).
- B-11: `fetch` devuelve `header_values` y `cookies`; un `Set-Cookie` repetido ya no se colapsa. Prueba en `tools/test_fetch.py`.
- S-01: `senion.lock` fija el commit de cada dependencia; `sen add --update` re-pincha y `sen install` verifica. Pruebas Rust de pin, referencia movida y pin incorrecto.
- S-02: releases firmadas con Ed25519 (`SHA256SUMS.ed25519`) y GPG (`SHA256SUMS.asc`); la clave pública va embebida en `sen`, `install.sh` e `install.ps1`. `sen verify-release` comprueba la firma; `sen upgrade` verifica firma y hash de `install.sh`/`install.ps1` antes de ejecutarlo. Pruebas: `tools/test_install.py` (instalación firmada, hash falso, firma falsa, firma ausente) y `tools/test_upgrade.py` (upgrade firmado, firma falsa, instalador manipulado).
- L-06: `f?.(...)` llama solo si `f` no es `nil`; si lo es, devuelve `nil` sin evaluar los argumentos. Prueba en `tests/core.test.sen`.
- L-04: `format` (y `text.format`) rellena `{}`, `{0}` y `{nombre}` con `Value::to_text`, exactamente la misma conversión que la interpolación. Prueba en `tests/core.test.sen`.
- L-08: `attempt` añade `error_info` con `kind`, `message`, `file`, `line` y `trace` estructurados, sin romper `error` textual. También se corrigió `return a op b`, que devolvía el error sin posición ni traza. Prueba en `tests/core.test.sen`.
- L-03: nuevo espacio `regex` (`is_match`, `find`, `find_all`, `captures`, `replace`, `replace_first`, `split`) con el crate `regex` (tiempo lineal, sin backtracking). Pruebas en `tests/text.test.sen`.
- L-10: nuevo `Value::NativeClosure` (función nativa con estado capturado) y `web.static(raíz)`, que devuelve un handler de estáticos componible con rutas API. `web.serve_static` ya no guarda la raíz en variables globales `%static`. Prueba en `tools/test_http.py`.
- L-07: `Value::BigInt` (`num-bigint`) con promoción automática al desbordar i64; literales, aritmética, bits, comparaciones, `json`, `int()`, `float()`, `math.abs/pow/factorial` y `lists.sum` conservan la precisión. Los valores que caben siguen siendo `Int(i64)`. Pruebas en `tests/bigint.test.sen` y `tests/core.test.sen`. La ruta rápida usa `checked_add/sub/mul/neg/abs` y solo construye `BigInt` al desbordar: el bench de bucle en función pasó de 4,00× CPython en CI (pre-fix, límite 4×) a 3,10× en CI y ~1,9× en la medición local con CPython 3.13, tras fusionar las operaciones y asignaciones entre variables en `GetBinaryVar`/`SetBinaryVar`.
- G-FUZZ: objetivos `fuzz_compile` y `fuzz_run` con corpus semilla versionado. Se añadieron `Vm::set_step_limit` y `Vm::clear_globals` para anfitriones con código no confiable y VMs en bucle. Pruebas de regresión de los límites BigInt en `tests/bigint.test.sen`.
- L-05: `export fn`/`export x := ...` y `use "archivo" as nombre`: el módulo se evalúa en un ámbito aislado y devuelve un mapa con sus exportaciones (o los nombres públicos si no hay `export`). `use` simple conserva la inclusión textual. Pruebas en `tests/modules.test.sen`.
- L-11: `web.serve` mantiene conexiones HTTP/1.1 (keep-alive y pipeline), respeta HTTP/1.0 y acepta `tls: {cert, key}` para HTTPS. Los workers escriben las respuestas (solo bytes cruzan hilos), así un cliente lento no bloquea la VM. Pruebas de keep-alive, pipeline, HTTP/1.0 y TLS en `tools/test_http.py`.
- CI: `tools/test_install.py` borraba `SHA256SUMS.ed25519` aunque no hubiera clave de firma; ahora usa `unlink(missing_ok=True)` y el caso de firma ausente se prueba igual. Reproducido sin `SENION_TEST_SIGNING_KEY` y verificado con y sin clave.
- G-UNSAFE: `cargo-deny` fallaba por `chrono`/`chrono-tz` (RUSTSEC-2026-0543/0555), `url` 2.5.7 (RUSTSEC-2026-0592) y `rustls` 0.23.35 (RUSTSEC-2026-0285/0346/0348/0349). Migración a `jiff`, `url` 2.5.9, `rustls` 0.23.49 y `rustls-pki-types` para PEM. `cargo deny check advisories bans sources`: ok.
- L-02: `time.format` y `time.parse` con zonas IANA (`America/New_York`), UTC y desplazamientos fijos (`+02:00`), DST incluido. Pruebas en `tests/core.test.sen`. La implementación usa `jiff` con la base de zonas incluida en el binario (sustituye a `chrono`/`chrono-tz`, que quedaron sin mantenimiento).
- G-RELEASE: tag anotado `v1.0.0-beta.6` sobre `ad1ceed`, publicado por el workflow `Release` 49660565391 (seis builds y `Publish release`, todo verde). Verificación independiente contra la release real: `sha256sum -c SHA256SUMS` (9/9), `openssl pkeyutl -verify` y `sen verify-release` para Ed25519, `gpg --verify` con la clave RSA 4096 `C76E ADD5 BCB9 81C8 FDB7 2356 8313 612A 81A6 B2EC`, `install.sh` con `SENION_REQUIRE_SIGNATURE=1` y `sen upgrade` instalando `sen 1.0.0-beta.6`. `install.ps1` publicado es byte a byte el mismo que pasó el smoke test del job `Build (windows-latest)`; el zip de Windows está íntegro y contiene `sen.exe` (no hay Windows/pwsh en este host para repetir la ejecución).
- Aprobaciones (2026-12-15): el usuario aprobó B-05, B-08, B-09 y S-03. Rechazó mantener B-10/L-09 como limitación de diseño y pidió implementar concurrencia.
- B-10/L-09: nuevo espacio `tasks` con `spawn`, `join`, `alive`, `channel`, `send`, `recv` y `close`. Cada trabajador compila un archivo en una VM nueva con pila de 64 MB; no cruza ningún `Rc` ni cierre. Los canales son colas acotadas con plazos y copia profunda de datos (BigInt y bytes incluidos). Pruebas: `tests/tasks.test.sen` (60 pruebas de lenguaje en total), cuatro pruebas Rust de conversión y sincronización, y `tools/test_tasks.py`, donde un WebSocket en una tarea envía un evento a un handler de `web.serve` en otra.
- G-RELEASE (beta.7): tag anotado `v1.0.0-beta.7` sobre `59502b9`, publicado por el workflow `Release` 49686687029 (seis builds y `Publish release`, todo verde). Verificación independiente: `sha256sum -c SHA256SUMS` (9/9), Ed25519 con OpenSSL y `sen verify-release`, GPG con la misma clave pública documentada, `install.sh` con firma obligatoria y `sen upgrade` instalando `sen 1.0.0-beta.7`. `install.ps1` es idéntico al validado en CI Windows y el zip está íntegro. Además, `tools/test_tasks.py` pasa usando el binario Linux descargado de la release y un canal devuelve `42` en ese binario.
- G-RELEASE (beta.8): primero se corrigió un YAML inválido en `ci.yml` (`run: "$SEN" doctor` con argumentos tras el escalar entrecomillado) en `505b071` para que GitHub Actions parsease el workflow. CI 49799626860 verde en `505b071` (Linux, macOS, Windows, audit y musl con Zig 0.17.1/Python 3.13 y bench). Tag anotado `v1.0.0-beta.8` sobre `505b071`, publicado por el workflow `Release` 49800372634 (seis builds y `Publish release`, todo verde). Verificación independiente contra los assets reales: `sha256sum -c SHA256SUMS` 9/9 (6 binarios, `install.sh`, `install.ps1`, `release-ed25519.pem`); Ed25519 con `openssl pkeyutl -verify` y `sen verify-release`; GPG RSA 4096 `C76E ADD5 BCB9 81C8 FDB7 2356 8313 612A 81A6 B2EC`; `install.sh` con `SENION_REQUIRE_SIGNATURE=1` sirviendo la release publicada instala `sen 1.0.0-beta.8`; `sen upgrade` contra la release publicada imprime `release signature verified` y actualiza a `sen 1.0.0-beta.8`; `tools/test_tasks.py` pasa con el binario Linux publicado; `install.sh` e `install.ps1` son byte a byte idénticos a los del repo; el zip de Windows está íntegro y contiene `sen.exe`; el binario Linux publicado mide 6.614.552 bytes (6,31 MiB).
- B-01 (reapertura, beta.8): reproducido `pair := [make_adder(10), heavy()]` → `undefined name n` con el colector activo y `11` con `SENION_NO_CYCLE_COLLECT=1`; ídem mapa, `return [mk(), heavy()]` y listas anidadas. Causa: los valores en la pila de operandos del llamante no eran raíces. Arreglo: fijar como raíces los valores no inmediatos (`Value::is_immediate`) de la pila mientras corre un cierre en `call_from_stack` y `CallNameBinaryConstArg`; el pin se omite si todos los operandos son inmediatos. Pruebas añadidas en `tools/test_gc.py`; pasan y el colector sigue activo.
- L-06 (reapertura, beta.8): `m.f?.(1)` con `f` ausente fallaba; el destinatario de `OptionalCall` ahora se compila en modo `safe_access` (campo o índice ausente → `nil` sin evaluar argumentos). Pruebas en `tests/core.test.sen`.
- HTTP-413 (beta.8): `POST` de 20 MB devolvía 400; `src/net.rs` distingue el error de cuerpo demasiado grande y responde `413 Payload Too Large` con la frase `Payload Too Large`, tanto por `Content-Length` como por `Transfer-Encoding: chunked` sobredimensionado. Pruebas crudas en `tools/test_http.py`.
- F11/P-03 (beta.8): el binario musl estático usaba el asignador de musl, ~2,6× más lento que glibc en código que reserva. Se añadió `mimalloc = "=0.1.52"` como `#[global_allocator]` con `MI_DEFAULT_ARENA_EAGER_COMMIT=0` en `.cargo/config.toml`, `tools/musl-cc.sh` y `make static`/`dist` con Zig. Optimizaciones: `for` sin cierres con un único ámbito, iterador de rango sin recalcular `len()`, `BindPat`/`define_str` sin asignar, `RuntimeError` boxeado, helpers out-of-line, ruta rápida `i64` para `%` y `//`, pin solo de no inmediatos. Bench final musl beta.8 con CPython 3.13.18: startup 0,9 ms; hello 1,3 ms / 2,9 MiB; fib30 197,4 ms (1,92×); loop10m 868,7 (1,06×); fn_loop 957,4 (1,99×); for10m 504,8 (1,67×); mod10m 1050,7 (1,27×); heap_calls 279,0 (1,92×); 200k maps 42,9 MiB; 200k keys 34,4 MiB; bigmap400k 608,8 (2,53×); 200k closures 91,4 ms / 3,6 MiB (sin colector 18,9 s / 84,1 MiB); binario local 6.615.256 bytes (6,31 MiB; publicado 6.614.552). `tools/bench.py` aplica gates reales a 3× CPython 3.13, RSS y tamaño ≤8 MiB; «All enforced budgets hold.» CI musl instala Zig 0.17.1 y Python 3.13.
- D-01/D-02 (beta.8): documentación reescrita y verificada contra el código: `arquitectura.md` (crates/TLS/servidor/colector/2000 marcos/mimalloc/rendimiento), `rendimiento.md` completo con gates y cifras reales, `despliegue.md`, `instalacion.md`, `biblioteca.md`, `lenguaje.md`, `especificacion.md`, `estabilidad.md`, `README.md`, `docs/README.md`, `docs/cli.md`; versión `1.0.0-beta.8`; comentario de `src/tls.rs` corregido; CHANGELOG beta.8 añadido sin reescribir beta.7.
- Color, registro y sintaxis (beta.9, 2026-12-23): `src/style.rs` centraliza la política ANSI (`SENION_COLOR`, `CLICOLOR_FORCE`, `NO_COLOR`, `CLICOLOR=0`, `TERM=dumb`, TTY por flujo) y la comparten diagnósticos, `color`/`ansi` y `log`. Diagnósticos coloreados en compilación, runtime, carga y servidor conservando texto plano al redirigir. Bibliotecas `log`, `semver`, `fmt` y `stats`; resaltado embebido para nano y Vim/Neovim instalable con `sen syntax install`, con estado en `sen doctor` y limpieza en `sen uninstall`. Pruebas en `tests/{color,log,semver,fmt,stats}.test.sen`, `tools/test_syntax.py` y unitarias; ejemplo `examples/logging.sen`; documentación, CI, `Makefile`, versión `1.0.0-beta.9` y CHANGELOG actualizados.
- G-RELEASE (beta.9, 2026-12-23): commits `43896c7` y `9f29ffd` en `main`; CI 51391020615 verde en `9f29ffd` (Linux, Windows, audit, language musl y macOS tras reintentar los runners de macOS cancelados por capacidad). Tag anotado `v1.0.0-beta.9` sobre `9f29ffd`; workflow `Release` 51395357365 verde tras reintentar los builds de macOS (android, linux x86_64/aarch64, windows, macOS x86_64/aarch64 y `Publish release`). Verificación independiente contra los assets reales: `sha256sum -c SHA256SUMS` 9/9; Ed25519 con `openssl pkeyutl -verify` y `sen verify-release`; GPG RSA 4096 `C76E ADD5 BCB9 81C8 FDB7 2356 8313 612A 81A6 B2EC`; `install.sh`/`install.ps1` y `release-ed25519.pem` idénticos a los del repo; `install.sh` con `SENION_REQUIRE_SIGNATURE=1` contra la release publicada imprime `release signature verified` e instala `sen 1.0.0-beta.9`; `sen upgrade` contra la release publicada también verifica la firma e instala `sen 1.0.0-beta.9`; `tools/test_syntax.py` pasa con el binario Linux publicado; zip de Windows íntegro con `sen.exe`; binario Linux publicado extraído: 6.780.824 bytes (6,47 MiB, bajo el presupuesto de 8 MiB).
- HTTP nativo sin curl (beta.10, 2026-12-23): `src/http_client.rs` es el motor HTTP/1.1 compartido por `http.*`, `fetch.*`, `sen search` y la descarga firmada de `sen upgrade`; `http.*` ya no lanza procesos externos. Soporta métodos estándar y arbitrarios con `request`, JSON/bytes/formularios por método, `post_multipart` con archivos por `path` en streaming sin límite de 64 MB, `download` en streaming (`Content-Length`, `chunked` con trailers), redirecciones `303/307/308`, proxies `http://`/`https://` con `CONNECT` y `NO_PROXY`, autenticación básica desde URL y de proxy, `tls: {ca_cert, client_cert, client_key}` para CA propia/mTLS y timeouts de plazo total. Pruebas: `tools/test_http.py` con `PATH` vacío (sin curl), todos los métodos/tipos de cuerpo, subida/descarga de 3 MB, chunked y HTTPS real con CA propia; `tools/test_fetch.py`; unitarias de `http_client`/`tls`; docs, ejemplo de Telegram, CHANGELOG y versión `1.0.0-beta.10` actualizados. `tools/bench.py` sobre el binario musl: todos los presupuestos se cumplen; binario musl local 6.821.528 bytes, publicado 6.820.824 bytes (6,50 MiB).
- G-RELEASE (beta.10, 2026-12-23): commit `ad0fac4` en `main`; CI 51415455033 verde. Tag anotado `v1.0.0-beta.10` sobre `ad0fac4`; workflow `Release` 51418059570 verde tras reintentar el build `macos-aarch64` cancelado por capacidad (android, linux x86_64/aarch64, windows, macOS x86_64/aarch64 y `Publish release`). Verificación independiente contra los assets reales: `sha256sum -c SHA256SUMS` 9/9; Ed25519 con `openssl pkeyutl -verify` y `sen verify-release`; GPG RSA 4096 `C76E ADD5 BCB9 81C8 FDB7 2356 8313 612A 81A6 B2EC`; `install.sh`/`install.ps1` y `release-ed25519.pem` idénticos a los del repo; `install.sh` con `SENION_REQUIRE_SIGNATURE=1` contra la release publicada imprime `release signature verified` e instala `sen 1.0.0-beta.10`; `sen upgrade` con el binario publicado verifica la firma e instala `sen 1.0.0-beta.10`; `tools/test_http.py`, `tools/test_fetch.py` y `tools/test_syntax.py` pasan con el binario Linux publicado; `sen search` funciona con `PATH` vacío; `sen doctor` muestra `http client native (rustls, no curl)`; zip de Windows íntegro con `sen.exe`.
- Keep-alive, compresión y medición GC (beta.11, 2026-12-23): `src/http_client.rs` usa un pool `thread_local` de conexiones (clave: esquema/host/puerto/proxy/TLS; TTL 30 s; máximo 8, 2 por clave), envía `Connection: keep-alive` y reutiliza HTTP y TLS; las respuestas `Connection: close` o delimitadas por cierre no se guardan; las peticiones idempotentes reintentan una vez si una conexión ociosa está cerrada. Añade `Accept-Encoding: gzip, deflate`, descompresión transparente `gzip`/`x-gzip`/`deflate` con `flate2`/`miniz_oxide` en memoria y `download`, y error ante codificación desconocida. `tools/test_http.py` verifica con servidor persistente 4 peticiones en 1 conexión TCP, `Connection: close`, reintento de conexión ociosa, gzip/deflate + chunked y descarga descomprimida. Medición local HTTPS (50 `GET` con CA propia): beta.10 125,3 ms / 50 conexiones frente a beta.11 56,4 ms / 1 conexión. B-01: la corrección estaba en beta.8 (`268c22c`, `d6ab28d`); medido con el binario publicado beta.10 con `map`/`filter`/`reduce` creando cierres capturados: N=20k 0,54 s/13,6 MiB, N=50k 3,2 s/22,5 MiB, N=100k 12,8 s/40,2 MiB, todo correcto y sin `undefined name`; `tools/test_gc.py` pasa con beta.11. `tools/bench.py` musl: todos los presupuestos se cumplen; binario local 6.905.304 bytes (6,59 MiB).
- G-RELEASE (beta.11, 2026-12-23): commit `1f7bf51` en `main`; CI 51479609904 verde. Tag anotado `v1.0.0-beta.11` sobre `1f7bf51`; workflow `Release` 51480910841 verde tras reintentar `macos-aarch64` cancelado por capacidad. Verificación independiente: `sha256sum -c SHA256SUMS` 9/9; Ed25519 con OpenSSL y `sen verify-release`; GPG RSA 4096 `C76E ADD5 BCB9 81C8 FDB7 2356 8313 612A 81A6 B2EC`; `install.sh`/`install.ps1`/`release-ed25519.pem` idénticos al repo; `install.sh` con `SENION_REQUIRE_SIGNATURE=1` instala `1.0.0-beta.11`; `sen upgrade` con el binario publicado verifica la firma e instala `1.0.0-beta.11`; `tools/test_http.py`, `test_fetch.py` y `test_syntax.py` pasan con el binario Linux publicado; `sen search` funciona con `PATH` vacío; zip de Windows íntegro con `sen.exe`; binario Linux publicado 6.904.536 bytes (6,58 MiB).
