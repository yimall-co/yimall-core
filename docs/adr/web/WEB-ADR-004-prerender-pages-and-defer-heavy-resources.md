# WEB-ADR-004: Prerenderizar las páginas y diferir los recursos pesados

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2026-12-31 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Prevalece sobre | — |
| Sustituye a | — |
| Sustituido por | — |
| Relacionado | [WEB-ADR-002](WEB-ADR-002-serve-adaptive-presentations-by-device.md), [WEB-ADR-007](WEB-ADR-007-limit-threejs-to-a-progressive-hero.md), [WEB-ADR-008](WEB-ADR-008-host-on-vercel-with-cookieless-analytics.md), [SPEC de landing](../../brain/web/landing/SPEC.md) |

## Contexto

El portal combina una experiencia visual rica con la exigencia de una primera pinta rápida. Los Core Web Vitals son señales que usa Google y que perciben las personas. Se fijaron como requisito los umbrales de Google: LCP de 2,5 s, INP de 200 ms y CLS de 0,1, con Lighthouse móvil de 90 o más.

### Impulsores de la decisión

- Primera pinta rápida.
- Carga diferida e imágenes en caché.
- El contenido cambia pocas veces y vive en el repositorio.

## Opciones consideradas

### Opción 1: renderizar cada página en cada visita

- Ventajas: contenido siempre actual.
- Desventajas: suma espera en el servidor sin ningún beneficio: el contenido no depende de la persona.
- Resultado: descartada porque retrasa la primera pinta.

### Opción 2: prerenderizar todo y cargar todos los recursos al inicio

- Ventajas: simple.
- Desventajas: el 3D, los videos y las imágenes compiten con el contenido principal.
- Resultado: descartada porque no cumple los umbrales.

### Opción 3: prerenderizar y cargar por prioridad

- Ventajas: texto e imagen principal primero; lo demás, cuando hace falta.
- Desventajas: obliga a clasificar cada recurso y a vigilar el peso.
- Resultado: elegida.

## Decisión

Todas las páginas se **prerenderizan** y se sirven desde la CDN. Los recursos se cargan en este orden: (1) HTML, estilos y fuente; (2) imagen principal; (3) interacción visible; (4) lo que está fuera de la pantalla, el video y el 3D. Las imágenes usan `next/image` y los archivos con huella en el nombre se guardan en caché como inmutables.

Hay una excepción: en la primera visita al inicio, Three.js se descarga con prioridad para la intro ([WEB-ADR-010](WEB-ADR-010-open-with-a-skippable-brand-intro.md)). Si no llega a tiempo, la intro se omite.

## Consecuencias

### Positivas

- La primera pinta no depende del 3D ni del video.
- Visitas repetidas casi sin descargas.

### Negativas / compromisos

- Publicar un cambio de contenido exige un nuevo despliegue.
- Cada recurso nuevo necesita una prioridad explícita.

### Riesgos

- La descarga de Three.js en la primera visita sube el LCP → **Mitigación**: la intro se omite si no está lista, y no se carga con ahorro de datos, movimiento reducido ni en visitas siguientes.
- Los efectos visuales degradan el rendimiento con el tiempo → **Mitigación**: Lighthouse CI en cada PR y datos reales en producción.

## Cumplimiento

- Toda página pública se genera en la compilación; solo el envío del formulario se ejecuta por petición.
- Solo la imagen principal se precarga, con `preload` y `fetchPriority="high"` (`priority` está obsoleto desde Next.js 16); el resto usa carga diferida.
- Toda imagen y todo video reservan su espacio antes de cargar.
- Montserrat se sirve en WOFF2 desde el dominio propio con `font-display: swap`.
- El 3D, el video y los efectos de React Bits se importan de forma dinámica.
- Un PR no se aprueba si Lighthouse móvil baja de 90 en rendimiento.
- Se verifica mediante revisión humana de cambios y PRs.

## Notas

| Campo | Valor |
| --- | --- |
| Versión | 0.3 |
| Autor | `briancastro-bc` |

### Preguntas abiertas

- Ninguna.

### Puntos de acción

| Acción | Responsable | Estado |
| --- | --- | --- |
| Revisar y aceptar o rechazar esta ADR | `briancastro-bc` | cerrado |
| Definir el presupuesto de JavaScript por presentación con la primera compilación medida | desarrollo | abierto |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2026-12-31 | Propuesta inicial |
| 0.2 | 2026-12-31 | Excepción para la intro con Three.js |
| 0.3 | 2026-12-31 | Aceptación por `briancastro-bc` |
