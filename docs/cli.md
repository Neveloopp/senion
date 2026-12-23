# CLI: `sen`

El binario `sen` compila, ejecuta, prueba y administra proyectos Senion. Los mensajes de la CLI y los errores están en inglés; la documentación está en español.

```bash
sen help
sen version
```

Sin argumentos, `sen` abre el REPL. `sen help` imprime la ayuda y termina con código 0.

## Resumen

| Comando | Alias | Descripción |
| --- | --- | --- |
| `sen archivo.sen [args...]` | | Atajo de `sen run`. |
| `sen run [archivo\|dir] [args...]` | `r` | Ejecuta un programa o el proyecto actual. |
| `sen -e '<código>' [args...]` | | Ejecuta código escrito en la línea de comandos. |
| `sen - [args...]` | | Ejecuta código leído de la entrada estándar. |
| `sen check [archivo\|dir\|-]` | `c` | Analiza y compila sin ejecutar. |
| `sen test [ruta...]` | `t` | Ejecuta archivos `*.test.sen`. |
| `sen repl` | | Sesión interactiva. |
| `sen new <nombre>` | | Crea un proyecto. |
| `sen init [nombre]` | | Añade un proyecto al directorio actual. |
| `sen add <owner/repo[@ref]>` | | Instala y registra un paquete. |
| `sen install [--force]` | `i` | Instala dependencias registradas. |
| `sen remove <nombre>` | `rm` | Elimina una dependencia. |
| `sen list` | `deps` | Lista dependencias. |
| `sen search <texto>` | | Busca paquetes en GitHub. |
| `sen syntax <install\|status\|show\|uninstall>` | | Instala o consulta el resaltado de sintaxis para nano y Vim. |
| `sen doctor` | | Diagnóstico de la instalación. |
| `sen upgrade` | | Descarga e instala la última release. |
| `sen verify-release <SHA256SUMS> [firma]` | | Verifica la firma Ed25519 de un release. |
| `sen uninstall` | | Elimina el binario y el bloque de `PATH`. |
| `sen version` | `-v`, `--version` | Versión. |
| `sen help` | `-h`, `--help` | Ayuda. |

## Resolución del punto de entrada

`sen run`, `sen archivo.sen` y `sen check` aceptan un archivo, un directorio o nada:

1. Si el argumento es un archivo, se usa tal cual.
2. Si es un directorio, se busca su entrada de proyecto.
3. Si no hay argumento, se usa el proyecto del directorio actual.

La entrada de un proyecto es:

1. el archivo indicado por `entry` en `senion.json`, si existe;
2. `main.sen` en ese directorio.

Si no se encuentra ninguno, la CLI muestra:

```
error: no Senion entry found; pass a .sen file or run inside a project
```

## `sen run`

```bash
sen run                         # proyecto actual
sen run main.sen
sen run examples/api.sen
sen run app.sen -- --puerto 8080
```

- Compila el archivo (y sus imports) y lo ejecuta en la VM.
- Los argumentos después del archivo se pasan al programa y están disponibles con `args()` y `os.args()`.
- `--` antes del primer argumento se ignora; permite separar banderas de la CLI de las del programa.
- Antes de terminar, si existe una función global `main()` sin parámetros, se llama automáticamente.
- Código de salida: `0` si termina bien; `1` si hay un error de compilación, runtime o un `panic`.

```bash
sen run examples/tour.sen
sen examples/tour.sen          # mismo resultado
sen run app.sen -- --puerto 8080
```

Un script con `#!/usr/bin/env sen` y permiso de ejecución también funciona directamente:

```bash
chmod +x bot.sen
./bot.sen
```

## `sen -e` y `sen -`

```bash
sen -e 'echo("hola")'
sen -e 'echo(args()[0])' mundo
printf 'echo("desde stdin")\n' | sen -
```

`-e` compila y ejecuta el texto indicado; los argumentos posteriores quedan en `args()`. `sen -` lee todo stdin antes de compilar, así que puede recibir un programa completo con imports relativos al directorio actual.

## Ejecución sin artefactos

Senion compila a bytecode **en memoria** y lo ejecuta. No existe `sen build`, no se escribe ningún `.senc` y no hay caché tipo `__pycache__`. El único archivo del programa es el código `.sen` en texto.

## `sen check`

```bash
sen check
sen check main.sen
sen check examples/
sen check -
```

- Carga imports, analiza y compila sin ejecutar.
- Con `-`, lee el código de la entrada estándar y lo analiza como `<stdin>`.
- Si el argumento es un directorio con proyecto (`senion.json` o `main.sen`), comprueba su entrada.
- Si es un directorio sin entrada de proyecto, recorre todos los `.sen` y compila cada uno; es lo que usa `sen check examples`.
- Éxito: imprime `ok <ruta>` y devuelve `0`.
- Error: imprime el diagnóstico y devuelve `1`.

Útil en editores, hooks de Git y CI:

```bash
echo 'echo("hola")' | sen check -
```

## `sen test`

```bash
sen test
sen test tests
sen test tests/core.test.sen
sen test tests examples
```

- Sin argumentos, recorre el directorio actual.
- Con argumentos, acepta archivos y directorios; los directorios se recorren recursivamente.
- Solo ejecuta archivos cuyo nombre termina en `.test.sen`.
- Se omiten `sen_modules`, `target` y `.git`.
- Ordena y elimina duplicados.
- Cada archivo se carga y compila en modo de prueba; los bloques `test(nombre, fn() ... end)` se ejecutan y se informa `ok` o `FAIL`.
- Si no encuentra archivos, devuelve `1`.
- Si todo pasa: `N test(s) passed` y código `0`; si algo falla, resumen con `N passed, M failed` y código `1`.

Formato de salida:

```
tests/core.test.sen
  ok   aritmética entera y flotante
  ok   comparaciones y lógica
tests/text.test.sen
  ok   texto básico
5 test(s) passed
```

Más detalles en [Pruebas](pruebas.md).

## `sen repl`

```bash
sen repl
```

Sesión interactiva que conserva variables y funciones entre fragmentos:

```
Senion 1.0.0-beta.10 REPL. :help for help, :quit to exit.
sen> x := 21
sen> x * 2
42
sen> fn doble(n) -> n * 2
sen> doble(x)
42
```

- El prompt es `sen>`; si una construcción queda incompleta, cambia a `...` y espera más líneas.
- Los valores no `nil` se imprimen con `inspect()` (el texto se entrecomilla).
- Los errores se muestran sin terminar la sesión.
- Cada fragmento se compila en un archivo virtual `<repl:N>`.

Comandos:

| Comando | Efecto |
| --- | --- |
| `:help`, `:h` | Muestra la ayuda del REPL. |
| `:clear` | Descarta la entrada pendiente. |
| `:vars` | Lista los nombres globales actuales. |
| `:quit`, `:q`, `:exit` | Sale. |

## `sen new`

```bash
sen new hola
sen new paquetes/hola
```

Crea un proyecto con:

```
hola/
├── main.sen
├── senion.json
└── tests/
    └── main.test.sen
```

- Falla si el directorio existe y no está vacío.
- El nombre se valida (letras, números, puntos, guiones y guiones bajos).
- Al terminar muestra los siguientes pasos: `cd`, `sen run main.sen`, `sen test`.

## `sen init`

```bash
sen init
sen init mi-bot
```

Inicializa un proyecto en el directorio actual:

- crea `senion.json` si no existe;
- crea `main.sen` si no existe (no sobrescribe);
- crea `tests/main.test.sen` si no existe.

Es seguro ejecutarlo varias veces.

## Paquetes

Referencia completa en [Paquetes y GitHub](paquetes.md).

```bash
sen add acme/saludos@v1.0.0
sen install
sen install --force
sen list
sen remove saludos
sen search telegram
```

- `sen add` registra la dependencia y clona en `sen_modules/`.
- `sen install` instala todas las dependencias del manifiesto; `--force` reinstala.
- `sen list` marca cada dependencia con `ok` (instalada) o `miss` (falta).
- `sen remove` quita la entrada y borra el directorio.
- `sen search` consulta el topic `senion-package` en GitHub usando el cliente HTTP nativo.
- `sen add` e `sen install` requieren `git`.

## `sen syntax`

```bash
sen syntax install            # nano + Vim/Neovim para el usuario actual
sen syntax install nano
sen syntax install vim
sen syntax status
sen syntax show nano
sen syntax show vim
sen syntax show vim-ftdetect
sen syntax uninstall
```

Los archivos de resaltado van embebidos en el binario:

- **nano:** escribe `${XDG_CONFIG_HOME:-~/.config}/senion/senion.nanorc` y añade un bloque idempotente `# >>> senion syntax >>>` con la línea `include` a `~/.nanorc` (o a `~/.config/nano/nanorc` si ese archivo ya existe y `~/.nanorc` no).
- **Vim/Neovim:** escribe `~/.vim/syntax/senion.vim` y `~/.vim/ftdetect/senion.vim` (en Windows, `~/vimfiles/`). La detección se activa por la extensión `.sen`.

`install` se puede repetir sin duplicar líneas; `uninstall` solo borra archivos o bloques que coincidan con lo instalado y no toca archivos modificados por el usuario. `show` imprime el recurso embebido. Tras instalar, abre un archivo `.sen` en una sesión nueva de nano o Vim.

## `sen doctor`

```bash
sen doctor
```

Comprueba:

- versión y plataforma, arquitectura y familia;
- ruta del ejecutable y directorio actual;
- `git`, el cliente HTTP nativo y shell;
- escritura en el directorio temporal;
- compilación y ejecución de `1 + 1` en la VM;
- si el resaltado de sintaxis de nano y Vim está instalado en el usuario actual.

Si falta `git`, muestra una nota con la consecuencia. `http.*`, `fetch.*`, `ws.*`, `sen search` y `sen upgrade` no necesitan `curl` ni otros programas externos.

## `sen version`

```bash
sen version
sen -v
```

```
sen 1.0.0-beta.10
```

## `sen upgrade` y `sen uninstall`

```bash
sen upgrade
sen uninstall
```

`sen upgrade` descarga el instalador del último release junto con `SHA256SUMS` y `SHA256SUMS.ed25519`, verifica la firma Ed25519 y el SHA-256 del propio instalador con la clave pública embebida y solo entonces lo ejecuta; el instalador vuelve a verificar la firma y el binario. Después actualiza el ejecutable con el mismo comportamiento que la instalación inicial. `sen uninstall` elimina el ejecutable actual, los archivos de sintaxis instalados por `sen syntax install` y el bloque `# >>> senion >>>` que el instalador añadió al perfil del shell. No borra proyectos ni `sen_modules/`.

## `sen verify-release`

```bash
sen verify-release SHA256SUMS
sen verify-release SHA256SUMS firma.ed25519
```

Comprueba que `SHA256SUMS` está firmado con la clave Ed25519 de releases embebida en el binario. Sin segundo argumento usa `<SHA256SUMS>.ed25519`. Termina con código 1 si la firma falta, tiene un tamaño incorrecto o no es válida. El instalador y `sen upgrade` usan la misma verificación.

## Códigos de salida

| Código | Significado |
| --- | --- |
| `0` | Éxito. |
| `1` | Error de compilación, runtime, pruebas fallidas, instalación fallida o comando sin efecto. |
| `2` | Comando desconocido (se imprime la ayuda). |
| otro | `exit(n)` del programa (limitado a 0–255). |

## Variables de entorno

| Variable | Uso |
| --- | --- |
| `SENION_PATH` | Directorios adicionales para resolver imports, separados por `:` (Unix) o `;` (Windows). |
| `PATH` | Localiza `sen`, `git` y procesos lanzados con `proc.*`. |
| `HOME` / `USERPROFILE` | `os.home()`, `fs.home()` y el destino por defecto del instalador. |
| `TMPDIR` / `TEMP` / `TMP` | Directorio temporal para las respuestas HTTP. |
| `HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY`, `NO_PROXY` | Los respetan `http.*`/`fetch.*`, `ws.*` (según corresponda) y `git`. |
| `SENION_COLOR` | `always`, `never` o `auto`; controla el color de diagnósticos, `color` y `log`. |
| `NO_COLOR` | Si no está vacía, desactiva el color salvo con `SENION_COLOR=always` o `CLICOLOR_FORCE`. |
| `CLICOLOR`, `CLICOLOR_FORCE` | `CLICOLOR=0` desactiva; `CLICOLOR_FORCE` distinto de `0` fuerza. |
| `TERM` | En modo automático, `TERM=dumb` desactiva el color. |

Los diagnósticos del compilador y del runtime se colorean solo cuando stderr es una terminal (o se fuerza el color); al redirigir o en una tubería salen en texto plano. La misma decisión usan `color.*` y `log.*` por flujo.

## Flujo de trabajo típico

```bash
sen new bot
cd bot
sen run
sen check
sen test
sen add acme/telegram
```

## Siguiente paso

- [Instalación](instalacion.md)
- [El lenguaje](lenguaje.md)
- [Biblioteca estándar](biblioteca.md)
- [Paquetes](paquetes.md)
