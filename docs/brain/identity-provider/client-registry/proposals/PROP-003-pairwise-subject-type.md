# PROP-003 — subject_type pairwise

| Campo | Valor |
|---|---|
| Estado | `proposed` |
| Origen | Elemento fuera de alcance del SPEC — 2026-11-23 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-043, FR-044, BR-013 |
| Historias relacionadas | [US-006](../user-stories/US-006-oidc-signing-and-subject.md) |

## Resumen

Admitir el `subject_type` `pairwise` de OpenID Connect, con el que cada cliente (o cada grupo de clientes de un mismo sector) recibe un identificador de usuario (`sub`) distinto para la misma persona.

## Problema u oportunidad

Con `public`, todos los clientes reciben el mismo `sub` para un usuario, de modo que dos clientes de **terceros** podrían cruzar sus datos y rastrear a la misma persona. `pairwise` impide esa correlación y mejora la privacidad de los usuarios finales frente a integradores externos.

## Por qué está fuera del MVP

El MVP solo admite `public` (BR-013).

## Comportamiento propuesto

- (candidato) Cuando una solicitud de registro incluya `subject_type` igual a `pairwise`, el registro deberá aceptarlo y registrarlo. Esto modificaría FR-044 y BR-013, que hoy lo rechazan.
- (candidato) Si `subject_type` es `pairwise` y la solicitud incluye `sector_identifier_uri`, entonces el registro deberá validar que esa URL use `https` y devuelva una lista JSON que contenga todas las `redirect_uris` del cliente (OpenID Connect Registration, sección 5).
- (candidato) Si `subject_type` es `pairwise`, no incluye `sector_identifier_uri` y las `redirect_uris` usan más de un host, entonces el registro deberá rechazar la solicitud con código 400 y el error `invalid_client_metadata`.

## Dependencias del MVP

- Validación de `subject_type` y de `sector_identifier_uri` como URL absoluta: FR-043, FR-044, FR-052 ([US-006](../user-stories/US-006-oidc-signing-and-subject.md)).
- Validación de redirect URIs ([US-003](../user-stories/US-003-redirect-uri-validation.md)).

## Impacto y riesgos

- El cálculo del `sub` pairwise ocurre al emitir tokens (contexto `authorization`), no en el registro; exige coordinarse con ese contexto.
- Cambiar el `subject_type` de un cliente existente cambiaría el `sub` de sus usuarios y rompería sus vínculos.
- Validar `sector_identifier_uri` exige una llamada saliente durante el registro, con sus fallos externos.
- El MVP no debe bloquearla: `sector_identifier_uri` ya se valida como URL absoluta, sin implementar nada más en el MVP.

## Preguntas abiertas

- ¿Qué contexto calcula el `sub` pairwise y con qué algoritmo y secreto?
- ¿Se permite cambiar el `subject_type` de un cliente ya registrado en una actualización?
- ¿Los clientes propios deben usar `public` siempre?

## Criterios de promoción

- Hay integradores externos que acceden a datos de usuario y existe riesgo real de correlación entre clientes.
- El contexto `authorization` acepta calcular el `sub` pairwise.
- El SPEC se actualiza primero, modificando BR-013 y FR-044.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-11-23 | Propuesta | Usuario |
