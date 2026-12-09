# PROP-006 — Alerta por avisos entre contextos sin confirmar durante 1 hora

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2026-12-07 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | BR-004 |
| Historias relacionadas | [US-005](../user-stories/US-005-credential-reuse-and-key-failure-detections.md) |

## Resumen

Crear una alerta cuando un aviso entre contextos (por ejemplo, una revocación de tokens) lleve 1 hora sin confirmarse.

## Problema u oportunidad

Los avisos entre contextos se reintentan sin límite hasta confirmarse (por ejemplo, FR-036 de `consent-and-grants`). Si un receptor falla de forma prolongada, nadie se entera y las revocaciones no surten efecto.

## Por qué queda fuera del MVP

Decisión del usuario (2026-12-07): queda fuera del MVP.

## Comportamiento propuesto

- (candidata) Cuando un aviso entre contextos lleve 1 hora sin confirmarse, el servicio de seguridad deberá crear una alerta con el contexto emisor, el receptor y el tipo de aviso.

## Dependencias con el MVP

- Detecciones y alertas (FR-009 a FR-022); no cambia la lista de BR-001 ni los reintentos de cada contexto.

## Impacto y riesgos

- Requiere que cada contexto publique el estado de sus avisos pendientes.
- No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Qué avisos se vigilan? ¿Cómo se entera este contexto de que un aviso sigue pendiente?

## Criterios de promoción

- Decisión del usuario de incluirla.
- Contrato de publicación del estado de los avisos acordado con los contextos.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-12-07 | Propuesta | Usuario |
