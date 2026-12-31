# WEB-ADR-007: Limitar Three.js a la intro y al hero, con mejora progresiva

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2026-12-31 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Prevalece sobre | — |
| Sustituye a | — |
| Sustituido por | — |
| Relacionado | [DESIGN.md](../../brand/DESIGN.md), [WEB-ADR-004](WEB-ADR-004-prerender-pages-and-defer-heavy-resources.md), [WEB-ADR-006](WEB-ADR-006-define-visual-and-interaction-language.md), [SPEC de landing](../../brain/web/landing/SPEC.md) |

## Contexto

La idea central aprobada para el sitio es «el símbolo como ventana»: tres piezas muy grandes que enmarcan trabajo real. El usuario quiere una experiencia interactiva con Three.js. Una escena 3D pesa, usa batería y no la leen los buscadores.

### Impulsores de la decisión

- Un momento memorable en la primera pantalla.
- No retrasar el contenido principal (LCP).
- Funcionar sin WebGL, con poca batería o con movimiento reducido.

## Opciones consideradas

### Opción 1: sin 3D, solo SVG y CSS

- Ventajas: la más liviana y compatible.
- Desventajas: no ofrece la experiencia diferente que se busca.
- Resultado: descartada como experiencia principal; se conserva como base y alternativa.

### Opción 2: escenas 3D en varias secciones

- Ventajas: muy inmersiva.
- Desventajas: peso, consumo y distracción; contradice la sobriedad fuera del hero.
- Resultado: descartada por el usuario al elegir efectos dosificados.

### Opción 3: una escena en el hero sobre una versión estática completa

- Ventajas: el contenido no depende del 3D.
- Desventajas: hay que mantener dos versiones del hero.
- Resultado: elegida.

## Decisión

Usaremos **Three.js solo en dos momentos del inicio: la intro ([WEB-ADR-010](WEB-ADR-010-open-with-a-skippable-brand-intro.md)) y el hero**, nunca a la vez. En el hero se usa React Three Fiber. El HTML incluye primero la versión estática completa (texto, SVG e imagen). La escena se carga después y la reemplaza sin mover el contenido. La convergencia ocurre en la intro; la escena del hero parte de las piezas ya unidas, y la profundidad responde de forma leve al puntero, sin girar el símbolo.

## Consecuencias

### Positivas

- El portal funciona igual sin 3D.
- El costo del 3D queda aislado en una sola pantalla.

### Negativas / compromisos

- Dos versiones del hero que deben coincidir.
- React Three Fiber y Three.js son dependencias grandes para una sola escena.

### Riesgos

- La escena perjudica INP en teléfonos de gama media → **Mitigación**: no se carga con ahorro de datos, movimiento reducido o sin WebGL, y se pausa fuera de la pantalla.
- El símbolo en 3D se interpreta como un logo alterado → **Mitigación**: el logo oficial de la navegación no cambia; la autorización se pide en OQ-008 de la SPEC.

## Cumplimiento

- Three.js se usa solo en la intro y en el hero, con una sola escena activa a la vez.
- La escena del hero se importa de forma dinámica, después de que el contenido principal sea visible.
- El hero es completo y utilizable si la escena nunca carga.
- La escena se detiene cuando sale de la pantalla o la pestaña queda oculta.
- La escena no contiene texto ni enlaces que no estén también en el HTML.
- Se verifica mediante revisión humana de cambios y PRs.

## Notas

| Campo | Valor |
| --- | --- |
| Versión | 0.4 |
| Autor | `briancastro-bc` |

### Preguntas abiertas

- Ninguna.

### Puntos de acción

| Acción | Responsable | Estado |
| --- | --- | --- |
| Revisar y aceptar o rechazar esta ADR | `briancastro-bc` | cerrado |
| Confirmar la versión 3D de las piezas del símbolo en el hero antes de implementarla (OQ-008 de la SPEC) | dueño de la marca | abierto |
| Medir la escena en un teléfono Android de gama media antes de publicarla | desarrollo | abierto |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2026-12-31 | Propuesta inicial |
| 0.2 | 2026-12-31 | La convergencia pasa a la intro en SVG |
| 0.3 | 2026-12-31 | La intro también usa Three.js |
| 0.4 | 2026-12-31 | Aceptación por `briancastro-bc`; las preguntas abiertas pasan a puntos de acción |
