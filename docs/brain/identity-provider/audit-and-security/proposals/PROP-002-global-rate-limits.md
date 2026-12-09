# PROP-002 — Límites globales de peticiones

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2026-12-07 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | BR-011, FR-028 |
| Historias relacionadas | [US-010](../user-stories/US-010-common-security-headers.md), [US-008](../user-stories/US-008-blocked-ip-check-by-contexts.md) |

## Resumen

Definir en este contexto límites de peticiones comunes a todo el Identity Provider, además de los que ya tiene cada contexto.

## Problema u oportunidad

Cada contexto aplica hoy sus propios límites (BR-011). No hay un límite común por IP o por cliente que proteja al conjunto frente a un volumen excesivo repartido entre varios endpoints.

## Por qué queda fuera del MVP

Decisión del usuario (2026-12-07): queda fuera del MVP.

## Comportamiento propuesto

- (candidata) Mientras una IP supere un límite global de peticiones por unidad de tiempo, el Identity Provider deberá responder con código 429 y `Retry-After`.

## Dependencias con el MVP

- No sustituye los límites de cada contexto (BR-011) ni el bloqueo global de IP (FR-023 a FR-029); la respuesta 429 con `Retry-After` reutilizaría el patrón de FR-028.

## Impacto y riesgos

- Riesgo de bloquear redes compartidas legítimas.
- Añade una consulta más en el camino de cada petición (NFR-001).
- No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Qué límites, por IP o por cliente, y en qué endpoints?
- ¿Se combinan o sustituyen los límites de cada contexto?

## Criterios de promoción

- Decisión del usuario de incluirla.
- Valores de los límites decididos por el usuario.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-12-07 | Propuesta | Usuario |
