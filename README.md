<p align="center">
  <img src="assets/logo.svg" alt="Senion" width="560">
</p>

<p align="center">
  <strong>Pequeño lenguaje. Gran alcance.</strong><br>
  Scripting de alto nivel con compilador y VM en Rust, cero dependencias externas.
</p>

<p align="center">
  <img alt="versión" src="https://img.shields.io/badge/senion-1.0.0-22D3EE">
  <img alt="licencia" src="https://img.shields.io/badge/licencia-MIT-A3E635">
  <img alt="dependencias" src="https://img.shields.io/badge/dependencias-0-0B1220">
  <img alt="bytecode" src="https://img.shields.io/badge/bytecode-SENION01-22D3EE">
</p>

---

**Senion** es un lenguaje de scripting pensado para bots de Telegram, Discord y WhatsApp, APIs web y automatización. Tiene una sintaxis pequeña y legible, un compilador y una máquina virtual escritos en Rust, y una biblioteca estándar que ya incluye HTTP, JSON, CSV, archivos, rutas, fechas, aleatoriedad y servidor web.

No necesita runtime externo, gestor de paquetes del sistema ni dependencias de Rust. El binario `sen` compila, ejecuta y administra proyectos; GitHub actúa como registro de paquetes.

> Documentación primero en español. Hay una sección en inglés al final y guías completas en [`docs/`](docs/).

## Origen y licencia

Senion fue **creado con inteligencia artificial**. El compilador, la VM, la biblioteca estándar, la CLI, la documentación y los recursos gráficos forman parte del proyecto y se publican con la licencia MIT.

Puedes usar, modificar, redistribuir y vender Senion, en código fuente o binario, **siempre que conserves el aviso de copyright y la atribución al repositorio original**:

- Licencia: [`LICENSE`](LICENSE)
- Atribución: [`NOTICE`](NOTICE)
- Repositorio original: <https://github.com/senion-lang/senion>

La atribución debe aparecer en las copias y redistribuciones, incluida la documentación y los binarios. Si publicas una versión modificada, indica tus cambios y no la presentes como la versión oficial.

## ¿Por qué Senion?

- **Un solo binario.** `sen` incluye lexer, parser, compilador, bytecode, VM y biblioteca estándar. Sin `node_modules`, sin entorno virtual, sin demonios.
- **Pipeline-first.** `datos |> filter(...) |> map(...) |> reduce(...)` expresa transformaciones de izquierda a derecha, sin anidar llamadas.
- **Bytecode portátil.** `sen build app.sen` produce `app.senc`; `sen exec app.senc` lo ejecuta sin el código fuente.
- **Biblioteca integrada.** Texto, listas, mapas, JSON, CSV, matemáticas, sistema de archivos, fechas, aleatoriedad, procesos, HTTP cliente, servidor HTTP y URLs.
- **Bots y APIs sin frameworks.** `web.serve(...)` y `http.*` permiten escribir un webhook o una API completa en un archivo.
- **Paquetes en GitHub.** `sen add owner/repo@tag` clona el paquete en `sen_modules/` y lo deja disponible con `use "repo"`.
- **Instalación simple.** Un script, un binario, o `cargo build`. Los usuarios finales no necesitan Rust.
- **Español primero.** La documentación principal está en español; el CLI y los mensajes de error están en inglés para facilitar el trabajo en equipos internacionales.

## Instalación rápida

### Desde un clon del repositorio

```bash
git clone https://github.com/senion-lang/senion.git
cd senion
./install.sh
sen doctor
```

El instalador usa el binario incluido en `bin/sen` si la plataforma coincide, descarga una versión publicada desde GitHub si existe, o compila desde el código fuente con Cargo. Por defecto instala en `~/.local/bin`; puedes cambiarlo con `SENION_INSTALL=/ruta ./install.sh`.

### Desde el zip de distribución

```bash
unzip senion-1.0.0.zip
cd senion
./install.sh
sen doctor
```

El zip contiene una carpeta `senion/`. Al descomprimirlo, las rutas de la documentación (`docs/...`, `examples/...`, `src/...`) son las de esa carpeta del repositorio, no rutas internas de un archivo comprimido. El binario Linux x86_64 ya está en `bin/sen`; en otras plataformas, `install.sh` descarga el artefacto de la release o compila con Cargo.

Las URLs de esta documentación usan `senion-lang/senion` como repositorio canónico. Si publicas una copia en otro repositorio, actualiza las URLs o define `SENION_REPO=tu-usuario/tu-repo` al instalar.

### Con Cargo

```bash
cargo build --release
./target/release/sen doctor
```

Requisitos para compilar: Rust estable y un enlazador del sistema. No hay dependencias de crates. Para un binario Linux estático:

```bash
rustup target add x86_64-unknown-linux-musl
RUSTFLAGS='-C linker=rust-lld' cargo build --release --target x86_64-unknown-linux-musl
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
`hello.sen`, `tour.sen`, `data.sen`, `api.sen`, `telegram-bot.sen`, `discord-bot.sen`, `whatsapp-webhook.sen` e `imports/`.

## CLI

| Comando | Para qué sirve |
| --- | --- |
| `sen run [archivo.sen] [args...]` | Ejecuta un archivo, un directorio de proyecto o el proyecto actual. |
| `sen build [archivo.sen] [-o salida.senc]` | Compila a bytecode. |
| `sen exec archivo.senc [args...]` | Ejecuta bytecode compilado. |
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
| `sen doctor` | Comprueba binario, plataforma, git, curl y runtime. |
| `sen version` | Muestra la versión y el formato de bytecode. |

Cuando no se indica archivo, `sen run`, `sen build` y `sen check` buscan primero `entry` en `senion.json` y después `main.sen`. Referencia completa en [`docs/cli.md`](docs/cli.md).

## Paquetes en GitHub

Un paquete es cualquier repositorio público de GitHub etiquetado con el topic **`senion-package`**. No hay un servidor de paquetes propio: el registro es GitHub.

```bash
sen add acme/saludos@v1.0.0
sen list
sen search saludos
```

`sen add` registra la dependencia en `senion.json` y clona el repositorio en `sen_modules/saludos/`. Después, dentro del código:

```senion
use "saludos"

echo(saludar("Ana"))
```

El cargador busca primero rutas relativas, luego `sen_modules/` en el directorio actual y sus ancestros, y finalmente los directorios de `SENION_PATH`. Los imports se expanden una sola vez y los ciclos producen un error claro. Más detalles en [`docs/paquetes.md`](docs/paquetes.md).

## Bots y APIs

Senion no impone un framework. La biblioteca estándar cubre lo necesario:

- **Telegram:** `http.get_json` + long polling (`examples/telegram-bot.sen`).
- **Discord:** API REST + polling de mensajes (`examples/discord-bot.sen`).
- **WhatsApp Cloud API:** webhook con verificación y respuestas (`examples/whatsapp-webhook.sen`).
- **APIs web:** rutas, parámetros, JSON, HTML, redirecciones y archivos estáticos (`examples/api.sen`).
- **Integraciones:** ejecuta `git`, `curl` o cualquier proceso con `proc.run` / `proc.shell`.

El servidor HTTP es intencionalmente **single-threaded**, sin runtime asíncrono: suficiente para webhooks y APIs pequeñas. Para producción, colócalo detrás de un proxy inverso con HTTPS. Ver [`docs/despliegue.md`](docs/despliegue.md).

## Documentación

- [Instalación](docs/instalacion.md)
- [El lenguaje](docs/lenguaje.md)
- [Biblioteca estándar](docs/biblioteca.md)
- [Paquetes y GitHub](docs/paquetes.md)
- [CLI y herramientas](docs/cli.md)
- [Pruebas](docs/pruebas.md)
- [Arquitectura interna](docs/arquitectura.md)
- [Despliegue de APIs y bots](docs/despliegue.md)
- [Guía de marca](assets/README.md)

## Estado del proyecto

Senion **1.0.0** es una versión estable del lenguaje y su implementación de referencia:

- formato de bytecode `1`, magia `SENION01`;
- extensión de código `.sen`, bytecode `.senc`;
- compilador y VM sin dependencias de Rust;
- suite de pruebas del lenguaje en `tests/` y pruebas unitarias en `cargo test`;
- ejemplos de API y bots verificados.

El proyecto es deliberadamente pequeño. Las contribuciones que mantengan el núcleo legible, sin dependencias externas y con pruebas son bienvenidas. Consulta [`CONTRIBUTING.md`](CONTRIBUTING.md).

## English

**Senion is a small, pipeline-first scripting language for bots, APIs and automation.** It ships as a single `sen` binary with a Rust compiler/VM, zero external Rust dependencies, a bytecode format, a batteries-included standard library, and GitHub as the package registry.

```bash
git clone https://github.com/senion-lang/senion.git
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

- Source files: `.sen` · bytecode: `.senc` · binary: `sen`
- Docs are Spanish-first; the CLI and all error messages are in English.
- Start with [`docs/lenguaje.md`](docs/lenguaje.md) (Spanish) and the runnable [`examples/`](examples/).
- Packages: `sen add owner/repo@tag`, then `use "repo"`. See [`docs/paquetes.md`](docs/paquetes.md).
- Build from source: `cargo build --release` (no crates required).
- **AI origin and license:** Senion was created with artificial intelligence. It is distributed under the MIT license; redistribution must preserve the copyright notice and attribution to the original repository ([`LICENSE`](LICENSE), [`NOTICE`](NOTICE)).

## Estructura del repositorio

```
.
├── assets/              logotipo, iconos y vista social
├── bin/                 binario Linux x86_64 estático (en la distribución)
├── docs/                documentación (español)
├── examples/            programas ejecutables
├── src/                 lexer, parser, compilador, VM, CLI, paquetes
├── tests/               pruebas del lenguaje (*.test.sen)
├── .github/workflows/   CI y publicación de releases
├── install.sh           instalador multiplataforma
├── Cargo.toml           metadatos del compilador (sin dependencias)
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
