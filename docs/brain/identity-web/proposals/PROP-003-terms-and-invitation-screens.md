# PROP-003 — Aceptar términos nuevos y completar un alta por invitación

| Campo | Valor |
| --- | --- |
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2027-01-01 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-001, FR-030 |
| Historias relacionadas | US-001, US-007 |

## Resumen

Pantallas para aceptar una versión nueva de los términos ([US-016](../../identity-provider/identity-and-accounts/user-stories/US-016-terms-re-acceptance.md)) y para completar una cuenta creada por un administrador ([US-015](../../identity-provider/identity-and-accounts/user-stories/US-015-admin-creation-and-invitation.md)).

## Problema u oportunidad

Sin ellas no se puede exigir una versión nueva de los términos ni invitar personas.

## Por qué está fuera del MVP

No forman parte de los flujos elegidos para el MVP: hoy no tienen pantalla ni paso en la API de acceso.

## Comportamiento propuesto

- (candidato) Cuando el paso sea aceptar términos, la interfaz deberá enlazar la versión nueva y ofrecer aceptar o rechazar.
- (candidato) Cuando la persona abra un enlace de alta válido, la interfaz deberá pedir los datos que falten, la contraseña y la aceptación de los términos.

## Dependencias con el MVP

- Pasos de US-001 y formulario de US-007.

## Impacto y riesgos

- Antes de publicar una versión nueva de los términos, esta propuesta debe estar promovida.

## Preguntas abiertas

- ¿Se implementa antes del primer cambio de términos?

## Criterios de promoción

- El motor implementa US-015 o US-016 de `identity-and-accounts`.

## Registro de decisiones

| Fecha | Decisión | Por |
| --- | --- | --- |
| 2027-01-01 | Propuesta | `briancastro-bc` y Claude |
