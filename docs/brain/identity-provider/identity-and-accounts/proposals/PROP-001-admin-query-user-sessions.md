# PROP-001 — El administrador consulta las sesiones activas de un usuario

| Campo | Valor |
|---|---|
| Estado | propuesta (sin planificar) |
| Origen | SPEC de authentication v0.3.0, BR-022, 2026-11-26 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | `authentication`: BR-022, FR-046 a FR-051 |
| Historias relacionadas | [US-006 de `authentication`](../../authentication/user-stories/US-006-session-lifecycle.md) |

> Propuesta sin planificar: se registró al cerrar el SPEC de `authentication`. Al escribir el SPEC de `identity-and-accounts`, el usuario la mantuvo fuera del MVP (2026-12-02).

## Resumen

Permitir que el administrador del Identity Provider consulte las sesiones activas de un usuario final (navegador, IP, creación, último uso, `acr`).

## Problema u oportunidad

Ante una sospecha de toma de cuenta o una consulta de soporte, el administrador necesita saber desde dónde y desde cuándo está conectado un usuario. Hoy solo puede consultar la auditoría de `authentication` (BR-022 de `authentication`), que muestra eventos pero no el estado actual de las sesiones.

## Por qué queda fuera del MVP

En el SPEC de `authentication` (BR-022) el usuario decidió que el administrador solo consulte la auditoría y que consultar sesiones sea una propuesta sin planificar de `identity-and-accounts`, que es quien autentica al administrador.

## Comportamiento propuesto

- (candidato) Cuando el administrador consulta las sesiones de un usuario, `identity-and-accounts` deberá devolver sus sesiones válidas con `sid`, navegador, IP, creación, último uso y `acr`, obtenidas de `authentication`.

## Dependencias con el MVP

- `authentication` es dueño de las sesiones (matriz CRUD de su SPEC): haría falta una interfaz de `authentication` para listar las sesiones válidas de una cuenta.
- Comprobación del administrador: FR-062 y [US-017](../user-stories/US-017-administrator-check.md).

## Impacto y riesgos

- Exponer IP y navegador de las sesiones es tratamiento de datos personales; la consulta debería auditarse.
- El MVP de `authentication` no debe bloquearlo: las sesiones guardan `sub`, IP, navegador y tiempos (sección 12 de su SPEC). No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Qué datos de cada sesión ve el administrador?
- ¿Se registra la consulta en la auditoría de `authentication` o en la de `identity-and-accounts`?
- ¿Cuál es la forma de la interfaz de `authentication` para listar sesiones?

## Criterios de promoción

- SPEC de `identity-and-accounts` escrito y aprobado.
- Interfaz de `authentication` para listar sesiones acordada.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-11-26 | Propuesta sin planificar (BR-022 del SPEC de `authentication` v0.3.0) | Usuario |
| 2026-12-02 | Se mantiene fuera del MVP de `identity-and-accounts` | Usuario |
