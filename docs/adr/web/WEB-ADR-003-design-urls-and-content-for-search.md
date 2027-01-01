# WEB-ADR-003: Diseñar URL, contenido y metadatos para los buscadores

| Campo | Valor |
| --- | --- |
| Estado | Sustituido por [WEB-ADR-015](WEB-ADR-015-translate-with-better-i18n-and-remember-language.md) |
| Fecha | 2026-12-31 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Prevalece sobre | — |
| Sustituye a | — |
| Sustituido por | [WEB-ADR-015](WEB-ADR-015-translate-with-better-i18n-and-remember-language.md) |
| Relacionado | [WEB-ADR-002](WEB-ADR-002-serve-adaptive-presentations-by-device.md), [WEB-ADR-004](WEB-ADR-004-prerender-pages-and-defer-heavy-resources.md), [SPEC de landing](../../brain/web/landing/SPEC.md) |

## Contexto

El usuario prioriza aparecer en los primeros resultados de búsqueda. Ninguna decisión técnica garantiza una posición: depende también de la competencia, los enlaces externos y la calidad del contenido. Esta ADR fija lo que sí controla el portal. Además, el portal sale en español e inglés.

### Impulsores de la decisión

- Una página por intención de búsqueda (cada servicio, cada caso).
- Dos idiomas sin contenido duplicado.
- Contenido visible sin ejecutar JavaScript.
- La marca prohíbe publicar datos inventados.

## Opciones consideradas

### Opción 1: una sola página con todas las secciones

- Ventajas: menos trabajo.
- Desventajas: una única página compite por búsquedas muy distintas.
- Resultado: descartada por el usuario al definir el MVP.

### Opción 2: páginas por servicio y por caso, con prefijo en ambos idiomas (`/es`, `/en`)

- Ventajas: estructura simétrica.
- Desventajas: la raíz debe redirigir, lo que añade una espera a la primera visita.
- Resultado: descartada por el usuario.

### Opción 3: páginas por servicio y por caso, con español en la raíz e inglés en `/en`

- Ventajas: la dirección principal responde sin redirigir.
- Desventajas: rutas asimétricas.
- Resultado: elegida.

## Decisión

Publicaremos una página por servicio y por caso, con **español en la raíz e inglés en `/en`**. Cada página declara título, descripción, URL canónica, alternativas de idioma (`hreflang`), imagen para redes y datos estructurados, generados con las funciones nativas de Next.js. El idioma nunca cambia de forma automática. El mapa del sitio incluye solo contenido publicado.

## Consecuencias

### Positivas

- Cada página puede posicionar para búsquedas propias.
- Los buscadores asocian las dos versiones de idioma.
- Metadatos generados desde el mismo contenido que se muestra.

### Negativas / compromisos

- Cada texto, metadato y URL se mantiene en dos idiomas.
- No garantiza una posición concreta en los resultados.

### Riesgos

- Textos en inglés traducidos literalmente y sin demanda real → **Mitigación**: investigación de palabras clave por idioma (OQ-009 de la SPEC).
- Páginas con poco contenido hasta reunir casos reales → **Mitigación**: las secciones sin contenido no se publican.

## Cumplimiento

- Toda página indexable tiene título y descripción únicos, canónica propia y `hreflang` recíproco para `es`, `en` y `x-default`.
- El contenido principal está en el HTML inicial.
- Cada página tiene un solo `h1`.
- Los datos estructurados describen solo contenido visible y real.
- Un contenido no publicado responde 404 y no figura en el mapa del sitio.
- No hay redirecciones automáticas por idioma ni por ubicación.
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
| Definir las palabras clave prioritarias por idioma (OQ-009 de la SPEC) | `briancastro-bc` | abierto |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2026-12-31 | Propuesta inicial |
| 0.2 | 2026-12-31 | Aceptación por `briancastro-bc`; las preguntas abiertas pasan a puntos de acción |
