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
sen syntax install        # resaltado opcional para nano y Vim/Neovim
```

## Qué hace el instalador

1. Detecta el sistema operativo y la arquitectura.
2. Descarga `senion-<os>-<arch>.tar.gz` (o `.zip` en Windows), `SHA256SUMS` y `SHA256SUMS.ed25519` del mismo release.
3. Verifica la firma Ed25519 de `SHA256SUMS` y después el SHA-256 del binario, antes de ejecutar nada. Si no hay un verificador disponible (`sen`, `openssl`), avisa y solo comprueba el hash; con `SENION_REQUIRE_SIGNATURE=1` falla en ese caso.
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
| `SENION_REQUIRE_SIGNATURE=1` | Falla si no se puede verificar la firma Ed25519 (en vez de avisar). |
| `SENION_FORCE_BUILD=1` | Compila con Cargo desde el árbol actual. |

```bash
SENION_VERSION=1.0.0-beta.10 sh install.sh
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

PowerShell 5.1 y 7 están soportados. El instalador verifica la firma Ed25519 y el hash, copia `sen.exe`, añade la carpeta al `PATH` del usuario y ejecuta el smoke test. Si no hay `sen` ni `openssl` para comprobar la firma, avisa; con `SENION_REQUIRE_SIGNATURE=1` falla. Si SmartScreen muestra un aviso al ejecutar un binario descargado, revisa la firma y el hash del release.

## Actualizar y desinstalar

Vuelve a ejecutar el comando de instalación para actualizar. También puedes usar:

```bash
sen upgrade      # descarga e instala la última release
sen uninstall    # elimina el binario y el bloque de PATH
```

`sen upgrade` descarga `install.sh` (o `install.ps1`), `SHA256SUMS` y su firma, **verifica la firma y el hash del propio instalador** con la clave pública embebida en el binario y solo entonces lo ejecuta.

`sen uninstall` no borra proyectos ni `sen_modules/`. También elimina los archivos y el bloque de configuración creados por `sen syntax install` si siguen intactos. En Windows, el binario se elimina cuando termina el proceso.

Para el resaltado de sintaxis en editores de terminal (nano y Vim/Neovim):

```bash
sen syntax install        # todos los editores compatibles
sen syntax install nano   # solo nano
sen syntax install vim    # solo Vim/Neovim
sen syntax status
```

## Desde el código fuente

```bash
git clone https://github.com/Neveloopp/senion.git
cd senion
cargo build --release
./target/release/sen version
```

Requisitos para compilar: Rust estable, un compilador de C (la dependencia `mimalloc` se compila con `cc-rs`) y el enlazador del sistema. Las demás dependencias quedan encapsuladas en el binario. El archivo `.cargo/config.toml` define `-DMI_DEFAULT_ARENA_EAGER_COMMIT=0` para que `mimalloc` confirme memoria bajo demanda en Linux y el arranque respete el presupuesto de RSS.

Instalación local:

```bash
cargo install --path .
# o
SENION_BIN=./target/release/sen sh install.sh
```

Compilación estática para Linux (musl) con Zig como compilador cruzado de C:

```bash
rustup target add x86_64-unknown-linux-musl
ZIG=/ruta/a/zig make static
```

El objetivo `make static` usa `tools/musl-cc.sh` (que invoca `zig cc -target x86_64-linux-musl`), `RUSTFLAGS='-C linker=rust-lld'` y `CC_x86_64_unknown_linux_musl`. También puedes invocarlo a mano con esas mismas variables de entorno o apuntar `CC_x86_64_unknown_linux_musl` a un compilador de C que genere código musl.

## Verificación

```bash
sen version
sen doctor
sen -e 'echo("hola")'
```

`sen doctor` comprueba la plataforma, el ejecutable, el directorio de trabajo, `git`, el shell, la escritura en el directorio temporal, una ejecución de prueba del compilador y la VM, el cliente HTTP nativo y el estado del resaltado de sintaxis instalado.

### Firma de releases

Cada release publica `SHA256SUMS` junto a tres piezas de verificación:

| Archivo | Qué es |
| --- | --- |
| `SHA256SUMS.ed25519` | Firma Ed25519 (64 bytes) de `SHA256SUMS`; la clave pública va embebida en `sen` y en los instaladores. |
| `SHA256SUMS.asc` | La misma firma en formato GPG, para quien prefiera ese ecosistema. |
| `release-ed25519.pem` y `senion-release-key.asc` | Claves públicas. |

Verificación con el propio binario:

```bash
sen verify-release SHA256SUMS
```

Verificación manual con OpenSSL:

```bash
openssl pkeyutl -verify -pubin -inkey release-ed25519.pem -rawin \
  -in SHA256SUMS -sigfile SHA256SUMS.ed25519
```

Verificación con GPG:

```bash
gpg --verify SHA256SUMS.asc SHA256SUMS
```

El instalador verifica la firma antes que el hash; si la firma no es válida, no instala nada. `sen verify-release` forma parte del binario desde 1.0.0-beta.6.

## Problemas frecuentes

| Síntoma | Solución |
| --- | --- |
| `sen: command not found` | Abre una terminal nueva o añade el directorio de instalación al `PATH`. |
| `curl: command not found` | Instala `curl` o usa `wget`; el instalador acepta ambos. |
| `SHA-256 mismatch` | La descarga se corrompió o el release no coincide. Vuelve a intentarlo y no ejecutes el archivo. |
| `release signature is not valid` | `SHA256SUMS` o su firma fueron manipulados, o el release no corresponde a la clave publicada. No instales ese archivo. |
| `sen add` falla con «could not run git» | Instala `git` y comprueba `git --version`. |
| `http.*` devuelve `status: 0` | No hay red o DNS, el plazo se agotó o el certificado TLS no es válido. El campo `error` contiene el detalle; `http.*` y `fetch.*` no usan `curl`. |
| Termux no resuelve nombres | Asegúrate de usar el binario `android-aarch64`, no el de Linux musl. |
| Windows no reconoce `sen` | Abre una terminal nueva para refrescar el `PATH` del usuario. |

## Siguiente paso

- [El lenguaje](lenguaje.md): sintaxis y semántica.
- [CLI](cli.md): todos los comandos.
- [Paquetes](paquetes.md): GitHub como registro.
