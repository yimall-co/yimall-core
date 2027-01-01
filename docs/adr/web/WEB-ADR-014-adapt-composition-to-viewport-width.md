# WEB-ADR-014: Adaptar la composición al ancho de la ventana después de hidratar

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2026-12-31 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Prevalece sobre | — |
| Sustituye a | [WEB-ADR-002](WEB-ADR-002-serve-adaptive-presentations-by-device.md) |
| Sustituido por | — |
| Relacionado | [WEB-ADR-004](WEB-ADR-004-prerender-pages-and-defer-heavy-resources.md), [SPEC de landing](../../brain/web/landing/SPEC.md) (FR-039 a FR-042) |

## Contexto

WEB-ADR-002 elige la composición en el servidor por el agente de usuario y no la cambia. Al redimensionar la ventana a mano, la interfaz no se acomodaba: un teléfono ensanchado conservaba el menú y el *hero* móviles, y una ventana de escritorio angosta conservaba la composición de escritorio. El usuario pidió un detector de dispositivo con un *hook*, como el de [`ym-landing`](https://github.com/yimall-co/ym-landing/tree/dev/apps/web), y que tenga en cuenta las *media queries*.

### Impulsores de la decisión

- La interfaz se acomoda al redimensionar.
- El HTML inicial sigue prerenderizado y coincide con el dispositivo en el caso común.
- Cambiar de composición no puede borrar lo escrito en el formulario.

## Opciones consideradas

### Opción 1: mantener WEB-ADR-002 (situación actual)

- Ventajas: se envía una sola composición y no hay cambio en el navegador.
- Desventajas: no responde al redimensionar.
- Resultado: descartada porque es el defecto reportado.

### Opción 2: detectar solo en el cliente, como en el repositorio de referencia

- Ventajas: sin variantes en el servidor.
- Desventajas: el HTML inicial no coincide con el dispositivo, y su condición (`agente` **y** ancho) tampoco cambia en escritorio.
- Resultado: descartada.

### Opción 3: suposición en el servidor y decisión por ancho en el navegador

- Ventajas: conserva la primera pinta y se acomoda a cualquier ventana.
- Desventajas: las tres composiciones viajan como datos en la respuesta y puede haber un cambio visible al cargar.
- Resultado: elegida.

## Decisión

El servidor seguirá entregando la variante prerenderizada según el agente de usuario. Después de hidratar, **manda el ancho de la ventana** con los cortes de `DESIGN.md`: menos de 640 px, móvil; de 640 a 1023 px, tableta; 1024 px o más, escritorio. Un único componente `DeviceDetector` con el *hook* `useDevice` muestra una composición. Táctil, puntero y movimiento siguen resolviéndose con *media queries*.

Una página declara composiciones separadas **solo donde cambian** (inicio y cabecera). El resto es un componente adaptable. El formulario queda fuera del detector para no perder respuestas.

## Consecuencias

### Positivas

- La interfaz se acomoda al redimensionar, sin recargar ni pedir datos.
- El código de una composición se descarga solo cuando se muestra.

### Negativas / compromisos

- La respuesta incluye las tres composiciones como datos: ya no se entrega «solo una presentación».
- Una tableta en horizontal o una ventana angosta ven un cambio de composición justo después de cargar.

### Riesgos

- El cambio al cargar sube el CLS → **Mitigación**: medirlo en la fase de rendimiento.

## Cumplimiento

- La composición se decide solo con `useDevice`; ningún otro componente lee el agente de usuario ni el ancho para elegirla.
- Los cortes del detector coinciden con los de `DESIGN.md`.
- Cambiar de composición conserva las respuestas del formulario.
- Las tres variantes de una página tienen los mismos textos, enlaces, metadatos y datos estructurados.
- Se verifica con las pruebas de `e2e/adaptive.spec.ts` y revisión humana.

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
