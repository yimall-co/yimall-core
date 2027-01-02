# PROP-002 — Passkeys

| Campo | Valor |
| --- | --- |
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2027-01-01 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-011, FR-019, FR-022 |
| Historias relacionadas | US-002, US-004, US-005 |

## Resumen

Pantallas para inscribir y usar passkeys, sobre la [PROP-002 de `authentication`](../../identity-provider/authentication/proposals/PROP-002-passkeys-webauthn.md).

## Problema u oportunidad

Las passkeys resisten el phishing. La regla «sin JavaScript» las impedía; con `identity-web` esa barrera desaparece.

## Por qué está fuera del MVP

El motor no las admite todavía, y su propuesta sigue fuera del MVP.

## Comportamiento propuesto

- (candidato) Donde el motor ofrezca passkey, la interfaz deberá permitir usarla en lugar del código.
- (candidato) Cuando la persona inscriba un factor, la interfaz deberá ofrecer una passkey si el navegador la admite.

## Dependencias con el MVP

- Mismo origen que el motor: la passkey queda ligada a ese dominio.

## Impacto y riesgos

- Cambiar el dominio de producción después invalidaría las passkeys inscritas.

## Preguntas abiertas

- Las de la propuesta de `authentication`.

## Criterios de promoción

- Se promueve la PROP-002 de `authentication`.
- El dominio de producción está decidido (ADR-006).

## Registro de decisiones

| Fecha | Decisión | Por |
| --- | --- | --- |
| 2027-01-01 | Propuesta | `briancastro-bc` y Claude |
