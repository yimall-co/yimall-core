# PROP-010 — Exportación a un SIEM externo

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2026-12-07 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-001, BR-002 |
| Historias relacionadas | [US-001](../user-stories/US-001-central-copy-ingestion.md) |

## Resumen

Exportar la copia central y las alertas a un SIEM (sistema de gestión de información y eventos de seguridad) externo.

## Problema u oportunidad

La copia central se conserva 90 días (BR-002) y solo se consulta por la API de administración. Un equipo de seguridad con un SIEM propio no puede correlacionar estos eventos con los de otros sistemas ni conservarlos más tiempo.

## Por qué queda fuera del MVP

Decisión del usuario (2026-12-07): queda fuera del MVP.

## Comportamiento propuesto

- (candidata) Donde el operador configure un destino SIEM, cuando se guarde un evento en la copia central o se cree una alerta, el servicio de seguridad deberá enviarlo a ese destino.

## Dependencias con el MVP

- Copia central (FR-001 a FR-005) y alertas (FR-009 a FR-017); no cambia la retención de 90 días.

## Impacto y riesgos

- Sacar datos de seguridad (IP, `sub`) fuera del Identity Provider exige revisar privacidad.
- No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Qué formato y protocolo (por ejemplo, syslog o HTTP)? ¿Qué SIEM?

## Criterios de promoción

- Decisión del usuario de incluirla.
- Destino y formato decididos por el usuario.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-12-07 | Propuesta | Usuario |
