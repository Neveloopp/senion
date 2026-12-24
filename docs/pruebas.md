# Pruebas

Senion incluye un ejecutor de pruebas en el propio lenguaje. No hace falta un framework externo: los archivos `*.test.sen` usan `test(nombre, fn() ... end)` y `assert(condición, mensaje?)`, y `sen test` los descubre y ejecuta.

## Escribir una prueba

```senion
test("la suma funciona", fn()
    assert(1 + 1 == 2)
end)

test("los pipelines transforman listas", fn()
    resultado := [1, 2, 3]
        |> map(x -> x * 2)
        |> sum()
    assert(resultado == 12)
end)
```

- `test(nombre, fn)` registra una prueba y ejecuta el bloque inmediatamente.
- `assert(condición, mensaje?)` lanza un error si la condición es falsa. El mensaje es opcional.
- Si el bloque termina sin error, la prueba pasa.
- Cualquier error de runtime (`panic`, índice fuera de rango, `assert`, etc.) hace fallar la prueba.

```senion
test("validación con mensaje", fn()
    usuario := {nombre: "Ana", edad: 28}
    assert(usuario.edad >= 18, "debe ser adulto")
end)
```

## Ejecutar

```bash
sen test
```

- Sin argumentos, recorre el directorio actual de forma recursiva.
- Con argumentos, acepta rutas de archivos o directorios.
- `python3 tools/test_http.py ./target/release/sen` ejecuta además una regresión local de HTTP binario, descarga y multipart, métodos, keep-alive (reutilización de conexión y reintento de conexión ociosa), compresión gzip/deflate, `max_body`, `throw`, redacción de credenciales, TLS con CA propia y mTLS con dos certificados de cliente.
- `python3 tools/test_fetch.py ./target/release/sen` comprueba credenciales entre orígenes, rechazo de CR/LF y proxy (forma absoluta y `CONNECT`).
- `python3 tools/test_ws.py ./target/release/sen` levanta un servidor WebSocket de eco y prueba texto, binario, ping y cierre.
- `python3 tools/test_gc.py ./target/release/sen` estresa el colector de ciclos con cierres vivos, literales a medio construir y 150 000 cierres anidados creados dentro de `map` (con límite de tiempo para detectar el coste cuadrático del registro de entornos).
- `python3 tools/test_tasks.py ./target/release/sen` prueba WebSocket y `web.serve` simultáneos en VMs aisladas con canales.
- `python3 tools/test_install.py ./target/release/sen` sirve un `tar.gz` local, ejecuta `install.sh` con `SENION_BASE_URL` y comprueba la verificación SHA-256, la instalación y `sen uninstall`.
- `python3 tools/test_syntax.py ./target/release/sen` prueba la instalación idempotente y desinstalación del resaltado de sintaxis en un `HOME` aislado, además de diagnósticos y `color`/`log` coloreados o planos según el entorno.
- `python3 tools/test_upgrade.py ./target/release/sen` (con `SENION_TEST_SIGNING_KEY`) valida `sen upgrade` contra una release local firmada: firma Ed25519, hash del instalador y rechazo de firma o script manipulados.
- `python3 tools/check_docs.py . ./target/release/sen` compila todos los bloques ```` ```senion ```` de la documentación.
- `python3 tools/fuzz_smoke.py ./target/release/sen` ejecuta 300 entradas pseudoaleatorias por `sen check` sin pánico ni caída.
- `python3 tools/bench.py ./target/release/sen --python python3.13` aplica los presupuestos de rendimiento, memoria y tamaño (véase [`rendimiento.md`](rendimiento.md)).
- Solo ejecuta archivos `*.test.sen`; ignora `sen_modules`, `target` y `.git`.
- Ordena las rutas y elimina duplicados.

```bash
sen test tests
sen test tests/core.test.sen
sen test tests examples
```

Salida:

```
tests/core.test.sen
  ok   aritmética entera y flotante
  ok   comparaciones y lógica
tests/text.test.sen
  ok   texto básico
4 test(s) passed
```

Si algo falla:

```
tests/core.test.sen
  ok   aritmética entera y flotante
  FAIL división segura
       error: division by zero
         --> tests/core.test.sen:12
          |
          |     assert(1 / 0 == 0)
          |     ^
 1 passed, 1 failed
```

El código de salida es `0` si todo pasa y `1` si hay fallos, errores de compilación o archivos de prueba que no se pueden cargar. Esto lo hace apto para CI.

## Fuzzing

Además del humo de `tools/fuzz_smoke.py`, el repositorio incluye objetivos de
`cargo-fuzz` en `fuzz/`:

```bash
cargo +nightly fuzz run fuzz_compile fuzz/seeds/fuzz_compile -- -max_total_time=300
cargo +nightly fuzz run fuzz_run fuzz/seeds/fuzz_run -- -max_total_time=300
```

`fuzz_compile` cubre lexer, parser, módulos y compilador; `fuzz_run` ejecuta el
bytecode con presupuesto de instrucciones y sin natives bloqueantes. Los
detalles y el corpus están en `fuzz/README.md`.

## Estructura recomendada

```
proyecto/
├── main.sen
├── senion.json
├── src/
│   └── logica.sen
└── tests/
    ├── logica.test.sen
    └── integracion.test.sen
```

Un archivo de prueba puede importar el código que prueba:

```senion no-check
use "../src/logica.sen"

test("normaliza nombres", fn()
    assert(normalizar("  ANA  ") == "Ana")
end)
```

Recuerda que los imports son textuales y comparten el espacio de nombres global. Si dos archivos de prueba importan el mismo módulo, cada archivo se compila por separado, así que no hay colisión entre archivos.

## Probar errores

Usa `attempt` para comprobar que una operación falla:

```senion
test("JSON inválido falla de forma controlada", fn()
    resultado := attempt(fn()
        return json.parse("\{no es json\}")
    end)
    assert(resultado.ok == false)
    assert(contains(resultado.error, "json.parse"))
end)
```

`attempt` devuelve `{ok: true, value: ...}` o `{ok: false, error: "..."}`. Nunca propaga el error.

También puedes usar `match` para comprobar la forma de un resultado:

```senion
test("parseo de respuestas", fn()
    respuesta := {status: 200, body: '{"ok": true}'}
    match respuesta
    case {status: 200, body: cuerpo} then
        assert(json.parse(cuerpo).ok == true)
    otherwise
        panic("estado inesperado")
    end
end)
```

## Pruebas deterministas

- Fija la semilla con `rand.seed(42)` antes de usar `rand.*`.
- Evita depender de `time.now_ms()` o `time.iso()` en aserciones exactas; compara rangos o usa `time.monotonic_ms()` para duraciones.
- Para fechas, pasa un timestamp fijo a `time.iso(ms)` o `time.parts(ms)`.
- Usa `fs.temp_dir()` con un nombre único para archivos temporales y bórralos al final.

```senion
test("escritura de archivos", fn()
    ruta := path.join(fs.temp_dir(), "senion-test-{os.pid}.txt")
    fs.write(ruta, "hola")
    assert(fs.read(ruta) == "hola")
    fs.remove(ruta)
    assert(fs.exists(ruta) == false)
end)
```

## Pruebas de red

El cliente HTTP es nativo y no depende de `curl`, pero sí de la red; para pruebas unitarias conviene evitar servicios externos. Si necesitas una prueba de integración, comprueba el estado y no el contenido exacto:

```senion
test("GitHub responde", fn()
    respuesta := http.get("https://api.github.com", {timeout: 15})
    when respuesta.status == 0 then
        return  # sin red: la prueba no aplica
    end
    assert(respuesta.status == 200)
end)
```

Para probar un servidor web, lanza `web.serve` en un proceso aparte o en una tarea con `tasks.spawn`, y consulta con `http.get`/`fetch.get` desde otro proceso o tarea (o con `curl` como herramienta externa). El servidor acepta y lee conexiones en hilos de trabajo, pero el handler se ejecuta en el hilo de su VM. `tools/test_tasks.py` comprueba además un cliente WebSocket y `web.serve` avanzando a la vez con un canal entre ambos.

## Pruebas del compilador y la VM

Además de las pruebas del lenguaje, el repositorio incluye pruebas unitarias de Rust:

```bash
cargo test
```

Cubren el lexer, el parser, el bytecode, los valores y el formateo JSON. `cargo test` compila la librería y ejecuta los tests; no requiere la base de datos ni servicios externos.

## Integración continua

Ejemplo de flujo con GitHub Actions:

```yaml
name: CI
on: [push, pull_request]
jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - run: cargo test
      - run: cargo build --release
      - run: ./target/release/sen test tests
      - run: ./target/release/sen check examples
```

El repositorio incluye `.github/workflows/ci.yml` con una configuración equivalente.

## Buenas prácticas

- Una prueba, una intención; nombres descriptivos en el idioma del proyecto.
- Prueba el caso feliz, los límites y los errores esperados.
- Evita estado global compartido entre pruebas; cada `test` debe poder ejecutarse solo.
- No dependas del orden de ejecución.
- Mantén las pruebas rápidas: sin esperas largas ni red innecesaria.
- Si una prueba requiere un recurso externo, omítela condicionalmente en lugar de hacerla fallar.

## Siguiente paso

- [El lenguaje](lenguaje.md)
- [Biblioteca estándar](biblioteca.md)
- [CLI](cli.md)
