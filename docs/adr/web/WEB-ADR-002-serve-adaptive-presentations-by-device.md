# WEB-ADR-002: Servir presentaciones adaptativas por tipo de dispositivo

| Campo | Valor |
| --- | --- |
| Estado | Sustituido por [WEB-ADR-014](WEB-ADR-014-adapt-composition-to-viewport-width.md) |
| Fecha | 2026-12-31 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Prevalece sobre | — |
| Sustituye a | — |
| Sustituido por | [WEB-ADR-014](WEB-ADR-014-adapt-composition-to-viewport-width.md) |
| Relacionado | [WEB-ADR-001](WEB-ADR-001-use-nextjs-app-router.md), [WEB-ADR-003](WEB-ADR-003-design-urls-and-content-for-search.md), [WEB-ADR-004](WEB-ADR-004-prerender-pages-and-defer-heavy-resources.md), [SPEC de landing](../../brain/web/landing/SPEC.md) |

## Contexto

El usuario pidió un diseño *mobile first* y adaptativo: cada página tiene tres presentaciones (móvil, tableta y escritorio) y se carga solo la que corresponde al dispositivo. Hay tres tensiones que esta decisión debe resolver:

- **Google** admite entregar HTML distinto en la misma URL (*dynamic serving*), pero recomienda diseño *responsive* y exige que el contenido, los metadatos y los datos estructurados sean equivalentes ([guía de indexación móvil](https://developers.google.com/search/docs/crawling-indexing/mobile/mobile-sites-mobile-first-indexing)).
- **El agente de usuario no es fiable.** iPadOS se identifica por defecto como un Mac, y una ventana de escritorio puede ser angosta.
- **La skill `mobile-native`** pide no deducir capacidades táctiles a partir del agente de usuario.

### Impulsores de la decisión

- Composición propia para cada tipo de dispositivo, no solo un reacomodo.
- No descargar el código de las otras presentaciones.
- Mantener páginas prerenderizadas y en caché.
- No perder posicionamiento por diferencias entre versiones.

## Opciones consideradas

### Opción 1: diseño *responsive* con un solo árbol de componentes

- Ventajas: es lo que recomienda Google; una sola versión que mantener y almacenar.
- Desventajas: todos los dispositivos descargan el mismo código y las composiciones muy distintas se vuelven difíciles de mantener.
- Resultado: descartada porque el usuario pidió composiciones separadas.

### Opción 2: elegir la presentación en el navegador

- Ventajas: sin lógica en el servidor.
- Desventajas: el HTML inicial no coincide con el dispositivo: hay saltos visuales y se descarga código que no se usa.
- Resultado: descartada porque perjudica LCP y CLS.

### Opción 3: URL separadas para móvil (`m.yimall.co`)

- Ventajas: separación total.
- Desventajas: Google la desaconseja y duplica URL, canónicas y enlaces.
- Resultado: descartada por su costo en SEO.

### Opción 4: elegir en el servidor entre variantes prerenderizadas, en la misma URL

- Ventajas: cada dispositivo recibe solo su composición y las páginas siguen siendo estáticas.
- Desventajas: tres composiciones que mantener y probar; depende de una detección imperfecta.
- Resultado: elegida.

## Decisión

Cada página tendrá tres presentaciones (**móvil, tableta y escritorio**) y un único contenido. `proxy.ts`, el nombre actual del *middleware* en Next.js 16, leerá el agente de usuario y reescribirá internamente hacia la variante prerenderizada, sin cambiar la URL visible. Si no se puede determinar el dispositivo, se sirve la móvil.

El tipo de dispositivo decide **solo la composición**. Las capacidades (táctil, puntero, movimiento, transparencia) se resuelven con *media queries*. Cada presentación es fluida: funciona en cualquier ancho, para cubrir ventanas angostas y iPads detectados como escritorio.

## Consecuencias

### Positivas

- Cada dispositivo descarga solo su composición.
- Las variantes se prerenderizan y se guardan en la CDN.
- Contenido y metadatos tienen una sola fuente.

### Negativas / compromisos

- Hasta tres composiciones por página que diseñar, mantener y probar.
- Se multiplica el número de páginas generadas: idioma por dispositivo.
- Se aparta de la recomendación general de Google a favor de *responsive*.

### Riesgos

- Diferencias de contenido entre variantes que afecten el SEO → **Mitigación**: contenido en una fuente única y prueba automática de paridad.
- Un iPad recibe la composición de escritorio → **Mitigación**: esa composición es fluida y se puede usar con el dedo.
- Una caché intermedia entrega la variante equivocada → **Mitigación**: cabecera `Vary: User-Agent` hacia el exterior y clave de caché interna por variante; se valida en una prueba técnica.

## Cumplimiento

- Cada página tiene `mobile`, `tablet` y `desktop`; los textos, enlaces y metadatos llegan desde un módulo de contenido compartido, nunca escritos en la presentación.
- Las tres variantes de una página tienen los mismos encabezados, enlaces, metadatos y datos estructurados.
- La URL visible no cambia según el dispositivo.
- Ningún componente decide si algo es táctil a partir del agente de usuario.
- Cada variante se revisa a 320, 768, 1024 y 1440 px sin desplazamiento horizontal.
- Se verifica mediante revisión humana de cambios y PRs.

## Notas

| Campo | Valor |
| --- | --- |
| Versión | 0.2 |
| Autor | `briancastro-bc` |

### Preguntas abiertas

- Ninguna.

### Puntos de acción

| Acción | Responsable | Estado |
| --- | --- | --- |
| Revisar y aceptar o rechazar esta ADR | `briancastro-bc` | cerrado |
| Prueba técnica de `proxy.ts` con variantes estáticas, `Vary` y caché de Vercel | desarrollo | abierto |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2026-12-31 | Propuesta inicial |
| 0.2 | 2026-12-31 | Aceptación por `briancastro-bc` |
