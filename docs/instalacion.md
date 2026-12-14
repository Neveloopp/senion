# Instalación

Senion se distribuye como un único binario llamado `sen`. No necesita runtime, máquina virtual del sistema ni dependencias de Rust.

Linux, macOS, Termux y WSL:

```bash
curl -fsSL https://github.com/Neveloopp/senion/releases/latest/download/install.sh | sh
```

Windows (PowerShell):

```powershell
irm https://github.com/Neveloopp/senion/releases/latest/download/install.ps1 | iex
```

Después, en una terminal nueva si el instalador tuvo que añadir la carpeta al `PATH`:

```bash
sen run archivo.sen
```

## Qué hace el instalador

1. Detecta el sistema operativo y la arquitectura.
2. Descarga `senion-<os>-<arch>.tar.gz` (o `.zip` en Windows) y `SHA256SUMS` del mismo release.
3. Verifica el SHA-256 antes de ejecutar nada.
4. Instala el binario en una carpeta escribible que ya esté en el `PATH`:
   - Termux: `$PREFIX/bin`;
   - root en Linux: `/usr/local/bin`;
   - resto: `~/.local/bin`.
5. Si la carpeta elegida no estaba en el `PATH`, añade un bloque marcado al perfil del shell (`.bashrc`, `.zshrc`, `.profile` o `config.fish`) y avisa de que hace falta abrir una terminal nueva.
6. Ejecuta `sen doctor` y un `echo("hola")` para comprobar que el binario funciona.
7. Termina con `Listo: usa sen run archivo.sen`.

En Windows instala en `%LOCALAPPDATA%\Programs\senion` y modifica el `PATH` del usuario, sin administrador.

## Versiones y directorios

| Variable | Efecto |
| --- | --- |
| `SENION_VERSION` | Instala una versión concreta en lugar de la última. |
| `SENION_INSTALL_DIR` | Cambia el directorio de destino. |
| `SENION_REPO` | Cambia el repositorio de GitHub (por defecto `Neveloopp/senion`). |
| `SENION_BIN` | Instala un binario local; no descarga. Útil en CI. |
| `SENION_BASE_URL` | Cambia la URL base de descarga (espejos y pruebas). |
| `SENION_FORCE_BUILD=1` | Compila con Cargo desde el árbol actual. |

```bash
SENION_VERSION=1.0.0-beta.6 sh install.sh
SENION_INSTALL_DIR="$HOME/bin" sh install.sh
```

El instalador nunca usa `sudo` por su cuenta. Si quieres instalar en una carpeta del sistema, ejecútalo con los permisos que correspondan y `SENION_INSTALL_DIR`.

## Termux

Termux usa el binario `senion-android-aarch64.tar.gz`, enlazado con la libc de Android. No uses el binario musl de Linux: en Android no existe `/etc/resolv.conf` y la resolución de nombres puede fallar.

```bash
pkg install curl tar
curl -fsSL https://github.com/Neveloopp/senion/releases/latest/download/install.sh | sh
sen run archivo.sen
```

Si `$PREFIX/bin` ya está en el `PATH`, el comando funciona en la misma sesión.

## Windows

PowerShell 5.1 y 7 están soportados. El instalador verifica el hash, copia `sen.exe`, añade la carpeta al `PATH` del usuario y ejecuta el smoke test. Si SmartScreen muestra un aviso al ejecutar un binario descargado, revisa la firma y el hash del release.

## Actualizar y desinstalar

Vuelve a ejecutar el comando de instalación para actualizar. También puedes usar:

```bash
sen upgrade      # descarga e instala la última release
sen uninstall    # elimina el binario y el bloque de PATH
```

`sen uninstall` no borra proyectos ni `sen_modules/`. En Windows, el binario se elimina cuando termina el proceso.

## Desde el código fuente

```bash
git clone https://github.com/Neveloopp/senion.git
cd senion
cargo build --release
./target/release/sen version
```

Instalación local:

```bash
cargo install --path .
# o
SENION_BIN=./target/release/sen sh install.sh
```

Compilación estática para Linux:

```bash
rustup target add x86_64-unknown-linux-musl
RUSTFLAGS='-C linker=rust-lld' cargo build --release --target x86_64-unknown-linux-musl
```

## Verificación

```bash
sen version
sen doctor
sen -e 'echo("hola")'
```

`sen doctor` comprueba la plataforma, el ejecutable, el directorio de trabajo, `git`, `curl`, el shell, la escritura en el directorio temporal y una ejecución de prueba del compilador y la VM.

## Problemas frecuentes

| Síntoma | Solución |
| --- | --- |
| `sen: command not found` | Abre una terminal nueva o añade el directorio de instalación al `PATH`. |
| `curl: command not found` | Instala `curl` o usa `wget`; el instalador acepta ambos. |
| `SHA-256 mismatch` | La descarga se corrompió o el release no coincide. Vuelve a intentarlo y no ejecutes el archivo. |
| `sen add` falla con «could not run git» | Instala `git` y comprueba `git --version`. |
| `http.*` devuelve `status: 0` | `curl` no está instalado, no hay red o el certificado TLS no es válido. El campo `error` contiene el detalle. |
| Termux no resuelve nombres | Asegúrate de usar el binario `android-aarch64`, no el de Linux musl. |
| Windows no reconoce `sen` | Abre una terminal nueva para refrescar el `PATH` del usuario. |

## Siguiente paso

- [El lenguaje](lenguaje.md): sintaxis y semántica.
- [CLI](cli.md): todos los comandos.
- [Paquetes](paquetes.md): GitHub como registro.
