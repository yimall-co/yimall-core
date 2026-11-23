# PROP-002 — Consola web de administración

| Campo | Valor |
|---|---|
| Estado | `proposed` |
| Origen | Elemento fuera de alcance del SPEC — 2026-11-23 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-070 a FR-084, FR-090, FR-091 |
| Historias relacionadas | [US-015](../user-stories/US-015-issue-initial-access-token.md), [US-016](../user-stories/US-016-admin-client-queries.md), [US-017](../user-stories/US-017-admin-client-status.md), [US-018](../user-stories/US-018-admin-trust-level.md), [US-019](../user-stories/US-019-admin-secret-rotation.md) |

## Resumen

Ofrecer al administrador una interfaz web para operar el registro de clientes: emitir initial access tokens, consultar clientes, cambiar su estado y su nivel de confianza y rotar secretos, sin tener que llamar directamente a la API de administración.

## Problema u oportunidad

En el MVP, el **administrador** opera solo por la API de administración, lo que exige herramientas técnicas y facilita errores al revisar o cambiar clientes. Una consola web reduce el tiempo de las tareas habituales (revisar un cliente antes de promoverlo, suspender uno sospechoso) y hace la supervisión accesible a operadores sin perfil técnico.

## Por qué está fuera del MVP

En el MVP el administrador opera solo por API.

## Comportamiento propuesto

- (candidato) Cuando el administrador autenticado abra la consola, la consola deberá mostrar la lista de clientes con los mismos datos que devuelve la consulta de la lista de clientes (FR-073).
- (candidato) Cuando el administrador ejecute desde la consola una operación de la API de administración (emitir o revocar un initial access token, consultar eventos de auditoría, suspender, reactivar, revocar, promover, degradar o rotar el `client_secret`), la consola deberá invocar esa operación de la API y mostrar su resultado.
- (candidato) Cuando la consola muestre un `client_secret` rotado o un initial access token recién emitido, deberá mostrarlo una sola vez.

La consola no añade operaciones nuevas: usa las de la API de administración del MVP (FR-070 a FR-084, FR-090 y FR-091) con sus mismas reglas.

## Dependencias del MVP

- API de administración: FR-070 a FR-084, FR-090 y FR-091, y sus historias ([US-015](../user-stories/US-015-issue-initial-access-token.md) a [US-019](../user-stories/US-019-admin-secret-rotation.md)).
- Autenticación del administrador mediante el contexto `identity-and-accounts` (respuesta a OQ-006).

## Impacto y riesgos

- Abre una nueva superficie de ataque (sesiones de navegador, CSRF, XSS) sobre operaciones sensibles.
- El MVP no debe bloquearla: la API de administración debe poder consumirse desde un cliente web, sin que el MVP implemente nada para la consola.

## Preguntas abiertas

- ¿Quiénes usan la consola y con qué permisos? ¿Hay roles distintos de administrador?
- ¿La consola debe mostrar los eventos de auditoría que ya devuelve la API de administración (FR-091)?
- ¿Se aloja dentro del Identity Provider o como aplicación aparte registrada como cliente propio?

## Criterios de promoción

- El volumen de clientes o la frecuencia de operaciones administrativas hace costosa la operación por API.
- La autenticación del administrador mediante el contexto `identity-and-accounts` (respuesta a OQ-006) está disponible para la consola.
- El SPEC se actualiza primero con los requisitos definitivos de la consola.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-11-23 | Propuesta | Usuario |
