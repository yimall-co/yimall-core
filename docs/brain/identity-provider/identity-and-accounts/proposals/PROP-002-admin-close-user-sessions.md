# PROP-002 — El administrador cierra una o todas las sesiones de un usuario

| Campo | Valor |
|---|---|
| Estado | propuesta (sin planificar) |
| Origen | SPEC de authentication v0.3.0, BR-022, 2026-11-26 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | `authentication`: BR-022, BR-026, FR-051, FR-052 |
| Historias relacionadas | [US-007 de `authentication`](../../authentication/user-stories/US-007-logout.md), [US-008 de `authentication`](../../authentication/user-stories/US-008-account-deactivation-closes-sessions.md) |

> Propuesta sin planificar: se registró al cerrar el SPEC de `authentication`. Al escribir el SPEC de `identity-and-accounts`, el usuario la mantuvo fuera del MVP (2026-12-02).

## Resumen

Permitir que el administrador del Identity Provider cierre una sesión concreta o todas las sesiones de un usuario final, por ejemplo ante una toma de cuenta.

## Problema u oportunidad

En el MVP, las sesiones de un usuario solo se cierran por su propio cierre de sesión, por expiración, por baja de la cuenta o por recuperación de contraseña. El administrador no puede cortar el acceso de una cuenta comprometida sin desactivarla.

## Por qué queda fuera del MVP

En el SPEC de `authentication` (BR-022) el usuario decidió que el administrador solo consulte la auditoría y que cerrar sesiones de un usuario sea una propuesta sin planificar de `identity-and-accounts`.

## Comportamiento propuesto

- (candidato) Cuando el administrador cierra una sesión o todas las de un usuario, `identity-and-accounts` deberá pedir a `authentication` que las cierre con una causa propia.
- (candidato) Cada sesión cerrada se avisaría a `authorization`, que revocaría sus tokens, como ya exige la BR-026 de `authentication`.

## Dependencias con el MVP

- `authentication` es dueño de las sesiones: haría falta una interfaz de `authentication` para cerrar una sesión por `sid` o todas las de una cuenta.
- FR-052 y BR-026 de `authentication`: aviso a `authorization` con el `sid` y la causa; la lista de causas tendría que ampliarse.
- [PROP-001](PROP-001-admin-query-user-sessions.md): para cerrar una sesión concreta hay que poder listarlas.

## Impacto y riesgos

- Modificaría la lista de causas de FR-052 de `authentication`.
- La acción del administrador debería auditarse.
- El MVP no debe bloquearlo: `authentication` ya cierra todas las sesiones de una cuenta ante la baja (FR-058). No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Qué causa se registra (por ejemplo, «cierre por administrador»)?
- ¿Se avisa al usuario por correo?
- ¿Cuál es la forma de la interfaz de `authentication` para cerrar sesiones?

## Criterios de promoción

- SPEC de `identity-and-accounts` escrito y aprobado.
- Interfaz de `authentication` para cerrar sesiones acordada.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-11-26 | Propuesta sin planificar (BR-022 del SPEC de `authentication` v0.3.0) | Usuario |
| 2026-12-02 | Se mantiene fuera del MVP de `identity-and-accounts` | Usuario |
