# PROP-006 — Gestión de factores fuera del inicio de sesión

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Entrevista del SPEC, 2026-11-26 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-040 a FR-045, FR-075, BR-001, BR-004, BR-009, BR-016, BR-024 |
| Historias relacionadas | [US-005](../user-stories/US-005-factor-enrollment-during-login.md), [US-011](../user-stories/US-011-security-notifications.md) |

## Resumen

Permitir que el usuario final gestione sus factores cuando quiera, no solo durante un inicio de sesión que pide `mfa`: inscribir un factor voluntariamente, quitar un factor y regenerar los códigos de respaldo.

## Problema u oportunidad

En el MVP solo se inscribe un factor cuando una solicitud pide `mfa` y el usuario no tiene ninguno (BR-004), y los 10 códigos de respaldo se entregan una sola vez al inscribir el primer factor (BR-009). Un usuario que quiere protegerse por iniciativa propia, que cambia de móvil o que gastó sus códigos de respaldo no tiene forma de hacerlo.

## Por qué queda fuera del MVP

Decisión del usuario durante la entrevista del SPEC (2026-11-26): fuera del MVP.

## Comportamiento propuesto

- (candidato) Cuando el usuario con sesión válida elige inscribir un factor, el servicio de autenticación deberá seguir la inscripción de la sección 10.5 y pedir a `identity-and-accounts` que lo guarde.
- (candidato) Cuando el usuario elige quitar un factor, el servicio de autenticación deberá pedir reautenticación y después pedir a `identity-and-accounts` que lo borre.
- (candidato) Cuando el usuario pide regenerar los códigos de respaldo, el servicio de autenticación deberá generar 10 códigos nuevos, invalidar los anteriores y mostrarlos una sola vez.
- (candidato) Cuando se quita un factor o se regeneran los códigos de respaldo, el servicio de autenticación deberá enviar un aviso de seguridad.

## Dependencias con el MVP

- FR-040 a FR-045 y [US-005](../user-stories/US-005-factor-enrollment-during-login.md): pantallas y pasos de inscripción.
- BR-024: inscribir sobre una sesión `pwd` exige volver a introducir la contraseña.
- FR-075 y BR-016: avisos de seguridad, que se ampliarían.
- `identity-and-accounts`: borrar factores y reemplazar códigos de respaldo.

## Impacto y riesgos

- Requiere una pantalla de gestión de la cuenta que hoy no existe en este contexto.
- Quitar el último factor reduce la protección de la cuenta; puede chocar con clientes que exigen `mfa`.
- El MVP no debe bloquearlo; no se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿La gestión vive en este contexto o en `identity-and-accounts`?
- ¿Se puede quitar el último factor?
- ¿Qué reautenticación se exige (solo contraseña, contraseña y factor)?
- ¿Se añaden nuevos tipos de evento de auditoría y de aviso de seguridad?

## Criterios de promoción

- Decisión del usuario.
- Acuerdo con `identity-and-accounts` sobre dónde vive la gestión de la cuenta.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-11-26 | Propuesta: fuera del MVP | Usuario |
