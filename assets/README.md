# Marca de Senion

Recursos oficiales del proyecto. El logotipo representa un flujo que dobla y continúa: el pipeline como idea central del lenguaje. La paleta combina un fondo profundo con cian y lima para transmitir velocidad, claridad y energía contenida.

Todos los recursos son originales y se distribuyen con el proyecto bajo la licencia MIT, conservando la atribución al repositorio original. Fueron generados con inteligencia artificial y revisados para su uso en documentación y presentaciones.

## Archivos

| Archivo | Uso |
| --- | --- |
| `icon.svg` | Icono principal con fondo redondeado y aura. Uso general. |
| `icon-1024.png` | Icono en PNG para avatares y tiendas. |
| `icon-512.png` | Avatar de GitHub, Slack, Discord. |
| `icon-256.png` | Icono mediano. |
| `icon-128.png` | Favicon de alta densidad. |
| `mark.svg` | Marca sin fondo, para incrustar sobre fondos propios. |
| `wordmark.svg` | Solo el nombre «senion» en curvas. |
| `wordmark.png` | Wordmark rasterizado para documentos. |
| `logo.svg` | Icono + wordmark + tagline. |
| `logo.png` | Versión rasterizada del logotipo. |
| `social-preview.svg` | Banner 1280×640 para GitHub. |
| `social-preview.png` | Banner listo para **Settings → Social preview**. |

## Paleta

| Color | Hex | Uso |
| --- | --- | --- |
| Fondo profundo | `#0B1220` | Fondo del icono y del logotipo. |
| Fondo social | `#070D19` | Banner y superficies grandes. |
| Cian | `#22D3EE` | Inicio del gradiente, acentos. |
| Lima | `#A3E635` | Final del gradiente, energía. |
| Blanco | `#F8FAFC` | Texto principal, trazo del icono. |
| Gris claro | `#E2E8F0` | Texto secundario. |
| Gris medio | `#94A3B8` | Tagline y texto de apoyo. |
| Borde | `#1E293B` | Bordes y separadores. |

Gradiente de marca:

```
linear-gradient(135deg, #22D3EE 0%, #A3E635 100%)
```

## Tipografía

El wordmark usa **Inter** (peso 700, optical size 32) convertida a curvas en los SVG, de modo que no depende de fuentes instaladas. Para texto nuevo, usa Inter o una sans-serif geométrica similar (system-ui, Segoe UI, Roboto). El tagline se compone en Inter 500/600.

## Reglas de uso

- Mantén un área de respeto equivalente a la altura de la «s» del wordmark alrededor del logotipo.
- No deformes, rotes ni recortes el icono.
- No cambies los colores del gradiente ni añadas sombras exteriores.
- Sobre fondos claros, usa `mark.svg` en color oscuro o coloca el icono con su fondo redondeado.
- No uses el icono como sustituto de la palabra «Senion» en titulares largos; para eso existe el wordmark.
- El tamaño mínimo legible del icono es 24 px; por debajo, usa solo la marca.
- No incorpores el logotipo en otro logotipo ni sugieras afiliación sin permiso.

## Ejemplos

README:

```html
<p align="center">
  <img src="assets/logo.svg" alt="Senion" width="560">
</p>
```

Avatar de GitHub: `assets/icon-512.png`.

Social preview: `assets/social-preview.png` (1280×640).

Favicon:

```html
<link rel="icon" href="/assets/icon.svg" type="image/svg+xml">
```

## Regenerar los recursos

El generador no forma parte de la distribución; los SVG y PNG ya están incluidos. Si necesitas recrearlos, el script usa `fontkit` y `@resvg/resvg-js` con la fuente Inter variable:

```
node build-assets.js
```

El wordmark se convierte a trazos, así que el resultado es independiente del sistema.

## Licencia y atribución

Los recursos gráficos forman parte de Senion y se distribuyen bajo la licencia MIT del proyecto. Al reutilizarlos, conserva el aviso de copyright y la atribución al repositorio original indicada en [`../NOTICE`](../NOTICE).
