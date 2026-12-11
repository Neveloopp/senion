# Despliegue de APIs y bots

Senion está pensado para servicios pequeños: un webhook de WhatsApp, un bot de Telegram por long polling, una API interna o un panel con pocas rutas. Esta guía cubre cómo llevar esos programas a un servidor sin frameworks ni contenedores obligatorios.

## Modelo de ejecución

- El servidor HTTP (`web.serve`) es **bloqueante y single-threaded**: atiende una petición a la vez.
- Los bots por polling ejecutan un bucle infinito con `while true` y `sleep`.
- No hay HTTPS, HTTP/2, WebSockets ni multipart en la biblioteca estándar.
- Para producción, coloca el proceso detrás de un proxy inverso que gestione TLS y límites.
- El binario `sen` es estático en Linux x86_64 y no necesita runtime.

## Estructura recomendada

```
/opt/mi-bot/
├── bin/sen
├── app/
│   ├── main.sen
│   ├── senion.json
│   └── sen_modules/
├── .env                  # opcional, solo lectura para el servicio
└── logs/
```

Mantén el binario y el código separados; así puedes actualizar `sen` sin tocar la aplicación.

## Variables de entorno y secretos

No hay un archivo `.env` integrado. Lee variables con `os.env(nombre, defecto?)` o `env(nombre, defecto?)`:

```senion
token := os.env("TELEGRAM_TOKEN")
when token == nil then
    panic("falta TELEGRAM_TOKEN")
end
```

Configura las variables en el supervisor (systemd, Docker, panel del proveedor), no en el repositorio. Para desarrollo local puedes exportarlas en tu shell:

```bash
export TELEGRAM_TOKEN="..."
sen run main.sen
```

## Servicio con systemd

`/etc/systemd/system/mi-bot.service`:

```ini
[Unit]
Description=Mi bot de Senion
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=senion
Group=senion
WorkingDirectory=/opt/mi-bot/app
ExecStart=/opt/mi-bot/bin/sen run main.sen
Restart=always
RestartSec=3
Environment=TELEGRAM_TOKEN=...
Environment=SENION_PATH=/opt/mi-bot/app/sen_modules
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ProtectHome=true
ReadWritePaths=/opt/mi-bot
StandardOutput=journal
StandardError=journal

[Install]
WantedBy=multi-user.target
```

```bash
sudo systemctl daemon-reload
sudo systemctl enable --now mi-bot
sudo journalctl -u mi-bot -f
```

Ajusta `ReadWritePaths` si el programa escribe archivos. `PrivateTmp=true` es seguro: las respuestas HTTP usan el directorio temporal y se limpian por petición.

### Bytecode en producción

Puedes compilar en el servidor o en CI:

```bash
sen build main.sen -o app.senc
```

y ejecutar:

```ini
ExecStart=/opt/mi-bot/bin/sen exec /opt/mi-bot/app/app.senc
```

Ventajas: no se recompila al arrancar y no se necesita el código fuente en el servidor. Ten en cuenta que el `.senc` incluye el texto fuente para los diagnósticos; si eso no es deseable, protege el archivo con permisos.

## Proxy inverso

### Caddy

`Caddyfile`:

```
api.ejemplo.com {
    encode gzip
    reverse_proxy 127.0.0.1:8080
}
```

Caddy obtiene y renueva certificados TLS automáticamente. Es la opción más simple.

### Nginx

```nginx
server {
    listen 443 ssl http2;
    server_name api.ejemplo.com;

    ssl_certificate     /etc/letsencrypt/live/api.ejemplo.com/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/api.ejemplo.com/privkey.pem;

    location / {
        proxy_pass http://127.0.0.1:8080;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_read_timeout 60s;
    }
}
```

Senion no lee `X-Forwarded-*` automáticamente; si necesitas la IP o el esquema, lee `req.headers["x-forwarded-for"]`.

## Escuchar en el host correcto

Por defecto, `web.serve` escucha en `0.0.0.0`, es decir, en todas las interfaces. Detrás de un proxy conviene restringirlo a loopback:

```senion
web.serve(8080, handler, {host: "127.0.0.1", log: true})
```

Si lo expones directamente (no recomendado sin proxy), mantén `0.0.0.0`, abre solo el puerto necesario y usa un firewall. En contenedores, `0.0.0.0` es lo habitual para que el puerto sea accesible desde fuera del contenedor.

## Health checks

Añade una ruta barata:

```senion
when req.path == "/health" then
    return web.json({ok: true, version: os.version})
end
```

Configura el chequeo en el proveedor o en el proxy. No ejecutes trabajo costoso en `/health`.

## Bot de Telegram

Dos estrategias:

1. **Long polling** (ejemplo `examples/telegram-bot.sen`): no necesita dominio ni certificado; el proceso consulta `getUpdates`.
2. **Webhook**: expón una ruta con `web.serve` y registra la URL con `setWebhook`.

```senion
web.serve(8080, fn(req)
    when req.method != "POST" then
        return web.error(405, "method not allowed")
    end

    update := json.parse(req.body)
    when has(update, "message") then
        chat := update.message.chat.id
        texto := update.message.text ?? ""
        http.post_json("https://api.telegram.org/bot{os.env(\"TELEGRAM_TOKEN\")}/sendMessage", {
            chat_id: chat,
            text: "Recibido: {texto}"
        })
    end

    return web.json({ok: true})
end, {host: "127.0.0.1"})
```

Valida el secreto del webhook con la cabecera `x-telegram-bot-api-secret-token` si lo configuras.

## Bot de WhatsApp Cloud API

El webhook de verificación usa `GET` con `hub.mode`, `hub.verify_token` y `hub.challenge`. Responde el challenge como texto:

```senion
when req.method == "GET" and req.query["hub.mode"] == "subscribe" then
    when req.query["hub.verify_token"] == os.env("WA_VERIFY_TOKEN") then
        return web.text(req.query["hub.challenge"])
    end
    return web.error(403, "forbidden")
end
```

Para mensajes entrantes, responde siempre `200` rápido y procesa después; WhatsApp reintenta si tardas o devuelves error. Como el servidor es secuencial, evita llamadas lentas dentro del handler.

## Bot de Discord

El ejemplo usa la API REST con un token de bot y polling. Para producción, considera:

- respetar el rate limit de Discord (cabeceras `x-ratelimit-*`);
- usar `Authorization: Bot <token>`;
- no registrar el token en logs;
- ejecutar una sola instancia para no duplicar respuestas.

## Docker

`Dockerfile` mínimo:

```dockerfile
FROM debian:bookworm-slim

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl git \
    && rm -rf /var/lib/apt/lists/*

COPY bin/sen /usr/local/bin/sen
WORKDIR /app
COPY app/ /app/

ENV SENION_PATH=/app/sen_modules
EXPOSE 8080
CMD ["sen", "run", "main.sen"]
```

El binario musl también funciona en `scratch` o `alpine`, pero necesitas `curl` y certificados para HTTPS:

```dockerfile
FROM alpine:3.20
RUN apk add --no-cache curl ca-certificates
COPY bin/sen /usr/local/bin/sen
WORKDIR /app
COPY app/ /app/
CMD ["sen", "run", "main.sen"]
```

No ejecutes como `root` en producción; crea un usuario y usa `USER`.

## Registro y observabilidad

- `web.serve` con `log: true` imprime cada petición.
- Usa `echo()` para eventos; el supervisor recoge stdout/stderr.
- No imprimas tokens, contraseñas ni cuerpos completos de webhooks.
- Para métricas, expón un endpoint JSON con contadores en memoria; no hay integración con Prometheus.
- Los errores no capturados terminan el proceso con código 1 y una traza; el supervisor debe reiniciarlo.

## Actualizaciones

1. Compila o descarga el nuevo `sen`.
2. Verifica con `sen doctor`.
3. Detén el servicio, reemplaza el binario y arranca.
4. Si cambiaste dependencias, ejecuta `sen install` antes.
5. Mantén una copia del binario anterior para revertir.

Con systemd:

```bash
sudo systemctl stop mi-bot
sudo install -m 755 sen /opt/mi-bot/bin/sen
sudo systemctl start mi-bot
```

## Capacidad y límites

| Recurso | Límite práctico |
| --- | --- |
| Peticiones simultáneas | 1 por proceso (secuencial). |
| Tamaño de cuerpo | Limitado por la lectura del servidor; no hay límite configurable. |
| TLS | Delegado al proxy. |
| WebSockets | No soportado. |
| Multipart | No soportado; parsea el cuerpo manualmente si es necesario. |
| Profundidad de llamadas | ~700 marcos. |
| Timeout HTTP cliente | 30 s por defecto; configurable con `{timeout: n}`. |

Para más carga, ejecuta varias instancias en puertos distintos detrás de un balanceador. Como el estado vive en memoria, no compartas sesiones entre instancias sin un almacén externo.

## Seguridad

- Ejecuta como usuario sin privilegios.
- No expongas el puerto del servidor a Internet sin proxy.
- Rota los tokens y mantenlos fuera del repositorio.
- Revisa los paquetes de terceros antes de instalarlos.
- Limita el acceso a `proc.run`/`proc.shell` si ejecutas código no confiable; Senion no tiene sandbox.
- Usa `ProtectSystem`, `NoNewPrivileges` y `PrivateTmp` en systemd cuando sea posible.

## Siguiente paso

- [CLI](cli.md)
- [Paquetes](paquetes.md)
- [Arquitectura](arquitectura.md)
