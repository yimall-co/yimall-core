# PROP-003 — El administrador levanta el bloqueo temporal de un usuario

| Campo | Valor |
|---|---|
| Estado | propuesta (sin planificar) |
| Origen | SPEC de authentication v0.3.0, BR-022, 2026-11-26 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | `authentication`: BR-011, BR-022, FR-070, FR-071 |
| Historias relacionadas | [US-010 de `authentication`](../../authentication/user-stories/US-010-failed-attempts-lockout.md) |

> Propuesta sin planificar: se registró al cerrar el SPEC de `authentication`. Al escribir el SPEC de `identity-and-accounts`, el usuario la mantuvo fuera del MVP (2026-12-02).

## Resumen

Permitir que el administrador del Identity Provider levante el bloqueo temporal por intentos fallidos antes de que expiren sus 300 segundos.

## Problema u oportunidad

En el MVP, 10 fallos en 5 minutos bloquean el par (identificador, IP) durante 300 segundos (BR-011 de `authentication`) y solo cabe esperar. Un usuario legítimo que se equivocó y llama a soporte no puede ser desbloqueado.

## Por qué queda fuera del MVP

En el SPEC de `authentication` (BR-022) el usuario decidió que el administrador solo consulte la auditoría y que desbloquear un usuario sea una propuesta sin planificar de `identity-and-accounts`.

## Comportamiento propuesto

- (candidato) Cuando el administrador desbloquea a un usuario, `identity-and-accounts` deberá pedir a `authentication` que borre el bloqueo y el contador de fallos de ese identificador.

## Dependencias con el MVP

- `authentication` es dueño del contador de intentos y del bloqueo (matriz CRUD de su SPEC): haría falta una interfaz de `authentication` para borrar el bloqueo de BR-011.
- FR-070 y FR-071 de `authentication` y [US-010](../../authentication/user-stories/US-010-failed-attempts-lockout.md).

## Impacto y riesgos

- El bloqueo es por par (identificador, IP), no por cuenta: hay que decidir si se desbloquean todos los pares del identificador o solo uno.
- Desbloquear podría usarse para facilitar un ataque si el administrador es engañado; la acción debería auditarse.
- El MVP no debe bloquearlo; no se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Se desbloquea por identificador (todas las IP) o por par (identificador, IP)?
- ¿Se reinicia también el contador de fallos?
- ¿Cuál es la forma de la interfaz de `authentication` para borrar el bloqueo?

## Criterios de promoción

- SPEC de `identity-and-accounts` escrito y aprobado.
- Interfaz de `authentication` para borrar el bloqueo acordada.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-11-26 | Propuesta sin planificar (BR-022 del SPEC de `authentication` v0.3.0) | Usuario |
| 2026-12-02 | Se mantiene fuera del MVP de `identity-and-accounts` | Usuario |
