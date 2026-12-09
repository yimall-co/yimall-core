# PROP-005 — Revocación automática de sesiones y tokens ante una detección

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2026-12-07 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | BR-008, FR-011, FR-012 |
| Historias relacionadas | [US-004](../user-stories/US-004-many-ips-one-account-detection.md), [US-005](../user-stories/US-005-credential-reuse-and-key-failure-detections.md) |

## Resumen

Revocar automáticamente las sesiones y los tokens afectados cuando se cumpla una detección.

## Problema u oportunidad

En el MVP las únicas acciones automáticas son el bloqueo de IP y la señal a clientes (BR-008). Una cuenta atacada desde muchas IP o un cliente con reuso de credenciales siguen con sus sesiones y tokens hasta que actúe el administrador.

## Por qué queda fuera del MVP

Decisión del usuario (2026-12-07): queda fuera del MVP.

## Comportamiento propuesto

- (candidata) Cuando se cree una alerta "muchas IP, una cuenta", el servicio de seguridad deberá pedir a `authentication` y `authorization` que revoquen las sesiones y los tokens del `sub` sujeto.

## Dependencias con el MVP

- Detecciones (FR-011, FR-012) y BR-008, que hoy limita las acciones automáticas. Las revocaciones existentes generarían `session-revoked` (FR-052).

## Impacto y riesgos

- Riesgo de que un atacante provoque la revocación de sesiones legítimas (denegación de servicio).
- No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Qué detecciones revocan y qué se revoca exactamente?

## Criterios de promoción

- Decisión del usuario de incluirla.
- Cambio de BR-008 aprobado por el usuario y contratos con `authentication` y `authorization`.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-12-07 | Propuesta | Usuario |
