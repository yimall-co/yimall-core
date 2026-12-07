# PROP-001 — Consentimiento parcial por scope y claim

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2026-12-06 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-017, FR-018, FR-019, BR-001; FR-042 de `authorization` |
| Historias relacionadas | [US-005](../user-stories/US-005-accept-or-reject-consent.md); [US-006 de `authorization`](../../authorization/user-stories/US-006-login-and-consent-orchestration.md) |

## Resumen

Permitir que el usuario final elija en la pantalla de consentimiento qué scopes y claims concede a un cliente de terceros, en lugar de aceptar todo lo mostrado o rechazarlo.

## Problema u oportunidad

Hoy el usuario que no quiere compartir un dato concreto (por ejemplo, su teléfono) solo puede rechazar toda la solicitud, y pierde el acceso a la aplicación. Con consentimiento parcial podría usar la aplicación compartiendo menos datos, lo que da más control al usuario final y reduce los rechazos completos.

## Por qué queda fuera del MVP

El usuario eligió consentimiento todo o nada para el MVP (BR-001).

## Comportamiento propuesto

- (candidata) Cuando el servicio de consentimiento muestre la pantalla, deberá permitir al usuario marcar o desmarcar cada scope y claim mostrado.
- (candidata) Cuando el usuario acepte una parte de lo mostrado, el servicio de consentimiento deberá guardar como concesión la unión de la concesión anterior y lo marcado.
- (candidata) Cuando el usuario acepte una parte de lo mostrado, el servicio de consentimiento deberá guardar el resultado `aceptado` solo con los scopes y claims concedidos.

Cambios sobre el MVP: sustituiría FR-017 (solo dos decisiones) y BR-001, y modificaría FR-018 (la unión sería con lo marcado, no con todo lo mostrado) y FR-019 (el resultado ya no sería igual a lo pedido).

## Dependencias con el MVP

- Pantalla de consentimiento y resultado: FR-013 a FR-021 ([US-004](../user-stories/US-004-consent-screen.md), [US-005](../user-stories/US-005-accept-or-reject-consent.md)).
- `authorization` ya concede solo los scopes recortados y consentidos (FR-042 de `authorization`), por lo que admitiría un resultado parcial.

## Impacto y riesgos

- El ejemplo de consentimiento parcial de US-006 de `authorization` («concede openid profile» de «openid profile email») coincide con esta propuesta, pero contradice BR-001 del MVP y debe cambiarse mientras la propuesta no se promueva (sección 16 del SPEC).
- Habría que decidir qué hacer si el usuario desmarca `openid` u otro scope imprescindible para el cliente.
- El MVP no debe bloquearla: el resultado ya lleva scopes y claims explícitos. No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Se puede desmarcar `openid`? ¿Qué pasa si no queda nada marcado?
- ¿Puede un cliente declarar scopes obligatorios que no se puedan desmarcar?
- ¿Cómo se muestra lo desmarcado en una solicitud posterior: como nuevo otra vez o como rechazado?

## Criterios de promoción

- Decisión del usuario de abandonar el todo o nada.
- Acuerdo con `authorization` sobre el tratamiento de un resultado parcial.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-12-06 | Propuesta | Usuario |
