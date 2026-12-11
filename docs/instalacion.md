# Instalación

Senion se distribuye como un único binario llamado `sen`. No necesita runtime, máquina virtual del sistema ni dependencias de Rust. Las herramientas opcionales `git` y `curl` amplían funcionalidad (paquetes y HTTP), pero no son necesarias para ejecutar programas locales.

## Requisitos

| Uso | Requisitos |
| --- | --- |
| Ejecutar programas | Un sistema Linux, macOS o Windows y el binario `sen`. |
| Paquetes de GitHub (`sen add`, `sen install`, `sen search`) | `git` y `curl` en `PATH`. |
| Cliente HTTP (`http.*`) | `curl` en `PATH`. |
| Compilar desde el código fuente | Rust estable reciente (probado con 1.75+) y un enlazador del sistema. |

Senion no usa crates externos: `cargo build` no descarga dependencias de Rust.

## Instalación desde el zip de distribución

El zip contiene una carpeta `senion/` con el código, la documentación, los ejemplos, los recursos de marca y un binario Linux x86_64 estático en `bin/sen`.

```bash
unzip senion-1.0.0.zip
cd senion
./install.sh
```

Las rutas que aparecen en esta documentación (`docs/...`, `src/...`, `examples/...`) son las de la carpeta del repositorio una vez descomprimida. No son rutas internas del zip.

El instalador copia el binario a `~/.local/bin` (o al directorio indicado en `SENION_INSTALL`) y comprueba que se pueda ejecutar. Si el binario incluido no corresponde a tu plataforma, intenta descargar el artefacto de la versión publicada o, como último recurso, compila con Cargo.

Añade el directorio a tu `PATH` si aún no está:

```bash
# bash / zsh
export PATH="$HOME/.local/bin:$PATH"
```

Para hacerlo permanente, añade esa línea a `~/.bashrc`, `~/.zshrc` o el perfil equivalente. En Windows, el instalador deja `sen.exe` en `%USERPROFILE%\.local\bin`; añade esa carpeta al `PATH` desde la configuración del sistema.

## Instalación desde un clon del repositorio

```bash
git clone https://github.com/senion-lang/senion.git
cd senion
./install.sh
sen doctor
```

También puedes compilar directamente:

```bash
cargo build --release
./target/release/sen version
```

## Instalación con Cargo

```bash
cargo install --path .
sen version
```

`cargo install` coloca el binario en `~/.cargo/bin`. Asegúrate de que ese directorio esté en `PATH`.

## Instalación con el script remoto

Si el repositorio está publicado y tiene releases:

```bash
curl -fsSL https://raw.githubusercontent.com/senion-lang/senion/main/install.sh | sh
```

El script detecta el sistema operativo y la arquitectura, descarga el binario de la release correspondiente si existe y, si no, intenta compilar el código fuente.

## Variables del instalador

| Variable | Efecto |
| --- | --- |
| `SENION_INSTALL` | Directorio de destino. Por defecto `$HOME/.local/bin`. |
| `SENION_VERSION` | Versión a descargar de GitHub. Por defecto la del `Cargo.toml` o `1.0.0`. |
| `SENION_BIN` | Ruta a un binario concreto; omite la detección y las descargas. |
| `SENION_FORCE_BUILD=1` | Ignora binarios incluidos y descargas; compila con Cargo. |
| `SENION_NO_BUILD=1` | Falla si no hay binario o descarga disponible, en lugar de compilar. |
| `SENION_REPO` | Repositorio de GitHub para las descargas. Por defecto `senion-lang/senion`. |

Ejemplos:

```bash
# Instalar en /usr/local/bin (puede requerir sudo)
sudo env SENION_INSTALL=/usr/local/bin ./install.sh

# Forzar compilación local
SENION_FORCE_BUILD=1 ./install.sh

# Usar un binario ya compilado
SENION_BIN=./target/release/sen ./install.sh
```

## Compilación estática para Linux

El binario incluido en la distribución se compila con el target musl y `rust-lld`, de modo que funciona en la mayoría de distribuciones sin glibc:

```bash
rustup target add x86_64-unknown-linux-musl
RUSTFLAGS='-C linker=rust-lld' cargo build --release --target x86_64-unknown-linux-musl
cp target/x86_64-unknown-linux-musl/release/sen bin/sen
```

En macOS y Windows se compila de forma nativa:

```bash
cargo build --release
```

## Verificación

```bash
sen version
sen doctor
```

`sen version` muestra la versión y el formato de bytecode. `sen doctor` comprueba la plataforma, el ejecutable, el directorio de trabajo, `git`, `curl`, el shell, la escritura en el directorio temporal y una ejecución de prueba del compilador y la VM.

Salida típica:

```
Senion 1.0.0
  bytecode format  1
  platform         linux / x86_64 (unix)
  executable       /home/ana/.local/bin/sen
  working dir      /home/ana/proyecto
  git              git version 2.43.0
  curl             curl 8.5.0 ...
  shell            shell ok
  temp directory   writable
  runtime          ok
```

Prueba rápida:

```bash
sen run examples/hello.sen
sen test tests
```

## Instalación manual

Copia el binario a cualquier directorio de tu `PATH`:

```bash
install -m 755 bin/sen ~/.local/bin/sen
# o
cp bin/sen ~/.local/bin/sen && chmod +x ~/.local/bin/sen
```

No hay archivos de configuración globales ni pasos de activación.

## Desinstalación

```bash
rm ~/.local/bin/sen
```

Los proyectos y sus `sen_modules/` se eliminan como cualquier carpeta. Senion no escribe fuera del proyecto salvo el binario y los archivos temporales de HTTP, que se borran al terminar cada petición.

## Problemas frecuentes

| Síntoma | Solución |
| --- | --- |
| `sen: command not found` | Añade `~/.local/bin` a `PATH` o instala en un directorio que ya esté en `PATH`. |
| `Permission denied` | Ejecuta `chmod +x ~/.local/bin/sen` o revisa los permisos del directorio de destino. |
| `sen add` falla con «could not run git» | Instala `git` y comprueba `git --version`. |
| `sen search` falla con «could not run curl» | Instala `curl` o revisa la conexión a `api.github.com`. |
| `http.*` devuelve `status: 0` | `curl` no está instalado, no hay red o el certificado TLS no es válido. El campo `error` contiene el detalle. |
| El binario no arranca en Linux antiguo | Usa el binario musl estático de la release o compila desde el código fuente. |
| Windows no reconoce `sen` | Usa `sen.exe` y añade `%USERPROFILE%\.local\bin` al `PATH`. |

## Siguiente paso

- [El lenguaje](lenguaje.md): sintaxis y semántica.
- [CLI](cli.md): todos los comandos.
- [Paquetes](paquetes.md): GitHub como registro.
