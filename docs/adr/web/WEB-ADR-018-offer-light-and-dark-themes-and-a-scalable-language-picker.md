# WEB-ADR-018: Ofrecer tema claro y oscuro, y un selector de idioma que escale

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2026-12-31 |
| Propietario | `briancastro-bc` |
| Interesados | `briancastro-bc` (dueño de la marca) |
| Prevalece sobre | — |
| Sustituye a | — |
| Sustituido por | — |
| Relacionado | [WEB-ADR-011](WEB-ADR-011-offer-sound-and-motion-with-visible-controls.md), [WEB-ADR-013](WEB-ADR-013-use-an-interactive-visual-language.md), [DESIGN.md](../../brand/DESIGN.md), [SPEC de landing](../../brain/web/landing/SPEC.md) (FR-066, FR-067) |

## Contexto

El sitio mezclaba secciones moradas y claras sin poder elegir, y el selector de idioma de dos posiciones no admite un tercero. El usuario pidió un tema claro y oscuro y un selector que funcione con más idiomas. Este ADR ajusta una sola fila de la jerarquía de acciones de WEB-ADR-013: el idioma deja de ser un selector de dos posiciones. El resto de WEB-ADR-013 sigue vigente.

### Impulsores de la decisión

- Sumar idiomas sin rediseñar la cabecera.
- Respetar la preferencia del sistema.
- Conservar la marca y el contraste en los dos temas.

## Opciones consideradas

### Opción 1: mantener el diseño mixto y el selector de dos posiciones

- Ventajas: sin trabajo adicional.
- Desventajas: no hay tema y no admite más idiomas.
- Resultado: descartada.

### Opción 2: tema que solo cambia las secciones claras

- Ventajas: no toca el *hero* morado de `DESIGN.md`.
- Desventajas: el tema «claro» seguiría empezando en morado.
- Resultado: descartada por el usuario.

### Opción 3: tema para todo el sitio, menú de idioma en la cabecera y enlaces en el pie

- Ventajas: un tema completo y un selector sin límite de idiomas.
- Desventajas: dos juegos de colores que revisar y un clic más para cambiar de idioma desde la cabecera.
- Resultado: elegida.

## Decisión

El portal tendrá los temas **Sistema, Claro y Oscuro** para todas las secciones. Sigue al sistema hasta que la persona elija, y la elección se guarda en su navegador. Los colores salen de `DESIGN.md`.

El idioma se cambia con un **menú** en la cabecera (Base UI) y con **enlaces a la vista** en el pie y en el panel móvil. Cada idioma se escribe en su propio idioma, sin banderas. No se usa una dependencia de temas: el guion de primer pintado ya existente aplica la elección.

## Consecuencias

### Positivas

- Agregar un idioma no cambia el diseño.
- Sin parpadeo de tema y sin dependencias nuevas.

### Negativas / compromisos

- Cada cambio visual se revisa en dos temas.
- En teléfonos de menos de 360 px, tema e idioma quedan solo en el panel.

### Riesgos

- Un color fijo rompe un tema → **Mitigación**: tokens por tema y auditoría de accesibilidad en ambos.

## Cumplimiento

- Los componentes usan tokens de tema para superficie y texto.
- Todo texto alcanza 4,5:1 en los dos temas.
- El logo sale de los archivos oficiales de cada fondo.
- El selector usa enlaces reales, nombra cada idioma en su propio idioma, marca el actual con `aria-current` y no usa banderas.
- El pie ofrece los enlaces de idioma en el HTML inicial.
- Se verifica con `e2e/theme.spec.ts` y revisión humana.

## Notas

| Campo | Valor |
| --- | --- |
| Versión | 1.0 |
| Autor | `briancastro-bc` |

### Preguntas abiertas

- Ninguna.

### Puntos de acción

| Acción | Responsable | Estado |
| --- | --- | --- |
| Revisar y aceptar o rechazar esta ADR | `briancastro-bc` | cerrado |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2026-12-31 | Propuesta inicial |
| 1.0 | 2026-12-31 | Aceptación por `briancastro-bc` |
