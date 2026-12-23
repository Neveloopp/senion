# Despliegue de APIs y bots

Senion está pensado para servicios pequeños: un webhook de WhatsApp, un bot de Telegram por long polling, una API interna o un panel con pocas rutas. Esta guía cubre cómo llevar esos programas a un servidor sin frameworks ni contenedores obligatorios.

## Modelo de ejecución

- El servidor HTTP (`web.serve`) lee peticiones en hilos de trabajo, pero ejecuta los handlers de uno en uno en cada VM.
- Para WebSocket + HTTP simultáneos, usa `tasks.spawn` y un canal: cada tarea tiene una VM aislada y los mensajes son copias de datos, sin memoria compartida.
- Los bots por polling ejecutan un bucle infinito con `while true` y `sleep`.
- Como cliente, `http.*`, `fetch.*` y `ws.*` son nativos e incluyen TLS (`https`/`wss`) sin `curl`. El servidor es HTTP/1.1 con keep-alive y TLS opcional (`tls: {cert, key}`), sin HTTP/2; admite cuerpos binarios y `multipart/form-data`.
- Para producción, puedes colocar el servidor detrás de un proxy inverso que añada HTTP/2, TLS gestionado o límites de red si los necesitas.
- El binario `sen` no necesita runtime; los binarios publicados son estáticos donde la plataforma lo permite.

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

### Código en producción

El único artefacto es el código `.sen`. Copia el proyecto y ejecútalo directamente:

```ini
ExecStart=/opt/mi-bot/bin/sen run /opt/mi-bot/app/main.sen
```

No hay paso de compilación ni archivos que se puedan quedar obsoletos. Senion compila en memoria al arrancar; si el código fuente no debe estar en el servidor, protege el directorio con permisos, porque no existe un formato compilado separado.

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

1. **Long polling** (ejemplo `examples/telegram-bot.sen`): no necesita dominio ni certificado; el proceso consulta `getUpdates`. El `timeout` total de la petición debe superar el tiempo de espera de Telegram: con `getUpdates?timeout=30`, usa `{timeout: 45}`. Si ambos valen 30, la petición se corta justo antes de que llegue la respuesta.
2. **Webhook**: expón una ruta con `web.serve` y registra la URL con `setWebhook`.

```senion
web.serve(8080, fn(req)
    when req.method != "POST" then
        return web.error(405, "method not allowed")
    end

    update := json.parse(req.body)
    mensaje := update?.["message"]
    when mensaje != nil then
        chat := mensaje.chat.id
        texto := mensaje?.text ?? ""
        token := os.env("TELEGRAM_TOKEN")
        http.post_json("https://api.telegram.org/bot{token}/sendMessage", {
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

Para mensajes entrantes, responde siempre `200` rápido y procesa después; WhatsApp reintenta si tardas o devuelves error. Los handlers se ejecutan de uno en uno, así que evita llamadas lentas dentro del handler.

## Bot de Discord

El ejemplo usa la API REST con un token de bot y polling. Para producción, considera:

- respetar el rate limit de Discord (cabeceras `x-ratelimit-*`);
- usar `Authorization: Bot <token>`;
- no registrar el token en logs;
- ejecutar una sola instancia para no duplicar respuestas.

## Cierres en servicios de larga duración

Cada petición crea un marco nuevo para el handler. Los marcos sin cierres capturados se liberan al terminar y se reciclan en un pool; los entornos capturados por cierres se registran de forma débil y un colector de ciclos periódico (cada 4096 unidades de trabajo) reclama los que ya no son accesibles, incluidos los cierres mutuamente recursivos que escapan. El colector se pausa mientras corre una función nativa. Los ciclos formados solo por listas o mapas aún pueden retener memoria.

Para servidores y bots que corren durante días:

- define las funciones auxiliares en el nivel superior o fuera del handler;
- evita crear y guardar cierres nuevos en estructuras globales en cada petición;
- si necesitas estado compartido, usa un mapa global con datos, no funciones.

```senion
fn responder(req)
    return web.json({ok: true, ruta: req.path})
end

web.serve(8080, responder, {host: "127.0.0.1"})
```

## Docker

`Dockerfile` mínimo:

```dockerfile
FROM rust:1 AS build
WORKDIR /src
COPY . .
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends git \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/target/release/sen /usr/local/bin/sen
WORKDIR /app
COPY app/ /app/

ENV SENION_PATH=/app/sen_modules
EXPOSE 8080
CMD ["sen", "run", "main.sen"]
```

`cargo build` necesita un compilador de C para `mimalloc`; la imagen `rust:1` ya lo incluye. El binario musl también funciona en `alpine`: usa `build-base` en la etapa de compilación. `http.*`, `fetch.*` y `ws.*` traen TLS y raíces propias, así que no hace falta instalar `curl` ni `ca-certificates` en la imagen final (añade `git` solo si usas `sen add`/`sen install`):

```dockerfile
FROM rust:1-alpine AS build
RUN apk add --no-cache build-base
WORKDIR /src
COPY . .
RUN cargo build --release

FROM alpine:3.20
COPY --from=build /src/target/release/sen /usr/local/bin/sen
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
sudo install -m 755 /ruta/al/sen-nuevo /opt/mi-bot/bin/sen
sudo systemctl start mi-bot
```

También puedes ejecutar `sen upgrade` para que el instalador actualice el binario en su propia carpeta.

## Capacidad y límites

| Recurso | Límite práctico |
| --- | --- |
| Conexiones simultáneas | 128 por defecto (`max_connections`; `503` al superarlo). |
| Handlers simultáneos | 1 por VM (secuencial); varias VMs aisladas con `tasks.spawn`. |
| Tamaño de cuerpo | 16 MB por defecto (`max_body`; `413` al superarlo). |
| Espera de cabeceras | 5 s por defecto (`read_timeout`). |
| TLS | Opcional con `tls: {cert, key}`; también puede delegarse al proxy. |
| WebSockets | Cliente con `ws.*`; servidor WebSocket no soportado. |
| Multipart | Soportado en `req.form` y `req.files`, con el límite `max_body`. |
| Profundidad de llamadas | 2000 marcos. |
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
