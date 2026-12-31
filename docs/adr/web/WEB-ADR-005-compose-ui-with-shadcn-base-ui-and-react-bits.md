# WEB-ADR-005: Componer la interfaz con shadcn/ui sobre Base UI y React Bits

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2026-12-31 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Prevalece sobre | — |
| Sustituye a | — |
| Sustituido por | — |
| Relacionado | [WEB-ADR-004](WEB-ADR-004-prerender-pages-and-defer-heavy-resources.md), [WEB-ADR-006](WEB-ADR-006-define-visual-and-interaction-language.md), [SPEC de landing](../../brain/web/landing/SPEC.md) |

## Contexto

El portal necesita componentes accesibles (menús, paneles, campos) con la identidad de Yimall, y algunos efectos interactivos. El usuario pidió shadcn/ui con Base UI y React Bits, y una familia de iconos entre Lucide, Radix Icons y Heroicons.

### Impulsores de la decisión

- Accesibilidad resuelta en los componentes interactivos.
- Control total del estilo para aplicar los tokens de marca.
- No cargar bibliotecas completas por un solo efecto.

## Opciones consideradas

### Opción 1: componentes propios desde cero

- Ventajas: control total y sin dependencias.
- Desventajas: rehacer teclado, foco y lectores de pantalla es costoso y propenso a errores.
- Resultado: descartada por costo y riesgo de accesibilidad.

### Opción 2: biblioteca con estilo propio, como Material UI

- Ventajas: muchos componentes listos.
- Desventajas: impone su lenguaje visual y pesa más.
- Resultado: descartada porque compite con la marca.

### Opción 3: shadcn/ui sobre Base UI, con efectos puntuales de React Bits

- Ventajas: el código queda en el repositorio y Base UI aporta el comportamiento accesible.
- Desventajas: el código copiado se mantiene en casa y no se actualiza solo.
- Resultado: elegida.

## Decisión

Usaremos **shadcn/ui con primitivas de Base UI** y Tailwind CSS para los componentes, y **React Bits** solo para efectos puntuales. Los tokens de `docs/brand/DESIGN.md` son la única fuente de colores, tipografía, radios, espacios y duraciones.

Para los iconos usaremos **Lucide** como única familia. `DESIGN.md` pide líneas finas con extremos redondeados:

| Familia | Retícula y trazo | Resultado |
| --- | --- | --- |
| Lucide | 24 px, línea de 2 px, extremos redondeados | Elegida: coincide con la marca y es la opción habitual de shadcn/ui |
| Heroicons | 24 px, línea de 1,5 px | Descartada: buena calidad, pero con menos iconos y otro grosor |
| Radix Icons | 15 px | Descartada: retícula distinta, pensada para interfaces densas |

## Consecuencias

### Positivas

- Accesibilidad de base en los componentes interactivos.
- Un solo origen para los valores de marca.

### Negativas / compromisos

- El equipo mantiene el código copiado.
- Los efectos de React Bits requieren adaptación a la marca y a movimiento reducido.

### Riesgos

- La licencia de React Bits (MIT con *Commons Clause*) impide vender o redistribuir sus componentes → **Mitigación**: se usan solo dentro del portal, nunca en un paquete o plantilla de Yimall.
- Un efecto rompe las reglas de movimiento → **Mitigación**: revisión con la skill `review-animations`.

## Cumplimiento

- Los componentes interactivos parten de Base UI; no se mezclan con Radix.
- Ningún componente escribe un color, radio o duración que no sea un token.
- Cada efecto de React Bits se copia en una carpeta propia, con su origen anotado, carga diferida y alternativa para movimiento reducido.
- Todos los iconos vienen de Lucide, se importan uno por uno y llevan texto o nombre accesible. No se mezclan familias.
- Las piezas del símbolo identifican los servicios; no se reemplazan por iconos.
- Una página usa como máximo un efecto de React Bits por sección.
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
| Confirmar el texto de la licencia de React Bits en su repositorio oficial | desarrollo | abierto |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2026-12-31 | Propuesta inicial |
| 0.2 | 2026-12-31 | Elección de Lucide como familia de iconos |
| 0.3 | 2026-12-31 | Aceptación por `briancastro-bc` |
