# PROP-005 — Vencimiento automático de concesiones

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2026-12-06 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | BR-003, FR-025, FR-035 |
| Historias relacionadas | [US-005](../user-stories/US-005-accept-or-reject-consent.md), [US-006](../user-stories/US-006-end-user-grant-management.md) |

## Resumen

Hacer que las concesiones venzan automáticamente tras un tiempo, de modo que el usuario vuelva a dar su consentimiento a las aplicaciones de terceros.

## Problema u oportunidad

Una concesión sin vencimiento puede quedar activa para una aplicación que el usuario ya no usa ni recuerda. Un vencimiento obligaría a reconfirmar periódicamente lo que comparte, lo que reduce los accesos olvidados.

## Por qué queda fuera del MVP

El usuario decidió que las concesiones no vencen en el MVP (BR-003, FR-025); se deja para valorarlo después.

## Comportamiento propuesto

- (candidata) Cuando una concesión alcance su vencimiento, el servicio de consentimiento deberá eliminarla y avisar a `authorization` para que revoque los tokens del par, igual que en una revocación (FR-035).
- (candidata) Mientras una concesión esté vencida, el servicio de consentimiento deberá responder `requerido` en la siguiente decisión de ese par.

La duración del vencimiento no está decidida (ver preguntas abiertas).

Cambios sobre el MVP: sustituiría FR-025 y modificaría BR-003.

## Dependencias con el MVP

- Revocación y aviso a `authorization` (FR-035, FR-036, [US-006](../user-stories/US-006-end-user-grant-management.md)).
- Fechas de la primera concesión y de la última ampliación (FR-018).

## Impacto y riesgos

- Los usuarios verían de nuevo la pantalla de consentimiento en aplicaciones que siguen usando.
- Habría que añadir una causa «vencimiento» en la auditoría y en el aviso a `authorization`.
- No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Cuánto dura una concesión antes de vencer?
- ¿El plazo cuenta desde la primera concesión, desde la última ampliación o desde el último uso?
- ¿Se avisa al usuario antes del vencimiento?

## Criterios de promoción

- Decisión del usuario sobre la duración y el punto de partida del plazo.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-12-06 | Propuesta | Usuario |
