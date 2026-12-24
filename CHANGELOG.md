# Changelog

Todos los cambios relevantes de Senion se documentan aquí. El formato sigue, de forma pragmática, las ideas de [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y el proyecto usa versiones `MAYOR.MENOR.PARCHE`.

## [1.0.0-beta.12] — 2026-12-23

Duodécima beta pública. Corrige el coste cuadrático de B-01 detectado en la revisión de beta.11, añade límites configurables y `throw`, acota el pool globalmente y refuerza la redacción de credenciales y las pruebas de seguridad.

### Corregido

- **B-01 (rendimiento cuadrático con cierres en nativas):** `Vm::register_env` llamaba a `retain` sobre todo el registro de entornos capturados cada vez que crecía más allá de 8192 entradas; si los cierres seguían vivos (por ejemplo `map(range(50), i -> h())` con 3000 cierres dentro de cada `h`), cada registro escaneaba todos los anteriores: O(N²). Ahora la poda usa un umbral que se duplica (`env_registry_next_prune`), por lo que el registro es amortizado O(1) y el colector solo hace un barrido lineal. En la misma máquina, el caso de 150 000 cierres anidados pasa de 9,7 s a 0,12 s (aprox. 81× más rápido) y la carga de `map`/`filter`/`reduce` con 100 000 cierres pasa de 12,8 s a 0,18 s (la memoria se mantiene en ~46 MiB). Se añadió el caso con límite de 5 s a `tools/test_gc.py`.
- **`max_body` configurable:** las respuestas en memoria aceptan `{max_body: bytes}` (por defecto 64 MiB); al superar el límite se devuelve `response body is too large` sin seguir acumulando. Aplica también al tamaño descomprimido.
- **Pool global acotado:** además de 8 conexiones por hilo, 2 por clave y 30 s de inactividad, hay un máximo de 32 conexiones ociosas en total entre todos los hilos (`tasks.*` incluidos); los hilos que salen liberan sus cupos.
- **Redacción de credenciales:** `usuario:clave@host` se redacta como `***@host` en `url`, errores y respuestas; los errores de proxy también ocultan userinfo. Las redirecciones a `usuario:clave@host` se tratan igual y se eliminan de la URL final.
- **Pruebas de seguridad:** mTLS con dos certificados de cliente en el mismo origen (dos conexiones separadas y cada uno recibe su identidad), cambio de esquema `https`→`http` como otro origen, y comprobación de que las credenciales no aparecen en errores ni en `url`.
- **`throw: true`:** opción booleana para que los fallos de transporte de `http.*`/`fetch.*` (y `download`) lancen una excepción capturable con `attempt` en lugar de devolver `{status: 0, ok: false, error}`. Las funciones `*_json` mantienen su comportamiento de lanzar siempre.
- **Documentación:** biblioteca, arquitectura, pruebas y README reflejan `max_body`, `throw`, tope global del pool, redacción de credenciales, compresión no solicitada y la advertencia sobre rutas de `tls.*`.

### Cambiado

- Versión `1.0.0-beta.12` en `Cargo.toml`, `Cargo.lock`, `fuzz/Cargo.lock`, README y documentación.
- `tools/test_http.py` cubre `max_body`, `throw`, redacción de credenciales y mTLS con dos certificados.

## [1.0.0-beta.11] — 2026-12-23

Undécima beta pública. Mejora la latencia del cliente HTTP con keep-alive real y añade compresión transparente; se reverifica el colector de ciclos con el binario nuevo.

### Añadido

- **Keep-alive y pool de conexiones:** `http.*` y `fetch.*` envían `Connection: keep-alive` y reutilizan conexiones HTTP y TLS (también a través de proxy) desde un pool por hilo: máximo 8 conexiones, hasta 2 por clave (esquema, host, puerto, proxy y configuración TLS) y 30 s de inactividad. Un `getUpdates` seguido de `sendMessage` al mismo origen ya no repite DNS, TCP ni handshake TLS. Las respuestas `Connection: close`, `HTTP/1.0` sin keep-alive y las delimitadas por cierre no vuelven al pool. Si una conexión ociosa falla al reutilizarse, las peticiones idempotentes se reintentan una vez con conexión nueva.
- **Compresión HTTP:** negociación automática con `Accept-Encoding: gzip, deflate` (sobrescribible con cabecera propia, p. ej. `identity`), descompresión transparente de `gzip`/`x-gzip` y `deflate` en respuestas en memoria y en `download` en streaming. Las cabeceras `Content-Encoding` se conservan; `body` y `body_bytes` contienen el cuerpo ya descomprimido. Añadida la dependencia `flate2` (backend Rust puro `miniz_oxide`).
- **Pruebas HTTP:** `tools/test_http.py` comprueba con un servidor persistente que 4 peticiones seguidas (incluyendo `http` y `fetch`) usan una sola conexión TCP, que `Connection: close` fuerza otra, que una conexión cerrada sin avisar se reintenta para un `GET`, la compresión gzip/deflate con y sin chunked y la descarga descomprimida en streaming.

### Verificado

- **Latencia HTTP:** medición local HTTPS con CA propia y 50 `http.get_json` seguidos al mismo origen: beta.10 sin pool 125,3 ms (2,51 ms/petición, 50 conexiones TLS); beta.11 con keep-alive 56,4 ms (1,13 ms/petición, 1 conexión TLS).
- **Colector de ciclos (B-01):** la corrección ya estaba en beta.8 (`268c22c` y `d6ab28d`); beta.9/10 no necesitaban cambios en `vm.rs`/`core.rs`. Medido con el binario publicado de beta.10 con `map`/`filter`/`reduce` creando cierres capturados: N=20 000 (0,54 s, 13,6 MiB RSS), N=50 000 (3,2 s, 22,5 MiB) y N=100 000 (12,8 s, 40,2 MiB), con resultado correcto y sin `undefined name`; `tools/test_gc.py` (1000/5000/20000) pasa con el binario nuevo. El colector no añade coste apreciable frente a `SENION_NO_CYCLE_COLLECT=1`.

### Cambiado

- Versión `1.0.0-beta.11` en `Cargo.toml`, `Cargo.lock`, `fuzz/Cargo.lock`, README y documentación.
- Documentación de keep-alive, compresión y pool de conexiones en biblioteca, arquitectura, pruebas y README.

## [1.0.0-beta.10] — 2026-12-23

Décima beta pública. `http.*` deja de depender de `curl` y pasa a usar un cliente HTTP/1.1 nativo compartido con `fetch.*`; la CLI (`sen search`, `sen upgrade`) también usa ese cliente.

### Añadido

- **Motor HTTP nativo (`src/http_client.rs`):** sockets TCP propios y TLS con `rustls`/RustCrypto, sin procesos externos ni archivos temporales con credenciales. Soporta `http://` y `https://`; métodos `GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `HEAD`, `OPTIONS` y métodos arbitrarios con `request`; redirecciones (`303` y `301/302` sobre `POST` pasan a `GET`; `307/308` conservan método y cuerpo; credenciales eliminadas al cambiar de origen); `Content-Length` y `Transfer-Encoding: chunked` con extensiones y trailers; respuestas `1xx` intermedias; autenticación básica desde `usuario:clave@host`; proxies `http://` y `https://` (forma absoluta y túnel `CONNECT`) con `Proxy-Authorization`; `NO_PROXY` con dominios, puertos, sufijos y `*`.
- **TLS configurable:** `tls: {ca_cert, client_cert, client_key}` para CA propia y autenticación mutua (mTLS) en `http.*` y `fetch.*`.
- **Tipos de solicitud completos en ambas APIs:** `request` con `body`, `get`, `post`, `put`, `patch`, `delete`, `head`, `options`, `get_json`, `post_json`, `put_json`, `patch_json`, `delete_json`, `get_bytes`, `post_bytes`, `put_bytes`, `patch_bytes`, `post_form`, `post_multipart` y `download`.
- **Multipart en streaming:** `post_multipart` acepta `data` en memoria o `path` y envía archivos por bloques sin cargarlos en la VM; `Content-Length` se calcula a partir del tamaño en disco y se eliminó el límite rígido de 64 MB.
- **Descargas en streaming:** `download` escribe respuestas `Content-Length`, `chunked` o hasta cierre directamente al archivo, sigue redirecciones y borra el archivo parcial si falla. `fetch.download` y `fetch.post_multipart` quedan disponibles con la misma API que `http.*`.
- **CLI sin `curl`:** `sen search` y la descarga firmada de `sen upgrade` usan el cliente nativo; `sen doctor` muestra `http client native (rustls, no curl)` y ya no pide instalar `curl`.
- **Pruebas:** `tools/test_http.py` ejecuta el cliente con `PATH` vacío y cubre todos los métodos y tipos de cuerpo, formularios, JSON, bytes, redirección `303/307`, autenticación básica, `query`, CA propia/TLS real, respuesta `chunked` con trailer, subida multipart de 3 MB desde archivo y descarga de 3 MB, además de mantener las pruebas de servidor. Pruebas unitarias nuevas en `src/http_client.rs`.

### Cambiado

- `http.*` mantiene la forma compatible `{status, ok, body, headers}` (con `error` en fallos de transporte); `fetch.*` conserva además `url`, `body_bytes`, `header_values` y `cookies`.
- `timeout` es ahora un plazo total para ambos espacios (30 s por defecto, admite decimales) y `body` acepta texto o bytes.
- Documentación actualizada: biblioteca, CLI, arquitectura, despliegue, instalación, paquetes, pruebas, README y ejemplos; ya no indican que `http.*` requiera `curl`.
- Versión `1.0.0-beta.10` en `Cargo.toml`, `Cargo.lock`, `fuzz/Cargo.lock`, README y documentación.

## [1.0.0-beta.9] — 2026-12-23

Novena beta pública. Añade salida con color, bibliotecas nativas de registro y utilidades, diagnósticos coloreados y resaltado de sintaxis para nano y Vim/Neovim.

### Añadido

- **Biblioteca `color` (alias `ansi`):** `enabled`/`is_tty`, `stderr_enabled`, `style`/`paint`/`apply` con atributos, colores con nombre, `bright_*`, fondos, `#rrggbb`, `rgb(...)` e índices 256; atajos por color y atributo; `rgb`; `strip`/`plain` y `width`.
- **Biblioteca `log`:** niveles `trace`, `debug`, `info`, `warn`, `error` y `fatal` con umbral por VM (`set_level`, `level`, `enabled`, `levels`); escritura a stderr con marca de tiempo UTC, etiqueta de nivel coloreada, campos `clave=valor` opcionales y `log.format` determinista. Opciones `{time, color}` y alias `log.log`/`log.emit` y `warn`/`warning`.
- **Biblioteca `semver`:** `parse`, `valid`, `compare`, `satisfies`, `sort` y `bump` con SemVer 2.0, prereleases, `^`, `~`, `~>`, comodines, rangos con guion, `||` y comparadores múltiples.
- **Biblioteca `fmt`:** `bytes` (binario/decimal), `duration`, `number`, `ordinal`, `plural` y `percent`.
- **Biblioteca `stats`:** `mean`/`average`, `median`, `variance` (poblacional o muestral), `stddev`, `percentile` con interpolación, `range` y `summary`.
- **Estilo ANSI compartido (`src/style.rs`):** resolución por flujo con `SENION_COLOR=always|never|auto`, `CLICOLOR_FORCE`, `NO_COLOR`, `CLICOLOR=0`, `TERM=dumb` y detección de TTY. Los diagnósticos de compilación, runtime y carga se colorean en stderr solo cuando corresponde, y quedan planos al redirigir.
- **Resaltado de sintaxis:** archivos embebidos para GNU nano (`syntax/nano/senion.nanorc`) y Vim/Neovim (`syntax/vim/`), con `sen syntax install [nano|vim|all]`, `status`, `show` y `uninstall`. La instalación es idempotente y preserva el resto de la configuración; `sen doctor` informa del estado y `sen uninstall` limpia lo instalado.
- Pruebas: `tests/color.test.sen`, `tests/log.test.sen`, `tests/semver.test.sen`, `tests/fmt.test.sen`, `tests/stats.test.sen`, pruebas unitarias de `style`, `syntax`, `logging`, `semver`, `fmt`, `stats` y diagnósticos, y `tools/test_syntax.py` (instalación aislada, idempotencia, desinstalación y color forzado/desactivado). Nuevo ejemplo `examples/logging.sen`.

### Cambiado

- Versión `1.0.0-beta.9` en `Cargo.toml`, `Cargo.lock`, `fuzz/Cargo.lock`, README y documentación.
- Documentación de las nuevas bibliotecas, del comando `sen syntax`, de las variables de color y del resaltado de sintaxis; `Makefile dist` incluye `syntax/` y la CI ejecuta `tools/test_syntax.py`.

## [1.0.0-beta.8] — 2026-12-16

Octava beta pública. Corrige los puntos que el usuario reabrió tras beta.7: literales a medio construir en el colector, rendimiento del binario musl publicado, errores 413, `m.f?.(1)` y documentación desactualizada.

### Corregido

- **B-01 (literales):** los valores no inmediatos de la pila del llamante se fijan como raíces del colector mientras corre un cierre (y en `call_from_stack`/`CallNameBinaryConstArg`), de modo que `[make_adder(10), heavy()]`, `{a: make_adder(10), b: heavy()}`, `return [mk(), heavy()]` y listas anidadas ya no pierden el cierre con `undefined name`. Antes fallaba y con `SENION_NO_CYCLE_COLLECT=1` daba 11; ahora pasa también con el colector activo. Pruebas ampliadas en `tools/test_gc.py`.
- **HTTP 413:** un cuerpo que supera `max_body` (por `Content-Length` o por `Transfer-Encoding: chunked`) responde `413 Payload Too Large`; antes se mezclaba con `503`. Pruebas con `Content-Length: 20971520` y chunked sobredimensionado en `tools/test_http.py`.
- **L-06 (`m.f?.(1)`):** el destinatario de una llamada opcional se compila en modo de acceso seguro: campo o índice ausente devuelve `nil` y no evalúa los argumentos. Pruebas de campo/índice ausentes y argumentos no evaluados en `tests/core.test.sen`.
- **Documentación (D-01, D-02):** se corrigieron afirmaciones falsas o desactualizadas sobre motor sin C, crates cero, TLS de servidor inexistente, multipart no soportado, límite de 700 marcos, versión beta.1/beta.7 y cifras de rendimiento; la documentación describe ahora la semántica real (`for` con ámbito propio, sin constantes, escapes desconocidos, 2000 marcos, colector cada 4096 unidades).

### Rendimiento (F11 / P-03)

- El binario musl estático publicado usa **`mimalloc`** como asignador global, compilado con `MI_DEFAULT_ARENA_EAGER_COMMIT=0`; antes el asignador de musl hacía ~2,6× más lento el código que reserva memoria respecto a glibc.
- Bucle `for` de 10M dentro de una función: **504,8 ms** (antes 8,6 s); `while` con `i % 7`: **1050,7 ms** con ruta rápida `i64` para `%` y `//`; 500.000 llamadas con reserva: 279,0 ms; 400.000 claves en un mapa: 608,8 ms.
- Un `for` sin cierres usa un único ámbito en lugar de crear un entorno por iteración; el iterador de rangos ya no recalcula `len()` en cada paso; `BindPat`/`define_str` evitan asignaciones; `RuntimeError` va boxeado para no copiar payloads grandes en cada operación; el pin de raíces solo pinea valores no inmediatos.
- `tools/bench.py` aplica gates reales: tiempos **≤3× CPython 3.13** (no 4×), «hola mundo» ≤6 MiB RSS, 200k mapas ≤80 MiB, 200k claves ≤64 MiB, 200k cierres ≤32 MiB y binario ≤8 MiB con TLS. El binario musl mide **6,31 MiB**.
- La CI compila el musl con Zig 0.17.1 y mide con Python 3.13; la release usa el mismo procedimiento.

### Cambiado

- Versión `1.0.0-beta.8` en `Cargo.toml`, `Cargo.lock`, `fuzz/Cargo.lock`, README y documentación. Requisitos de compilación documentados: compilador de C (por `mimalloc`) y `ZIG=... make static` para musl.
- `tools/musl-cc.sh` y objetivos `Makefile static`/`dist` para compilar el binario musl con Zig; workflows `ci.yml` y `release.yml` actualizados.

## [1.0.0-beta.7] — 2026-12-15

### Añadido

- **B-10/L-09:** espacio `tasks` con `spawn`, `join`, `alive`, `channel`, `send`, `recv` y `close`. Cada tarea ejecuta un archivo `.sen` en un hilo con una VM aislada; los canales acotados copian datos (incluidos BigInt y bytes), con plazos y cierre, sin compartir memoria. Un WebSocket y `web.serve` pueden avanzar simultáneamente.
- `tools/test_tasks.py`: prueba de integración de WebSocket + HTTP en tareas distintas; `tests/tasks.test.sen` cubre canales, límites, cierre y errores del trabajador.

### Cambiado

- La limitación de una única VM bloqueante queda revertida tras la revisión del usuario. Cada VM sigue siendo de un solo hilo, pero el proceso puede tener varias VMs aisladas que se comunican por copias de datos.

## [1.0.0-beta.6] — 2026-12-15

Sección C incluida. **No es estable** mientras queden hallazgos abiertos (ver [`docs/PROGRESO.md`](PROGRESO.md)).

### Añadido

- **S-01:** `senion.lock` fija el commit exacto de cada dependencia; `sen install` falla si la referencia se movió o si `sen_modules/` está en otro commit. `sen add --update` acepta el cambio y reescribe el lockfile.
- **S-02:** las releases se firman con Ed25519 (`SHA256SUMS.ed25519`) y GPG (`SHA256SUMS.asc`); `sen verify-release` valida la firma y `sen upgrade` verifica el instalador (firma y SHA-256) antes de ejecutarlo. `SENION_REQUIRE_SIGNATURE=1` hace obligatoria la verificación en los instaladores.
- Operadores bit a bit `|`, `^`, `&`, `<<`, `>>`, `~` y sus asignaciones compuestas, con precedencia de Python.
- **L-06:** llamada opcional `f?.(...)`: si el destinatario es `nil` devuelve `nil` y no evalúa los argumentos.
- **L-04:** `format`/`text.format` con `{}`, `{0}` y `{nombre}`, usando la misma conversión que la interpolación.
- **L-08:** `attempt` devuelve `error_info` estructurado (`kind`, `message`, `file`, `line`, `trace`); los errores de `return a op b` conservan posición y traza.
- **L-03:** espacio `regex` con coincidencias, capturas con nombre, reemplazos y división; motor de tiempo lineal del crate `regex`.
- **L-10:** `web.static(raíz)` devuelve un handler de estáticos componible con otras rutas; las funciones nativas pueden capturar estado (`NativeClosure`).
- **L-07:** enteros de precisión arbitraria con promoción automática al desbordar `i64`; los literales, la aritmética, los operadores bit a bit y JSON conservan todos los dígitos. Límites controlados: 10.000 dígitos por literal, 1.000.000 de bits por resultado y exponente máximo 1.000.000. La aritmética que cabe en `i64` usa la ruta rápida (`checked_add/sub/mul`) y solo crea un `BigInt` al desbordar.
- **L-05:** módulos con espacio de nombres: `export` y `use "archivo" as nombre` devuelven un mapa aislado con las exportaciones.
- **L-11:** `web.serve` soporta keep-alive (incluido pipeline), HTTP/1.0 y HTTPS con `tls: {cert, key}`.
- **L-02:** `time.format` y `time.parse` con patrones `strftime`, zonas IANA, UTC y desplazamientos fijos; cambios de horario (DST) comprobados.
- `tools/test_gc.py`: estrés del colector con 1000/5000/20000 cierres vivos.
- `tools/fuzz_smoke.py`: 300 entradas pseudoaleatorias a `sen check` sin pánico ni caída, en CI.
- **G-FUZZ:** objetivos `cargo-fuzz` `fuzz_compile` (lexer, parser, módulos y compilador) y `fuzz_run` (bytecode con presupuesto de instrucciones), con corpus semilla versionado. Campaña: 1.729.144 y 251.175 entradas sin caídas.
- `Vm::set_step_limit` y `Vm::clear_globals` para anfitriones que ejecutan código no confiable o crean VMs en bucle.
- Job `audit` con `cargo deny` y comprobación de que no hay `unsafe` en `src/`.
- [`docs/estabilidad.md`](estabilidad.md) y [`docs/especificacion.md`](especificacion.md).

### Corregido

- **B-01 (crítico):** el colector de ciclos corría dentro de funciones nativas (`map`, `filter`, `reduce`, `sort_by`) que retienen el resultado en locales de Rust invisibles a las raíces, y vaciaba ámbitos de cierres vivos (`undefined name`). Ahora la recolección y la liberación de ámbitos se suspenden mientras hay una nativa activa (`native_depth`). Se eliminó `release_scope`, que recorría todo el entorno global por cada marco (coste cuadrático e incompleto). Prueba: `tools/test_gc.py` (1000/5000/20000 cierres vivos en `map`, `filter`, `reduce`, `sort_by`, listas, mapas y argumentos).
- **B-02:** el servidor estático devolvía el texto `not found` como 200 al bloquear un recorrido de ruta; ahora responde 404.
- **B-03:** las peticiones `Transfer-Encoding: chunked` llegaban con el cuerpo vacío y sin error; ahora se decodifican.
- **B-04:** un archivo con BOM UTF-8 (Notepad) fallaba con `unexpected character`; el lexer lo ignora.
- **B-06 / S-04:** `Content-Length` inválido o duplicado, y `Content-Length` junto con `Transfer-Encoding`, ahora responden 400 (antes se elegía el último o el primero: riesgo de request smuggling).
- **B-07:** el target en forma absoluta (`GET http://host/path`) llegaba entero a `req.path`; ahora se reduce a la ruta.
- **B-12:** el límite de recursión sube de 700 a 2000 niveles, con el mismo error limpio.
- **S-05:** `web.serve_static` ya no sirve archivos alcanzados por symlinks fuera de la raíz.
- **S-07:** `NO_PROXY=*` desactiva el proxy en `fetch`.
- **S-08:** el plazo de `fetch` ahora cubre también la lectura del cuerpo (un servidor que gotea bytes ya no mantiene la petición viva).
- **B-11:** `fetch` conserva las cabeceras repetidas en `header_values` y `cookies` (antes dos `Set-Cookie` se colapsaban en la última).
- **S-09:** las respuestas de `fetch` mayores de 8 MiB ya no duplican el pico de memoria en `body`.

### Seguridad

- `cargo deny` queda limpio: `chrono`/`chrono-tz`, sin mantenimiento, se sustituyen por `jiff` (mismas zonas IANA y reglas de DST); `url` sube a 2.5.9 (RUSTSEC-2026-0592), `rustls` a 0.23.49 y `rustls-pemfile` se elimina en favor de `rustls-pki-types`.
- `tools/test_install.py` ya no falla cuando la CI no configura una clave de firma: el caso de firma ausente se prueba sin borrar un archivo inexistente.

### Cambiado

- `time.format` y `time.parse` usan `jiff` con la base de zonas incluida en el binario; el comportamiento (zonas IANA, offsets, DST) no cambia.
- El código con muchos cierres es ~2× más rápido (200.000 cierres transitorios: de ~1,8 s a ~0,85 s) y sigue liberando memoria (~2 MB).
- La aritmética entera normal vuelve a ser una operación nativa de `i64`: el camino rápido no asigna `BigInt` y solo promociona al desbordar. Además, las operaciones y asignaciones compuestas entre dos variables se ejecutan en un solo opcode con cachés en línea (`GetBinaryVar`/`SetBinaryVar`); el bucle en función queda en ~1,9× CPython en la medición local y 3,10× en CI (gate de CI: 4×).
- Los commits y las notas de release usan saltos de línea reales (D-03).

### Documentación

- [`docs/PROGRESO.md`](PROGRESO.md) es la lista viva y honesta de hallazgos abiertos, con su estado y evidencia (D-01, D-02).

## [1.0.0-beta.5] — 2026-12-13

Quinta beta pública. Corrige un fallo del colector de ciclos, acelera mapas grandes y variables globales, y endurece `fetch`. Sigue sin declararse estable.

### Corregido

- **Colector de ciclos:** un ámbito que seguía vivo en la pila del llamante podía vaciarse y producir `undefined name` (por ejemplo, un cierre guardado en un contenedor que el llamante sigue usando). Los argumentos de los marcos con cierres se fijan como raíces del marcado, lo que cierra el único hueco que dejaban las pilas de operandos. Añadida `tests/cycles.test.sen`.
- `fetch`: ya no reenvía `authorization`, `cookie` ni `proxy-authorization` cuando una redirección cambia de origen.
- `fetch`: rechaza nombres y valores de cabecera con CR/LF o controles, y métodos de petición inválidos, antes de abrir el socket.

### Añadido

- `fetch`: `timeout` es ahora un **plazo total** que cubre conexión, lectura, escritura y redirecciones.
- `fetch`: soporte de proxy con la opción `proxy` o las variables `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY` y `NO_PROXY`; forma absoluta para `http` y túnel `CONNECT` para `https`.
- `tools/test_fetch.py`: regresión de credenciales, CR/LF y proxy, integrada en Makefile y CI.
- `tools/bench.py`: benchmarks de 200.000 claves en un solo mapa, 200.000 cierres transitorios y lectura de local frente a global, con presupuestos de memoria.
- `SENION_NO_CYCLE_COLLECT=1` desactiva el colector para medir su coste (y como escape).
- Release `v1.0.0-beta.5` publicada con binarios para Linux, macOS, Windows y Termux; `sen upgrade` y `sen uninstall` verificados contra ella.

### Cambiado

- **`Map` híbrido:** los mapas pequeños siguen siendo un `Vec` ordenado; a partir de 16 claves pasan a un `BTreeMap`, de modo que insertar 200.000 claves deja de ser cuadrático.
- **Caché de variables:** los accesos a nombres externos (`depth > 0`) recuerdan cuántos enlaces tenía el marco y evitan el recorrido lineal de sombreado mientras no cambien; una global dentro de una función cuesta ya lo mismo que una local.
- El README aclara que el objetivo de velocidad se mide a nivel de script completo, no por operación.

## [1.0.0-beta.4] — 2026-12-13

Cuarta beta pública. Llega la **sección C**: módulos nativos de criptografía, HTTP con TLS y WebSocket, más `use ... as`, y se publica la primera release con `sen upgrade` validado. Senion sigue sin declararse estable; quedan los ciclos formados solo por listas o mapas.

### Añadido

- Espacio `crypto`: `sha1`, `sha256`, `sha512`, `hmac_sha256`, `hmac_sha512`, `base64_encode`, `base64_decode`, `random_bytes` y `constant_time_eq`, con el proveedor puro de RustCrypto.
- Espacio `fetch`: cliente HTTP/1.1 nativo (`request`, `get`, `post`, `put`, `patch`, `delete`, `head`, `get_json`, `post_json`) con TLS `rustls`, raíces `webpki-roots`, redirecciones y cuerpos binarios; no depende de `curl`.
- Espacio `ws`: cliente WebSocket (`connect`, `send`, `send_bytes`, `recv`, `ping`, `close`, `is_open`) sobre TCP o TLS.
- `use nombre as alias` para abreviar espacios integrados; equivale a una asignación global.
- `tools/test_ws.py`: servidor de eco WebSocket en Python y regresión del cliente, integrada en Makefile y CI.
- `tools/test_http.py` cubre también `fetch` contra el servidor local.
- Pruebas `tests/crypto.test.sen` y `tests/nsalias.test.sen`.
- `tools/bench.py` y `make bench`: miden arranque, memoria, `fib(30)`, bucle de 10M, 200.000 mapas y tamaño del binario, con comparación contra CPython.
- Página [`docs/rendimiento.md`](docs/rendimiento.md) con objetivos, método y resultados.
- La CI imprime el tamaño del binario en cada sistema y ejecuta los benchmarks en Linux; las releases publican un `SIZES.txt`.
- `tools/test_install.py` y la variable `SENION_BASE_URL` permiten probar `install.sh` de extremo a extremo (descarga, SHA-256, instalación y `sen uninstall`) contra un servidor local.
- Primera release publicada (`v1.0.0-beta.4`): assets para Linux (x86_64/aarch64), macOS (x86_64/aarch64), Windows y Termux/Android, más `SHA256SUMS`, `SIZES.txt` e instaladores. `sen upgrade` descarga el binario, verifica su SHA-256 y actualiza la instalación; se validó contra la release real.

### Cambiado

- El binario incluye TLS y criptografía sin compilador de C: `rustls` con `rustls-rustcrypto`, `tungstenite`, `sha1`, `sha2`, `hmac`, `base64`, `url`, `getrandom` y `webpki-roots`.
- El servidor HTTP sigue sin TLS; como cliente, `fetch` y `ws` sí lo ofrecen (`https`/`wss`).
- El binario estático pasa de ~1,7 MB a ~3,6 MB; el arranque y la memoria de «hola mundo» se mantienen (≈1,3 ms y ≈1,8 MB).

### Pendiente

- Ciclos formados únicamente por listas o mapas, sin un entorno de cierre que los ancle.
- `export` y espacios de nombres para módulos de archivo (`use ... as` solo abarca nombres globales).
- El camino de descarga de `install.ps1` (Windows) no se probó contra una release real; su instalación local sí se ejecuta en CI.

## [1.0.0-beta.3] — 2026-12-13

Tercera beta pública. **F6 queda cerrado**: Senion ya trabaja con datos binarios, descargas por streaming y `multipart/form-data`. Sigue sin declararse estable: faltan los módulos nativos de la sección C y los ciclos formados solo por listas o mapas.

### Añadido

- Tipo `bytes` inmutable sobre `Rc<[u8]>`, sin aumentar el tamaño de `Value`: construcción con `bytes()`, índices, cortes, iteración, pertenencia, comparación, concatenación y repetición.
- Espacio `bin` con `to_hex`, `from_hex`, `to_text` y `from_text`; cinco pruebas nuevas en `tests/bytes.test.sen`.
- Cliente HTTP binario: `http.get_bytes`, `http.post_bytes`, `http.download` (curl escribe el archivo por bloques) y `http.post_multipart`.
- Peticiones del servidor con `body_bytes`, `form` y `files`; cada archivo incluye `{filename, content_type, size, data}`.
- Respuestas binarias con `web.bytes` o devolviendo directamente `bytes`.
- `tools/test_http.py`: regresión local de extremo a extremo para bytes, descarga, multipart y estáticos, integrada en Makefile y CI.
- Pruebas Rust para multipart mal formado, archivos binarios y normalización de respuestas.

### Cambiado

- `fs.read_bytes` devuelve `bytes` en lugar de una lista de enteros. `fs.write_bytes` sigue aceptando tanto bytes como listas.
- El servidor conserva el cuerpo como `Vec<u8>` y los archivos estáticos ya no pasan por una conversión UTF-8 con pérdida.
- **F6:** resuelto con pruebas unitarias, de lenguaje y HTTP reales sobre loopback.

### Pendiente

- Módulos nativos `sen_fetch`, `sen_ws` y `sen_crypto`, incluido TLS con `rustls` y `webpki-roots`.
- Ciclos formados únicamente por listas o mapas, sin un entorno de cierre que los ancle.
- Probar contra una release real `sen upgrade`, `install.ps1` y el job de Android.

## [1.0.0-beta.2] — 2026-12-12

Segunda beta pública. Sigue sin declararse estable: quedan pendientes **F6** (`bytes`, respuestas binarias, streaming y `multipart/form-data`), los módulos nativos de la sección C y los ciclos formados solo por listas o mapas. Esta entrega se centra en rendimiento, memoria y documentación.

### Añadido

- `SENION_MEMORY_REPORT=1` imprime `peak-rss` al terminar, leído de `VmHWM` en `/proc/self/status`; medir dentro del proceso evita heredar el pico del lanzador.
- Cachés inline por instrucción para lectura, escritura y llamadas, con validación de nombre e índice.
- Superinstrucciones `GetBinaryConst`, `BinaryConst`, `SetBinaryConst`, `CallNameBinaryConstArg`, `ReturnName`, `ReturnConst`, `ReturnBinary` y `ReturnIfBinaryConst`.
- `when` usado como sentencia compila sus ramas en modo sentencia, sin construir y descartar `nil`.
- Pruebas de regresión para el sombreado de la caché de variables y los retornos fusionados.

### Cambiado

- `Value` baja de 32 a 24 bytes: `RangeValue` y `NativeFn` se guardan tras `Rc`.
- Los parámetros se enlazan con `Vars::push`; los marcos sin literales de cierre se reciclan en un pool mediante `finish_fresh_env`.
- Los entornos de `for` y de las ramas solo se registran en el colector cuando un cierre los captura.
- La resolución de variables ocurre en runtime con caché por instrucción. Un enlace local creado después de una lectura cacheada de un entorno externo sigue sombreando al externo.
- La documentación de arquitectura y lenguaje describe el bytecode en memoria, las cachés, el pooling y el colector.
- **F10/F11 (parcial):** se midieron arranque, memoria, `fib(30)`, bucle de 10M y tamaño del binario. Los objetivos se cumplen en Linux x86_64; la comparación automática en CI queda pendiente.

### Rendimiento

Medido el 2026-12-12 en Linux x86_64 (musl, `release`) con el binario de 1.730.824 bytes (~1,7 MB) y CPython 3.13.18 como referencia:

| Prueba | Senion | CPython | Objetivo |
| --- | ---: | ---: | --- |
| Arranque con `echo("hola")` | 1,8 ms (mediana) | — | ≤10 ms |
| `sen --version` | 0,7 ms (mediana) | — | — |
| `fib(30)` | 272,7 ms (mediana) | 117,4 ms | ≤3× (~2,3×) |
| Bucle `while` de 10M | 984,9 ms (mediana) | 815,4 ms | ≤3× (~1,2×) |
| 200.000 mapas de una clave | 44,2 MB RSS | — | ≤80 MB |
| `echo("hola")` | 1,5 MB RSS | — | ≤6 MB |

### Pendiente

- **F6:** tipo `bytes`, respuesta binaria, descarga por streaming y `multipart/form-data`.
- Módulos nativos `sen_fetch`, `sen_ws` y `sen_crypto`, incluido TLS con `rustls` y `webpki-roots`.
- Ciclos formados únicamente por listas o mapas, sin un entorno de cierre que los ancle.
- Probar contra una release real `sen upgrade`, `install.ps1` y el job de Android.

## [1.0.0-beta.1] — 2026-12-11

Primera beta pública del lenguaje y su implementación de referencia. **No es una versión estable**: quedan pendientes el tipo `bytes`, los ciclos de cierres que escapan y los objetivos de rendimiento.

### Añadido

- Lenguaje Senion con extensión `.sen`, sintaxis de bloques `when/otherwise/end`, funciones, cierres, patrones, mapas, listas, rangos y pipelines con `|>`.
- Compilador y VM en Rust, con bytecode compilado y ejecutado únicamente en memoria.
- Acceso opcional `?.campo` y `?.[clave]`; `??` tolera campos e índices ausentes.
- Ejecución directa: `sen archivo.sen`, `sen run archivo.sen`, `sen -e '<código>'`, `sen -` y scripts con `#!/usr/bin/env sen`.
- Lexer con interpolación de texto, cadenas multilínea, comentarios y separadores por salto de línea o `;`.
- Cargador de módulos `use` con include-once, detección de ciclos, `sen_modules/` y `SENION_PATH`.
- Biblioteca estándar integrada:
  - núcleo: salida, conversiones, verdad, `len`, `range`, `attempt`, `assert`, `test`, `input`, `sleep`;
  - texto: división, unión, recorte, mayúsculas, reemplazo, relleno, Unicode, HTML;
  - colecciones: transformación, búsqueda, agregación, orden, agrupación y mutación;
  - datos: JSON y CSV propios, utilidades de mapas;
  - sistema: matemáticas, archivos, rutas, tiempo, aleatoriedad, procesos y datos del SO;
  - red: cliente HTTP sobre `curl`, servidor HTTP con `std::net`, rutas y URLs.
- Servidor HTTP con lectura de peticiones en hilos de trabajo y handler secuencial en la VM.
- Opciones de servidor `read_timeout`, `max_connections` y `max_body`; respuestas `400`, `503` y `500` sin tumbar el proceso.
- CLI `sen` con `run`, `-e`, `-`, `check`, `test`, `repl`, `new`, `init`, `add`, `install`, `remove`, `list`, `search`, `doctor`, `version` y `help`.
- REPL con entradas multilínea y comandos `:help`, `:clear`, `:vars`, `:quit`.
- Gestor de paquetes basado en GitHub:
  - topic `senion-package`;
  - `senion.json` con `entry` y `dependencies`;
  - instalación directa en `sen_modules/` con `git clone --depth 1`;
  - referencias `@tag`, `@branch` y URLs de GitHub.
- Ejecutor de pruebas `sen test` con descubrimiento de `*.test.sen` y modo de prueba para `test()`.
- Diagnósticos con archivo, línea, fragmento de código y traza de llamadas.
- Ejemplos ejecutables: `hello`, `tour`, `data`, `api`, `telegram-bot`, `discord-bot`, `whatsapp-webhook` e `imports`.
- Suite de pruebas del lenguaje (`tests/`) y pruebas unitarias de Rust (`cargo test`), incluidas regresiones de los fallos F1, F2, F4, F5 y F9.
- `tools/check_docs.py` para comprobar que todos los bloques `senion` de la documentación compilan.
- Documentación en español: lenguaje, biblioteca, instalación, CLI, paquetes, pruebas, arquitectura y despliegue.
- Recursos de marca: icono, marca, wordmark, logotipo y banner social en SVG y PNG.
- Makefile y workflows de CI y release.

### Cambiado

- `sen` sin argumentos abre el REPL; `sen help` muestra la ayuda.
- El único artefacto del programa es el código `.sen`. Se eliminaron `sen build`, `sen exec`, la extensión `.senc`, la cabecera `SENION01`, la serialización de bytecode y las menciones en la documentación.
- La URL y las cabeceras de `http.*` ya no se pasan como argumentos de `curl`: van en un archivo de configuración privado (`0600`) mediante `--config`.
- `http.get_json` y `http.post_json` incluyen estado HTTP, causa de red y un fragmento del cuerpo en sus errores.
- El servidor HTTP ya no se bloquea con una conexión inactiva; los handlers siguen ejecutándose de uno en uno.
- Los mapas pasan de `BTreeMap` a un `Vec` ordenado con búsqueda binaria: conservan el orden lexicográfico y reducen el coste de los mapas pequeños. 200.000 mapas de una clave bajan de ~167 MB a ~46 MB de RSS en Linux x86_64.
- La versión del proyecto pasa a `1.0.0-beta.1`; no se publica como estable.
- La documentación describe el acceso opcional, los límites de profundidad y las nuevas opciones del servidor.

### Corregido

- **F1:** `percent_decode` trabaja byte a byte y ya no entra en pánico con texto no ASCII. Las peticiones mal formadas reciben `400` y el servidor sigue atendiendo.
- **F2:** el parser limita la anidación de expresiones a 64 niveles y JSON a 256; la CLI ejecuta la VM en un hilo con 64 MB de pila. Una entrada profunda produce un error normal en lugar de un desbordamiento de pila.
- **F3:** una o varias conexiones mudas ya no bloquean al servidor; se leen en hilos con `read_timeout` y se aplican `max_connections` y `max_body`.
- **F4:** la VM libera los marcos cuyos cierres no escapan y un colector de ciclos reclama los entornos retenidos por cierres mutuamente recursivos que escapan. Los ciclos formados solo por listas o mapas siguen siendo trabajo futuro.
- **F5:** los tokens de las URLs y cabeceras ya no aparecen en `ps` ni en `/proc/<pid>/cmdline`; el archivo de configuración de `curl` se crea con permisos `0600` y se borra al terminar.
- **F7:** los errores de `get_json`/`post_json` ya no son un `unexpected end of JSON input` opaco.
- **F8:** `examples/telegram-bot.sen` usa `{timeout: 45}` para que curl espere más que el long polling de 30 segundos.
- **F9:** `m.zzz ?? "def"` y `m?.zzz` devuelven el valor por defecto en lugar de lanzar `field not found`.
- **F12:** los 70 bloques `senion` de la documentación compilan; los fragmentos que dependen de archivos externos están marcados `no-check` y los esquemas usan bloques `text`.
- **F13:** eliminado el `.senc`; ya no existe un formato compilado que pueda contener el código fuente.

### Pendiente

- Ciclos formados únicamente por listas o mapas, sin un entorno de cierre que los ancle.
- **F6:** tipo `bytes`, respuesta binaria, descarga por streaming y `multipart/form-data`.
- **F10/F11:** rendimiento, memoria, benchmarks en CI y binarios de release medidos.
- Módulos nativos `sen_fetch`, `sen_ws` y `sen_crypto`.

## [Unreleased]

Ideas para versiones futuras, sin compromiso:

- gestor de módulos con `export`, espacios de nombres y `use ... as`;
- errores estructurados, `defer` y `finally`;
- mapas con orden de inserción;
- `sen fmt`, `sen lsp`, `sen doc` y `sen bench`;
- `install.sh` e `install.ps1` con `sen upgrade` y `sen uninstall`.
