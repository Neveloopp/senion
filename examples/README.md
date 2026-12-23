# Ejemplos

Programas ejecutables que muestran el lenguaje y la biblioteca estándar. Todos se comprueban con `sen check examples` y la mayoría se pueden ejecutar sin configuración.

```bash
# Desde la raíz del repositorio
sen run examples/hello.sen
sen run examples/tour.sen
sen run examples/data.sen
sen run examples/logging.sen
sen check examples
```

| Archivo | Qué muestra | Requisitos |
| --- | --- | --- |
| `hello.sen` | Hola mundo, interpolación y datos del sistema. | Ninguno. |
| `tour.sen` | Recorrido por tipos, operadores, control de flujo, funciones, pipelines, mapas y patrones. | Ninguno. |
| `data.sen` | CSV, JSON, pipelines, agrupación y archivos temporales. | Ninguno. |
| `logging.sen` | Registro con niveles, color, versiones semánticas, formato legible y estadística. | Ninguno. |
| `api.sen` | Servidor HTTP con rutas, JSON, HTML, parámetros y echo. | Un puerto libre (8080 por defecto). |
| `telegram-bot.sen` | Bot de Telegram con long polling. | `TELEGRAM_TOKEN` y red. |
| `discord-bot.sen` | Bot de Discord con la API REST y polling. | `DISCORD_TOKEN` y red. |
| `whatsapp-webhook.sen` | Webhook de WhatsApp Cloud API con verificación y respuestas. | Variables de WhatsApp y un proxy/URL pública para producción. |
| `imports/main.sen` | Módulos textuales, include-once y funciones compartidas. | Ninguno. |

## hello.sen

```senion
nombre := os.env("USER", "mundo")
echo("Hola, {nombre}!")
```

```bash
sen run examples/hello.sen
```

## tour.sen

Recorre los conceptos principales en un solo archivo. Es la forma más rápida de ver la sintaxis completa:

```bash
sen run examples/tour.sen
```

## data.sen

Lee un CSV embebido, filtra y agrupa registros, calcula un promedio y escribe JSON en el directorio temporal:

```bash
sen run examples/data.sen
```

## logging.sen

Muestra los mensajes de `log` en stderr con campos estructurados y el nivel configurable, además de `fmt`, `semver`, `stats` y `color`:

```bash
sen run examples/logging.sen
LOG_LEVEL=debug sen run examples/logging.sen
NO_COLOR=1 sen run examples/logging.sen
```

## api.sen

API HTTP sin frameworks:

```bash
sen run examples/api.sen
curl http://127.0.0.1:8080/health
curl http://127.0.0.1:8080/users/7
curl -X POST http://127.0.0.1:8080/echo -d 'hola'
curl -X POST http://127.0.0.1:8080/echo \
  -H 'content-type: application/json' \
  -d '{"mensaje":"hola"}'
```

`/echo` acepta texto plano o JSON y devuelve `{recibido: ...}` con estado 201.

El puerto se puede cambiar:

```bash
PORT=9000 sen run examples/api.sen
```

El servidor es secuencial y bloqueante; detenlo con `Ctrl+C`.

## Bots

Los ejemplos de bots leen tokens de variables de entorno y fallan de forma controlada si faltan. No incluyen secretos.

### Telegram

```bash
export TELEGRAM_TOKEN="123:ABC..."
sen run examples/telegram-bot.sen
```

Usa `getUpdates` con long polling y responde a `/start` y a texto. La petición pasa `{timeout: 45}` a `http.get_json`: el plazo total de la petición debe ser mayor que el `timeout=30` de Telegram para que la conexión no se corte antes de recibir la respuesta. Para producción considera un webhook y un proxy con TLS; consulta [Despliegue](../docs/despliegue.md).

### Discord

```bash
export DISCORD_TOKEN="..."
sen run examples/discord-bot.sen
```

El ejemplo consulta canales y responde a mensajes; respeta los rate limits de Discord en cargas reales.

### WhatsApp

```bash
export WA_TOKEN="..."
export WA_PHONE_ID="..."
export WA_VERIFY_TOKEN="..."
sen run examples/whatsapp-webhook.sen
```

Expón el puerto a través de un proxy con HTTPS y configura la URL en Meta. El `GET` de verificación responde el challenge y el `POST` procesa mensajes.

## imports/

```bash
sen run examples/imports/main.sen
```

`main.sen` importa `lib/saludos.sen` y `lib/estadisticas.sen`; el primero se importa dos veces para demostrar que el cargador lo expande una sola vez. Los módulos comparten el espacio de nombres global.

## Notas

- Los ejemplos no dependen de paquetes externos; usan solo la biblioteca estándar.
- `http.*` y `fetch.*` son nativos y no requieren `curl`; los bots y la instalación de paquetes requieren red (`sen add` además requiere `git`).
- Los archivos temporales se crean en `fs.temp_dir()` y se eliminan al terminar o se sobrescriben en la siguiente ejecución.
- Puedes copiar cualquier ejemplo como punto de partida de tu proyecto (`sen init`).

## Siguiente paso

- [El lenguaje](../docs/lenguaje.md)
- [Biblioteca estándar](../docs/biblioteca.md)
- [Despliegue](../docs/despliegue.md)
