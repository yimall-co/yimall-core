# IDP-ADR-002: Emitir logs estructurados en JSON con `tracing`

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2027-01-01 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Prevalece sobre | — |
| Sustituye a | — |
| Sustituido por | — |
| Relacionado | [ADR-001](../ADR-001-use-rust-for-backend-services.md), [README del Identity Provider](../../brain/identity-provider/README.md#operación) (OP-006 a OP-009), NFR-005 de [audit-and-security](../../brain/identity-provider/audit-and-security/SPEC.md), NFR-007 de [authentication](../../brain/identity-provider/authentication/SPEC.md) |

## Contexto

El ***identity-provider*** escribe texto suelto en la salida del proceso. Las líneas no tienen nivel, ni instante, ni nada que una las de una misma petición, y no queda constancia de qué peticiones se atendieron ni cuánto tardaron. Con el servicio desplegado en Render, esa salida es lo único disponible para entender un fallo.

La auditoría de cada contexto no cubre esta necesidad: registra hechos de seguridad para el administrador, no el funcionamiento del proceso.

### Impulsores de la decisión

- Poder seguir una petición de principio a fin cuando algo falla en producción.
- Poder filtrar por gravedad, contexto, ruta o estado.
- No exponer secretos ni datos personales en los logs (NFR-005 de `audit-and-security`, NFR-007 de `authentication`).

## Opciones consideradas

### Opción 1: mantener el texto suelto (situación actual)

- Ventajas: sin dependencias ni cambios.
- Desventajas: no se puede filtrar ni relacionar líneas; no hay registro de peticiones.
- Resultado: descartada (Usuario, 2027-01-01).

### Opción 2: `tracing` con salida JSON, sin métricas

- Ventajas: nivel, contexto e identificador de petición en cada línea; `tracing` ya forma parte del árbol de dependencias; Render recoge la salida sin otro servicio.
- Desventajas: añade `tracing` y `tracing-subscriber` como dependencias directas; no ofrece tiempos de respuesta agregados.
- Resultado: elegida (Usuario, 2027-01-01).

### Opción 3: `tracing` con salida JSON y métricas

- Ventajas: además, percentiles de respuesta para comprobar los requisitos de rendimiento.
- Desventajas: exige proteger otra ruta y un servicio que recoja las métricas; Render ya muestra CPU y memoria.
- Resultado: descartada por ahora (Usuario, 2027-01-01).

## Decisión

Emitiremos los logs del ***identity-provider*** con **`tracing`**, como una línea **JSON** por suceso en la salida estándar. No publicaremos métricas por ahora.

- Cada petición recibe un identificador propio, que aparece en todas sus líneas y en la respuesta. No se acepta uno enviado por el cliente.
- El registro de una petición lleva la plantilla de la ruta, nunca la ruta recibida ni sus parámetros: pueden contener códigos y enlaces de un solo uso. Tampoco lleva la IP, que ya está en la auditoría.
- De las bibliotecas de terceros solo se emiten avisos y errores: en niveles de detalle escriben cabeceras.

## Consecuencias

### Positivas

- Un fallo se puede seguir desde el identificador que recibió el cliente.
- El formato único permite enviar los logs a otra herramienta sin cambiar el servicio.

### Negativas / compromisos

- Leer JSON en desarrollo es incómodo; hay un formato de texto configurable.
- Los percentiles de respuesta no se pueden consultar directamente: se calculan a partir de la duración de cada petición.

### Riesgos

- Un log nuevo puede incluir un secreto → **Mitigación**: los tipos con secretos se redactan al mostrarse, y una prueba comprueba que el registro de peticiones no contiene la ruta ni sus parámetros.
- Una petición que el cliente abandona no deja registro → aceptado.

## Cumplimiento

- El código de la librería no escribe directamente en la salida estándar ni en la de error; `clippy` lo impide.
- `shared_kernel` y `domain` no usan `tracing`.
- Ningún log incluye secretos, tokens, códigos, cookies, correos, IP ni la ruta recibida.
- Se verifica mediante `clippy`, pruebas y revisión humana de cambios y PRs.

## Notas

| Campo | Valor |
| --- | --- |
| Versión | 0.2 |
| Autor | `briancastro-bc` |

### Preguntas abiertas

- Ninguna. Se acepta como decisión del ***identity-provider***; extenderla a otros servicios requiere una ADR global.

### Puntos de acción

| Acción | Responsable | Estado |
| --- | --- | --- |
| Aceptar o rechazar esta ADR | `briancastro-bc` | cerrado |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2027-01-01 | Propuesta inicial |
| 0.2 | 2027-01-01 | Aceptación (Usuario, 2027-01-01) |
