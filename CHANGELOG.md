# Changelog

Todos los cambios relevantes de Senion se documentan aquí. El formato sigue, de forma pragmática, las ideas de [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y el proyecto usa versiones `MAYOR.MENOR.PARCHE`.

## [1.0.0] — 2026-12-10

Primera versión estable del lenguaje y su implementación de referencia.

### Añadido

- Lenguaje Senion con extensión `.sen`, sintaxis de bloques `when/otherwise/end`, funciones, cierres, patrones, mapas, listas, rangos y pipelines con `|>`.
- Compilador y VM en Rust sin dependencias externas.
- Bytecode `.senc` con magia `SENION01` y formato versión `1`.
- Lexer con interpolación de texto, cadenas multilínea, comentarios y separadores por salto de línea o `;`.
- Cargador de módulos `use` con include-once, detección de ciclos, `sen_modules/` y `SENION_PATH`.
- Biblioteca estándar integrada:
  - núcleo: salida, conversiones, verdad, `len`, `range`, `attempt`, `assert`, `test`, `input`, `sleep`;
  - texto: división, unión, recorte, mayúsculas, reemplazo, relleno, Unicode, HTML;
  - colecciones: transformación, búsqueda, agregación, orden, agrupación y mutación;
  - datos: JSON y CSV propios, utilidades de mapas;
  - sistema: matemáticas, archivos, rutas, tiempo, aleatoriedad, procesos y datos del SO;
  - red: cliente HTTP sobre `curl`, servidor HTTP con `std::net`, rutas y URLs.
- CLI `sen` con `run`, `build`, `exec`, `check`, `test`, `repl`, `new`, `init`, `add`, `install`, `remove`, `list`, `search`, `doctor`, `version` y `help`.
- Resolución automática de la entrada de proyecto (`senion.json` → `entry`, luego `main.sen`) para `run`, `build` y `check`.
- REPL con entradas multilínea y comandos `:help`, `:clear`, `:vars`, `:quit`.
- Gestor de paquetes basado en GitHub:
  - topic `senion-package`;
  - `senion.json` con `entry` y `dependencies`;
  - instalación directa en `sen_modules/` con `git clone --depth 1`;
  - referencias `@tag`, `@branch` y URLs de GitHub.
- Ejecutor de pruebas `sen test` con descubrimiento de `*.test.sen` y modo de prueba para `test()`.
- Diagnósticos con archivo, línea, fragmento de código y traza de llamadas.
- Ejemplos ejecutables: `hello`, `tour`, `data`, `api`, `telegram-bot`, `discord-bot`, `whatsapp-webhook` e `imports`.
- Suite de pruebas del lenguaje (`tests/`) y pruebas unitarias de Rust (`cargo test`).
- Documentación en español: lenguaje, biblioteca, instalación, CLI, paquetes, pruebas, arquitectura y despliegue.
- Recursos de marca: icono, marca, wordmark, logotipo y banner social en SVG y PNG.
- Instalador multiplataforma `install.sh`, Makefile, workflows de CI y release.
- Distribución en zip con binario estático Linux x86_64, código, documentación y ejemplos.

### Notas

- El servidor HTTP es single-threaded y no implementa TLS, HTTP/2, WebSockets ni multipart.
- Los paquetes se instalan de forma directa; no hay resolución transitiva ni lockfile.
- Los mapas ordenan sus claves lexicográficamente.
- El proyecto fue creado con inteligencia artificial y se distribuye bajo MIT con atribución al repositorio original.

## [Unreleased]

Ideas para versiones futuras, sin compromiso:

- caché de bytecode por proyecto;
- límites configurables de cuerpo y tiempo en el servidor;
- más utilidades de fecha y zona horaria;
- pruebas de integración de paquetes;
- mejoras de rendimiento del intérprete.
