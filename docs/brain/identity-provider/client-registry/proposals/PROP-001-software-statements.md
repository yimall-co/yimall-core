# PROP-001 — Software statements (RFC 7591, sección 2.3)

| Campo | Valor |
|---|---|
| Estado | `proposed` |
| Origen | Elemento fuera de alcance del SPEC — 2026-11-23 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-014 (OQ-014, respondida) |
| Historias relacionadas | [US-010](../user-stories/US-010-software-statement-handling.md) |

## Resumen

Permitir que un integrador incluya en su solicitud de registro un **software statement**: un JWT firmado por un emisor de confianza que declara metadatos del cliente (por ejemplo, `software_id`, `client_name` o `redirect_uris`), para que el registro los acepte con más garantías que los metadatos que el integrador declara por sí mismo.

## Problema u oportunidad

En el MVP, todos los metadatos del cliente son autodeclarados por el integrador. Un software statement permite que un tercero de confianza (por ejemplo, el editor de una aplicación distribuida a muchos operadores) garantice que ciertos metadatos son auténticos. Para el **integrador**, simplifica el alta de muchas instancias de una misma aplicación; para el **administrador**, da una base más sólida para confiar en lo que declara un cliente.

## Por qué está fuera del MVP

El usuario decidió dejarlos fuera del MVP. Mientras tanto, el registro rechaza toda solicitud que incluya un `software_statement` con código 400 y el error `invalid_software_statement`, sin crear el cliente (FR-014, respuesta a OQ-014; [US-010](../user-stories/US-010-software-statement-handling.md)).

## Comportamiento propuesto

- (candidato) Cuando una solicitud de registro incluya un `software_statement` firmado por un emisor de confianza y con firma válida, el registro deberá usar los metadatos del software statement en lugar de los valores enviados en la solicitud para esos mismos metadatos (RFC 7591, sección 2.3).
- (candidato) Si el `software_statement` no es un JWT válido o su firma no se puede verificar, entonces el registro deberá responder con código 400 y el error `invalid_software_statement`.
- (candidato) Si el `software_statement` es válido pero su emisor no está aprobado por el Identity Provider, entonces el registro deberá responder con código 400 y el error `unapproved_software_statement`.
- (candidato) Cuando el registro acepte un software statement, deberá incluirlo sin cambios en la respuesta de registro (RFC 7591, sección 3.2.1).

Este comportamiento reemplazaría el rechazo incondicional de FR-014.

## Dependencias del MVP

- Endpoint de registro y validación de metadatos: [US-001](../user-stories/US-001-open-registration.md) a [US-007](../user-stories/US-007-oidc-encryption-and-request-objects.md).
- Rechazo provisional de FR-014 con `invalid_software_statement` ([US-010](../user-stories/US-010-software-statement-handling.md)).

## Impacto y riesgos

- Requiere gestionar qué emisores son de confianza y sus claves públicas, lo que introduce una nueva dependencia de configuración o administración.
- Riesgo de que un emisor comprometido permita registrar clientes con metadatos falsos.
- El MVP no debe bloquear su incorporación: el rechazo de FR-014 debe poder sustituirse más adelante. Como el MVP rechaza el metadato, ningún integrador depende de que se ignore.

## Preguntas abiertas

- ¿Qué emisores de software statements se consideran de confianza y cómo se registran sus claves?
- ¿Un software statement válido puede cambiar el nivel de confianza inicial del cliente o habilitar `client_credentials`, o solo garantiza metadatos?
- ¿El software statement es opcional u obligatorio para algún tipo de cliente?

## Criterios de promoción

- El usuario decide incorporar integradores que distribuyen una misma aplicación a varios operadores, o un emisor externo de confianza lo exige.
- Están resueltas la lista de emisores de confianza y la gestión de sus claves.
- El SPEC se actualiza primero con requisitos definitivos que sustituyan FR-014.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-11-23 | Propuesta | Usuario |
| 2026-11-23 | OQ-014 respondida: mientras esta propuesta no se promueva, el MVP rechaza los software statements con `invalid_software_statement` (FR-014) | Usuario |
