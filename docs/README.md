# Documentación de Senion

Bienvenido a la documentación de **Senion 1.0.0-beta.12**, un lenguaje de scripting pequeño y orientado a pipelines para bots, APIs y automatización.

Esta carpeta usa rutas del repositorio (`docs/...`, `src/...`, `examples/...`). Si descargaste el zip de distribución y lo descomprimiste, esas rutas están dentro de la carpeta `senion/`; no son rutas internas de un archivo comprimido. Puedes leer los documentos directamente en GitHub o en tu editor.

## Primeros pasos

1. [Instalación](instalacion.md): binario, zip, Cargo y verificación.
2. [El lenguaje](lenguaje.md): sintaxis, tipos, control de flujo, funciones, patrones y módulos.
3. [CLI](cli.md): todos los comandos de `sen`.
4. [Ejemplos](../examples/): programas ejecutables.

## Referencia

| Documento | Contenido |
| --- | --- |
| [El lenguaje](lenguaje.md) | Guía completa del lenguaje y su semántica. |
| [Biblioteca estándar](biblioteca.md) | Funciones globales, espacios de nombres, HTTP, web, JSON, CSV, sistema, color, log, semver, fmt y stats. |
| [CLI](cli.md) | `run`, `-e`, `-`, `check`, `test`, `repl`, proyectos, paquetes, sintaxis y color. |
| [Paquetes y GitHub](paquetes.md) | Publicar, instalar y resolver paquetes con `sen_modules/`. |
| [Pruebas](pruebas.md) | `test()`, `assert`, descubrimiento y CI. |
| [Rendimiento](rendimiento.md) | Objetivos, cómo medir y qué vigila la CI. |
| [Estabilidad](estabilidad.md) | Qué es API pública, versionado y deprecación. |
| [Especificación](especificacion.md) | Gramática EBNF y semántica observable. |
| [Arquitectura](arquitectura.md) | Lexer, parser, compilador, bytecode, VM y decisiones de diseño. |
| [Despliegue](despliegue.md) | systemd, proxy inverso, Docker, bots y APIs en producción. |
| [Marca](../assets/README.md) | Logotipo, iconos, colores y uso. |

## Ruta de lectura sugerida

Para usar Senion:

```
instalacion → lenguaje → biblioteca → ejemplos → despliegue
```

Para contribuir:

```
arquitectura → pruebas → CONTRIBUTING.md
```

## Estado y compatibilidad

- Versión del lenguaje: `1.0.0-beta.12` (beta, no estable).
- Extensión de código: `.sen`.
- Artefactos: solo el texto `.sen`; sin `.senc`, cachés ni formatos binarios.
- Binario: `sen`, sin dependencias en tiempo de ejecución.
- Documentación principal: español. La CLI y los errores están en inglés.

## Origen y licencia

Senion fue creado con inteligencia artificial. El código, la documentación y los recursos gráficos se distribuyen bajo la licencia MIT incluida en [`../LICENSE`](../LICENSE).

La redistribución y el uso comercial están permitidos siempre que se conserven el aviso de copyright y la atribución al repositorio original de Senion. Consulta también [`../NOTICE`](../NOTICE) para la atribución completa.

## Convenciones de esta documentación

- Los bloques `senion` son código válido.
- `x?` indica un argumento opcional.
- Las rutas son relativas a la raíz del repositorio salvo que se indique lo contrario.
- Los mensajes literales de la CLI y los errores se muestran en inglés porque así los emite el binario.
