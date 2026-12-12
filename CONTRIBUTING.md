# Guía de contribución

Gracias por querer mejorar Senion. El proyecto es deliberadamente pequeño: un compilador, una VM, una biblioteca estándar y una CLI que se distribuyen como un solo binario. Las contribuciones que mantengan esa filosofía son bienvenidas.

## Antes de empezar

- Lee [Arquitectura](docs/arquitectura.md) y [Pruebas](docs/pruebas.md).
- Busca si ya existe un issue o una discusión relacionada.
- Para cambios grandes, abre primero un issue con la propuesta y el enfoque.
- Prefiere `std` antes que un crate. Si un crate es necesario (por ejemplo TLS con `rustls`), justifícalo en el cambio, fija la versión, actualiza `Cargo.lock` y añade `cargo audit` a la revisión.

## Entorno

```bash
git clone https://github.com/Neveloopp/senion.git
cd senion
cargo test
cargo build
./target/debug/sen doctor
./target/debug/sen test tests
./target/debug/sen check examples
```

Requisitos: Rust estable reciente. Opcionalmente `git` y `curl` para las pruebas de paquetes y HTTP.

## Estilo de código

- Rust estable, edición 2021.
- Sin dependencias en tiempo de ejecución; las de Rust quedan dentro del binario.
- Código claro antes que microoptimizaciones.
- Nombres descriptivos; evita abreviaturas innecesarias.
- Los errores de runtime deben incluir el nombre de la función (`text.split: ...`).
- Los mensajes de la CLI y del compilador están en inglés; la documentación, en español.
- Mantén las funciones nativas pequeñas y valida la aridad con `arity`.
- No uses `unsafe` salvo que sea imprescindible y esté justificado en un comentario.

Si tu editor usa `rustfmt`, aplica el formato por defecto. El repositorio no impone una configuración especial.

## Pruebas

Cualquier cambio de comportamiento debe incluir pruebas.

### Pruebas del lenguaje

Añade o amplía un archivo en `tests/*.test.sen`:

```senion
test("mi función maneja límites", fn()
    assert(mi_funcion(0) == 0)
end)
```

```bash
sen test tests
```

### Pruebas de Rust

Para el lexer, parser, bytecode, valores o utilidades, añade un `#[test]` en el módulo correspondiente:

```bash
cargo test
```

### Ejemplos

Si añades una función visible para el usuario, actualiza [`docs/biblioteca.md`](docs/biblioteca.md) y, cuando aporte valor, añade un ejemplo en `examples/` que pase `sen check`.

## Documentación

- Español primero; el inglés se reserva para la sección final del README y los mensajes del binario.
- Usa bloques ```senion para código.
- Mantén las tablas ordenadas y los enlaces relativos.
- Si cambias la CLI, actualiza [`docs/cli.md`](docs/cli.md) y la ayuda de `src/main.rs`.
- Si cambias el bytecode, actualiza [`docs/arquitectura.md`](docs/arquitectura.md) y la versión de formato.

## Commits y pull requests

- Un cambio lógico por commit.
- Mensajes en imperativo y en inglés o español, consistentes con el historial.
- Describe el qué y el porqué en el PR.
- Incluye los comandos que ejecutaste y su resultado.
- Si el cambio afecta al rendimiento, adjunta una medición reproducible.

Plantilla sugerida:

```
## Qué cambia
...

## Por qué
...

## Pruebas
- [ ] cargo test
- [ ] sen test tests
- [ ] sen check examples
```

## Contribuciones generadas con IA

Senion fue creado con inteligencia artificial. Las contribuciones asistidas por IA son bienvenidas. Indica en el PR qué partes se generaron con IA y revisa el código, las pruebas y la documentación antes de enviarlo. No incluyas código de terceros sin licencia compatible.

## Licencia y atribución

Al contribuir, aceptas que tu aportación se distribuya bajo la licencia MIT del proyecto (ver [`LICENSE`](LICENSE)) y que se conserve la atribución al repositorio original descrita en [`NOTICE`](NOTICE). No elimines los avisos de copyright.

## Código de conducta

Sé respetuoso y constructivo. No se toleran acosos, ataques personales ni discriminación. Las discusiones técnicas deben centrarse en el código y en el impacto para los usuarios.

## ¿Por dónde empezar?

- Revisa los issues abiertos etiquetados como `good first issue`.
- Mejora un mensaje de error poco claro.
- Añade una prueba que falte.
- Documenta una función sin ejemplos.
- Reporta un fallo con un programa mínimo reproducible.

Gracias por contribuir.
