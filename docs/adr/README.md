# Registros de Decisiones de Arquitectura (ADR)

Registro histórico de las decisiones arquitectónicas significativas del ecosistema **Yimall**. Consulta los títulos para obtener contexto general y abre cada ADR para revisar su justificación, opciones evaluadas y consecuencias.

## Jerarquía

Las ADR se organizan en dos niveles:

| Nivel | Ubicación | ID | Alcance |
| --- | --- | --- | --- |
| Global | `docs/adr/` | `ADR-NNN` | Todo el ecosistema: toda aplicación las hereda. |
| Aplicación | `docs/adr/<app>/` | `<PREFIJO>-ADR-NNN` | Solo la aplicación `<app>`. |

- **Herencia**: una aplicación hereda todas las ADR globales vigentes. Su carpeta solo registra las decisiones propias de la aplicación.
- **Precedencia**: dentro de su aplicación, una ADR de aplicación `Aceptada` prevalece sobre la ADR global que contradiga o ajuste. Debe declararlo en su campo `Prevalece sobre` (p. ej. `ADR-002`) y justificar la excepción en su contexto. La ADR global no cambia de estado: sigue vigente para el resto del ecosistema.
- **Sustitución**: `Sustituido por` solo enlaza ADR del mismo nivel. Una ADR de aplicación nunca sustituye una global; si una decisión de aplicación debe valer para todo el ecosistema, se registra como una nueva ADR global.
- **Numeración**: cada nivel numera por separado desde `001`, sin reutilizar IDs. El prefijo distingue el nivel en cualquier referencia (`ADR-001` es global; `IDP-ADR-001` es de `identity-provider`).
- **Índices**: cada carpeta de aplicación mantiene su propio `README.md`, enlazado en la tabla de aplicaciones de este índice.

## ADR globales

| ID | Título | Estado | Fecha | Sustituido por |
| --- | --- | --- | --- | --- |
| [ADR-001](ADR-001-use-rust-for-backend-services.md) | Adoptar Rust como lenguaje predominante para servicios backend | Aceptado | 2026-12-07 | — |
| [ADR-002](ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md) | Adoptar una base de datos PostgreSQL general aislada por esquemas de contexto con evolución a CQRS | Aceptado | 2026-12-07 | — |
| [ADR-003](ADR-003-use-seaorm-in-rust-backend-services.md) | Estandarizar SeaORM en la capa de infraestructura de los servicios backend en Rust | Aceptado | 2026-12-07 | — |
| [ADR-004](ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) | Adoptar Transactional Outbox por contexto con relay en proceso para la integración entre contextos con entrega garantizada | Aceptado | 2026-12-09 | — |
| [ADR-005](ADR-005-access-postgresql-tables-through-seaorm-entities.md) | Acceder a las tablas PostgreSQL mediante entidades SeaORM en los servicios backend en Rust | Aceptado | 2026-12-16 | — |
| [ADR-006](ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md) | Separar la interfaz de identidad del motor OIDC y servirlos en un mismo origen | Aceptado | 2027-01-01 | — |
| [ADR-007](ADR-007-host-the-identity-stack-on-render.md) | Alojar el motor de identidad, su interfaz y PostgreSQL en Render | Aceptado | 2027-01-01 | — |

## ADR por aplicación

| Aplicación | Prefijo | Índice |
| --- | --- | --- |
| `identity-provider` | `IDP` | [docs/adr/identity-provider/](identity-provider/README.md) |
| `identity-web` | `IDW` | [docs/adr/identity-web/](identity-web/README.md) |
| `web` | `WEB` | [docs/adr/web/](web/README.md) |

## Estados

| Estado | Significado |
| --- | --- |
| Propuesto | Redactado y en revisión; sujeto a cambios. |
| Aceptado | Aceptado por el equipo; inmutable; exigido en revisión de código. |
| Rechazado | Descartado por el equipo con un motivo explícito; inmutable. |
| Sustituido por ADR-xxx | Reemplazado por un ADR aceptado posterior; conservado como registro histórico. |

## Proceso

- AWS Prescriptive Guidance — Proceso de ADR: <https://docs.aws.amazon.com/es_es/prescriptive-guidance/latest/architectural-decision-records/adr-process.html>
