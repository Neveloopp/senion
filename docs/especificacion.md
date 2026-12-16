# Especificación del lenguaje

Esta página describe la gramática y la semántica observable de Senion. La **suite de conformidad** son las pruebas de `tests/*.test.sen` y los bloques ```` ```senion ```` de la documentación, que se compilan en CI.

## Gramática (EBNF)

Los terminales entre comillas son tokens literales; `newline` separa sentencias.

```ebnf
program      = { stmt } ;
stmt         = fn_def | shape_def | define | assign | when_stmt | while_stmt
             | for_stmt | return_stmt | break_stmt | continue_stmt | use_stmt
             | export_stmt
             | expr_stmt ;

fn_def       = "fn" IDENT "(" [ params ] ")" newline block "end" ;
shape_def    = "shape" IDENT "{" [ fields ] "}" ;
params       = param { "," param } ;
param        = IDENT | IDENT "?" | "..." IDENT ;
fields       = IDENT { "," IDENT } ;

define       = pattern (":=" | "=") expr ;
assign       = target ( "=" | "+=" | "-=" | "*=" | "/=" | "//=" | "%=" | "**="
                      | "|=" | "^=" | "&=" | "<<=" | ">>=" ) expr ;
target       = IDENT | postfix "[" expr "]" | postfix "." IDENT ;
use_stmt     = "use" ( STRING | IDENT ) [ "as" IDENT ] ;
export_stmt  = "export" ( fn_def | define ) ;

when_stmt    = "when" expr "then" newline block
               { "elsewhen" expr "then" newline block }
               [ "otherwise" newline block ] "end" ;
while_stmt   = "while" expr "do" newline block "end" ;
for_stmt     = "for" pattern "in" expr "do" newline block "end" ;
return_stmt  = "return" [ expr ] ;
break_stmt   = "break" ;
continue_stmt= "continue" ;
expr_stmt    = expr ;
block        = { stmt } ;

expr         = coalesce ;
coalesce     = or_expr { "??" or_expr } ;
or_expr      = and_expr { "or" and_expr } ;
and_expr     = not_expr { "and" not_expr } ;
not_expr     = "not" not_expr | comparison ;
comparison   = range { ( "==" | "!=" | "<" | "<=" | ">" | ">=" | "in" ) range } ;
range        = bitor [ ( ".." | "..=" ) bitor ] ;
bitor        = bitxor { "|"  bitxor } ;
bitxor       = bitand { "^"  bitand } ;
bitand       = shift  { "&"  shift } ;
shift        = additive { ( "<<" | ">>" ) additive } ;
additive     = multiplicative { ( "+" | "-" ) multiplicative } ;
multiplicative = unary { ( "*" | "/" | "//" | "%" ) unary } ;
unary        = ( "-" | "+" | "~" ) unary | power ;
power        = postfix [ "**" unary ] ;
postfix      = primary { "." IDENT | "?." IDENT | "[" expr "]" | "?.[" expr "]"
                      | "(" [ args ] ")" } ;
primary      = INT | FLOAT | STRING | "true" | "false" | "nil"
             | IDENT | list | map | lambda | "(" expr ")" | when_expr ;
args         = expr { "," expr } ;
list         = "[" [ expr { "," expr } ] "]" ;
map          = "{" [ STRING ":" expr { "," STRING ":" expr } ] "}" ;
lambda       = "fn" "(" [ params ] ")" [ "->" expr | newline block "end" ] ;
when_expr    = "when" expr "then" expr [ "otherwise" expr ] "end" ;
```

Los literales de texto usan comillas dobles (interpolan con `{expr}`) o simples (no interpolan). Los escapes desconocidos se conservan literalmente (por ejemplo `"\q"` es `\q`), como decisión de diseño para no romper rutas de Windows.

## Tipos y valores

`nil`, `bool`, `int` (i64 con promoción automática a precisión arbitraria), `float` (f64), `text` (Unicode inmutable), `bytes` (inmutable), `list` (mutable compartida), `map` (mutable compartida, claves ordenadas), `range`, `fn` (cierre) e `iterator`.

## Igualdad, orden y coerción

- `==`/`!=` comparan por valor; listas y mapas lo hacen de forma estructural y recursiva.
- `<`, `<=`, `>`, `>=` ordenan números entre sí, texto lexicográficamente, bytes lexicográficamente y listas elemento a elemento. Comparar tipos incompatibles es un error.
- Enteros y floats se comparan numéricamente (`1 == 1.0`).
- `/` siempre devuelve `float`; `//` redondea hacia abajo; `%` sigue el signo del divisor.
- `and`, `or` y `not` devuelven `bool`. `??` sustituye `nil` y campos/índices ausentes.
- Los enteros son `i64` y promueven a precisión arbitraria en cuanto el resultado no cabe; no hay desbordamiento observable. Los literales enteros y los números JSON grandes usan la misma representación. Límites: 10.000 dígitos por literal, 1.000.000 de bits por resultado y exponente máximo 1.000.000; superarlos es un error de runtime, no un pánico.

## Ámbito

- Un `fn` crea un nuevo ámbito; los cierres capturan las variables de los ámbitos que envuelven.
- Un `for` tiene un ámbito propio (la variable de bucle no escapa). Si el cuerpo crea cierres, cada iteración recibe un entorno nuevo y capturar la variable de bucle da un valor distinto por iteración; si no hay cierres, el bucle usa un único ámbito.
- Un `while` no crea un ámbito por iteración; una variable definida fuera y modificada dentro es compartida.
- `use "ruta"` es inclusión textual: el código importado comparte el espacio global. `use "ruta" as alias` evalúa el módulo en un ámbito aislado y devuelve un mapa con sus exportaciones (`export`, o los nombres públicos de primer nivel si no hay ninguna). `use nombre as alias` con un espacio integrado equivale a `alias := nombre`.
- Definir un nombre ya existente en el mismo ámbito lo reemplaza. No hay constantes ni declaraciones inmutables: `:=` define o reemplaza siempre.

## Errores

No hay `try/catch`. `attempt(fn() ... end)` devuelve `{ok, value}` o `{ok: false, error, error_info}`. `error` es el texto del mensaje; `error_info` es el error estructurado `{kind, message, file, line, trace}`, con la traza de marcos internos a externos. `assert(condición)` lanza un error si la condición es falsa.

## Determinismo

El orden de iteración de listas es el de inserción y el de mapas es por clave ordenada, así que la ejecución es determinista.
