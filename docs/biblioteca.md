# Biblioteca estándar

La biblioteca estándar se instala en cada VM y está disponible sin imports. Está organizada en funciones globales y espacios de nombres (`bin`, `crypto`, `text`, `lists`, `dicts`, `maps`, `json`, `csv`, `math`, `fs`, `path`, `time`, `rand`, `proc`, `os`, `http`, `fetch`, `ws`, `web`, `url`, `tasks`, `color`, `log`, `semver`, `fmt`, `stats`).

Convenciones de esta página:

- `x?` significa argumento opcional.
- `...` significa uno o más argumentos.
- Los errores se lanzan como valores de error del runtime; usa `attempt` para capturarlos.
- Los callbacks pueden declarar `(elemento)` o `(elemento, índice)`; la VM elige según la aridad de la función.

## Núcleo

| Función | Descripción |
| --- | --- |
| `echo(...)` | Escribe los valores separados por espacio y añade salto de línea. |
| `print(...)` | Igual que `echo` pero sin salto de línea. |
| `show(valor)` | Texto para el usuario. El texto de nivel superior no se entrecomilla. |
| `inspect(valor)` | Representación estructural; el texto se entrecomilla. |
| `type_of(valor)` / `typeof(valor)` | `nil`, `bool`, `int`, `float`, `text`, `bytes`, `list`, `map`, `range`, `fn` o `iterator`. |
| `str(valor)` | Convierte a texto. |
| `int(valor)` | Convierte a entero; acepta texto, float, bool y enteros. |
| `float(valor)` | Convierte a float. |
| `bool(valor)` | Verdad de Senion. |
| `bytes(valor?)` | Bytes desde texto UTF-8, otra secuencia binaria o una lista de enteros 0–255; sin argumentos devuelve bytes vacíos. |
| `len(valor)` | Longitud de texto (caracteres), bytes, lista, mapa o rango. |
| `range(fin)` / `range(inicio, fin)` / `range(inicio, fin, paso)` | Rango exclusivo. |
| `args()` | Argumentos del programa. |
| `env(nombre, por_defecto?)` | Variable de entorno. |
| `cwd()` | Directorio de trabajo actual. |
| `exit(código?)` | Termina el proceso con el código indicado. |
| `assert(condición, mensaje?)` | Error si la condición es falsa. |
| `panic(mensaje)` | Error explícito. |
| `attempt(fn)` | Ejecuta una función sin argumentos y devuelve `{ok, value}` o `{ok, error}`. |
| `input(prompt?)` | Lee una línea de la entrada estándar; `nil` al final. |
| `sleep(ms)` | Pausa el proceso. |
| `test(nombre, fn)` | Registra/ejecuta una prueba. |
| `now_ms()` | Milisegundos desde la época Unix. |

Ejemplos:

```senion
echo("Hola", "mundo")        # Hola mundo
echo(show(["a", "b"]))       # ["a", "b"]
echo(inspect("a"))           # "a"
echo(len("ñandú"))           # 5 caracteres

resultado := attempt(fn()
    return 1 / 0
end)
echo(resultado.ok)           # false
echo(resultado.error)        # division by zero
echo(resultado.error_info.message)  # division by zero
echo(resultado.error_info.line)     # línea del fallo
```

## Bytes

Espacio `bin`:

| Función | Descripción |
| --- | --- |
| `bin.to_hex(bytes)` | Hexadecimal minúsculo. |
| `bin.from_hex(texto)` | Decodifica hexadecimal; ignora espacios en blanco y exige un número par de dígitos. |
| `bin.to_text(bytes)` | Decodifica UTF-8 o falla si no es válido. |
| `bin.from_text(texto)` | Codifica texto como bytes UTF-8. |

```senion
datos := bytes([0, 15, 255])
assert(bin.to_hex(datos) == "000fff")
assert(bin.from_hex("00 0f ff") == datos)
assert(bin.to_text(bytes("ñ")) == "ñ")
```

Los bytes admiten índices, cortes, iteración, igualdad, orden lexicográfico, concatenación con `+` y repetición con `*`. Son inmutables. `fs.read_bytes` devuelve este tipo y `fs.write_bytes` acepta bytes o una lista de enteros.

## Criptografía

Espacio `crypto`. Todas las funciones aceptan `bytes` o texto (UTF-8) y devuelven hexadecimal en minúsculas, salvo donde se indique.

| Función | Descripción |
| --- | --- |
| `crypto.sha1(datos)` | SHA-1 en hexadecimal. |
| `crypto.sha256(datos)` | SHA-256 en hexadecimal. |
| `crypto.sha512(datos)` | SHA-512 en hexadecimal. |
| `crypto.hmac_sha256(clave, mensaje)` | HMAC-SHA-256 en hexadecimal. |
| `crypto.hmac_sha512(clave, mensaje)` | HMAC-SHA-512 en hexadecimal. |
| `crypto.base64_encode(datos)` | Codifica en base64 estándar con relleno. |
| `crypto.base64_decode(texto)` | Decodifica base64; falla si es inválido. Devuelve `bytes`. |
| `crypto.random_bytes(n)` | `n` bytes aleatorios del sistema (máximo 1 MB por llamada). |
| `crypto.constant_time_eq(a, b)` | Compara en tiempo constante. |

```senion
assert(crypto.sha256("abc") == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
assert(crypto.base64_decode("TWFu") == bytes("Man"))
assert(len(crypto.random_bytes(16)) == 16)
```

Se usa el proveedor criptográfico puro de RustCrypto: no hay dependencias de OpenSSL ni de una biblioteca C externa.

## Texto

Globales: `split`, `lines`, `words`, `join`, `trim`, `strip`, `trim_start`, `trim_end`, `upper`, `lower`, `capitalize`, `title`, `replace`, `starts_with`, `ends_with`, `contains`, `index_of`, `last_index_of`, `slice`, `chars`, `repeat`, `pad_left`, `pad_right`, `ord`, `chr`, `format`.

Espacio `text`: además de los anteriores, `count`, `bytes_len`, `center`, `escape_html`, `unescape_html`, `is_blank`, `format`.

| Función | Descripción |
| --- | --- |
| `split(texto, separador?)` | Divide por separador; sin separador divide por espacios; separador vacío devuelve caracteres. |
| `format(plantilla, ...valores)` / `text.format` | Rellena `{}`, `{0}` y `{nombre}` con la misma conversión que la interpolación. |
| `lines(texto)` | Divide en líneas. |
| `words(texto)` | Divide por espacios en blanco. |
| `join(iterable, separador?)` | Une valores convertidos a texto. |
| `trim(texto, caracteres?)` | Recorta espacios o el conjunto de caracteres indicado. |
| `trim_start` / `trim_end` | Recorta solo al inicio o al final. |
| `upper` / `lower` | Mayúsculas/minúsculas Unicode. |
| `capitalize(texto)` | Primera letra mayúscula, resto minúsculas. |
| `title(texto)` | Primera letra de cada palabra en mayúscula. |
| `replace(texto, buscar, reemplazo)` | Reemplaza todas las apariciones. |
| `text.replace_first(texto, buscar, reemplazo)` | Solo la primera. |
| `starts_with` / `ends_with` | Comprobaciones de prefijo/sufijo. |
| `contains(texto, aguja)` | Subcadena. |
| `index_of(texto, aguja, desde?)` | Índice en caracteres o `-1`. |
| `last_index_of(texto, aguja)` | Última aparición o `-1`. |
| `slice(texto, inicio, fin?)` | Corte por caracteres; acepta índices negativos. |
| `chars(texto)` | Lista de caracteres. |
| `repeat(texto, n)` | Repite texto. |
| `pad_left(texto, ancho, relleno)` / `pad_right` | Rellena hasta el ancho. |
| `text.center(texto, ancho, relleno)` | Centra. |
| `ord(carácter)` / `chr(código)` | Punto de código Unicode. |
| `text.count(texto, aguja)` | Cuenta apariciones no solapadas. |
| `text.bytes_len(texto)` | Longitud en bytes UTF-8. |
| `text.escape_html(texto)` / `text.unescape_html(texto)` | Escapa/desescapa HTML. |
| `text.is_blank(texto)` | Verdadero si solo hay espacios o está vacío. |

```senion
echo(split("a,b,c", ","))          # ["a", "b", "c"]
echo(join(["a", "b"], " | "))      # a | b
echo(capitalize("hOLA"))           # Hola
echo(title("hola mundo"))          # Hola Mundo
echo(pad_left("7", 3, "0"))       # 007
echo(text.center("x", 5, "-"))     # --x--
echo(ord("A"), chr(65))            # 65 A
```

## Expresiones regulares (`regex`)

El motor es el crate `regex`: búsqueda en tiempo lineal, sin retroceso exponencial. Los patrones usan la sintaxis de Rust; los grupos se escriben `(...)` y los grupos con nombre `(?<nombre>...)`.

| Función | Descripción |
| --- | --- |
| `regex.is_match(patrón, texto)` | `true` si el patrón aparece en el texto. |
| `regex.find(patrón, texto)` | Primera coincidencia `{text, start, end}` (índices en caracteres) o `nil`. |
| `regex.find_all(patrón, texto)` | Lista con todas las coincidencias, sin solaparse. |
| `regex.captures(patrón, texto)` | Coincidencia con `groups` (lista, grupo 0 incluido) y `named` (mapa), o `nil`. |
| `regex.replace(patrón, texto, reemplazo)` | Sustituye todas las coincidencias; `$1`, `${nombre}` y `$$` en el reemplazo. |
| `regex.replace_first(patrón, texto, reemplazo)` | Solo la primera coincidencia. |
| `regex.split(patrón, texto)` | Divide el texto por las coincidencias. |

```senion
m := regex.find("[0-9]+", "pedido 42 listo")
echo(m.text, m.start)                    # 42 7

c := regex.captures("(?<clave>[a-z]+)=([0-9]+)", "edad=42")
echo(c.named.clave, c.groups[2])         # edad 42
echo(regex.replace("[0-9]+", "a1b22", "#"))  # a#b#
```

Un patrón inválido produce un error en tiempo de ejecución, capturable con `attempt`. Para escapar barras en patrones con comillas dobles usa `\\`, o comillas simples.

## Listas y colecciones

Globales: `map`, `filter`, `reject`, `each`, `reduce`, `find`, `find_index`, `any`, `all`, `count`, `sum`, `min`, `max`, `sort`, `sort_by`, `reverse`, `take`, `drop`, `take_while`, `drop_while`, `zip`, `enumerate`, `flatten`, `flat_map`, `unique`, `group_by`, `chunk`, `partition`, `first`, `last`, `push`, `pop`, `shift`, `unshift`, `keys`, `values`, `items`, `get`, `set`, `has`, `delete`, `merge`, `pick`, `omit`.

Espacio `lists`: los mismos, más `fold` (alias de `reduce`), `to_map`, `from_pairs`, `entries` (alias de `items`) y `contains`.

Espacio `dicts`: `keys`, `values`, `items`, `entries`, `get`, `set`, `has`, `delete`, `merge`, `pick`, `omit`, `from_pairs`, `to_pairs`.

### Transformación

| Función | Descripción |
| --- | --- |
| `map(iterable, fn)` | Transforma cada elemento. |
| `filter(iterable, fn)` | Conserva los que cumplen. |
| `reject(iterable, fn)` | Descarta los que cumplen. |
| `each(iterable, fn)` | Ejecuta el callback y devuelve la colección original. |
| `reduce(iterable, inicial, fn)` | Acumula con valor inicial. |
| `reduce(iterable, fn)` | Acumula usando el primer elemento como inicial. |
| `flat_map(iterable, fn)` | Mapea y aplana un nivel. |
| `flatten(iterable, profundidad?)` | Aplana listas anidadas; por defecto un nivel. |
| `unique(iterable, clave?)` | Elimina duplicados, opcionalmente por clave. |
| `group_by(iterable, fn)` | Agrupa en un mapa; la clave se convierte a texto. |
| `chunk(iterable, tamaño)` | Divide en bloques. |
| `partition(iterable, fn)` | Devuelve `[cumplen, no_cumplen]`. |
| `zip(a, b, fn?)` | Empareja; con `fn(a, b)` combina. |
| `enumerate(iterable, inicio?)` | Devuelve `[[índice, valor], ...]`. |

### Búsqueda y agregación

| Función | Descripción |
| --- | --- |
| `find(iterable, fn)` | Primer elemento que cumple o `nil`. |
| `find_index(iterable, fn)` | Índice del primero o `-1`. |
| `any(iterable, fn)` / `all(iterable, fn)` | Existencia/universalidad. |
| `count(iterable, fn?)` | Cuenta elementos o los que cumplen. |
| `sum(iterable)` | Suma numérica. |
| `min(...)` / `max(...)` | Mínimo/máximo de una colección o de argumentos. |
| `first(iterable, n?)` | Primer elemento o primeros `n`. |
| `last(iterable, n?)` | Último elemento o últimos `n`. |
| `contains(colección, valor)` | Texto, lista o clave de mapa. |
| `get(colección, índice_o_clave, defecto?)` | Acceso seguro. |
| `has(mapa, clave)` | Existencia de clave. |

### Orden y cortes

| Función | Descripción |
| --- | --- |
| `sort(iterable, descendente?)` | Orden ascendente o descendente. |
| `sort_by(iterable, fn, descendente?)` | Ordena por clave calculada. |
| `reverse(iterable)` | Invierte lista, texto o rango. |
| `take(iterable, n)` / `drop(iterable, n)` | Primeros/últimos `n`. |
| `take_while(iterable, fn)` / `drop_while(iterable, fn)` | Corta mientras se cumple. |

### Mutación de listas

| Función | Descripción |
| --- | --- |
| `push(lista, ...valores)` | Añade al final; devuelve la lista. |
| `pop(lista, índice?)` | Extrae del final o de un índice. |
| `shift(lista)` | Extrae el primero. |
| `unshift(lista, ...valores)` | Inserta al inicio. |

### Mapas

| Función | Descripción |
| --- | --- |
| `keys(mapa)` / `values(mapa)` | Claves/valores en orden determinista. |
| `items(mapa)` / `entries(mapa)` | Lista de pares `[clave, valor]`. |
| `set(mapa, clave, valor)` | Inserta o reemplaza. |
| `delete(mapa, clave)` | Elimina y devuelve el valor anterior. |
| `merge(...mapas)` | Fusiona de izquierda a derecha. |
| `pick(mapa, claves)` | Submapa con las claves indicadas. |
| `omit(mapa, claves)` | Submapa sin las claves indicadas. |
| `maps.new(pares?)` | Construye un mapa desde `[[clave, valor], ...]`. |
| `maps.from_pairs(pares)` | Alias de `maps.new`. |
| `maps.to_pairs(mapa)` | Lista de pares. |
| `maps.copy(mapa)` | Copia superficial. |

```senion
xs := [3, 1, 4, 1, 5]
echo(map(xs, x -> x * 2))                # [6, 2, 8, 2, 10]
echo(filter(xs, x -> x > 2))             # [3, 4, 5]
echo(reduce(xs, 0, (a, x) -> a + x))     # 14
echo(sort(xs))                           # [1, 1, 3, 4, 5]
echo(group_by(xs, x -> x % 2))           # {"0": [4], "1": [3, 1, 1, 5]}
echo(chunk(xs, 2))                       # [[3, 1], [4, 1], [5]]
echo(partition(xs, x -> x <= 3))         # [[3, 1, 1], [4, 5]]
echo(zip([1, 2], ["a", "b"]))            # [[1, "a"], [2, "b"]]
```

## JSON

| Función | Descripción |
| --- | --- |
| `json.parse(texto)` / `json.decode` | Convierte JSON a valores Senion. |
| `json.encode(valor, pretty?)` / `json.stringify` | Serializa; `pretty` opcional. |
| `json.pretty(valor)` | JSON con indentación. |
| `json.read(ruta)` | Lee y parsea un archivo JSON. |
| `json.write(ruta, valor, pretty?)` | Escribe JSON; por defecto con indentación. |

Globales de conveniencia: `json_parse`, `json_encode`.

```senion
usuario := {id: 7, nombre: "Ana", tags: ["dev", "api"]}
texto := json.encode(usuario)
echo(texto)
echo(json.parse(texto).nombre)
json.write("usuario.json", usuario)
```

## CSV

| Función | Descripción |
| --- | --- |
| `csv.parse(texto, delimitador?)` / `csv.decode` | Devuelve filas como listas de texto. |
| `csv.encode(filas, delimitador?)` | Serializa listas de valores. |
| `csv.records(texto, delimitador?)` / `csv.parse_records` | Primera fila como cabeceras; devuelve mapas. |
| `csv.encode_records(registros, delimitador?)` | Serializa mapas; unión de cabeceras ordenada. |
| `csv.read(ruta, delimitador?)` | Lee y parsea un archivo. |
| `csv.write(ruta, filas, delimitador?)` | Escribe filas. |

Globales: `csv_parse`, `csv_encode`. Los valores leídos de CSV son siempre texto; convierte con `int()` o `float()`.

```senion
filas := csv.parse("nombre,edad\nAna,28\nLuis,34")
registros := csv.records("nombre,edad\nAna,28")
echo(registros[0].nombre)  # Ana
echo(int(registros[0].edad)) # 28
```

## Matemáticas

Espacio `math`:

`abs`, `floor`, `ceil`, `round`, `trunc`, `sqrt`, `pow`, `min`, `max`, `clamp`, `sign`, `gcd`, `lcm`, `factorial`, `hypot`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `ln`, `log`, `log10`, `exp`, `is_nan`, `is_inf`, `is_finite`.

Constantes: `math.pi`, `math.e`, `math.tau`, `math.inf`.

Globales: `abs`, `floor`, `ceil`, `round`, `trunc`, `sqrt`, `pow`, `clamp`, `sign`, `gcd`, `lcm`.

| Función | Descripción |
| --- | --- |
| `round(x, decimales?)` | Redondea; con decimales positivos devuelve float, con cero/negativos entero. |
| `clamp(x, mínimo, máximo)` | Limita al intervalo. |
| `gcd(a, b)` / `lcm(a, b)` | Máximo común divisor / mínimo común múltiplo. |
| `factorial(n)` | Factorial entero. |
| `math.log(x, base?)` | Logaritmo; `ln` es natural. |
| `math.min(...)` / `math.max(...)` | Extremos numéricos. |

```senion
echo(math.sqrt(144))       # 12.0
echo(math.round(3.14159, 2)) # 3.14
echo(math.clamp(150, 0, 100)) # 100
echo(math.gcd(24, 36))     # 12
```

## Sistema de archivos

Espacio `fs`:

| Función | Descripción |
| --- | --- |
| `fs.read(ruta)` / `fs.read_text` | Lee texto UTF-8. |
| `fs.read_or(ruta, defecto)` | Lee o devuelve el valor por defecto. |
| `fs.read_lines(ruta)` | Lista de líneas. |
| `fs.write(ruta, texto)` / `fs.write_text` | Escribe (sobrescribe). |
| `fs.write_lines(ruta, líneas)` | Escribe líneas con salto final. |
| `fs.append(ruta, texto)` | Añade al final. |
| `fs.exists` / `fs.is_file` / `fs.is_dir` | Comprobaciones. |
| `fs.remove(ruta)` / `fs.remove_all(ruta)` | Borra archivo o árbol. |
| `fs.mkdir(ruta)` / `fs.mkdir_all(ruta)` | Crea directorio(s). |
| `fs.list(ruta, completo?)` | Lista ordenada; `completo=true` devuelve rutas completas. |
| `fs.walk(ruta)` | Lista recursiva de archivos. |
| `fs.copy(origen, destino)` / `fs.rename(origen, destino)` | Copia/mueve. |
| `fs.size(ruta)` | Tamaño en bytes. |
| `fs.modified_ms(ruta)` | Fecha de modificación en ms. |
| `fs.read_bytes(ruta)` | Contenido como `bytes`. |
| `fs.write_bytes(ruta, bytes)` | Escribe bytes; también acepta una lista de enteros 0–255. |
| `fs.temp_dir()` / `fs.home()` / `fs.cwd()` | Directorios del sistema. |

Globales: `read_file`, `write_file`, `append_file`, `file_exists`, `mkdir`, `mkdir_all`, `list_dir`, `remove_file`.

```senion
ruta := path.join(fs.temp_dir(), "senion.txt")
fs.write(ruta, "hola\n")
echo(fs.read(ruta))
echo(fs.exists(ruta))
fs.remove(ruta)
```

## Rutas

Espacio `path`:

| Función | Descripción |
| --- | --- |
| `path.join(...partes)` | Une componentes con el separador del sistema. |
| `path.dirname(ruta)` | Directorio padre. |
| `path.basename(ruta)` / `path.file_name` | Nombre final. |
| `path.stem(ruta)` | Nombre sin extensión. |
| `path.ext(ruta)` / `path.extension` | Extensión sin punto (o cadena vacía). |
| `path.with_ext(ruta, ext)` | Cambia la extensión. |
| `path.absolute(ruta)` | Ruta absoluta léxica. |
| `path.clean(ruta)` / `path.normalize` | Normaliza `.` y `..` sin tocar el disco. |
| `path.exists(ruta)` | Existencia. |
| `path.is_absolute(ruta)` | ¿Es absoluta? |
| `path.separator()` | Separador del sistema. |

```senion
echo(path.join("datos", "usuarios.json"))
echo(path.ext("archivo.tar.gz"))    # gz
echo(path.with_ext("a.txt", "md"))  # a.md
```

## Tiempo

Espacio `time`:

| Función | Descripción |
| --- | --- |
| `time.now_ms()` / `time.millis()` | Milisegundos desde la época Unix. |
| `time.now_s()` / `time.seconds()` | Segundos desde la época Unix. |
| `time.monotonic_ms()` | Reloj monótono para medir duraciones. |
| `time.sleep(ms)` | Pausa en milisegundos. |
| `time.iso(ms?)` | Fecha UTC ISO 8601 (`YYYY-MM-DDTHH:MM:SSZ`). |
| `time.format(ms?, formato?, zona?)` | Formatea con patrones tipo `strftime`; por defecto ISO 8601. |
| `time.parse(texto, formato?, zona?)` | Devuelve milisegundos Unix; acepta ISO 8601 o un formato explícito. |
| `time.date(ms?)` | Fecha UTC (`YYYY-MM-DD`). |
| `time.parts(ms?)` | Mapa con año, mes, día, hora, minuto, segundo, milisegundos, día de semana y timestamp. |
| `time.weekday(ms?)` | Día de la semana: 0 = domingo. |

Globales: `now()` (segundos), `unix_ms()`, `now_ms()`, `sleep(ms)`.

```senion
inicio := time.monotonic_ms()
echo(time.iso())
echo(time.parts().year)
sleep(100)
echo(time.monotonic_ms() - inicio)
```

### Formato y zonas horarias

`time.format` y `time.parse` aceptan una zona: un nombre IANA (`"Europe/Madrid"`, `"America/New_York"`), `"UTC"` o un desplazamiento fijo (`"+02:00"`, `"-0500"`, `"+02"`). Sin zona se usa UTC. Los patrones son los de `strftime`: `%Y`, `%m`, `%d`, `%H`, `%M`, `%S`, `%z` (desplazamiento), `%F`, `%T`, entre otros.

```senion
ms := 1710057600000     # 2024-03-10 08:00 UTC
echo(time.format(ms, "%Y-%m-%d %H:%M %z", "America/New_York"))
# 2024-03-10 04:00 -0400 (ya en horario de verano)
echo(time.format(0, "%F %T", "+02:00"))     # 1970-01-01 02:00:00
echo(time.parse("2024-03-10 04:00:00", "%F %T", "America/New_York") == ms)  # true
echo(time.parse("2024-03-10T08:00:00Z"))    # 1710057600000
```

Con zona y sin formato explícito, `time.format` añade el desplazamiento (`...T04:00:00-04:00`). Si el formato contiene `%z`, `time.parse` usa el desplazamiento del propio texto. Una hora local inexistente por el cambio de horario es un error; una hora repetida se resuelve al instante más temprano.

## Aleatoriedad

Espacio `rand`:

| Función | Descripción |
| --- | --- |
| `rand.float()` / `rand.float(máximo)` / `rand.float(mínimo, máximo)` | Float aleatorio. |
| `rand.int(mínimo, máximo)` | Entero inclusivo en ambos extremos. |
| `rand.below(máximo)` | Entero en `[0, máximo)`. |
| `rand.bool()` | Booleano aleatorio. |
| `rand.choice(colección)` | Elemento aleatorio. |
| `rand.shuffle(colección)` | Copia barajada. |
| `rand.sample(colección, n)` | `n` elementos sin reemplazo. |
| `rand.seed(n)` | Fija la semilla del generador. |
| `rand.token(bytes?)` | Token hexadecimal; 16 bytes por defecto. |
| `rand.uuid()` | UUID v4. |

```senion
rand.seed(42)
echo(rand.int(1, 6))
echo(rand.choice(["piedra", "papel", "tijera"]))
echo(rand.uuid())
```

## Procesos

Espacio `proc`:

| Función | Descripción |
| --- | --- |
| `proc.run(programa, argumentos?, opciones?)` | Ejecuta un programa sin shell. |
| `proc.shell(script, opciones?)` | Ejecuta con `sh -c` (o `cmd /C` en Windows). |
| `proc.which(nombre)` | Ruta del ejecutable o `nil`. |

Opciones: `{cwd, env, clear_env, stdin}`. El resultado es `{status, ok, stdout, stderr}`; `status` es `-1` si no se pudo lanzar.

```senion
salida := proc.run("git", ["--version"])
echo(salida.stdout)

echo(proc.shell("echo hola desde el shell").stdout)
echo(proc.which("curl"))
```

## Sistema operativo

Espacio `os`:

| Función / campo | Descripción |
| --- | --- |
| `os.args()` | Argumentos del programa. |
| `os.env(nombre, defecto?)` | Variable de entorno. |
| `os.environ()` | Mapa con todas las variables. |
| `os.cwd()` | Directorio actual. |
| `os.home()` | Directorio del usuario. |
| `os.hostname()` | Nombre del host o `nil`. |
| `os.cpu_count()` | Núcleos disponibles. |
| `os.platform` | `linux`, `macos`, `windows`, etc. |
| `os.arch` | Arquitectura (`x86_64`, `aarch64`, ...). |
| `os.family` | Familia (`unix`, `windows`). |
| `os.pid` | PID del proceso. |
| `os.version` | Versión de Senion. |
| `os.separator` | Separador de rutas. |

## HTTP cliente nativo (`http` y `fetch`)

`http.*` y `fetch.*` usan el mismo motor HTTP/1.1 **nativo**: abren el socket TCP, negocian TLS con `rustls` y el proveedor puro de RustCrypto, validan certificados con `webpki-roots` y no lanzan `curl` ni ningún otro proceso. Soportan `http://` y `https://`, todos los métodos HTTP estándar (`GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `HEAD`, `OPTIONS` y cualquier método válido con `request`), redirecciones, proxies, `Content-Length`, `Transfer-Encoding: chunked`, compresión `gzip`/`deflate`, formularios, JSON, bytes, `multipart/form-data`, descargas en streaming y **keep-alive con reutilización de conexiones**.

| Función | Descripción |
| --- | --- |
| `http.request(método, url, opciones?)` | Petición genérica; acepta `body` en texto o `bytes`. |
| `http.get(url, opciones?)` | GET. |
| `http.post(url, cuerpo, opciones?)` | POST; el cuerpo puede ser texto o `bytes`. |
| `http.put` / `http.patch` / `http.delete` | PUT, PATCH (con cuerpo) y DELETE. |
| `http.head` / `http.options` | HEAD y OPTIONS sin cuerpo. |
| `http.get_json(url, opciones?)` | GET y parsea la respuesta JSON. |
| `http.post_json` / `http.put_json` / `http.patch_json` | Serializan el valor, añaden `content-type: application/json` si falta y parsean la respuesta. |
| `http.delete_json(url, opciones?)` | DELETE y parsea la respuesta JSON. |
| `http.get_bytes(url, opciones?)` | GET; devuelve `body` como `bytes`, sin decodificar UTF-8. |
| `http.post_bytes` / `http.put_bytes` / `http.patch_bytes` | Envían un cuerpo binario; añaden `application/octet-stream` si falta y devuelven `body` como `bytes`. |
| `http.download(url, ruta, opciones?)` | Descarga por streaming directamente a un archivo; devuelve `{status, ok, path, size, headers}`. |
| `http.post_multipart(url, campos, archivos?, opciones?)` | POST `multipart/form-data` y respuesta de texto. |
| `http.post_form(url, campos, opciones?)` | POST `application/x-www-form-urlencoded` a partir de un mapa. |

`fetch.*` expone exactamente las mismas funciones con los mismos argumentos (`fetch.get`, `fetch.post_multipart`, `fetch.download`, `fetch.put_json`, etc.). Además de los campos de `http.*`, sus respuestas incluyen `body_bytes` (cuerpo recibido, ya descomprimido), `url` (URL final tras redirecciones), `header_values` (todas las apariciones de cada cabecera, en orden) y `cookies` (valores de `Set-Cookie`, en orden).

### Opciones

`{headers: {}, query: {}, timeout: segundos, proxy: ..., tls: ..., body: "...", max_body: ..., throw: bool}`

- `headers` es un mapa de cabeceras; se validan nombres y valores (sin CR/LF) antes de abrir el socket. `Content-Type` se añade por defecto según la función si no lo indicas. `Host`, `Content-Length`, `Transfer-Encoding` y `Connection` los controla el cliente (`Connection: keep-alive`). Si no indicas `Accept-Encoding`, se envía `gzip, deflate`; puedes pasar `Accept-Encoding: identity` para desactivarlo.
- `query` añade pares a la query string con codificación porcentual.
- `body` acepta texto o `bytes` y se usa en `request` y en las funciones sin cuerpo explícito; en las que reciben cuerpo como argumento, ese argumento tiene prioridad.
- `max_body` limita en bytes el cuerpo de las respuestas en memoria (y descomprimidas); por defecto 64 MiB. Al superarlo se devuelve un error de transporte `response body is too large` sin seguir acumulando memoria. Afecta a `get`, `post`, `get_json`, `get_bytes`, etc.; `download` escribe en disco por streaming.
- `throw` (`false` por defecto) hace que los fallos de transporte (DNS, conexión, TLS, plazo, `max_body`, etc.) lancen una excepción en vez de devolver `{status: 0, ok: false, error: ...}`. Útil para que `attempt(...)` los capture; las funciones `*_json` ya lanzan siempre.
- `timeout` (30 segundos por defecto) es un **plazo total**: cubre conexión, DNS, TLS, envío, lectura y todas las redirecciones. Acepta enteros o decimales no negativos hasta 86 400 s. En long polling, usa un valor mayor que el `timeout` de la URL; por ejemplo, `getUpdates?timeout=30` con `{timeout: 45}`. Para descargas grandes conviene aumentarlo.
- `proxy` acepta `http://host:puerto` o `https://host:puerto`; `nil` o `""` lo desactivan. Sin esa opción se usan `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY` y `NO_PROXY` del entorno (incluye dominios, puertos, `*` y sufijos). Para `http` se envía la petición en forma absoluta; para `https` se abre un túnel `CONNECT`. Si la URL del proxy incluye `usuario:clave`, se añade `Proxy-Authorization: Basic`; también puedes pasar `Proxy-Authorization` en `headers`.
- `tls` permite `{ca_cert: "ruta.pem", client_cert: "ruta.pem", client_key: "ruta.pem"}`. `ca_cert` añade autoridades de confianza en PEM (además de las raíces públicas); `client_cert` y `client_key` habilitan autenticación mutua (mTLS) y deben ir juntos. Son rutas a archivos del proceso: no pases rutas recibidas de terceros o de datos no confiables.

### Comportamiento y respuestas

- Se siguen hasta 5 redirecciones. `303` (y `301/302` sobre `POST`) pasan a `GET` sin cuerpo; `307/308` conservan método y cuerpo. **Las credenciales** (`authorization`, `cookie`) **se eliminan al cambiar de origen**.
- Una URL con `usuario:clave@host` genera automáticamente `Authorization: Basic` si no pasas otra cabecera y se elimina de la URL de la petición y de la respuesta.
- El cuerpo de las respuestas en memoria se limita por defecto a 64 MiB configurables con `max_body` (ya descomprimido). Se admiten `Content-Length` y `Transfer-Encoding: chunked` (con extensiones y trailers); las respuestas `HEAD`, `204`, `205` y `304` no leen cuerpo. Las respuestas `gzip`/`x-gzip` y `deflate` se descomprimen de forma transparente, también en `download`, aunque el servidor las envíe sin haberlas pedido; una codificación desconocida devuelve un error. `Content-Encoding` permanece en `headers`, pero `body`/`body_bytes` ya están descomprimidos, así que su tamaño puede no coincidir con `Content-Length`.
- **Keep-alive:** las conexiones (también TLS y las abiertas a través de un proxy) se guardan en un pool por hilo, con un máximo de 8 conexiones (hasta 2 por origen/proxy/configuración TLS), un tope global de 32 conexiones ociosas entre todos los hilos y 30 s de inactividad. Las peticiones seguidas al mismo origen —por ejemplo `getUpdates` y `sendMessage` de un bot— reutilizan el socket y el handshake TLS. Cada configuración de certificado de cliente usa su propia clave de pool, de modo que dos certificados mTLS distintos nunca comparten conexión. Una respuesta `Connection: close`, `HTTP/1.0` sin keep-alive o sin longitud/chunked no se reutiliza; si una conexión ociosa reutilizada falla antes de responder, las peticiones idempotentes (`GET`, `HEAD`, `OPTIONS`, `TRACE`, `PUT`, `DELETE`) se reintentan una vez con una conexión nueva. Un `POST`/`PATCH` sobre una conexión ociosa cerrada por el servidor puede fallar una vez y debe reintentarse en el código del usuario.
- **Credenciales:** una URL `usuario:clave@host` se convierte en `Authorization: Basic`, se elimina de la URL de la petición y se redacta como `***@host` en `url`, errores y respuestas. Las redirecciones a otro esquema/host/puerto eliminan `Authorization` y `Cookie`; `https` → `http` cuenta como otro origen.
- `post_multipart`: `campos` es un mapa de valores de texto. Cada entrada de `archivos` puede ser directamente `bytes`/texto (el nombre de archivo será el nombre del campo) o un mapa `{filename, content_type?, data}` / `{filename?, content_type?, path}`. Con `path`, el archivo se abre y se envía por bloques sin cargarlo en memoria, y el `Content-Length` se calcula a partir de su tamaño. Si el archivo cambia de tamaño durante el envío se detecta y la petición falla. Usa `nil` como tercer argumento si necesitas pasar opciones sin archivos.
- `download` escribe la respuesta por bloques directamente al archivo (sin cargar la descarga completa en la VM) y sigue redirecciones. Si falla antes de terminar, elimina el archivo parcial. Acepta respuestas `Content-Length`, `chunked`, hasta cierre de conexión y `gzip`/`deflate` en streaming.

Respuesta de `http.get/post/...`:

```text
{
    status: 200,
    ok: true,
    body: "...",
    headers: {content-type: "application/json"}
}
```

En `http.get_bytes`/`post_bytes`/`put_bytes`/`patch_bytes`, `body` es `bytes`. En `fetch.*`, `body_bytes` siempre es `bytes`; `body` es texto (o `bytes` en las variantes de bytes). Si el cuerpo supera 8 MiB, `fetch` deja `body` vacío para evitar duplicar la memoria y conserva el contenido completo en `body_bytes`.

Si hay un fallo de red, DNS, TLS o de plazo antes de obtener respuesta: `{status: 0, ok: false, error: "...", headers: {}}` (y `body: ""` en `http.*`, `body_bytes: bytes()` en `fetch.*`). Con `{throw: true}` ese fallo lanza una excepción que `attempt(...)` puede capturar. Las respuestas HTTP 4xx/5xx no son errores de transporte: devuelven su `status`, `ok: false`, cabeceras y cuerpo. `get_json`, `post_json`, etc. devuelven directamente el valor JSON; si el cuerpo no es JSON o está vacío, el error incluye el estado HTTP, la causa y un fragmento:

```text
http.get_json: HTTP 502 returned invalid JSON (unexpected character); body: <html>...
```

```senion
respuesta := http.get("https://api.github.com/repos/Neveloopp/senion", {
    headers: {Accept: "application/vnd.github+json"},
    timeout: 15
})

when respuesta.ok then
    datos := json.parse(respuesta.body)
    echo(datos.full_name)
end
```

```senion
# Subida multipart desde archivo sin cargarlo en memoria y descarga en streaming.
subida := http.post_multipart("https://api.telegram.org/botTOKEN/sendDocument",
    {chat_id: "123"},
    {document: {filename: "informe.pdf", content_type: "application/pdf", path: "/tmp/informe.pdf"}},
    {timeout: 120})
archivo := http.download("https://api.telegram.org/file/botTOKEN/fotos/foto.jpg",
    "/tmp/foto.jpg", {timeout: 120})
echo("Subida: {subida.ok}, descarga: {archivo.ok}")
```

## WebSocket (`ws`)

Cliente RFC 6455. `ws://` usa TCP directo; `wss://` usa el mismo TLS que `fetch`. Cada conexión devuelve un identificador entero que se usa en el resto de llamadas.

| Función | Descripción |
| --- | --- |
| `ws.connect(url, timeout?)` | Abre la conexión y devuelve un identificador. `timeout` en segundos (30 por defecto). |
| `ws.send(id, texto)` | Envía un mensaje de texto. |
| `ws.send_bytes(id, bytes)` | Envía un mensaje binario. |
| `ws.recv(id)` | Lee el siguiente mensaje, o `nil` si vence el tiempo de espera. |
| `ws.ping(id, payload?)` | Envía un ping (máximo 125 bytes). |
| `ws.close(id, código?, motivo?)` | Cierra la conexión. |
| `ws.is_open(id)` | `true` mientras se pueda escribir. |

`ws.recv` devuelve un mapa con `type` (`"text"`, `"binary"`, `"ping"`, `"pong"` o `"close"`) y, según el caso, `text`, `bytes` y `code`.

```senion no-check
id := ws.connect("wss://example.com/socket")
ws.send(id, "hola")
mensaje := ws.recv(id)
when mensaje != nil then
    echo(mensaje.type)
end
ws.close(id, 1000)
```

## Tareas y canales (`tasks`)

`tasks.spawn` ejecuta un archivo `.sen` en un hilo con una VM nueva, su propia pila de 64 MB y su propia biblioteca estándar. No comparte variables, listas, mapas, cierres ni conexiones con la VM que lo lanza. Las rutas relativas se resuelven desde el archivo actual y `args()` del trabajador recibe la lista de textos indicada. Esto permite, por ejemplo, mantener un cliente WebSocket en una tarea mientras otra ejecuta `web.serve`.

| Función | Descripción |
| --- | --- |
| `tasks.spawn(ruta, argumentos?)` | Ejecuta el archivo en una VM aislada y devuelve un id entero. `argumentos` es una lista de textos. Máximo 64 tareas activas. |
| `tasks.join(id, timeout_ms?)` | Espera al trabajador y devuelve el valor de `main`; propaga su error. `0` u omitido espera sin límite; otro valor es un plazo en milisegundos. |
| `tasks.alive(id)` | `true` mientras el trabajador sigue ejecutándose; `false` al terminar o si ya se hizo `join`. |
| `tasks.channel(nombre, capacidad?)` | Crea un canal con nombre y capacidad acotada (1024 por defecto). Si el nombre ya existía, cierra el canal anterior y crea uno vacío. |
| `tasks.send(nombre, valor, timeout_ms?)` | Envía una copia del valor; espera si el canal está lleno. Error al vencer el plazo o si está cerrado. |
| `tasks.recv(nombre, timeout_ms?)` | Recibe el siguiente valor; espera si el canal está vacío. Error al vencer el plazo o si está cerrado y vacío. |
| `tasks.close(nombre)` | Cierra el canal y despierta a quienes esperan. Los valores ya encolados se pueden leer antes del error de cierre. |

Los canales transportan `nil`, booleanos, enteros (incluida precisión arbitraria), floats, texto, bytes, listas y mapas. Cada envío hace una **copia profunda**: no hay memoria compartida. Se rechazan funciones, cierres, rangos e iteradores, así como estructuras cíclicas o de más de 128 niveles. Texto y bytes están limitados a 64 MiB por mensaje y los contenedores a 1.000.000 de elementos.

```senion
# main.sen
tasks.channel("eventos", 16)
worker := tasks.spawn("worker.sen", ["eventos", "41"])
echo(tasks.recv("eventos", 5000))  # {respuesta: 42}
echo(tasks.join(worker, 5000))     # listo
```

```senion
# worker.sen
fn main()
    canal := args()[0]
    tasks.send(canal, {respuesta: int(args()[1]) + 1})
    return "listo"
end
```

Los plazos se expresan en milisegundos y `0` significa esperar indefinidamente. Usa `attempt` para tratar un plazo vencido sin detener el programa. Las tareas que no reciben `join` continúan hasta terminar; el proceso no espera a las que sigan activas al salir. `exit` termina el proceso completo, no solo la tarea.

## Servidor web

| Función | Descripción |
| --- | --- |
| `web.serve(puerto, handler, opciones?)` | Servidor HTTP/1.1 con keep-alive y pipeline. Opciones: `host` (`0.0.0.0`), `log` (`true`), `read_timeout` (5 s), `max_connections` (128, responde `503` al superarlo), `max_body` (16 MB, responde `413` al superarlo), `keep_alive` (`true`) y `tls: {cert, key}` para HTTPS. |
| `web.serve_static(puerto, raíz, opciones?)` | Sirve archivos estáticos con `index.html`. |
| `web.static(raíz)` | Devuelve un handler de archivos estáticos con la raíz capturada; se puede llamar desde otro handler. |
| `web.text(cuerpo, estado?, content_type?)` | Respuesta de texto. |
| `web.bytes(bytes, estado?, content_type?)` | Respuesta binaria; `application/octet-stream` por defecto. |
| `web.html(cuerpo, estado?)` | Respuesta HTML. |
| `web.json(valor, estado?, pretty?)` | Respuesta JSON. |
| `web.redirect(destino, estado?)` | Redirección, 302 por defecto. |
| `web.not_found()` | 404. |
| `web.error(estado, mensaje?)` | Error de texto. |
| `web.match(patrón, ruta)` | Parámetros de ruta o `nil`. |
| `web.parse_query(texto)` | Alias de `url.parse_query`. |

El handler recibe un mapa:

```senion
{
    method: "GET",
    path: "/users/7",
    query: {orden: "nombre"},
    query_string: "orden=nombre",
    headers: {accept: "*/*"},  # claves en minúsculas
    body: "",                 # UTF-8 con reemplazo
    body_bytes: bytes(),      # cuerpo original, sin decodificar
    form: {},                 # campos de multipart/form-data
    files: {}                 # archivos de multipart/form-data
}
```

Cada archivo de `req.files` tiene la forma `{filename, content_type, size, data}`, donde `data` es `bytes`. El límite `max_body` también se aplica a los formularios multipart; un cuerpo que lo supera recibe `413 Payload Too Large`. Un multipart mal formado recibe `400` y no tumba el servidor.

Puede devolver:

- un mapa `{status, body, content_type, headers}`, con `body` de texto o `bytes`;
- un texto (200, `text/plain`);
- `bytes` (200, `application/octet-stream`);
- `nil` (204);
- un mapa normal sin esas claves, que se serializa como JSON 200.

```senion
web.serve(8080, fn(req)
    when req.path == "/health" then
        return web.json({ok: true, uptime: time.monotonic_ms()})
    end

    params := web.match("/users/:id", req.path)
    when params != nil then
        return web.json({id: params.id})
    end

    when req.path == "/descargar" then
        return web.redirect("/archivo.txt")
    end

    return web.not_found()
end, {host: "127.0.0.1", log: true})
```

Con HTTP/1.1 la conexión queda abierta tras cada respuesta y admite más peticiones (también en pipeline); el cliente la cierra con `Connection: close`, y HTTP/1.0 solo la mantiene si pide `keep-alive`. La opción `keep_alive: false` la cierra siempre. Para HTTPS, pasa las rutas de un certificado y su clave privada en PEM:

```senion no-check
web.serve(8443, handler, {tls: {cert: "cert.pem", key: "key.pem"}})
```

`web.static(raíz)` permite componer estáticos con rutas propias en el mismo servidor, sin estado global: el handler guarda su raíz y devuelve 404 si el archivo no existe, de modo que sirve como último eslabón de una cadena de rutas.

```senion
archivos := web.static("./public")
web.serve(8080, fn(req)
    when req.path == "/api/saludo" then
        return web.json({saludo: "hola"})
    end
    return archivos(req)
end)
```

`web.match` soporta `:param` y `*` (el resto de la ruta en `params.rest`). Las conexiones se leen y escriben en hilos de trabajo (TLS incluido), pero los handlers se ejecutan de uno en uno en la VM. `web.serve_static` conserva los bytes originales de los archivos, incluidas imágenes y otros binarios. El servidor es HTTP/1.1, sin HTTP/2 ni WebSockets; para producción conviene un proxy inverso.

## URLs

| Función | Descripción |
| --- | --- |
| `url.encode(texto, plus?)` | Codifica por ciento; `plus=true` convierte espacios en `+`. |
| `url.decode(texto, plus?)` | Decodifica. |
| `url.query(mapa)` | Serializa un mapa como query string. |
| `url.parse_query(texto)` | Parsea una query string a mapa. |

```senion
echo(url.encode("hola mundo"))       # hola%20mundo
echo(url.query({q: "senion", page: 2})) # page=2&q=senion
echo(url.parse_query("a=1&b=hola+mundo"))
```

## Color y ANSI (`color` / `ansi`)

`ansi` es un alias exacto de `color`. El color se decide por flujo (stdout o stderr) y respeta el entorno:

1. `SENION_COLOR=always|never|auto` tiene la última palabra.
2. `CLICOLOR_FORCE` con un valor distinto de `0` y vacío fuerza el color.
3. `NO_COLOR` no vacío y `CLICOLOR=0` lo desactivan.
4. En modo automático solo se colorea si el flujo es una terminal y `TERM` no es `dumb`.

Las funciones de pintado aceptan un último argumento booleano opcional; sin él usan la decisión automática de stdout. Así, la salida redirigida o en tuberías queda en texto plano.

| Función | Descripción |
| --- | --- |
| `color.enabled()` / `color.is_tty()` | Indica si stdout recibe color. |
| `color.stderr_enabled()` | Indica si stderr recibe color (lo usa `log`). |
| `color.style(texto, estilos, activo?)` | Aplica un estilo o una lista de estilos: `bold`, `dim`, `italic`, `underline`, `inverse`, `strike`, colores con nombre (`red`, `bright_blue`, `gray`…), `bg:blue`, `#rrggbb`, `rgb(r, g, b)` o un índice 0–255. Alias: `paint`, `apply`. |
| `color.rgb(texto, r, g, b, activo?)` | Color verdadero de 24 bits. |
| `color.strip(texto)` / `color.plain(texto)` | Elimina secuencias ANSI. |
| `color.width(texto)` | Cuenta caracteres visibles sin ANSI (no celdas de terminal para glifos anchos). |
| `color.black` … `color.white`, `color.gray` | Atajos de color; alias `magenta`/`purple`. |
| `color.bold(texto, activo?)`, `color.dim`, `color.italic`, `color.underline`, `color.inverse`, `color.strike` | Atajos de atributos. |

```senion
plano := color.red("error", false)
assert(plano == "error")
pintado := color.red("error", true)
assert(pintado == "\u{1b}[31merror\u{1b}[0m")
assert(color.strip(pintado) == "error")
assert(color.width(pintado) == 5)
assert(color.style("x", ["bold", "red"], true) == "\u{1b}[1;31mx\u{1b}[0m")
assert(color.rgb("x", 255, 0, 0, true) == "\u{1b}[38;2;255;0;0mx\u{1b}[0m")
```

## Registro (`log`)

Escribe a **stderr** con niveles `trace`, `debug`, `info`, `warn`, `error` y `fatal`. El nivel mínimo es `info` por defecto y se guarda por VM.

| Función | Descripción |
| --- | --- |
| `log.trace(msg, campos?, opciones?)` … `log.fatal(...)` | Emite en el nivel indicado; `warn` también acepta `warning`. |
| `log.log(nivel, msg, campos?, opciones?)` / `log.emit(...)` | Emite con nivel dinámico (texto o entero 0–5). |
| `log.format(nivel, msg, campos?, opciones?)` | Devuelve la línea formateada sin escribirla. |
| `log.set_level(nivel)` | Cambia el nivel mínimo; devuelve el nombre normalizado. |
| `log.level()` | Nivel mínimo actual. |
| `log.enabled(nivel)` | Indica si ese nivel se emitiría. |
| `log.levels()` | Lista ordenada de nombres de nivel. |

`campos` es un mapa opcional que se imprime como `clave=valor` en orden de clave; los textos con espacios se entrecomillan. `opciones` admite `{time: bool, color: bool | "auto" | "always" | "never"}`. Por defecto incluye marca de tiempo UTC y decide el color según stderr. El nivel se muestra en una etiqueta de cinco caracteres (`INFO `, `WARN `, `ERROR`) coloreada si el color está activo.

```senion
log.set_level("warn")
assert(log.level() == "warn")
assert(log.enabled("error"))
assert(not log.enabled("info"))
assert(log.format("error", "fallo", {codigo: 42}, {time: false}) == "ERROR fallo codigo=42")
assert(log.format("info", "hola", nil, {time: false}) == "INFO  hola")
log.set_level("info")
log.info("servidor listo", {puerto: 8080})
```

## Versiones semánticas (`semver`)

Implementa SemVer 2.0 con rangos al estilo npm. La metadata de build se conserva al mostrar pero se ignora al comparar.

| Función | Descripción |
| --- | --- |
| `semver.parse(texto)` | Devuelve `{major, minor, patch, prerelease, build, text}`; acepta prefijo `v`. |
| `semver.valid(texto)` | Comprueba si es una versión completa válida. |
| `semver.compare(a, b)` | `-1`, `0` o `1` siguiendo el orden SemVer (un prerelease es menor que su versión estable). |
| `semver.satisfies(version, rango)` | Evalúa requisitos: exactos, `>=`, `>`, `<=`, `<`, `!=`, `^`, `~`, `~>`, comodines `x`/`*`, rangos con guion `1.2 - 1.4`, uniones `||` y comparadores separados por espacios o comas. |
| `semver.sort(lista)` | Ordena textos de versión y conserva el texto original. |
| `semver.bump(version, parte)` | Sube `major`, `minor`, `patch` o `release`/`stable` (quita prerelease y build). `patch` sobre un prerelease solo lo libera (`1.0.0-beta.12` → `1.0.0`). |

```senion
assert(semver.valid("1.2.3-beta.1"))
assert(semver.compare("1.2.3-alpha", "1.2.3") == -1)
assert(semver.satisfies("1.2.3", "^1.2.0"))
assert(not semver.satisfies("2.0.0", "^1.2.0"))
assert(semver.sort(["2.0.0", "1.0.0", "1.1.0-beta"]) == ["1.0.0", "1.1.0-beta", "2.0.0"])
assert(semver.bump("1.2.3", "patch") == "1.2.4")
```

## Formato legible (`fmt`)

| Función | Descripción |
| --- | --- |
| `fmt.bytes(n, binario?)` | Tamaño con unidades; binario (1024, `KiB`) por defecto, decimal (1000, `kB`) con `false`. |
| `fmt.duration(ms)` | Duración legible: `ms`, `s`, `m`, `h` o `d`, con hasta dos unidades. |
| `fmt.number(n, separador?)` | Agrupa la parte entera cada tres dígitos; separador `,` por defecto. |
| `fmt.ordinal(n)` | Ordinal inglés: `1st`, `2nd`, `3rd`, `4th`, `11th`. |
| `fmt.plural(n, singular, plural?)` | Devuelve singular si `abs(n) == 1`; si no, el plural indicado o `singular + "s"`. |
| `fmt.percent(proporción, decimales?)` | Multiplica por 100 y añade `%`; sin decimales explícitos recorta el `.0`. |

```senion
assert(fmt.bytes(1536) == "1.5 KiB")
assert(fmt.bytes(1536, false) == "1.5 kB")
assert(fmt.duration(90000) == "1 m 30 s")
assert(fmt.number(1234567) == "1,234,567")
assert(fmt.ordinal(22) == "22nd")
assert(fmt.plural(2, "archivo") == "archivos")
assert(fmt.percent(0.25) == "25%")
```

## Estadística descriptiva (`stats`)

Todas las funciones aceptan una lista o cualquier iterable de números finitos; rechazan listas vacías y `NaN`/infinito.

| Función | Descripción |
| --- | --- |
| `stats.mean(valores)` / `stats.average(valores)` | Media aritmética. |
| `stats.median(valores)` | Mediana; interpola la media de los dos centrales si hay un número par. |
| `stats.variance(valores, muestra?)` | Varianza poblacional por defecto; con `true`, varianza muestral (n−1). |
| `stats.stddev(valores, muestra?)` | Raíz cuadrada de la varianza correspondiente. |
| `stats.percentile(valores, p)` | Percentil 0–100 con interpolación lineal entre valores ordenados. |
| `stats.range(valores)` | `max − min`. |
| `stats.summary(valores)` | Mapa `{count, min, max, sum, mean, median, variance, stddev}`. |

```senion
valores := [1, 2, 3, 4]
assert(stats.mean(valores) == 2.5)
assert(stats.median(valores) == 2.5)
assert(stats.percentile(valores, 50) == 2.5)
assert(stats.range(valores) == 3)
resumen := stats.summary(valores)
assert(resumen.count == 4)
assert(resumen.variance == 1.25)
```

## Límites y notas

- Los enteros empiezan en 64 bits y promueven automáticamente a precisión arbitraria al desbordar; `json` los conserva exactos. Los literales admiten hasta 10.000 dígitos y una operación no puede superar 1.000.000 de bits (unos 301.000 dígitos); el exponente de `**` está limitado a 1.000.000.
- Los floats son de 64 bits; `int()` rechaza NaN e infinito.
- La profundidad máxima de llamadas es de 2000 marcos.
- El servidor es HTTP/1.1 con keep-alive y TLS opcional; no soporta HTTP/2 ni WebSockets de servidor. Las respuestas se materializan antes de escribirse, sin streaming chunked.
- `sen add` y `sen install` dependen de `git`; `http.*`, `fetch.*`, `ws.*` y `sen search` son nativos y no necesitan `curl` ni otros programas.
- `fetch` no negocia compresión (`Accept-Encoding`); si el servidor comprime igualmente, el cuerpo llega tal cual.
- `ws.recv` es bloqueante y devuelve `nil` al vencer el `timeout` de la conexión.
- Los mapas ordenan sus claves; no conservan el orden de inserción.
- El texto y los bytes son inmutables; las listas y mapas son referencias mutables compartidas.
