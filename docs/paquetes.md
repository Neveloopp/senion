# Paquetes y GitHub

Senion no tiene un servidor de paquetes propio. **GitHub es el registro.** Cualquier repositorio público etiquetado con el topic `senion-package` se puede instalar con `sen add`; el código se clona en `sen_modules/` dentro del proyecto y el cargador lo resuelve con `use`.

Esto mantiene el ecosistema pequeño y transparente: publicar un paquete es crear un repositorio, y consumirlo es una orden.

## Crear un paquete

Estructura mínima:

```
saludos/
├── main.sen
├── senion.json          # opcional pero recomendado
├── README.md
└── tests/
    └── saludos.test.sen
```

`main.sen`:

```senion
fn saludar(nombre)
    return "Hola, {nombre}!"
end

fn despedir(nombre)
    return "Hasta luego, {nombre}."
end
```

`senion.json`:

```json
{
  "name": "saludos",
  "version": "1.0.0",
  "description": "Saludos y despedidas para bots y APIs",
  "entry": "main.sen",
  "dependencies": {}
}
```

El nombre del paquete es el nombre del repositorio (`saludos`). Usa el mismo valor en `name` para evitar confusión. El `entry` puede ser `main.sen`, `index.sen` u otro archivo `.sen`; si no existe `senion.json`, el cargador busca `main.sen`, `index.sen` o `saludos.sen`.

Durante el desarrollo:

```bash
sen init saludos          # crea senion.json, main.sen y tests/
cd saludos
sen test
```

### Publicar

1. Crea un repositorio público en GitHub llamado, por ejemplo, `saludos`.
2. Sube el código.
3. En GitHub, abre **About → Topics** y añade `senion-package`.
4. Publica una release o un tag, por ejemplo `v1.0.0`.
5. Comprueba la instalación desde otro proyecto:

```bash
sen add tu-usuario/saludos@v1.0.0
```

El topic es lo que usa `sen search`; sin él, el paquete se puede instalar igualmente si conoces el repositorio, pero no aparecerá en las búsquedas.

## Instalar un paquete

Dentro de un proyecto con `senion.json`:

```bash
sen add acme/saludos
sen add acme/saludos@v1.0.0
sen add acme/saludos@main
sen add https://github.com/acme/saludos
sen add github:acme/saludos
```

Formatos aceptados:

| Forma | Ejemplo |
| --- | --- |
| `owner/repo` | `sen add acme/saludos` |
| `owner/repo@ref` | `sen add acme/saludos@v1.0.0` |
| URL de GitHub | `sen add https://github.com/acme/saludos` |
| Prefijos | `github:`, `gh:`, `git+` |

`sen add` hace tres cosas:

1. Registra la dependencia en `senion.json` bajo `dependencies`.
2. Clona el repositorio en `sen_modules/<repo>/` con `git clone --depth 1` y, si hay `@ref`, `--branch <ref>`.
3. Anota el commit exacto en `senion.lock`.

Salida típica:

```
  fetch saludos from github.com/acme/saludos@v1.0.0
  ok  saludos 3f2c1ab9c4d5 installed in /home/ana/proyecto/sen_modules/saludos
Added saludos (acme/saludos@v1.0.0). Use: use "saludos"
```

Después, en el código:

```senion no-check
use "saludos"

echo(saludar("Ana"))
```

También puedes aislarlo en un espacio de nombres: `use "saludos" as saludos` y después `saludos.saludar("Ana")`. El paquete expone lo que declara con `export` (o sus nombres públicos de primer nivel).

`use "saludos"` busca primero una ruta relativa, después `sen_modules/saludos/` en el directorio actual y sus ancestros. El cargador prueba, en orden:

1. `sen_modules/saludos` (archivo exacto);
2. `sen_modules/saludos.sen`;
3. `sen_modules/saludos/index.sen`;
4. el `entry` declarado en `sen_modules/saludos/senion.json`;
5. `sen_modules/saludos/main.sen`.

## Reproducibilidad y `senion.lock`

El gestor instala **solo las dependencias declaradas en el `senion.json` del proyecto**. No resuelve dependencias transitivas. Si un paquete necesita otro, su README debe indicar los `sen add` adicionales, o el proyecto debe declararlos también.

La primera instalación de cada dependencia fija su commit en `senion.lock`:

```json
{
  "packages": {
    "saludos": {
      "commit": "3f2c1ab9c4d5e6f708192a3b4c5d6e7f8091a2b3",
      "repo": "acme/saludos"
    }
  },
  "version": 1
}
```

A partir de ahí, `sen install` clona la referencia del manifiesto y **falla si el commit no coincide** con el del lockfile. También falla si `sen_modules/<repo>/` está en otro commit. Esto protege contra una rama o etiqueta que se mueve a código distinto.

- `sen install --force` vuelve a clonar, pero sigue exigiendo el commit fijado.
- `sen add acme/saludos --update` (o `-u`) acepta el commit actual de la referencia y reescribe el lockfile. Úsalo solo después de revisar el cambio.
- `sen remove` elimina también la entrada del lockfile.
- `sen list` muestra el commit fijado entre corchetes.

El lockfile se escribe con claves ordenadas; puedes versionarlo en git. Si editas `senion.json` a mano y añades una dependencia, `sen install` fija su commit en la primera instalación (modelo TOFU: la primera descarga se confía).

## Administrar dependencias

### Listar

```bash
sen list
```

```
ok   saludos  acme/saludos@v1.0.0 [3f2c1ab9c4d5]
miss util    acme/util@main
```

`ok` indica que el directorio existe en `sen_modules/`; `miss`, que está declarado pero no instalado.

### Instalar todo

```bash
sen install
sen install --force
```

Sin `--force`, los paquetes ya presentes se dejan intactos. Con `--force`, se borran y se vuelven a clonar. Es útil tras cambiar una referencia en `senion.json` o para recuperar una instalación corrupta.

### Eliminar

```bash
sen remove saludos
```

Quita la entrada de `senion.json` y borra `sen_modules/saludos/` si existe.

### Buscar

```bash
sen search saludos
sen search telegram bot
```

La búsqueda consulta la API de GitHub:

```
https://api.github.com/search/repositories?q=<consulta>+topic:senion-package&sort=stars
```

Muestra hasta diez resultados con nombre, estrellas, descripción y la orden `sen add` lista para copiar. Usa el cliente HTTP nativo del binario y requiere conexión a `api.github.com`. GitHub limita las peticiones anónimas; si recibes un error 403, espera unos minutos.

## El manifiesto `senion.json`

```json
{
  "dependencies": {
    "saludos": "acme/saludos@v1.0.0",
    "util": "acme/util@main"
  },
  "description": "Bot de ejemplo",
  "entry": "main.sen",
  "name": "mi-bot",
  "version": "1.0.0"
}
```

- `name`: nombre del proyecto o paquete.
- `version`: versión propia; no se usa para resolver dependencias.
- `description`: texto libre.
- `entry`: archivo que ejecutan `sen run` y `sen check` cuando no se pasa uno.
- `dependencies`: mapa `nombre → owner/repo[@ref]`. También acepta objetos con `repo`/`git` y `ref`/`tag`/`branch`, que se normalizan al formato de texto.

`sen add`, `sen remove` e `sen init` reescriben el archivo con formato JSON indentado y claves ordenadas. Puedes editarlo a mano; después ejecuta `sen install`.

### Ejemplo con objeto

```json
{
  "dependencies": {
    "saludos": {
      "repo": "acme/saludos",
      "ref": "v1.0.0"
    }
  }
}
```

## Resolución de imports

El cargador (`src/loader.rs`) aplica estas reglas:

1. `./` y `../` se resuelven respecto al archivo que importa.
2. Una ruta sin prefijo se intenta relativa al archivo y después en `sen_modules/` del directorio actual y sus ancestros.
3. `SENION_PATH` añade directorios separados por `:` en Unix y `;` en Windows.
4. Para una ruta sin extensión se prueban `ruta`, `ruta.sen`, `ruta/index.sen`, el `entry` de `ruta/senion.json` y `ruta/main.sen`.
5. Cada archivo se expande una sola vez por programa.
6. Un ciclo de imports produce un error con la cadena completa de archivos.

Los módulos comparten el espacio de nombres global. No hay `export`, `import as` ni namespaces por archivo: todos los nombres de nivel superior son visibles. Por eso conviene prefijar funciones y constantes:

```senion
# saludos/main.sen
fn saludos_saludar(nombre)
    return "Hola, {nombre}!"
end
```

## Variables de entorno

| Variable | Uso |
| --- | --- |
| `SENION_PATH` | Directorios adicionales de búsqueda para imports. |
| `GIT_*`, credenciales de Git | Autenticación para repositorios privados. |
| `HTTPS_PROXY` / `HTTP_PROXY` / `NO_PROXY` | Proxy para `git` y para el cliente HTTP nativo (`sen search`, `http.*`, `fetch.*`). |

`sen add` construye una URL `https://github.com/owner/repo.git`; los repositorios privados funcionan si Git tiene credenciales configuradas (credential helper, token en `~/.git-credentials` o SSH con `insteadOf`). `sen search` solo indexa repositorios públicos.

## Seguridad

Un paquete es código que se ejecuta con los permisos de tu usuario. El gestor **no ejecuta scripts de instalación**: solo clona el repositorio. Aun así, revisa el código antes de usar paquetes de terceros, fija versiones y evita dependencias innecesarias.

Senion no firma paquetes ni verifica checksums; la confianza viene de GitHub y de la revisión del código.

## Versionado

No hay semver impuesto por el gestor. La convención recomendada:

- `vMAYOR.MENOR.PARCHE` para tags (`v1.0.0`).
- Cambios incompatibles suben `MAYOR`.
- `@main` solo para desarrollo; en producción usa tags.
- Documenta la versión compatible de Senion en el README del paquete.

## Problemas frecuentes

| Síntoma | Causa probable |
| --- | --- |
| `could not install X from ...` | Repositorio inexistente, privado sin credenciales o sin red. |
| `a different dependency named X already exists` | Ya hay una dependencia con ese nombre apuntando a otro repositorio. Usa `sen remove` primero. |
| `could not find remote branch` | El tag o rama indicada no existe. |
| `undefined name` tras `use` | El paquete no define ese nombre o el entry no es el esperado. |
| El paquete no aparece en `sen search` | Falta el topic `senion-package` o GitHub aún no lo indexó. |
| Un import circular falla | Dos archivos se importan mutuamente. Extrae lo común a un tercer módulo. |

## Siguiente paso

- [CLI](cli.md): referencia de comandos.
- [El lenguaje](lenguaje.md): módulos e imports.
- [Pruebas](pruebas.md): cómo probar un paquete antes de publicarlo.
