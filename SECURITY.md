# Seguridad

Senion ejecuta código con los permisos del usuario que lanza `sen`. No hay sandbox, aislamiento de procesos ni límites de recursos más allá de la profundidad de llamadas y los timeouts de red.

## Reportar una vulnerabilidad

Si encuentras un problema de seguridad, evita abrir un issue público con detalles explotables. Contacta de forma privada a los mantenedores del repositorio original:

<https://github.com/senion-lang/senion/security/advisories/new>

Incluye:

- versión de Senion (`sen version`);
- sistema operativo y arquitectura;
- programa mínimo reproducible;
- impacto esperado y pasos para reproducirlo;
- si lo deseas, una propuesta de solución.

Intentaremos responder en un plazo razonable y coordinar la divulgación.

## Modelo de confianza

- **Paquetes:** `sen add` clona repositorios de GitHub. No ejecuta scripts de instalación, pero el código del paquete se ejecuta al importarlo. Revisa y fija versiones.
- **HTTP:** `http.*` invoca `curl`; las peticiones y respuestas pasan por archivos temporales del sistema. No hay TLS propio.
- **Servidor web:** `web.serve` no implementa TLS, autenticación, límites de cuerpo ni protección contra ataques de red. Úsalo detrás de un proxy inverso.
- **Procesos:** `proc.run` y `proc.shell` ejecutan programas externos sin restricciones. No los expongas a entrada no confiable.
- **Archivos:** `fs.*` accede a cualquier ruta permitida por el usuario del proceso.
- **Memoria:** el runtime usa conteo de referencias; los ciclos pueden retener memoria. No es una frontera de seguridad.

## Buenas prácticas

- Ejecuta servicios como un usuario sin privilegios.
- Mantén los tokens en variables de entorno, nunca en el repositorio.
- Revisa los paquetes antes de instalarlos y fija tags.
- Usa un proxy con TLS y limita el acceso al puerto del servidor.
- Mantén actualizados `sen`, `curl` y `git`.

## Alcance

Esta política cubre el compilador, la VM, la biblioteca estándar, la CLI y el cargador de paquetes de este repositorio. Los paquetes de terceros son responsabilidad de sus autores.
