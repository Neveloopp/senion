# Resaltado de sintaxis para archivos `.sen`

Este directorio contiene los archivos de resaltado de sintaxis para GNU nano y para Vim/Neovim. El binario `sen` los lleva embebidos, así que no hace falta copiarlos a mano.

## Instalación automática

```bash
sen syntax install          # nano + Vim/Neovim para el usuario actual
sen syntax install nano     # solo nano
sen syntax install vim      # solo Vim/Neovim
```

`sen syntax install` es idempotente: puedes ejecutarlo varias veces sin duplicar líneas.

### Qué instala

| Editor | Archivo generado | Configuración |
| --- | --- | --- |
| GNU nano | `$XDG_CONFIG_HOME/senion/senion.nanorc` (por defecto `~/.config/senion/senion.nanorc`) | Bloque `# >>> senion syntax >>>` en `~/.nanorc` (o en `$XDG_CONFIG_HOME/nano/nanorc` si ya existe y `~/.nanorc` no). |
| Vim / Neovim | `~/.vim/syntax/senion.vim` y `~/.vim/ftdetect/senion.vim` (en Windows, `~/vimfiles/...`) | Detección automática por extensión `.sen`. |

Abre un archivo `.sen` con `nano archivo.sen` o `vim archivo.sen` y el resaltado se activa solo. Si nano o Vim ya estaban abiertos, ciérralos y vuelve a abrirlos.

## Otros comandos

```bash
sen syntax status           # muestra qué está instalado
sen syntax show nano        # imprime el archivo de nano
sen syntax show vim         # imprime el archivo de sintaxis de Vim
sen syntax show vim-ftdetect
sen syntax uninstall        # quita lo instalado por sen syntax install
```

## Instalación manual

- **nano:** copia `syntax/nano/senion.nanorc` a `~/.config/senion/senion.nanorc` y añade `include "~/.config/senion/senion.nanorc"` a `~/.nanorc`.
- **Vim/Neovim:** copia `syntax/vim/syntax/senion.vim` a `~/.vim/syntax/` y `syntax/vim/ftdetect/senion.vim` a `~/.vim/ftdetect/`.

Los archivos fuente de este directorio son los mismos que `sen` embebe en el binario.
