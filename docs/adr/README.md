# Registros de Decisiones de Arquitectura (ADR)

Registro histórico de las decisiones arquitectónicas significativas del ecosistema **Yimall**. Consulta los títulos para obtener contexto general y abre cada ADR para revisar su justificación, opciones evaluadas y consecuencias.

| ID | Título | Estado | Fecha | Sustituido por |
| --- | --- | --- | --- | --- |
| [ADR-001](ADR-001-use-rust-for-backend-services.md) | Adoptar Rust como lenguaje predominante para servicios backend | Aceptado | 2026-12-07 | — |
| [ADR-002](ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md) | Adoptar una base de datos PostgreSQL general aislada por esquemas de contexto con evolución a CQRS | Aceptado | 2026-12-07 | — |
| [ADR-003](ADR-003-use-seaorm-in-rust-backend-services.md) | Estandarizar SeaORM en la capa de infraestructura de los servicios backend en Rust | Aceptado | 2026-12-07 | — |
| [ADR-004](ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) | Adoptar Transactional Outbox por contexto con relay en proceso para la integración entre contextos con entrega garantizada | Propuesto | 2026-12-07 | — |

## Estados

| Estado | Significado |
| --- | --- |
| Propuesto | Redactado y en revisión; sujeto a cambios. |
| Aceptado | Aceptado por el equipo; inmutable; exigido en revisión de código. |
| Rechazado | Descartado por el equipo con un motivo explícito; inmutable. |
| Sustituido por ADR-xxx | Reemplazado por un ADR aceptado posterior; conservado como registro histórico. |

## Proceso

- AWS Prescriptive Guidance — Proceso de ADR: https://docs.aws.amazon.com/es_es/prescriptive-guidance/latest/architectural-decision-records/adr-process.html
