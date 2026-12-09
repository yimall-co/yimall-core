# PROP-004 — Bloqueo manual de IP por el administrador

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2026-12-07 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-023, FR-026, FR-027, BR-009 |
| Historias relacionadas | [US-009](../user-stories/US-009-admin-blocked-ip-list-and-unblock.md) |

## Resumen

Permitir que el administrador bloquee una IP a mano, sin esperar a una detección.

## Problema u oportunidad

En el MVP solo la detección "una IP, muchas cuentas" bloquea IP (BR-009). Si el administrador identifica una IP maliciosa por otra vía, no puede cortarla.

## Por qué queda fuera del MVP

Decisión del usuario (2026-12-07): queda fuera del MVP.

## Comportamiento propuesto

- (candidata) Cuando el administrador pida bloquear una IP con una duración, el servicio de seguridad deberá bloquearla durante ese tiempo y aplicarla en los mismos endpoints de FR-028.

## Dependencias con el MVP

- Reutilizaría el bloqueo de IP, su consulta y su listado (FR-023 a FR-029); hoy BR-009 prohíbe el alta manual.

## Impacto y riesgos

- Riesgo de bloquear por error una red legítima; requeriría auditoría con actor administrador.
- No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Duración libre o fija? ¿Se admiten rangos de IP?

## Criterios de promoción

- Decisión del usuario de incluirla.
- Cambio de BR-009 aprobado por el usuario.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-12-07 | Propuesta | Usuario |
