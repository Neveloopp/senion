# Progreso de la auditoría de Senion 1.0.0-beta.7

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
| B-01 | Crítico | completado | (commit B-01) | `tools/test_gc.py`, `tests/cycles.test.sen` | Recolección suspendida mientras hay nativas activas; `release_scope` eliminado (era cuadrático e incompleto); 1000/5000/20000 cierres vivos correctos |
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
| L-06 | — | completado | (commit L-06) | `tests/core.test.sen` | `f?.(...)` con cortocircuito |
| L-07 | — | completado | (commit L-07/perf) | `tests/bigint.test.sen` + `tools/bench.py` | enteros arbitrarios con promoción al desbordar; ruta rápida sin `BigInt` |
| L-08 | — | completado | (commit L-08) | `tests/core.test.sen` | `attempt` devuelve `error_info` estructurado |
| L-09 | — | completado | (commit B-10/L-09) | `tests/tasks.test.sen`, `tools/test_tasks.py` | `tasks.spawn`/`join` y canales con copia profunda |
| L-10 | — | completado | (commit L-10) | `tools/test_http.py` | `web.static` con estado en `NativeClosure` |
| L-11 | — | completado | (commit L-11) | `tools/test_http.py` | keep-alive, pipeline y TLS de servidor |
| P-01 | — | completado | beta.5 | `tools/bench.py` | mapa híbrido |
| P-02 | — | completado | (commit P-02/P-03) | `tools/bench.py` | cierres rápidos |
| P-03 | — | completado | (commit P-02/P-03/perf) | `tools/bench.py` | bucle en función 3,10× CPython en CI (gate 4×; ~1,9× local) |
| P-04 | — | completado | (commit P-02/P-03) | `tools/bench.py` | gate por perfil |
| D-01 | — | completado | (commit D) | CHANGELOG + PROGRESO.md | lista viva de abiertos |
| D-02 | — | completado | (commit D) | CHANGELOG | afirmación corregida |
| D-03 | — | completado | (commit D) | `git log` | commits con saltos reales |
| D-04 | — | completado | (commit B-01) | `tools/test_gc.py` | cierres en nativas cubiertos |
| G-FUZZ | Puerta | completado | (commit G-FUZZ) | `fuzz/` + `tools/fuzz_smoke.py` | cargo-fuzz real: 1.729.144 + 251.175 entradas sin caídas |
| G-UNSAFE | Puerta | completado | (commit G-UNSAFE/CI) | CI `audit` | 0 `unsafe`, cargo-deny sin avisos |
| G-LOCK | Puerta | completado | (commit S-02) | `tools/test_upgrade.py` | releases firmadas y verificadas por instaladores y `sen upgrade` |
| G-ESTAB | Puerta | completado | (commit docs) | `docs/estabilidad.md` | política de estabilidad |
| G-ESPEC | Puerta | completado | (commit docs) | `docs/especificacion.md` + tests | EBNF y semántica; conformidad = tests |
| G-PERF | Puerta | completado | (commit P-02/P-03) | `tools/bench.py` | gate por perfil |
| G-RELEASE | Puerta | completado | beta.6: `ad1ceed`; beta.7: `59502b9` | workflows `Release` 49660565391 y 49686687029 + verificación independiente | ambos tags verificados; beta.7 además ejecuta `test_tasks` desde el binario publicado |

## Decisiones de diseño y aprobaciones

El usuario revisó las decisiones el 2026-12-15. **B-05, B-08, B-09 y S-03 quedaron aprobadas.** **B-10/L-09 no se aprobó como limitación de diseño:** se reabrió y se implementó el espacio `tasks`.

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
