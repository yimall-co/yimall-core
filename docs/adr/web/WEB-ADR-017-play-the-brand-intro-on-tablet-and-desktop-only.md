# WEB-ADR-017: Mostrar la intro de marca solo en tableta y escritorio

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2026-12-31 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Prevalece sobre | — |
| Sustituye a | [WEB-ADR-010](WEB-ADR-010-open-with-a-skippable-brand-intro.md) |
| Sustituido por | — |
| Relacionado | [WEB-ADR-004](WEB-ADR-004-prerender-pages-and-defer-heavy-resources.md), [WEB-ADR-007](WEB-ADR-007-limit-threejs-to-a-progressive-hero.md), [WEB-ADR-014](WEB-ADR-014-adapt-composition-to-viewport-width.md), [SPEC de landing](../../brain/web/landing/SPEC.md) (FR-049 a FR-051, US-016) |

## Contexto

WEB-ADR-010 muestra la intro en la primera visita desde cualquier dispositivo. Medida con Lighthouse en móvil, la primera visita al inicio daba un LCP de 4,7 a 5,9 s; sin la intro, menos de 1 s. NFR-001 pide 2,5 s o menos y WEB-ADR-004 un rendimiento de 90 o más, que se miden en móvil.

### Impulsores de la decisión

- Cumplir NFR-001 y el mínimo de WEB-ADR-004 en móvil.
- Conservar el momento de marca donde no pone en riesgo esos umbrales.

## Opciones consideradas

### Opción 1: intro en todos los dispositivos (situación actual)

- Ventajas: todas las personas ven el logo completo al llegar.
- Desventajas: la primera visita en móvil incumple NFR-001.
- Resultado: descartada.

### Opción 2: intro solo en tableta y escritorio

- Ventajas: en móvil el contenido aparece de inmediato y no se descarga Three.js para la intro.
- Desventajas: en móvil, el logo completo solo se ve en el pie.
- Resultado: elegida.

### Opción 3: rediseñar la intro para que el título se vea desde el inicio

- Ventajas: conservaría la intro en móvil.
- Desventajas: exige un diseño nuevo sin garantía de cumplir el umbral.
- Resultado: descartada.

## Decisión

La intro se mostrará **solo en ventanas de 640 px de ancho o más**, los cortes de tableta y escritorio de `DESIGN.md`. En menos de 640 px no se muestra, no se descarga y no se ofrece repetirla; si la ventana baja de 640 px mientras corre, termina.

Se conserva lo demás de WEB-ADR-010: unos 2 segundos con Three.js en los que las piezas forman el logo horizontal oficial y el elemento distintivo viaja hasta la navegación; si no está lista a tiempo o no hay WebGL, no hay intro ni pantalla de espera; y termina con cualquier intención de usar la página.

## Consecuencias

### Positivas

- La primera visita en móvil muestra el título sin esperar.
- El teléfono no descarga Three.js para la intro.

### Negativas / compromisos

- Quien llega desde un teléfono ve solo el elemento distintivo arriba y el logo completo en el pie.

### Riesgos

- Un teléfono en horizontal supera los 640 px y ve la intro → **Mitigación**: ninguna por ahora; se puede saltar.

## Cumplimiento

- La intro no se muestra ni se descarga en ventanas de menos de 640 px.
- El logo usa los trazados del archivo oficial, en un color plano: sin luces, sombras ni texturas.
- Al terminar, el elemento coincide en tamaño y posición con el de la navegación.
- La escena se destruye al terminar.
- La intro dura 2,5 segundos o menos y no bloquea el desplazamiento.
- «Saltar intro» y el control de sonido son visibles desde el inicio.
- Se muestra solo en el inicio, en la primera visita, y nunca al entrar por un enlace a una sección.
- No se muestra con movimiento reducido ni con las animaciones desactivadas.
- El pie del inicio permite repetirla en tableta y escritorio.
- Las piezas se mueven en línea recta, sin rebote, giro ni desenfoque.
- Se verifica con las pruebas de `e2e/experience.spec.ts` y revisión humana.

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
| Medir el LCP con la intro en una tableta real | desarrollo | abierto |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2026-12-31 | Propuesta inicial |
| 1.0 | 2026-12-31 | Aceptación por `briancastro-bc` |
