# WEB-ADR-016: Adoptar react-hook-form, zod, TanStack Query y motion en el portal

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2026-12-31 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Prevalece sobre | — |
| Sustituye a | — |
| Sustituido por | — |
| Relacionado | [WEB-ADR-004](WEB-ADR-004-prerender-pages-and-defer-heavy-resources.md), [WEB-ADR-005](WEB-ADR-005-compose-ui-with-shadcn-base-ui-and-react-bits.md), [WEB-ADR-009](WEB-ADR-009-ask-one-question-per-step-in-contact.md) |

## Contexto

La primera implementación resolvía formulario, validación, envío y animaciones con código propio y CSS. El usuario pidió formularios con **react-hook-form**, validaciones con **zod**, **TanStack Query** para peticiones en el cliente, **motion** para animaciones y estilos coherentes con Tailwind, con la estructura de [`ym-landing`](https://github.com/yimall-co/ym-landing/tree/dev/apps/web).

### Impulsores de la decisión

- Estructura y librerías comunes a los portales de Yimall.
- Un solo esquema de validación para navegador y servidor.
- El formulario sigue funcionando sin JavaScript.

## Opciones consideradas

### Opción 1: código propio (situación anterior)

- Ventajas: menos JavaScript en el navegador.
- Desventajas: validación y estado del formulario mantenidos a mano.
- Resultado: descartada por el usuario.

### Opción 2: las librerías indicadas

- Ventajas: patrones conocidos y compartidos.
- Desventajas: más JavaScript en el navegador.
- Resultado: elegida.

## Decisión

- **zod** valida el formulario, el envío al servidor y las variables de entorno.
- **react-hook-form** maneja los pasos; **TanStack Query** (`useMutation`) envía, sin reintentos.
- **motion** (`LazyMotion`) hace las transiciones; **Animaciones** apagadas las lleva al estado final.
- Los estilos se escriben con utilidades de Tailwind. `globals.css` queda para *tokens*, estado del documento y materiales (vidrio, *mesh*, *grain*).

Sin JavaScript, el formulario se publica como un formulario HTML a una *server action*.

## Consecuencias

### Positivas

- Las reglas de validación están en un solo lugar.
- Un fallo de red se informa en el formulario y conserva lo escrito.

### Negativas / compromisos

- Aumenta el JavaScript de cada página con formulario.

### Riesgos

- El peso nuevo dificulta el mínimo de WEB-ADR-004 → **Mitigación**: medir y fijar presupuesto en la fase de rendimiento.

## Cumplimiento

- El navegador y el servidor validan con el mismo esquema.
- Las respuestas viven solo en memoria.
- Los componentes usan utilidades y *tokens*; no se agregan clases de componente a `globals.css`.
- Se verifica mediante pruebas y revisión humana.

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
| Medir el peso de JavaScript y fijar presupuesto | desarrollo | abierto |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2026-12-31 | Propuesta inicial |
| 1.0 | 2026-12-31 | Aceptación por `briancastro-bc` |
