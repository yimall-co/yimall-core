# PROP-004 — Aviso al usuario de una concesión nueva

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2026-12-06 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-018 |
| Historias relacionadas | [US-005](../user-stories/US-005-accept-or-reject-consent.md); [US-011 de `authentication`](../../authentication/user-stories/US-011-security-notifications.md) |

## Resumen

Enviar un correo al usuario final cuando concede acceso a una aplicación de terceros por primera vez.

## Problema u oportunidad

Si alguien usa la cuenta del usuario para conceder acceso a una aplicación, el usuario no se entera hasta que revisa «Aplicaciones con acceso». Un aviso por correo le permitiría detectar concesiones que no reconoce y revocarlas a tiempo.

## Por qué queda fuera del MVP

Queda fuera del MVP.

## Comportamiento propuesto

- (candidata) Cuando se otorgue una concesión nueva para un par (`sub`, `client_id`), el servicio de consentimiento deberá enviar al correo del usuario un aviso con el nombre de la aplicación, lo concedido y cómo revocarlo.

## Dependencias con el MVP

- Otorgamiento de concesiones (FR-018, [US-005](../user-stories/US-005-accept-or-reject-consent.md)) y revocación por el usuario (FR-028, [US-006](../user-stories/US-006-end-user-grant-management.md)).
- Relación con los avisos de seguridad por correo de `authentication` ([US-011 de `authentication`](../../authentication/user-stories/US-011-security-notifications.md)); esta propuesta no afirma ni cambia su comportamiento.

## Impacto y riesgos

- Requiere un canal de correo y el correo del usuario, que son de otros contextos.
- Riesgo de ruido si se avisa también en cada ampliación.
- No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Se avisa solo en la concesión nueva o también en cada ampliación?
- ¿Qué contexto envía el correo: este, `authentication` o `identity-and-accounts`?
- ¿Se puede desactivar el aviso?

## Criterios de promoción

- Decisión del usuario de incluirlo.
- Canal de envío de correo acordado con el contexto que lo posea.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-12-06 | Propuesta | Usuario |
