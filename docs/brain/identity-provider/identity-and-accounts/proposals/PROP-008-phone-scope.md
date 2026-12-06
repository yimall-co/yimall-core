# PROP-008 — Entrega del teléfono a los clientes con el scope phone

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Entrevista del SPEC, 2026-12-02 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-046, FR-047, BR-016 |
| Historias relacionadas | [US-013](../user-stories/US-013-account-data-for-authorization.md) |

## Resumen

Entregar `phone_number` y `phone_number_verified` a los clientes que tengan el scope `phone`.

## Problema u oportunidad

Una aplicación que necesita llamar al usuario tiene que volver a pedirle el teléfono.

## Por qué queda fuera del MVP

El usuario decidió que en el MVP el teléfono solo lo vean el usuario y el administrador (2026-12-02).

## Comportamiento propuesto

- (candidato) Cuando `authorization` consulta una cuenta para una solicitud con el scope `phone`, el servicio de cuentas deberá entregar `phone_number` y `phone_number_verified`.

## Dependencias con el MVP

- FR-047 y BR-016.
- `client-registry`: catálogo de scopes (BR-021). `authorization`: FR-085 y BR-010.

## Impacto y riesgos

- Modifica FR-047 y BR-016.
- Sin [PROP-005](PROP-005-phone-verification.md), `phone_number_verified` sería siempre falso.
- No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿`phone` es un scope base o solo para clientes propios?

## Criterios de promoción

- Una aplicación concreta lo necesita.
- Catálogo de scopes actualizado.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-12-02 | Fuera del MVP | Usuario |
