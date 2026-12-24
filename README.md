<p align="center">
  <img src="assets/logo.svg" alt="Senion" width="560">
</p>

<p align="center">
  <strong>Pequeño lenguaje. Gran alcance.</strong> Scripting de alto nivel con compilador y VM en Rust, sin dependencias en tiempo de ejecución.
</p>

```bash
curl -fsSL https://github.com/Neveloopp/senion/releases/latest/download/install.sh | sh   # Linux, macOS y Termux
irm https://github.com/Neveloopp/senion/releases/latest/download/install.ps1 | iex        # Windows (PowerShell)
```

<p align="center">
  <img alt="versión" src="https://img.shields.io/badge/senion-1.0.0--beta.12-22D3EE">
  <img alt="licencia" src="https://img.shields.io/badge/licencia-MIT-A3E635">
  <img alt="runtime" src="https://img.shields.io/badge/runtime-sin%20dependencias-0B1220">
  <img alt="artefactos" src="https://img.shields.io/badge/artefactos-sin%20cach%C3%A9-22D3EE">
</p>

---

**Senion** es un lenguaje de scripting pensado para bots de Telegram, Discord y WhatsApp, APIs web y automatización. Tiene una sintaxis pequeña y legible, un compilador y una máquina virtual escritos en Rust, y una biblioteca estándar que ya incluye HTTP, JSON, CSV, archivos, rutas, fechas, aleatoriedad y servidor web.

No necesita runtime externo ni gestor de paquetes del sistema. El binario `sen` compila en memoria, ejecuta y administra proyectos; GitHub actúa como registro de paquetes.

> Documentación primero en español. Hay una sección en inglés al final y guías completas en [`docs/`](docs/).

## Origen y licencia

Senion fue **creado con inteligencia artificial**. El compilador, la VM, la biblioteca estándar, la CLI, la documentación y los recursos gráficos forman parte del proyecto y se publican con la licencia MIT.

Puedes usar, modificar, redistribuir y vender Senion, en código fuente o binario, **siempre que conserves el aviso de copyright y la atribución al repositorio original**:

- Licencia: [`LICENSE`](LICENSE)
- Atribución: [`NOTICE`](NOTICE)
- Repositorio original: <https://github.com/Neveloopp/senion>

La atribución debe aparecer en las copias y redistribuciones, incluida la documentación y los binarios. Si publicas una versión modificada, indica tus cambios y no la presentes como la versión oficial.

## ¿Por qué Senion?

- **Un solo binario.** `sen` incluye lexer, parser, compilador, VM y biblioteca estándar. Sin `node_modules`, sin entorno virtual, sin demonios.
- **Pipeline-first.** `datos |> filter(...) |> map(...) |> reduce(...)` expresa transformaciones de izquierda a derecha, sin anidar llamadas.
- **Ejecución directa.** `sen app.sen` o `sen run app.sen` ejecutan el código sin generar `.senc`, cachés ni ningún otro artefacto. Lo único que existe es el texto `.sen`.
- **Biblioteca integrada.** Texto, listas, mapas, JSON, CSV, matemáticas, sistema de archivos, fechas, aleatoriedad, procesos, HTTP cliente nativo con TLS, servidor HTTP, URLs, color/ANSI, registro con niveles, versiones semánticas, formato legible y estadística descriptiva.
- **HTTP sin dependencias externas.** `http.*` y `fetch.*` comparten un cliente HTTP/1.1 nativo (sockets propios + `rustls`): todos los métodos, JSON, bytes, formularios, multipart en streaming, descargas por bloques, proxies, redirecciones, chunked, gzip/deflate, CA personalizada, mTLS, keep-alive con reutilización de conexiones, `max_body` y `throw`. No necesitan `curl`.
- **Diagnósticos legibles.** Los errores de compilación y runtime se colorean en terminal y quedan en texto plano al redirigir; `SENION_COLOR`, `NO_COLOR` y `CLICOLOR*` controlan el comportamiento.
- **Resaltado de sintaxis.** `sen syntax install` instala archivos embebidos para nano y Vim/Neovim con detección de `.sen`.
- **Bots y APIs sin frameworks.** `web.serve(...)` y `http.*` permiten escribir un webhook o una API completa en un archivo.
- **Paquetes en GitHub.** `sen add owner/repo@tag` clona el paquete en `sen_modules/` y lo deja disponible con `use "repo"`.
- **Instalación simple.** Un script, un binario, o `cargo build`. Los usuarios finales no necesitan Rust.
- **Español primero.** La documentación principal está en español; el CLI y los mensajes de error están en inglés para facilitar el trabajo en equipos internacionales.

## Instalación rápida

### Desde un clon del repositorio

```bash
git clone https://github.com/Neveloopp/senion.git
cd senion
./install.sh
sen doctor
```

El instalador descarga el binario de la release que corresponde a tu plataforma, verifica la firma Ed25519 de `SHA256SUMS` y el SHA-256 del archivo. Si no existe un binario publicado, compila desde el código fuente con Cargo. Por defecto instala en una carpeta que ya esté en el `PATH`; puedes cambiarlo con `SENION_INSTALL_DIR=/ruta ./install.sh`.

### Desde el zip de distribución

```bash
unzip senion-1.0.0-beta.12.zip
cd senion
./install.sh
sen doctor
```

El zip contiene una carpeta `senion/`. Al descomprimirlo, las rutas de la documentación (`docs/...`, `examples/...`, `src/...`) son las de esa carpeta del repositorio, no rutas internas de un archivo comprimido. El instalador descarga el binario de la release para tu plataforma o compila con Cargo.

Las URLs de esta documentación usan `Neveloopp/senion` como repositorio canónico. Si publicas una copia en otro repositorio, actualiza las URLs o define `SENION_REPO=tu-usuario/tu-repo` al instalar.

### Con Cargo

```bash
cargo build --release
./target/release/sen doctor
```

Requisitos para compilar: Rust estable, un compilador de C (para el asignador `mimalloc`) y el enlazador del sistema. Las dependencias quedan encapsuladas en el binario. Para un binario Linux estático (musl), usa Zig como compilador cruzado de C mediante el wrapper del repositorio:

```bash
rustup target add x86_64-unknown-linux-musl
ZIG=/ruta/a/zig make static
```

Más detalles en [`docs/instalacion.md`](docs/instalacion.md).

## 60 segundos de Senion

Crea un proyecto y ejecútalo:

```bash
sen new hola
cd hola
sen run
```

`main.sen` se ve así:

```senion
# Senion: pequeño lenguaje, gran alcance.
nombre := os.env("USER", "mundo")
echo("Hola, {nombre}!")

fn main()
    echo("Senion {os.version} corre en {os.platform}/{os.arch}.")
end
```

Un pipeline real:

```senion
numeros := 1..=20

resultado := numeros
    |> filter(n -> n % 2 == 0)
    |> map(n -> n * n)
    |> reduce(0, (total, n) -> total + n)

echo("Suma de cuadrados pares: {resultado}")
```

Una API HTTP completa:

```senion
web.serve(8080, fn(req)
    when req.path == "/health" then
        return web.json({ok: true, servicio: "senion"})
    end

    params := web.match("/users/:id", req.path)
    when params != nil then
        return web.json({id: params.id, nombre: "Usuario {params.id}"})
    end

    return web.not_found()
end)
```

```bash
sen run api.sen
curl http://127.0.0.1:8080/health
```

Más ejemplos listos para ejecutar en [`examples/`](examples/):
`hello.sen`, `tour.sen`, `data.sen`, `logging.sen`, `api.sen`, `telegram-bot.sen`, `discord-bot.sen`, `whatsapp-webhook.sen` e `imports/`.

## CLI

| Comando | Para qué sirve |
| --- | --- |
| `sen archivo.sen [args...]` | Atajo de `sen run`. |
| `sen run [archivo.sen] [args...]` | Ejecuta un archivo, un directorio de proyecto o el proyecto actual. |
| `sen -e '<código>'` | Ejecuta código escrito en la línea de comandos. |
| `sen -` | Ejecuta código leído de la entrada estándar. |
| `sen check [archivo.sen\|dir\|-]` | Analiza y compila sin ejecutar. |
| `sen test [ruta...]` | Ejecuta archivos `*.test.sen`. |
| `sen repl` | Sesión interactiva con `:help`, `:vars`, `:clear`, `:quit`. |
| `sen new <nombre>` | Crea un proyecto con `main.sen`, `tests/` y `senion.json`. |
| `sen init [nombre]` | Añade un proyecto al directorio actual. |
| `sen add <owner/repo[@ref]>` | Instala y registra un paquete de GitHub. |
| `sen install [--force]` | Instala las dependencias registradas. |
| `sen remove <nombre>` | Elimina una dependencia. |
| `sen list` | Lista dependencias y si están instaladas. |
| `sen search <texto>` | Busca paquetes con el topic `senion-package`. |
| `sen syntax install [nano\|vim\|all]` | Instala el resaltado de sintaxis para nano y Vim/Neovim. |
| `sen syntax status\|show\|uninstall` | Consulta, imprime o quita el resaltado instalado. |
| `sen doctor` | Comprueba binario, plataforma, git, cliente HTTP nativo, runtime y sintaxis. |
| `sen version` | Muestra la versión. |

Cuando no se indica archivo, `sen run` y `sen check` buscan primero `entry` en `senion.json` y después `main.sen`. Sin argumentos, `sen` abre el REPL. Referencia completa en [`docs/cli.md`](docs/cli.md).

## Paquetes en GitHub

Un paquete es cualquier repositorio público de GitHub etiquetado con el topic **`senion-package`**. No hay un servidor de paquetes propio: el registro es GitHub.

```bash
sen add acme/saludos@v1.0.0
sen list
sen search saludos
```

`sen add` registra la dependencia en `senion.json` y clona el repositorio en `sen_modules/saludos/`. Después, dentro del código:

```senion no-check
use "saludos"

echo(saludar("Ana"))
```

El cargador busca primero rutas relativas, luego `sen_modules/` en el directorio actual y sus ancestros, y finalmente los directorios de `SENION_PATH`. Los imports se expanden una sola vez y los ciclos producen un error claro. Más detalles en [`docs/paquetes.md`](docs/paquetes.md).

## Bots y APIs

Senion no impone un framework. La biblioteca estándar cubre lo necesario:

- **Telegram:** `http.get_json`/`post_json` (o `fetch.*`) + long polling (`examples/telegram-bot.sen`).
- **Discord:** API REST + polling de mensajes (`examples/discord-bot.sen`).
- **WhatsApp Cloud API:** webhook con verificación y respuestas (`examples/whatsapp-webhook.sen`).
- **APIs web:** rutas, parámetros, JSON, HTML, redirecciones y archivos estáticos (`examples/api.sen`).
- **WebSockets:** cliente `ws.connect` para `ws://` y `wss://`.
- **Concurrencia aislada:** `tasks.spawn` ejecuta otra VM en un hilo y los canales `tasks.*` copian datos, sin memoria compartida.
- **Criptografía:** hashes, HMAC, base64 y aleatoriedad con `crypto.*`.
- **Integraciones:** ejecuta `git` o cualquier proceso con `proc.run` / `proc.shell`.

El servidor HTTP acepta conexiones, lee y escribe en hilos de trabajo, pero ejecuta el handler de una en una en cada VM. Así una conexión lenta no bloquea al resto. Para WebSocket + HTTP simultáneos, `tasks.spawn` crea otra VM aislada y los canales copian datos entre ambas. El servidor soporta keep-alive y TLS con `tls: {cert, key}`; para producción, colócalo detrás de un proxy inverso. Como cliente, en cambio, `http.*`, `fetch.*` y `ws.*` negocian TLS por sí solos, sin `curl`. Ver [`docs/despliegue.md`](docs/despliegue.md).

## Documentación

- [Instalación](docs/instalacion.md)
- [El lenguaje](docs/lenguaje.md)
- [Biblioteca estándar](docs/biblioteca.md)
- [Paquetes y GitHub](docs/paquetes.md)
- [CLI y herramientas](docs/cli.md)
- [Pruebas](docs/pruebas.md)
- [Rendimiento](docs/rendimiento.md)
- [Arquitectura interna](docs/arquitectura.md)
- [Despliegue de APIs y bots](docs/despliegue.md)
- [Guía de marca](assets/README.md)

## Estado del proyecto

Senion **1.0.0-beta.12** es una beta pública en desarrollo. **No está listo para producción:** la lista viva de hallazgos abiertos y su estado está en [`docs/PROGRESO.md`](docs/PROGRESO.md). Ya incluye `bytes`, respuestas binarias, descarga por streaming, `multipart/form-data`, y módulos nativos `crypto`, `http` y `fetch` (HTTP/1.1 y TLS propios, sin `curl`), `ws` (WebSocket), `regex`, `tasks` (VMs aisladas con canales), `color`/`ansi`, `log`, `semver`, `fmt` y `stats`, además de diagnósticos coloreados y resaltado de sintaxis para nano y Vim/Neovim. Los objetivos de arranque, memoria y velocidad se aplican como presupuestos en [`tools/bench.py`](tools/bench.py) sobre el binario musl publicado: tiempos ≤3× CPython 3.13, «hola mundo» ≤6 MiB de RSS y binario ≤8 MiB con TLS. Los números están en [`docs/rendimiento.md`](docs/rendimiento.md) y [`docs/arquitectura.md`](docs/arquitectura.md#rendimiento-y-recursos).

- código fuente `.sen` en texto; sin `.senc`, cachés ni formatos binarios propios;
- compilación a bytecode en memoria y ejecución directa con `sen run` o `sen archivo.sen`;
- acceso opcional `?.` / `?.[]` y coalescencia segura con `??`;
- servidor HTTP con lectura concurrente y handler secuencial en la VM;
- límites de profundidad y de tamaño para entradas hostiles;
- suite de pruebas del lenguaje en `tests/` y pruebas unitarias en `cargo test`.

El proyecto es deliberadamente pequeño. Las contribuciones que mantengan el núcleo legible y con pruebas son bienvenidas. Consulta [`CONTRIBUTING.md`](CONTRIBUTING.md).

## English

**Senion is a small, pipeline-first scripting language for bots, APIs and automation.** It ships as a single `sen` binary with a Rust compiler/VM, no runtime dependencies, no cache or binary artifacts, a batteries-included standard library, and GitHub as the package registry. This is `1.0.0-beta.12`, not a stable release.

```bash
git clone https://github.com/Neveloopp/senion.git
cd senion
./install.sh
sen doctor
```

```senion
nombres := ["Ana", "Luis", "Marta"]

nombres
    |> map(n -> upper(n))
    |> each(n -> echo("Hola, {n}!"))
```

- Source files: `.sen` · binary: `sen` · no cache or bytecode files
- Docs are Spanish-first; the CLI and all error messages are in English.
- Start with [`docs/lenguaje.md`](docs/lenguaje.md) (Spanish) and the runnable [`examples/`](examples/).
- Packages: `sen add owner/repo@tag`, then `use "repo"`. See [`docs/paquetes.md`](docs/paquetes.md).
- Build from source: `cargo build --release`.
- **AI origin and license:** Senion was created with artificial intelligence. It is distributed under the MIT license; redistribution must preserve the copyright notice and attribution to the original repository ([`LICENSE`](LICENSE), [`NOTICE`](NOTICE)).

## Estructura del repositorio

```
.
├── assets/              logotipo, iconos y vista social
├── docs/                documentación (español)
├── examples/            programas ejecutables
├── src/                 lexer, parser, compilador, VM, CLI, paquetes
├── syntax/              resaltado de sintaxis para nano y Vim/Neovim
├── tests/               pruebas del lenguaje (*.test.sen)
├── tools/               comprobación de bloques de documentación
├── .github/workflows/   CI y publicación de releases
├── install.sh           instalador para Linux, macOS y Termux
├── install.ps1          instalador para Windows
├── Cargo.toml           metadatos del compilador
├── LICENSE / NOTICE     licencia MIT y atribución
├── SECURITY.md          política de seguridad
└── Makefile             atajos de desarrollo y distribución
```

## Licencia y atribución

MIT. Consulta [`LICENSE`](LICENSE) y [`NOTICE`](NOTICE).

Senion fue creado con inteligencia artificial. La distribución y el uso comercial están permitidos siempre que se conserven el copyright y la atribución al repositorio original. No se permite eliminar los avisos de autoría ni presentar una copia modificada como la versión oficial.

<p align="center">
  <img src="assets/mark.svg" alt="" width="48"><br>
  <sub>Senion · pequeño lenguaje, gran alcance.</sub>
</p>
