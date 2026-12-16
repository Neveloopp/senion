# Política de estabilidad

Senion usa versiones `MAYOR.MENOR.PARCHE` y publica cada cambio relevante en el [`CHANGELOG`](../CHANGELOG.md). Mientras la versión sea `0.x` o `1.0.0-beta.N`, **nada es estable todavía**: la lista de hallazgos abiertos está en [`PROGRESO.md`](PROGRESO.md).

## Qué es superficie pública

- La **sintaxis** del lenguaje documentada en [`lenguaje.md`](lenguaje.md).
- Los **nombres de la biblioteca estándar** documentados en [`biblioteca.md`](biblioteca.md) (funciones globales y espacios `text`, `lists`, `dicts`, `maps`, `json`, `csv`, `regex`, `math`, `fs`, `path`, `time`, `rand`, `proc`, `os`, `http`, `web`, `url`, `bin`, `crypto`, `fetch`, `ws`, `tasks`).
- La interfaz de la **CLI** descrita en [`cli.md`](cli.md): comandos, banderas y variables de entorno documentadas.
- El formato del **manifiesto** `senion.json`.

Todo lo demás (módulos internos de Rust, bytecode, cachés, `docs/` de arquitectura) es detalle de implementación y puede cambiar sin aviso.

## Compatibilidad

- **PARCHE:** solo correcciones de errores; sin cambios de comportamiento observables salvo que el CHANGELOG lo indique.
- **MENOR:** adiciones compatibles; se evitan cambios que rompan programas existentes.
- **MAYOR:** puede romper compatibilidad. Cada ruptura se documenta con su reemplazo.

Durante las betas `1.0.0-beta.N`, una versión nueva **puede** cambiar cualquier cosa; el CHANGELOG y `PROGRESO.md` lo reflejan.

## Deprecación

Cuando algo se sustituye:

1. Se anuncia en el CHANGELOG con la versión en la que empieza a estar deprecado.
2. Se mantiene durante, al menos, una versión MENOR (o un ciclo de beta completo) emitiendo un aviso si es posible.
3. Se elimina, como muy pronto, en la siguiente versión MAYOR, y se documenta el reemplazo.

## Cambios del lenguaje

Un cambio de sintaxis o de semántica necesita:

1. Una entrada en `docs/` que describa el comportamiento final.
2. Una prueba en `tests/*.test.sen` y, si aplica, en los bloques de documentación compilados.
3. Una nota en el CHANGELOG con el motivo y, si rompe compatibilidad, la forma de migrar.

No hay todavía un proceso formal de RFC; hasta la `1.0` estable, el mantenedor decide y deja constancia en el CHANGELOG.
