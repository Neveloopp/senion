# El lenguaje Senion

Esta guía cubre la sintaxis y la semántica de Senion 1.0.0-beta.11. Los ejemplos se pueden ejecutar con `sen run archivo.sen` o `sen archivo.sen`; las pruebas viven en archivos `*.test.sen`.

## Filosofía

Senion busca tres cosas:

1. **Leer como un guion.** Pocas construcciones, bloques claros y llamadas explícitas.
2. **Trabajar con pipelines.** Los datos fluyen de izquierda a derecha.
3. **Mantenerse pequeño.** El compilador, la VM y la biblioteca estándar se distribuyen en un solo binario; las dependencias de Rust quedan encapsuladas y no llegan al usuario.

No hay clases, herencia, macros ni un runtime `async`/`await`. Hay funciones, cierres, listas, mapas, patrones, módulos y una biblioteca integrada. La concurrencia se hace con `tasks`: hilos con VMs aisladas y canales que copian datos, nunca memoria compartida.

## Archivos y programa

- Código fuente: `.sen`, en texto. No hay bytecode en disco, cachés ni archivos generados.
- El programa se ejecuta de arriba abajo.
- Si existe una función `main()` sin parámetros, se llama automáticamente después de las sentencias de nivel superior.
- Los argumentos de `sen run archivo.sen a b` están disponibles con `args()` y `os.args()`.
- Un script con `#!/usr/bin/env sen` y permiso de ejecución se puede lanzar directamente.
- Para resaltar la sintaxis en editores de terminal, ejecuta `sen syntax install`: instala los archivos de nano y Vim/Neovim con detección por extensión `.sen` (ver [`cli.md`](cli.md#sen-syntax)).

```senion
# Las sentencias de nivel superior se ejecutan primero.
echo("Preparando...")

fn main()
    echo("Argumentos: {args()}")
end
```

## Comentarios

Solo hay comentarios de línea, con `#`:

```senion
# Esto es un comentario.
echo("Hola") # también al final de una línea
```

No hay comentarios de bloque.

## Valores

| Tipo | Ejemplo | Notas |
| --- | --- | --- |
| `nil` | `nil` | Ausencia de valor. |
| `bool` | `true`, `false` | Solo `false` y `nil` son falsos. |
| `int` | `42`, `-7`, `1_000_000` | Entero con signo de 64 bits. |
| `float` | `3.14`, `1.5e3` | Punto flotante de 64 bits. |
| `text` | `"hola"`, `'hola'` | Texto Unicode inmutable. |
| `bytes` | `bytes([0, 255])` | Secuencia binaria inmutable. |
| `list` | `[1, 2, 3]` | Secuencia mutable y compartida. |
| `map` | `{nombre: "Ana"}` | Claves de texto; orden determinista. |
| `range` | `1..5`, `1..=5` | Secuencia perezosa de enteros. |
| `fn` | `x -> x * 2` | Cierre o función nativa. |

Los literales numéricos admiten `_` como separador y exponentes. No hay literales hexadecimales, binarios ni octales; usa `int()` para convertir texto.

```senion
precio := 1_250_000
ratio := 2.5e-3
echo(type_of(precio)) # int
echo(type_of(ratio))  # float
```

### Verdad

Solo `false` y `nil` son falsos. `0`, `""`, `[]` y `{}` son verdaderos.

```senion
when 0 then echo("0 es verdadero en Senion") end
echo(bool(""))  # true
echo(bool(nil)) # false
```

### Conversiones

```senion
echo(int("42"))     # 42
echo(int(3.9))      # 3 (trunca hacia cero)
echo(float("2.5"))  # 2.5
echo(str(42))       # "42"
echo(type_of(nil))  # nil
```

`str()` produce la representación para el usuario; `show()` y `inspect()` permiten controlar texto y estructuras.

## Variables y asignación

Se declara con `:=` y se reasigna con `=`:

```senion
nombre := "Ana"
nombre = "Marta"

contador := 0
contador += 1
contador *= 3
contador -= 2
contador //= 2
contador %= 3
contador **= 2
```

Operadores compuestos disponibles: `+=`, `-=`, `*=`, `/=`, `//=`, `%=`, `**=`.

Las variables viven en el entorno de la función (o en el entorno global si están en el nivel superior). Los bloques `when` y `while` no crean un ámbito léxico adicional. Un bucle `for` sí tiene un ámbito propio (la variable de bucle no escapa al terminar): si el cuerpo crea cierres, cada iteración recibe un entorno nuevo para que captures el valor correcto; si no hay cierres, el bucle reutiliza un único ámbito para evitar asignaciones.

La resolución de nombres ocurre al ejecutar, no al compilar: cada acceso guarda una caché con la profundidad y el índice del enlace encontrado y la valida contra el nombre. Si más adelante se crea un enlace local con ese nombre, el enlace local pasa a sombrear al externo desde ese punto. Una función puede leer y asignar variables de marcos externos; si la variable no existe, la lectura falla y la asignación con `=` también.

Las asignaciones pueden tener como destino una variable, un campo o un índice:

```senion
persona := {nombre: "Ana", edad: 28}
persona.edad = 29
persona["nombre"] = "Ana María"

valores := [10, 20, 30]
valores[0] = 15
valores[-1] += 5

echo(persona) # {edad: 29, nombre: "Ana María"}
echo(valores) # [15, 20, 35]
```

## Operadores

De menor a mayor precedencia:

| Operadores | Uso |
| --- | --- |
| `\|>` | Pipeline: inserta el valor a la izquierda como primer argumento. |
| `??` | Coalescencia: usa la derecha si la izquierda es `nil` o un campo/índice ausente. |
| `or` | O lógico con cortocircuito; devuelve `bool`. |
| `and` | Y lógico con cortocircuito; devuelve `bool`. |
| `not` | Negación lógica. |
| `== != < <= > >= in` | Comparación y pertenencia. |
| `\|` | O bit a bit (enteros). |
| `^` | XOR bit a bit. |
| `&` | Y bit a bit. |
| `<< >>` | Desplazamiento a la izquierda y a la derecha. |
| `.. ..=` | Rangos exclusivo e inclusivo. |
| `+ -` | Suma y resta. |
| `* / // %` | Multiplicación, división, división entera y módulo. |
| unario `-`, `+`, `~` | Signo y complemento a uno. |
| `**` | Potencia, asociativa a la derecha. |
| `f(...)`, `obj[...]`, `obj.campo`, `obj?.[...]`, `obj?.campo`, `f?.(...)` | Llamada, índice, campo, acceso opcional y llamada opcional. |

Detalles importantes:

- `and` y `or` **siempre devuelven un booleano**, no el operando. Usa `??` si quieres conservar valores.
- `??` sustituye `nil` y los campos o índices ausentes; no sustituye `false` ni `0`.
- `?.` y `?.[]` devuelven `nil` si el objeto es `nil`, la clave no existe o el índice está fuera de rango. No ocultan errores de tipo: `1?.campo` sigue siendo un error.
- `f?.(...)` solo llama si `f` no es `nil`; en caso contrario devuelve `nil` sin evaluar los argumentos. En una cadena como `m.f?.(1)`, la ausencia de `f` (campo o índice) también devuelve `nil` sin evaluar los argumentos.
- `/` siempre produce `float`; `//` redondea hacia abajo y `%` sigue el signo del divisor: `-7 % 3 == 2`.
- Los enteros no tienen un límite de 64 bits visible: al desbordar `i64`, las operaciones promueven automáticamente a precisión arbitraria. `//` y `%` también funcionan con esos valores.
- Los operadores bit a bit (`|`, `^`, `&`, `<<`, `>>`, `~`) exigen enteros; el desplazamiento debe ser no negativo y como máximo 1.000.000. La precedencia es `|` < `^` < `&` < `<< >>` < `+ -` < `* / // %`, como en Python.
- `+` concatena texto con texto, une listas y fusiona mapas. No convierte números a texto automáticamente.
- `*` repite texto o listas cuando uno de los lados es un entero.
- `in` comprueba subcadenas en texto, igualdad en listas, claves en mapas y pertenencia en rangos.

### Acceso opcional

```senion
m := {usuario: {nombre: "Ana"}}

echo(m?.usuario?.nombre)      # Ana
echo(m?.usuario?.edad)        # nil
echo(m?.inexistente ?? "—")   # —
echo(m?.["usuario"]?.nombre)  # Ana
echo(m.usuario.edad ?? 0)     # 0: ?? también tolera el campo ausente

opcional := nil
echo(opcional?.(1))           # nil: no se llama ni se evalúan los argumentos
```

El acceso normal sigue siendo estricto: `m.inexistente` lanza `field not found`, lo que ayuda a detectar errores. Usa `?.` cuando la ausencia sea parte del contrato, por ejemplo en respuestas de APIs.
- La comparación entre `int` y `float` es numérica: `1 == 1.0` es verdadero.

```senion
echo("sen" + "ion")        # senion
echo([1, 2] + [3])        # [1, 2, 3]
echo({a: 1} + {a: 9, b: 2}) # {a: 9, b: 2}
echo("ab" * 3)            # ababab
echo(2 ** 10)             # 1024
echo(7 // 2)              # 3
echo(7 / 2)               # 3.5
echo("na" in "banana")    # true
echo(3 in 1..=5)          # true
```

## Texto

El texto con comillas dobles interpola expresiones entre `{...}`:

```senion
nombre := "Ana"
edad := 28
echo("Hola, {nombre}. Tienes {edad} años.")
echo("El doble es {edad * 2}.")
```

Para escribir llaves literales, escápalas con `\{` y `\}` o usa una cadena sin interpolación:

```senion
echo("JSON: \{ \"ok\": true \}")
echo('También {esto} es literal')
```

Variantes:

```senion
simple := "una línea\ncon salto"
cruda := 'sin interpolación: {nombre}'
bloque := """
Texto de varias líneas.
Las comillas dobles también interpolan: {nombre}.
"""
```

Las cadenas con comillas simples (`'...'` o `'''...'''`) no interpolan. Las comillas dobles (`"..."` o `"""..."""`) sí. Las secuencias de escape habituales están disponibles: `\n`, `\t`, `\r`, `\0`, `\\`, `\"`, `\'`, `\{`, `\}` y `\u{1F600}`.

Para plantillas que se rellenan en tiempo de ejecución usa `format` (o `text.format`), que comparte la conversión de valores con la interpolación: `{}` consume el siguiente argumento, `{0}` usa un índice y `{nombre}` busca la clave en un mapa. Usa comillas simples para que la plantilla no se interpole al compilar:

```senion
nombre := "Ana"
ficha := {nombre: "Ana", edad: 28}
echo(format('Hola, {}', nombre))                    # Hola, Ana
echo(format('{0} + {1} = {2}', 1, 2, 3))           # 1 + 2 = 3
echo(format('{nombre} tiene {edad}', ficha))      # Ana tiene 28
echo(format('llaves {{}} y valor {}', 9))            # llaves {} y valor 9
```

`{{` y `}}` producen llaves literales. Un marcador sin argumento o una clave ausente es un error, igual que una interpolación con un nombre indefinido.

Funciones de texto muy usadas:

```senion
echo(upper("senion"))              # SENION
echo(trim("  hola  "))             # hola
echo(split("a,b,c", ","))          # ["a", "b", "c"]
echo(join(["a", "b"], " | "))      # a | b
echo(replace("a-b", "-", "+"))     # a+b
echo(pad_left("7", 3, "0"))       # 007
echo(text.slice("abcdef", 1, 4))   # bcd
```

`len(texto)` cuenta caracteres Unicode, no bytes. Para la longitud UTF-8 de un texto usa `text.bytes_len`; para una secuencia binaria usa `len(bytes)`.

## Bytes

`bytes` es una secuencia inmutable de octetos. Se construye a partir de texto UTF-8, una lista de enteros entre 0 y 255, otros bytes o sin argumentos para obtener una secuencia vacía:

```senion
datos := bytes([0, 127, 128, 255])
texto := bytes("hola")
vacio := bytes()

assert(len(datos) == 4)
assert(datos[0] == 0)
assert(datos[-1] == 255)
assert(datos[0..2] == bytes([0, 127]))
assert(bin.to_hex(datos) == "007f80ff")
assert(bin.from_hex("007f80ff") == datos)
```

Los bytes se pueden iterar (cada elemento es un entero), concatenar con `+`, repetir con `*`, comparar y cortar con rangos. `numero in datos` busca un octeto y `otros_bytes in datos` busca una subsecuencia. No se puede asignar a un índice: como el texto, son inmutables.

`bin.to_text(bytes)` decodifica UTF-8 y falla si la secuencia no es válida; `bin.from_text(texto)` realiza la conversión inversa. `str(bytes)` usa una decodificación UTF-8 con reemplazo, mientras que `show(bytes)`/`echo(bytes)` muestran `<bytes N>` para no volcar contenido binario a la terminal.

## Listas

```senion
frutas := ["manzana", "pera", "uva"]

echo(frutas[0])    # manzana
echo(frutas[-1])   # uva
echo(frutas[0..2]) # ["manzana", "pera"]

frutas[1] = "plátano"
push(frutas, "kiwi")
echo(pop(frutas))  # kiwi

for fruta in frutas do
    echo("- {fruta}")
end
```

Los índices negativos cuentan desde el final. Un índice fuera de rango produce un error; usa `get(lista, i, valor_por_defecto)` si el índice puede no existir. Las listas son mutables y se comparten por referencia.

Funciones habituales: `map`, `filter`, `reject`, `reduce`, `find`, `find_index`, `any`, `all`, `count`, `sum`, `sort`, `sort_by`, `reverse`, `take`, `drop`, `zip`, `enumerate`, `flatten`, `flat_map`, `unique`, `group_by`, `chunk`, `partition`, `first`, `last`, `push`, `pop`, `shift`, `unshift`.

```senion
numeros := [3, 1, 4, 1, 5, 9]

echo(sort(numeros))                       # [1, 1, 3, 4, 5, 9]
echo(reverse(numeros))                    # [9, 5, 1, 4, 1, 3]
echo(filter(numeros, n -> n > 3))         # [4, 5, 9]
echo(map(numeros, n -> n * 10))           # [30, 10, 40, 10, 50, 90]
echo(reduce(numeros, 0, (a, n) -> a + n)) # 23
echo(zip([1, 2], ["a", "b"]))             # [[1, "a"], [2, "b"]]
```

Los callbacks de `map`, `filter`, `each` y similares reciben `(elemento)` o `(elemento, índice)` según la cantidad de parámetros declarada:

```senion
echo(map(["a", "b"], (valor, i) -> "{i}:{valor}"))
# ["0:a", "1:b"]
```

## Mapas

Los mapas tienen claves de texto. Se puede usar la forma abreviada `{nombre}` para `{nombre: nombre}`:

```senion
persona := {
    nombre: "Ana",
    edad: 28,
    "clave con espacios": true
}

echo(persona.nombre)              # Ana
echo(persona["edad"])             # 28
echo(get(persona, "pais", "ES"))  # ES
echo(keys(persona))               # ["clave con espacios", "edad", "nombre"]

persona.pais = "España"
set(persona, "activo", true)
echo(has(persona, "pais"))        # true
delete(persona, "clave con espacios")
```

Los mapas preservan un orden determinista por clave (orden lexicográfico), no el orden de inserción. `keys`, `values` e `items` reflejan ese orden. Después de un `.` se permiten palabras reservadas como nombres de campo, por ejemplo `web.match(...)` o `registro.type`.

Funciones habituales: `keys`, `values`, `items`, `entries`, `get`, `set`, `has`, `delete`, `merge`, `pick`, `omit`, `maps.new`, `maps.from_pairs`, `maps.to_pairs`.

## Rangos e iteración

```senion
a := 1..5    # 1, 2, 3, 4
b := 1..=5   # 1, 2, 3, 4, 5
c := range(0, 10, 2)  # 0, 2, 4, 6, 8

echo(len(a))  # 4
echo(sum(b))  # 15

for n in b do
    echo(n)
end
```

Un rango se puede usar como índice de lista o texto; los cortes requieren paso positivo:

```senion
letras := "abcdef"
echo(letras[1..4])  # bcd
echo([10, 20, 30, 40][1..3]) # [20, 30]
```

Al iterar un mapa se obtienen pares `[clave, valor]`:

```senion
for [clave, valor] in {a: 1, b: 2} do
    echo("{clave} = {valor}")
end
```

## Control de flujo

### `when`

No existe `if`. La construcción es `when condición then ... end`, con `elsewhen` y `otherwise` opcionales:

```senion
when edad >= 18 then
    echo("adulto")
elsewhen edad >= 13 then
    echo("adolescente")
otherwise
    echo("menor")
end
```

`when` también es una expresión: devuelve el último valor de la rama ejecutada.

```senion
etiqueta := when altura > 1.5 then "alta" otherwise "baja" end
echo(etiqueta)
```

### `while` y `for`

```senion
contador := 0
while contador < 3 do
    contador += 1
end

for n in 1..=3 do
    when n == 2 then
        continue
    end
    echo(n)
end
```

`break` y `continue` funcionan dentro de bucles.

### `match`

`match` compara un valor con patrones. Los patrones pueden ser literales, variables, listas (con `...resto`) y mapas (coincidencia parcial):

```senion
match respuesta
case {ok: true, datos: datos} then
    echo("Datos: {datos}")
case {ok: false, error: mensaje} then
    echo("Error: {mensaje}")
case [primero, ...resto] then
    echo("Lista: {primero} + {len(resto)}")
otherwise
    echo("Forma desconocida")
end
```

Se puede añadir una guarda con `when` después del patrón:

```senion
match n
case x when x < 0 then echo("negativo")
case 0 then echo("cero")
case x then echo("positivo: {x}")
end
```

`match` también es una expresión:

```senion
categoria := match edad
case x when x < 13 then "infancia"
case x when x < 20 then "juventud"
otherwise "adultez"
end
```

Un patrón de lista sin `...` exige la longitud exacta. Un patrón de mapa solo exige las claves indicadas; las demás se ignoran. `_` es el comodín.

## Funciones y cierres

```senion
fn saludar(nombre, saludo = "Hola")
    return "{saludo}, {nombre}!"
end

echo(saludar("Ana"))          # Hola, Ana!
echo(saludar("Luis", "Hey"))  # Hey, Luis!
```

Forma corta para una sola expresión:

```senion
fn doble(n) -> n * 2
echo(doble(21)) # 42
```

Lambdas:

```senion
doble := x -> x * 2
sumar := (a, b) -> a + b
cero := () -> 42
```

Una lambda con cuerpo de varias sentencias se escribe como una función anónima:

```senion
fn aplicar(fn_valor, valor)
    return fn_valor(valor)
end

resultado := aplicar(fn(x)
    cuadrado := x * x
    return cuadrado + 1
end, 5)

echo(resultado) # 26
```

Parámetros:

- Los parámetros con valor por defecto van después de los obligatorios.
- Un parámetro variádico `...resto` debe ser el último y recibe una lista con los argumentos extra.
- No hay propagación de argumentos con `...` en las llamadas; pasa una lista explícita si necesitas algo dinámico.

```senion
fn sumar_todo(inicial, ...numeros)
    total := inicial
    for n in numeros do
        total += n
    end
    return total
end

echo(sumar_todo(10, 1, 2, 3)) # 16
```

Las funciones son valores: se pueden pasar, devolver y guardar en listas o mapas. Los cierres capturan su entorno léxico. La profundidad de llamadas está limitada a 2000 marcos para evitar desbordamientos de pila.

Los marcos sin cierres capturados se liberan al terminar y se reciclan en un pool. Los entornos capturados por cierres se registran de forma débil y un colector de ciclos periódico (cada 4096 unidades de trabajo) reclama los que ya no son alcanzables desde las raíces, incluidos los cierres mutuamente recursivos que escapan y los literales a medio construir. El colector se pausa mientras corre una función nativa. Los ciclos formados solo por listas o mapas aún pueden retener memoria. En servicios de larga duración, define las funciones auxiliares en el nivel superior o fuera del handler.

## Pipelines

`|>` inserta el valor de la izquierda como **primer argumento** de la llamada de la derecha:

```senion
resultado := 1..=10
    |> filter(n -> n % 2 == 0)
    |> map(n -> n * n)
    |> reduce(0, (a, n) -> a + n)

echo(resultado) # 220
```

Equivale a:

```senion
resultado := reduce(map(filter(1..=10, n -> n % 2 == 0), n -> n * n), 0, (a, n) -> a + n)
```

Si la derecha no es una llamada, se invoca como función con el valor:

```senion
echo(["senion"] |> len) # 6
```

## Formas (`shape`)

`shape` define un constructor sencillo que produce un mapa con campos conocidos:

```senion
shape Punto(x, y)

p := Punto(3, 4)
echo(p)        # {x: 3, y: 4}
echo(p.x)      # 3
echo(p["y"])   # 4
```

No hay clases ni métodos: `shape` es azúcar para construir mapas y facilita la lectura. Los patrones de mapa funcionan con ellos:

```senion
match p
case {x: 0, y: 0} then echo("origen")
case {x: x, y: y} then echo("({x}, {y})")
end
```

## Módulos e imports

`use` inserta el contenido de otro archivo en tiempo de compilación:

```senion no-check
use "./lib/saludos.sen"
use "./lib/estadisticas.sen"

echo(saludar("Ana"))
```

Reglas del cargador:

1. Una ruta que empieza por `./` o `../` se resuelve respecto al archivo que importa.
2. Una ruta sin prefijo se intenta primero de forma relativa y después dentro de `sen_modules/` en el directorio actual y sus ancestros.
3. `SENION_PATH` añade directorios de búsqueda separados por el separador del sistema (`:` en Unix, `;` en Windows).
4. Para una ruta sin extensión se prueban `ruta.sen`, `ruta/index.sen`, el `entry` de `senion.json` y `ruta/main.sen`.
5. Cada archivo se expande una sola vez por programa.
6. Un ciclo de imports produce un error de compilación con la cadena de archivos.

Con `use "ruta"` el módulo comparte el espacio de nombres global. Si quieres aislarlo, usa la forma con alias: `use "ruta" as nombre` evalúa el módulo en su propio ámbito y devuelve un mapa con sus exportaciones, sin contaminar los nombres del programa.

```senion no-check
use "./lib/saludos.sen" as saludos

echo(saludos.saludar("Ana"))
```

El módulo declara lo que expone con `export`:

```senion no-check
export fn saludar(nombre)
    return "hola " + nombre
end

export VERSION := "1.0"

# Sin export: queda privado dentro del módulo.
fn auxiliar(x)
    return x + 1
end
```

Reglas de exportación:

- Si el módulo tiene alguna declaración `export`, solo esos nombres aparecen en el mapa.
- Si no tiene ninguna, se exportan sus funciones y variables de primer nivel, salvo las que empiezan por `_`.
- Con `use "ruta"` (sin alias), `export` no cambia nada: todo se incluye como antes.

Cada `use "ruta" as alias` evalúa el módulo en su punto de importación; sus funciones conservan el ámbito del módulo, así que pueden usar sus propias funciones y variables privadas. Un ciclo de imports sigue siendo un error.

Cualquier espacio integrado también se puede abreviar con `use ... as`:

```senion
use fetch as f
use crypto as c

datos := f.get_json("https://example.com/api")
firma := c.hmac_sha256("clave", "mensaje")
```

`use nombre as alias` equivale a `alias := nombre` cuando `nombre` es un espacio integrado (`fetch`, `ws`, `crypto`, `http`, `web`, `text`, ...).

## Errores, `attempt` y `assert`

No hay `try/catch`. Para capturar un error, usa `attempt` con una función de cero argumentos:

```senion
resultado := attempt(fn()
    return json.parse("\{no es json\}")
end)

when resultado.ok then
    echo("Valor: {resultado.value}")
otherwise
    echo("Error: {resultado.error}")
end
```

`attempt` devuelve siempre un mapa:

- éxito: `{ok: true, value: ...}`
- error: `{ok: false, error: "mensaje", error_info: {...}}`

`error` conserva el texto listo para mostrar. `error_info` es el error
estructurado: `{kind, message, file, line, trace}`, donde `trace` es una lista
de marcos `{function, file, line}` desde el más interno al más externo. Así se
puede reaccionar al tipo de fallo sin analizar el texto:

```senion
resultado := attempt(fn()
    return 1 / 0
end)
when not resultado.ok then
    echo(resultado.error_info.message)
    echo(resultado.error_info.trace[0].function)
end
```

`assert(condición, mensaje?)` lanza un error si la condición es falsa. `panic(mensaje)` lanza un error explícito. Un error no capturado termina el programa con código 1 y un diagnóstico con traza.

## Pruebas

El lenguaje incluye `test(nombre, fn() ... end)`. `sen test` descubre archivos `*.test.sen` y ejecuta cada `test` en modo de prueba:

```senion
test("la suma funciona", fn()
    assert(1 + 1 == 2)
end)

test("los pipelines transforman listas", fn()
    resultado := [1, 2, 3] |> map(x -> x * 2) |> sum()
    assert(resultado == 12)
end)
```

En modo normal, `test` también ejecuta el bloque y propaga sus errores, lo que permite usar los mismos archivos con `sen run`. Consulta [`pruebas.md`](pruebas.md).

## Diferencias con Python

| Python | Senion |
| --- | --- |
| `if/elif/else` | `when/elsewhen/otherwise` |
| `def` | `fn` |
| `None` | `nil` |
| `True/False` | `true/false` |
| `len(x)` | `len(x)` (igual) |
| `x if c else y` | `when c then x otherwise y end` |
| `for x in xs:` | `for x in xs do ... end` |
| `try/except` | `attempt(fn() ... end)` |
| `x | f` (no existe) | `x \|> f(...)` |
| `import modulo` | `use "./modulo.sen"` |
| Clases | `shape` + mapas + funciones |
| `dict` con orden de inserción | mapa ordenado por clave |

Senion no pretende ser un superconjunto de Python. La sintaxis es deliberadamente distinta para que los programas sean explícitos y para mantener el parser pequeño.

## Estilo recomendado

- Un archivo, una responsabilidad.
- Funciones pequeñas y nombres en `snake_case`.
- Usa `when` para condiciones y `match` para formas.
- Prefiere pipelines cuando haya dos o más transformaciones.
- Escribe pruebas en `tests/*.test.sen`.
- Evita depender de efectos globales entre módulos; pasa datos explícitamente.

## Siguiente paso

- [Biblioteca estándar](biblioteca.md): todas las funciones disponibles.
- [Paquetes](paquetes.md): cómo publicar y consumir módulos desde GitHub.
- [Arquitectura](arquitectura.md): cómo funciona el compilador y la VM.
