# PROP-002 — Consentimiento por resource-server (RFC 8707)

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2026-12-06 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | BR-009, FR-001, FR-003, FR-018 |
| Historias relacionadas | [US-001](../user-stories/US-001-consent-decision-for-authorization.md) |

## Resumen

Pedir y recordar el consentimiento del usuario por resource-server, es decir, por cada API a la que el cliente quiere acceder con el parámetro `resource` (RFC 8707), además de por scope y claim.

## Problema u oportunidad

Un mismo cliente puede pedir tokens para varias API (por ejemplo, la de fletes y la de pagos). Hoy el usuario concede scopes sin saber a qué API se aplican. Consentir por resource-server le permitiría autorizar el acceso a una API sin autorizarlo a otra.

## Por qué queda fuera del MVP

El usuario decidió que `resource` no forma parte del consentimiento en el MVP (BR-009).

## Comportamiento propuesto

- (candidata) Cuando `authorization` consulte la decisión con uno o varios valores de `resource`, el servicio de consentimiento deberá considerar cada `resource` como parte de lo pedido.
- (candidata) Cuando el servicio de consentimiento muestre la pantalla, deberá incluir los resource-servers que el usuario debe aceptar.
- (candidata) Cuando el usuario acepte, el servicio de consentimiento deberá guardar en la concesión los resource-servers aceptados.

Cambios sobre el MVP: sustituiría BR-009 y ampliaría la entrada de FR-001, la comparación de FR-003/FR-004 y la unión de FR-018.

## Dependencias con el MVP

- Decisión de consentimiento (FR-001 a FR-008) y concesión (FR-018, FR-024).
- `authorization` valida `resource` (BR-009) y tendría que enviarlo en la consulta.

## Impacto y riesgos

- La concesión pasaría a tener una dimensión más; las concesiones existentes del MVP no tendrían resource-servers y habría que decidir cómo interpretarlas.
- La pantalla necesitaría un nombre y una descripción en español de cada resource-server.
- No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Quién registra el nombre y la descripción de cada resource-server?
- ¿Cómo se interpretan las concesiones guardadas sin resource-server al promoverla?
- ¿Se combina con [PROP-001](PROP-001-partial-consent.md) para aceptar unos resource-servers y no otros?

## Criterios de promoción

- Decisión del usuario de incluir `resource` en el consentimiento.
- Catálogo de resource-servers con nombre y descripción disponible.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-12-06 | Propuesta | Usuario |
