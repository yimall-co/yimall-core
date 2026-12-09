# PROP-009 — Varios streams por cliente

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2026-12-07 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | BR-012, FR-039 |
| Historias relacionadas | [US-012](../user-stories/US-012-client-stream-management.md) |

## Resumen

Permitir que un cliente tenga más de un stream, por ejemplo uno push y otro poll, o uno por tipo de evento.

## Problema u oportunidad

El MVP admite un único stream por `client_id` (BR-012). Un cliente con varios servicios internos que quieren recibir señales distintas debe repartirlas por su cuenta.

## Por qué queda fuera del MVP

Decisión del usuario (2026-12-07): queda fuera del MVP.

## Comportamiento propuesto

- (candidata) Cuando un cliente receptor pida crear un stream adicional, el servicio de seguridad deberá crearlo con su propio identificador de stream.

## Dependencias con el MVP

- Gestión de streams (FR-037 a FR-046); hoy FR-039 responde 409 al segundo stream.

## Impacto y riesgos

- Más SETs por evento y más carga de entrega.
- No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Cuántos streams por cliente? ¿Cómo se identifica cada uno en la API?

## Criterios de promoción

- Decisión del usuario de incluirla.
- Cambio de BR-012 aprobado por el usuario.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-12-07 | Propuesta | Usuario |
