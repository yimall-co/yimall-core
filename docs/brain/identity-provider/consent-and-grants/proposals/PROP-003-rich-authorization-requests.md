# PROP-003 — Consentimiento de `authorization_details` (RFC 9396)

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2026-12-06 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-001, FR-014, FR-018 |
| Historias relacionadas | [US-001](../user-stories/US-001-consent-decision-for-authorization.md), [US-004](../user-stories/US-004-consent-screen.md) |

## Resumen

Mostrar al usuario y guardar en la concesión los detalles de autorización estructurados (`authorization_details`, Rich Authorization Requests, RFC 9396) que pida un cliente, como un pago concreto o el acceso a un recurso determinado.

## Problema u oportunidad

Los scopes solo expresan permisos genéricos. Con `authorization_details` un cliente puede pedir permisos precisos (por ejemplo, «leer los fletes del pedido 123») y el usuario los vería y aceptaría tal cual, lo que da un consentimiento más informado.

## Por qué queda fuera del MVP

Queda fuera del MVP: `authorization` no admite Rich Authorization Requests en su MVP.

## Comportamiento propuesto

- (candidata) Cuando `authorization` consulte la decisión con `authorization_details`, el servicio de consentimiento deberá considerarlos parte de lo pedido.
- (candidata) Cuando el servicio de consentimiento muestre la pantalla, deberá describir en español cada elemento de `authorization_details` que el usuario debe aceptar (RFC 9396, sección 7).
- (candidata) Cuando el usuario acepte, el servicio de consentimiento deberá devolver en el resultado los `authorization_details` aceptados.

## Dependencias con el MVP

- Decisión, pantalla y resultado (FR-001 a FR-023).
- Requiere que `authorization` admita `authorization_details` primero.

## Impacto y riesgos

- Cada tipo de `authorization_details` necesita una descripción legible; un detalle mal descrito invalida el consentimiento informado.
- Habría que decidir si se recuerdan en la concesión o se piden en cada solicitud.
- No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Qué tipos de `authorization_details` se admitirían?
- ¿Se guardan en la concesión o se consienten cada vez?
- ¿Cómo se describen en la pantalla en español?

## Criterios de promoción

- `authorization` admite Rich Authorization Requests.
- Decisión del usuario sobre los tipos admitidos y si se recuerdan.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-12-06 | Propuesta | Usuario |
