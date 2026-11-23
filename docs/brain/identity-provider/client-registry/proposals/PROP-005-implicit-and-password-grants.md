# PROP-005 — Grant types implicit y password

| Campo | Valor |
|---|---|
| Estado | `proposed` |
| Origen | Elemento fuera de alcance del SPEC — 2026-11-23 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-017, FR-018, BR-012 |
| Historias relacionadas | [US-002](../user-stories/US-002-grant-and-response-types.md) |

## Resumen

Admitir el registro de clientes con los grant types `implicit` (con sus response types asociados) y `password` (resource owner password credentials, RFC 6749, secciones 4.2 y 4.3).

## Problema u oportunidad

Algunas aplicaciones heredadas o bibliotecas antiguas solo saben usar `implicit` (aplicaciones de navegador sin backend) o `password` (aplicaciones que recogen directamente usuario y contraseña). Admitirlos permitiría a esos **integradores** conectarse sin reescribir su flujo de autorización.

## Por qué está fuera del MVP

El MVP los rechaza (FR-017, FR-018); el usuario pidió registrarlos como propuesta futura, no como no objetivo.

## Comportamiento propuesto

- (candidato) Cuando una solicitud de registro incluya el grant type `implicit` junto con un response type de flujo implícito, el registro deberá aceptarla. Esto modificaría FR-017, FR-018 y BR-012, que hoy los rechazan.
- (candidato) Cuando una solicitud de registro incluya el grant type `password`, el registro deberá aceptarla. Esto modificaría FR-017 y BR-012.

## Dependencias del MVP

- Validación de `grant_types` y `response_types`: FR-015 a FR-020 ([US-002](../user-stories/US-002-grant-and-response-types.md)).
- Nivel de confianza y tipo de origen del registro (FR-005, FR-006), por si se restringen a ciertos clientes.

## Impacto y riesgos

- **Riesgo de seguridad:** la buena práctica actual de seguridad de OAuth 2.0 ([RFC 9700](https://www.rfc-editor.org/rfc/rfc9700), OAuth 2.0 Security Best Current Practice) desaconseja ambos: indica que los clientes no deberían usar el grant `implicit`, por la exposición del token de acceso en la URL, y que el grant `password` no debe usarse, porque expone las credenciales del usuario al cliente y no admite autenticación de varios factores. Promover esta propuesta va en contra de esa práctica.
- Exigiría cambios en el contexto `authorization` (emisión de tokens en el flujo implícito y validación de credenciales de usuario en `password`), fuera de este bounded context.
- El MVP no debe bloquearla, pero tampoco implementa nada para ella: sigue rechazando ambos valores.

## Preguntas abiertas

- ¿Qué integraciones concretas necesitan `implicit` o `password` y no pueden migrar a `authorization_code` con PKCE?
- ¿Se limitarían a clientes con nivel de confianza propio o a clientes de registro con token?
- ¿Qué response types del flujo implícito se admitirían (`token`, `id_token`, `id_token token`)?

## Criterios de promoción

- Existe una integración necesaria para el negocio que no puede usar `authorization_code` con PKCE.
- El usuario acepta de forma explícita el riesgo de seguridad descrito en la RFC 9700 y define medidas de mitigación.
- El contexto `authorization` acepta implementar los flujos.
- El SPEC se actualiza primero, modificando BR-012, FR-017 y FR-018.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-11-23 | Propuesta | Usuario |
