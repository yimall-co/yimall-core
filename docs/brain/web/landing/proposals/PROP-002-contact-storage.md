# PROP-002 — Guardar los contactos en una base de datos

| Campo | Valor |
| --- | --- |
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2026-12-31 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-022, BR-009 |
| Historias relacionadas | ninguna |

## Resumen

Conservar cada contacto además de enviarlo por correo.

## Problema u oportunidad

Si el correo falla o se borra, el contacto se pierde y no hay historial.

## Por qué está fuera del MVP

El usuario eligió correo y WhatsApp, sin base de datos propia.

## Comportamiento propuesto

- (candidato) Cuando la persona envíe un formulario válido, el portal deberá guardar el contacto antes de confirmar el envío.

## Dependencias con el MVP

- Formulario y entrega (US-006 y US-007).

## Impacto y riesgos

- Exige un servicio en Rust con PostgreSQL (ADR-001 a ADR-005) y obligaciones de conservación de datos.
- Cambia BR-009.

## Preguntas abiertas

- ¿Cuánto tiempo se guardan los contactos y quién los consulta?

## Criterios de promoción

- Se pierden contactos o el equipo necesita hacerles seguimiento.

## Registro de decisiones

| Fecha | Decisión | Por |
| --- | --- | --- |
| 2026-12-31 | Propuesta | `briancastro-bc` |
| 2026-12-31 | Documento aprobado; sigue fuera del MVP | `briancastro-bc` |
