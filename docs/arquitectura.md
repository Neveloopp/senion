# Arquitectura interna

Senion es un intérprete de bytecode escrito en Rust. La mayor parte se apoya en la biblioteca estándar; para TLS, criptografía, HTTP/WebSocket, fechas con zona horaria, regex, enteros grandes y el asignador global usa crates acotados. TLS y criptografía son de Rust puro (`rustls` con `rustls-rustcrypto`, sin OpenSSL ni runtime asíncrono), mientras que `mimalloc` es el asignador global escrito en C y se compila con `cc-rs`. Esta página describe cómo se transforma un archivo `.sen` en ejecución y qué decisiones de diseño hay detrás.

## Objetivos

- **Un solo binario.** Lexer, parser, compilador, bytecode, VM, biblioteca estándar y CLI viven en `sen`.
- **Dependencias acotadas.** Se usan crates pequeños y versionados para TLS, criptografía, WebSocket, fecha/hora, regex, BigInt y `mimalloc`; no hay `serde`, `tokio`, `clap` ni un runtime asíncrono. Compilar requiere Rust estable, un compilador de C (por `mimalloc`) y el enlazador del sistema; para musl el `Makefile` y la CI usan Zig como compilador cruzado mediante `tools/musl-cc.sh`.
- **Arranque rápido.** No hay fase de enlace, caché en disco ni servidor de lenguaje.
- **Diagnósticos útiles.** Cada instrucción conserva archivo y línea; los errores muestran una traza.
- **Portabilidad.** El bytecode es una estructura en memoria; el único artefacto portable es el código `.sen`.

No es un objetivo competir en rendimiento con lenguajes compilados nativamente ni soportar clases, macros o metaprogramación. La concurrencia se limita a VMs aisladas con canales de datos, sin memoria compartida ni `async`/`await`.

## Flujo de compilación

```
archivo .sen
    │
    ▼
┌─────────┐   tokens   ┌────────┐   AST   ┌──────────┐   bytecode   ┌────┐
│  Lexer  │ ─────────▶ │ Parser │ ──────▶ │ Compiler │ ───────────▶ │ VM │
└─────────┘            └────────┘         └──────────┘              └────┘
      ▲                                           │
      │                                           ▼
┌─────────┐                                ┌─────────────┐
│ Loader  │  expande `use`                 │ ProgramImage│
└─────────┘                                └─────────────┘
```

El bytecode se produce y se ejecuta en memoria. `sen run` y `sen archivo.sen` no escriben archivos intermedios: el `ProgramImage` vive solo durante la ejecución.

## Módulos del repositorio

| Archivo | Responsabilidad |
| --- | --- |
| `src/lexer.rs` | Convierte texto en tokens, gestiona interpolación, comentarios, literales y separadores. |
| `src/parser.rs` | Parser descendente recursivo; produce el AST. |
| `src/ast.rs` | Tipos de programa, sentencias, expresiones, patrones y parámetros. |
| `src/loader.rs` | Expande `use`, resuelve rutas, detecta ciclos e imports duplicados. |
| `src/compiler.rs` | Comprueba nombres y compila el AST a instrucciones. |
| `src/bytecode.rs` | Define `Op`, `FunctionProto` y `ProgramImage` en memoria. |
| `src/vm.rs` | Ejecuta bytecode, gestiona entornos, cierres, iteradores y errores. |
| `src/value.rs` | Valores, mapas ordenados, rangos, funciones y formateo. |
| `src/diag.rs` | Posiciones, mapa de fuentes, diagnósticos y trazas. |
| `src/json.rs` | Parser y serializador JSON propio. |
| `src/net.rs` | Servidor HTTP/1.1 con `std::net` y TLS opcional, URLs y registro de `http`/`web`/`url`. |
| `src/http_client.rs` | Cliente HTTP/1.1 nativo compartido por `http.*`, `fetch.*` y la CLI: sockets, TLS, proxies, chunked, streaming y multipart. |
| `src/fetch.rs` | Cliente HTTP/1.1 nativo con TLS, redirecciones y cuerpos binarios. |
| `src/ws.rs` | Cliente WebSocket nativo sobre `tungstenite` y el mismo TLS que `fetch`. |
| `src/tasks.rs` | Tareas con VMs aisladas en hilos y canales acotados con copia de datos. |
| `src/tls.rs` | Configuración `rustls` compartida (cliente y servidor) y proveedor RustCrypto. |
| `src/pkg.rs` | Manifiesto `senion.json` y gestor de paquetes de GitHub. |
| `src/builtins/` | Biblioteca estándar nativa instalada en la raíz de la VM: `bin.rs` (bytes), `crypto.rs` (hashes), `patterns.rs` (`regex`), etc. |
| `src/main.rs` | CLI, REPL, `doctor`, ejecutor de pruebas, resolución de proyectos y asignador global `mimalloc`. |

## Lexer

El lexer recorre el texto una vez y produce tokens con posición (archivo y línea).

- Los comentarios empiezan con `#` y llegan hasta el final de la línea.
- Los saltos de línea y `;` se emiten como separadores; el parser los usa para delimitar sentencias.
- Dentro de `()`, `[]` y `{}` los saltos también se emiten, pero el parser los ignora donde corresponde. Esto permite listas y llamadas multilínea sin una regla especial en el lexer.
- Las cadenas con comillas dobles interpolan `{expresión}`. El lexer extrae el texto crudo y el parser compila cada hueco como una expresión independiente, con soporte de llaves anidadas.
- Las comillas simples y los bloques `"""..."""` / `'''...'''` se tratan según su tipo (interpolación o texto literal).
- Los números admiten `_` y exponentes; los identificadores admiten Unicode.

Los errores del lexer indican línea y un mensaje, por ejemplo un literal sin cerrar o un carácter inesperado.

## Cargador

Antes de parsear, `loader::load_program` lee el archivo de entrada y expande los `use` de forma recursiva:

1. Resuelve la ruta según las reglas de [Paquetes](paquetes.md).
2. Si el archivo ya se cargó, no lo vuelve a insertar.
3. Si está en la pila de carga actual, informa de un ciclo.
4. Sustituye cada sentencia `use` por las sentencias del archivo importado.
5. Registra cada archivo en el `SourceMap` para que las posiciones sigan siendo correctas.

El resultado es un único `Program` con todos los módulos expandidos. No hay enlazador ni espacio de nombres por módulo: los nombres deben ser únicos.

Los imports se resuelven antes de compilar, así que un error de importación se detecta incluso con `sen check`.

## Parser

El parser es descendente recursivo con precedencia por niveles:

```
pipeline → coalesce → or → and → not → comparación → rango
        → suma → producto → unario → potencia → postfijo → primario
```

Produce `Program`, `Stmt` y `Expr`. Las construcciones principales:

- sentencias `fn`, asignación (`:=`, `=` y compuestos), `while`, `for`, `return`, `break`, `continue` y `use`;
- expresiones con literales, listas, mapas, llamadas, índices, campos, `when`, `match`, lambdas y `fn` anónimas;
- patrones para `match`: literales, comodín `_`, variables, listas con `...resto` y mapas con claves.

El parser distingue entre un error recuperable (entrada incompleta, usado por el REPL) y un error definitivo. La bandera `incomplete` permite seguir leyendo líneas en la sesión interactiva.

Las llamadas siempre requieren paréntesis. No hay invocación implícita ni paso de argumentos con `...`; el variádico solo se declara.

## Compilador

El compilador recorre el AST y emite instrucciones para una máquina de pila. Cada función se convierte en una `FunctionProto` con:

- nombre, parámetros, cantidad obligatoria y variádico;
- cuerpo de instrucciones con posición;
- índice en la tabla de protos.

Decisiones destacadas:

- **Ámbitos.** El compilador valida nombres y emite `Get`/`Define`/`Set` con el nombre; la resolución final ocurre en runtime sobre la cadena de entornos. Los bloques `when` y `while` no crean ámbitos léxicos. Un `for` abre un ámbito propio alrededor del bucle (la variable no escapa); si el cuerpo crea cierres, emite `EnterScope`/`ExitScope` en cada iteración para que cada clausura capture su valor, y si no los crea reutiliza un único entorno para evitar asignaciones. Los ámbitos solo se registran en el colector cuando un cierre los captura.
- **Cortocircuito.** `and`, `or` y `??` se compilan con saltos; `and`/`or` normalizan el resultado a booleano, `??` solo sustituye `nil`.
- **Pipelines.** `x |> f(a)` se compila como `f(x, a)`. Si la derecha no es una llamada, se compila como una llamada con `x` como único argumento.
- **Patrones.** `match` usa `TryPat`/`BindPat` para probar y enlazar sin construir estructuras temporales.
- **Interpolación.** Cada hueco se convierte en una expresión y se concatena con `ToText`.
- **`shape`.** Se expande a una función constructora que devuelve un mapa con los campos indicados.
- **`use`.** Ya no llega al compilador: el cargador lo eliminó.

El compilador también valida nombres duplicados de funciones y variables en el mismo ámbito y produce errores antes de ejecutar.

## Bytecode en memoria

El compilador produce un `ProgramImage` con el `SourceMap`, las funciones y el índice de la raíz. Ese objeto se pasa directamente a la VM y se libera al terminar; no se serializa ni se lee de disco.

No existe una cabecera `SENION01`, una extensión `.senc` ni un decodificador. Tampoco hay caché: cada ejecución vuelve a lexear, parsear y compilar el texto `.sen`. El coste es parte del arranque (unos milisegundos en programas pequeños) y evita formatos binarios propios, archivos obsoletos y problemas de portabilidad.

Instrucciones principales:

| Grupo | Instrucciones |
| --- | --- |
| Pila y literales | `Lit`, `Pop`, `Dup`, `Get`, `Define`, `Set` |
| Estructuras | `MakeList`, `MakeMap`, `MakeRange`, `Index`, `IndexOpt`, `SetIndex`, `Field`, `FieldOpt`, `SetField` |
| Operadores | `Unary`, `Binary` (`Add`, `Sub`, `Mul`, `Div`, `FloorDiv`, `Mod`, `Pow`, comparaciones, `In`, rangos) |
| Control | `Jump`, `JumpIfFalse`, `JumpIfNotNil` |
| Funciones | `Call`, `CallNameBinaryConstArg`, `Return`, `ReturnName`, `ReturnConst`, `ReturnBinary`, `ReturnIfBinaryConst`, `MakeClosure`, `HasArg` |
| Fusionadas | `GetBinaryConst`, `BinaryConst`, `SetBinaryConst`, `GetBinaryVar`, `SetBinaryVar` |
| Iteración | `IterInit`, `IterNext`, `EnterScope`, `ExitScope` |
| Patrones | `BindPat`, `TryPat`, `CheckType`, `HasKey`, `ListRest` |
| Utilidades | `IndexConst`, `Len`, `ToText`, `Fail` |

`IndexOpt` y `FieldOpt` implementan `?.[clave]` y `?.campo`; el compilador también los emite para el lado izquierdo de `??`, de modo que un campo ausente se convierte en `nil`.

Las superinstrucciones evitan pasos intermedios en los patrones más frecuentes: `GetBinaryConst("n", Lt, 2)` resuelve el nombre, compara con la constante y deja un booleano; `ReturnIfBinaryConst` fusiona `when n < 2 then return n end`; `CallNameBinaryConstArg` resuelve la función y calcula el argumento. Los nombres de cada instrucción se cachean junto a su índice de entorno y se validan antes de usarse.

## Máquina virtual

La VM es una máquina de pila de un solo hilo.

- **Pila de valores.** Cada función tiene su marco lógico; las instrucciones consumen y producen `Value`.
- **Entornos.** `Env` es un mapa de nombres a valores con un puntero al entorno padre. Las funciones y cierres capturan el entorno léxico.
- **Cachés.** Cada instrucción que usa un nombre guarda una caché `(profundidad, índice)` y valida la clave antes de reutilizarla. La caché local se comprueba en el sitio; si apunta a un entorno externo, primero se busca un enlace local para preservar el sombreado dinámico.
- **Valores.** `Value` incluye `Nil`, `Bool`, `Int`, `Float`, `Text`, `Bytes`, `List`, `Map`, `Range`, `Closure`, `Native` e `Iter` (iterador). Mide 24 bytes: `RangeValue` y `NativeFn` se guardan tras un `Rc` para no engordar cada valor de la pila; texto y bytes usan `Rc<str>` y `Rc<[u8]>`. `shape` se compila como una función constructora que devuelve un mapa, no como un tipo nuevo. Listas y mapas usan `Rc<RefCell<...>>`, por lo que son referencias mutables compartidas.
- **Memoria.** No hay recolector de basura con trazado: se usa conteo de referencias. Los marcos sin cierres capturados se limpian al terminar y se reciclan en un pool (hasta 1024). Los entornos que capturan cierres se registran de forma débil, podando las referencias muertas con un umbral que se duplica para que el registro sea amortizado O(1) aunque haya muchos cierres vivos; cada 4096 unidades de trabajo (y nunca dentro de una función nativa, `native_depth > 0`), el colector de ciclos marca los alcanzables desde el entorno global, todos los marcos activos, los argumentos y la pila del llamante que estén fijados como raíces (los valores no inmediatos en la pila de operandos, para no perder literales a medio construir) y el valor de retorno, y rompe los ciclos de los entornos no alcanzables. Así se reclaman los cierres mutuamente recursivos que escapan y los literales que contienen cierres. Los ciclos formados únicamente por listas o mapas (por ejemplo, un mapa que se contiene a sí mismo) aún pueden retener memoria.
- **Llamadas.** `call_value` comprueba la aridad, crea o reutiliza el entorno, enlaza parámetros en un solo préstamo, aplica valores por defecto y ejecuta el proto. La profundidad máxima es de 2000 marcos para evitar desbordar la pila nativa.
- **Iteradores.** `IterState` abstrae listas, texto, mapas y rangos; `for` usa `IterInit`/`IterNext`.
- **Errores.** `RuntimeError` guarda mensaje, posición y traza; el contenido va detrás de un `Box` para que `Result<Value, RuntimeError>` no copie un payload grande en cada operación. La VM la enriquece con cada marco y la CLI la renderiza con `SourceMap`.
- **Pruebas.** En modo `test`, `test(nombre, fn)` captura el error, imprime `ok`/`FAIL` y continúa; en modo normal propaga el error.
- **Aleatoriedad y tiempo.** La VM mantiene el estado del generador pseudoaleatorio y expone relojes del sistema a través de la biblioteca estándar.

### Valores y semántica

- Los enteros son `i64` y promueven a `BigInt` (`num-bigint`) solo cuando el resultado no cabe; los programas normales no pagan asignaciones extra. Los floats son `f64`.
- Los mapas pequeños usan un `Vec` de pares ordenado por clave con búsqueda binaria; a partir de 16 claves pasan a `BTreeMap`. Así mantienen el orden lexicográfico determinista, reducen el coste de los mapas pequeños y evitan inserciones cuadráticas en mapas grandes.
- Los rangos son perezosos y se materializan al iterarlos o indexarlos.
- La igualdad entre `int` y `float` es numérica; la igualdad de listas y mapas es estructural.
- La verdad solo es falsa para `false` y `nil`.

## Biblioteca estándar

`src/builtins/mod.rs` instala los grupos base en la raíz de la VM (incluidos `fetch`, `ws` y `tasks`) y después `net::install` añade `http`, `web` y `url`:

| Módulo | Contenido |
| --- | --- |
| `builtins/core.rs` | `echo`, `print`, conversiones, `bytes`, `len`, `range`, `attempt`, `assert`, `test`, entrada/salida, reloj básico. |
| `builtins/bin.rs` | Hexadecimal y conversiones entre bytes y texto UTF-8. |
| `builtins/crypto.rs` | SHA-1/256/512, HMAC, base64, aleatoriedad y comparación en tiempo constante. |
| `builtins/collections.rs` | Listas, mapas, transformación, orden, agregación y mutación (`lists`, `dicts`). |
| `builtins/text.rs` | Texto, Unicode, recorte, relleno, HTML. |
| `builtins/patterns.rs` | Expresiones regulares (`regex`). |
| `builtins/data.rs` | JSON, CSV y utilidades de mapas (`json`, `csv`, `maps`). |
| `builtins/logging.rs`, `style.rs` | `color`/`ansi` y `log`; política ANSI compartida con los diagnósticos (`SENION_COLOR`, `NO_COLOR`, `CLICOLOR*`, TTY por flujo). |
| `builtins/semver.rs`, `fmt.rs`, `stats.rs` | Versiones semánticas y rangos, formato legible (`bytes`, `duration`, `number`, `ordinal`, `plural`, `percent`) y estadística descriptiva. |
| `syntax.rs` | Recursos de resaltado embebidos y `sen syntax install/status/show/uninstall` para nano y Vim/Neovim. |
| `builtins/system.rs` | Matemáticas, archivos, rutas, tiempo, aleatoriedad, procesos y SO. |
| `fetch.rs`, `http_client.rs` | Cliente HTTP/1.1 nativo y bindings de `http` y `fetch` (sockets propios, TLS con `rustls`, proxies, multipart y streaming). |
| `ws.rs`, `tasks.rs` | Cliente WebSocket nativo y tareas/canales aislados. |
| `net.rs` | Servidor web con TLS opcional y URLs (`web`, `url`); registra el espacio `http`. |

Cada función nativa recibe `&mut Vm` y `&[Value]`, valida la aridad con `arity` y devuelve `VResult<Value>`. Los nombres se registran como globales y, cuando tiene sentido, también dentro de un espacio de nombres (`text.*`, `lists.*`, etc.).

### HTTP cliente

`http.*` y `fetch.*` comparten `http_client.rs` y devuelven un mapa normalizado:

```text
{status, ok, url, headers, header_values, cookies, body, body_bytes, error?}
```

No usan `curl` ni procesos externos: abren un `TcpStream`, negocian TLS con `rustls` (proveedor puro de RustCrypto y raíces de `webpki-roots`), y hablan HTTP/1.1 directamente. Soportan los métodos estándar, redirecciones con conservación de método/cuerpo en `307/308`, proxies `http://` y `https://` (forma absoluta o túnel `CONNECT`), `Content-Length`, `Transfer-Encoding: chunked`, compresión `gzip`/`deflate` con `flate2`, autenticación básica desde la URL, formularios, JSON, bytes, CA personalizada/mTLS y timeouts de plazo total. Las conexiones se conservan en un pool `thread_local` (clave: esquema, host, puerto, proxy y configuración TLS; TTL 30 s; máximo 8 por hilo, 2 por clave y 32 ociosas en total entre hilos) y se reutilizan con `Connection: keep-alive`; las respuestas `Connection: close` o delimitadas por cierre no vuelven al pool y las peticiones idempotentes reintentan una vez si una conexión ociosa estaba cerrada. `post_multipart` envía archivos desde disco por bloques y `download` escribe respuestas (incluidas chunked y comprimidas) al archivo sin cargar el cuerpo completo en memoria. `fetch.*` conserva las claves extendidas; `http.*` mantiene `{status, ok, body, headers}` para compatibilidad. La CLI (`sen search` y la descarga firmada de `sen upgrade`) usa el mismo cliente y tampoco depende de `curl`. El registro de entornos capturados poda sus referencias débiles de forma amortizada (umbral duplicado) para que crear muchos cierres vivos dentro de nativas no sea cuadrático.

### HTTP y WebSocket nativos

`fetch.*` y `ws.*` no lanzan procesos. `fetch` abre un `TcpStream`, escribe una petición HTTP/1.1 y lee la respuesta (con `Content-Length` o `chunked`), siguiendo hasta cinco redirecciones. Para `https` y `wss` envuelve el socket con `rustls::StreamOwned`. La configuración TLS se construye una vez en `tls.rs`: raíces de `webpki-roots` y el proveedor puro `rustls-rustcrypto`, sin `ring` ni OpenSSL. `ws` reutiliza esa configuración y guarda cada `WebSocket` en un registro por hilo; la API expone un identificador entero y `tungstenite` se encarga del framing. Como las funciones nativas son síncronas, ambas bloquean la VM mientras dura la operación.

Las dependencias de TLS, WebSocket y criptografía son de Rust puro: `rustls` + `rustls-rustcrypto` + `webpki-roots` (TLS), `tungstenite` (WebSocket), `sha1`/`sha2`/`hmac`/`base64`/`getrandom` (criptografía) y `url` (análisis de URLs). No hay `ring`, `aws-lc-rs`, OpenSSL ni Tokio. El asignador global sí es C (`mimalloc`), por lo que compilar el binario requiere un compilador de C, pero no un runtime asíncrono ni OpenSSL.

### Servidor web

`web.serve` usa `std::net::TcpListener`. El aceptador, los lectores y los escritores de cada conexión corren en hilos de trabajo; el handler se ejecuta en el hilo de la VM, de uno en uno:

1. el aceptador recibe conexiones y aplica `max_connections` (responde `503` al excederlo);
2. si hay TLS configurado, la conexión se envuelve con `rustls::ServerConnection`;
3. un hilo lee la petición (método, ruta, query, cabeceras, cuerpo, `multipart/form-data`) con `read_timeout`;
4. la petición se envía por un canal al hilo de la VM;
5. se construye el mapa `req` y se llama al handler;
6. se normaliza la respuesta (`texto`, `bytes`, `nil`, mapa estructurado o mapa JSON);
7. el hilo de la conexión escribe la respuesta (solo cruzan bytes) y mantiene la conexión abierta si es HTTP/1.1 con keep-alive; también atiende peticiones en pipeline.

Opciones: `host` (`0.0.0.0`), `log` (`true`), `read_timeout` (5 s), `max_connections` (128), `max_body` (16 MB), `keep_alive` (`true`) y `tls: {cert, key}` para HTTPS. Un cuerpo mayor que `max_body` recibe `413 Payload Too Large`; los errores de formato o lectura reciben `400`.

El handler sigue siendo secuencial por VM: una conexión inactiva o lenta no bloquea al servidor, pero dos handlers de la misma VM no se ejecutan a la vez. Cada petición y cada escritura están aisladas con `catch_unwind`, de modo que un pánico responde `500` y no tumba el proceso. El cuerpo se conserva como bytes y se parsea `multipart/form-data` en el lector usando solo `String`/`Vec<u8>`; los mapas con `Rc` se construyen después en el hilo de la VM. No hay HTTP/2 ni WebSockets de servidor; para producción se recomienda un proxy inverso delante si se necesita HTTP/2, terminación TLS gestionada o límites de red.

Los parsers aplican límites para que una entrada hostil no agote la pila: 64 niveles de anidación de expresiones, 256 en JSON y una pila de 64 MB para el hilo principal.

## Diagnósticos

`Pos` guarda `file` y `line`. `SourceMap` mantiene los textos y sabe renderizar:

```
error: undefined name `min`
  --> tests/collections.test.sen:22
   |
   |     assert(min(xs) == 1)
   |     ^
```

Las trazas de runtime añaden marcos:

```
trace:
  in <lambda> at tests/collections.test.sen:22
  in sumar at tests/core.test.sen:8
```

La columna es aproximada: se calcula la indentación de la línea. No hay intervalos de columnas por token.

## Rendimiento y recursos

Medición del 2026-12-16 en Linux x86_64 (musl estático, `release`, `mimalloc`), con el binario publicado `1.0.0-beta.8` de 6.614.552 bytes (6,31 MiB, TLS incluido; la compilación local del mismo commit midió 6.615.256 bytes) y CPython 3.13.18:

| Prueba | Senion | CPython 3.13.18 | Presupuesto aplicado |
| --- | ---: | ---: | --- |
| `sen --version` | 0,9 ms | — | ≤10 ms |
| `echo("hola")` | 1,3 ms; 2,9 MiB RSS | — | ≤6 MiB RSS |
| `fib(30)` | 197,4 ms de mediana | 102,6 ms | ≤3× |
| Bucle `while` de 10M | 868,7 ms de mediana | 817,8 ms | ≤3× |
| Bucle `while` de 10M en función | 957,4 ms de mediana | 480,8 ms | ≤3× |
| `for` de 10M en función | 504,8 ms de mediana | 302,2 ms | ≤3× |
| `while` de 10M con `i % 7` | 1050,7 ms de mediana | 826,6 ms | ≤3× |
| 500.000 llamadas con reserva | 279,0 ms de mediana | 145,2 ms | ≤3× |
| 400.000 claves en un mapa | 608,8 ms de mediana | 240,5 ms | ≤3× |
| 200.000 mapas de una clave | 124,0 ms; 42,9 MiB RSS | — | ≤80 MiB RSS |
| 200.000 claves en un solo mapa | 313,1 ms; 34,4 MiB RSS | — | ≤64 MiB RSS |
| 200.000 cierres transitorios | 91,4 ms; 3,6 MiB RSS | — | ≤32 MiB RSS |
| Binario `sen` | 6,31 MiB | — | ≤8 MiB con TLS |

Todos los presupuestos son gates de `tools/bench.py`: la CI instala Python 3.13 y hace fallar el job si se supera cualquiera. La tabla completa y cómo repetirla están en [`rendimiento.md`](rendimiento.md).

- El bytecode se compila en cada arranque; no hay JIT ni caché en disco.
- La velocidad se mide sobre scripts completos, con el arranque incluido; no es una garantía por operación.
- `Value` mide 24 bytes; listas y mapas se comparten por `Rc`; los mapas pequeños usan un `Vec` ordenado y cambian a `BTreeMap` a partir de 16 claves.
- El asignador global es `mimalloc` compilado con `MI_DEFAULT_ARENA_EAGER_COMMIT=0`; en musl evita que los programas que reservan memoria se alejen del rendimiento de glibc y mantiene el RSS inicial en ~3 MiB.
- El colector de entornos se activa cada 4096 unidades de trabajo, no en cada instrucción, y se pausa mientras corre una función nativa. Los marcos sin cierres se reciclan y los ámbitos solo se registran cuando un cierre los captura.
- Los valores de pila del llamante que contienen literales a medio construir se fijan como raíces mientras el colector puede correr; `SENION_MEMORY_REPORT=1` imprime el pico de RSS (`VmHWM`) al terminar.
- El servidor lee y escribe conexiones en hilos de trabajo, pero ejecuta los handlers de uno en uno; para cargas altas se usan varias VMs con `tasks.*` o varias instancias detrás de un proxy.
- Los ciclos formados únicamente por listas o mapas siguen dependiendo del conteo de referencias.

## Concurrencia

Cada VM ejecuta una sola instrucción a la vez, pero un proceso puede tener varias VMs aisladas. No hay `async`/`await`, memoria compartida ni planificador dentro de una VM:

- `tasks.spawn(ruta, argumentos)` compila y ejecuta un archivo `.sen` en un hilo nuevo con una VM y una pila de 64 MB propias. Como máximo hay 64 tareas activas; `tasks.join` espera y devuelve el valor de `main` o propaga el error, y `tasks.alive` consulta el estado.
- Los canales con nombre son colas acotadas protegidas por `Mutex` y `Condvar`. `tasks.send` y `tasks.recv` bloquean solo la VM desde la que se llaman y admiten plazos. `tasks.close` despierta a los esperantes.
- Solo cruzan datos (`nil`, booleanos, enteros, floats, texto, bytes, listas y mapas), copiados a una representación `Send`. Ningún `Rc`, cierre, entorno, rango o iterador cruza el hilo. Las estructuras cíclicas o demasiado profundas se rechazan.
- `web.serve` acepta conexiones y las lee en hilos de trabajo, pero pasa cada petición al hilo de su VM, que ejecuta un handler cada vez. Varias VMs pueden servir o consumir red a la vez; `tools/test_tasks.py` ejecuta un WebSocket en una tarea y `web.serve` en otra.
- `fetch.*` y `ws.*` son llamadas nativas bloqueantes: esperan solo a la VM que las invocó, no al resto de tareas.
- `proc.run`/`proc.shell` también bloquean, aunque permiten lanzar procesos en segundo plano si el programa no espera a que terminen.

El objetivo sigue siendo que cada programa sea fácil de seguir de arriba abajo: la concurrencia es explícita y la única comunicación es por copias de datos.

## Pruebas de la implementación

- `tests/*.test.sen`: pruebas del lenguaje y la biblioteca.
- `cargo test`: pruebas unitarias de lexer, parser, bytecode, valores, JSON y utilidades.
- `examples/`: programas ejecutables que también se usan como smoke tests (`sen check examples`).
- `tools/bench.py`: presupuestos de arranque, memoria y velocidad (ver [`rendimiento.md`](rendimiento.md)).

## Cómo añadir una función nativa

1. Añade la función en el módulo adecuado de `src/builtins/`.
2. Valida la aridad con `arity` y convierte argumentos con los helpers (`text_arg`, `int_arg`, etc.).
3. Registra el nombre en `globals` y/o en el `namespace`.
4. Añade una prueba en `tests/*.test.sen`.
5. Documenta la función en [`biblioteca.md`](biblioteca.md).
6. Ejecuta `cargo test` y `sen test tests`.

Mantén las funciones pequeñas, sin dependencias externas y con errores que incluyan el nombre de la función.

## Siguiente paso

- [CLI](cli.md)
- [Biblioteca estándar](biblioteca.md)
- [Despliegue](despliegue.md)
