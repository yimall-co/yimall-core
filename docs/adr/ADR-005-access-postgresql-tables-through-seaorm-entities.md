# ADR-005: Acceder a las tablas PostgreSQL mediante entidades SeaORM en los servicios backend en Rust

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2026-12-16 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Sustituye a | — |
| Sustituido por | — |
| Relacionado | [ADR-002](ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md), [ADR-003](ADR-003-use-seaorm-in-rust-backend-services.md), `identity-provider` (`identity-and-accounts`, `authentication`) |

## Contexto

[ADR-003](ADR-003-use-seaorm-in-rust-backend-services.md) estandarizó SeaORM y descartó `sqlx`, entre otras razones, porque carece del modelo declarativo de entidades. Sin embargo, no exige de forma literal definir entidades. En `identity-provider`, `client-registry`, `key-management` y `audit-and-security` usan entidades; `identity-and-accounts` y `authentication` se implementaron con SQL parametrizado escrito a mano ejecutado a través de SeaORM.

### Impulsores de la decisión

- Un mismo patrón de acceso a datos en todos los contextos.
- Coherencia con la intención de ADR-003.
- Detectar antes los errores de columnas: con SQL escrito a mano solo aparecen al ejecutar (un *upsert* de `authentication` no actualizaba `browser_id_hash`).

## Opciones consideradas

### Opción 1: mantener permitido el SQL escrito a mano sobre SeaORM (situación actual)

- Ventajas: sin refactorización; control directo de cada sentencia.
- Desventajas: dos patrones conviven; los nombres de columna solo se comprueban al ejecutar; contradice la intención de ADR-003.
- Resultado: descartada porque mantiene la divergencia.

### Opción 2: entidades SeaORM obligatorias, con SQL a mano solo donde el ORM no alcance

- Ventajas: un único patrón; modelo declarativo de cada tabla; coherente con ADR-003.
- Desventajas: exige refactorizar dos contextos y traducir entre modelos y dominio.
- Resultado: elegida.

## Decisión

Accederemos a las tablas PostgreSQL mediante **entidades SeaORM** en la capa `infrastructure` de cada contexto. El SQL escrito a mano queda reservado a las operaciones que SeaORM no exprese. Esta decisión complementa ADR-003 y no la sustituye. Las migraciones no están dentro de su alcance.

## Consecuencias

### Positivas

- Todos los contextos comparten la misma forma de acceder a los datos.
- El esquema que usa cada adaptador queda declarado en un solo lugar.

### Negativas / compromisos

- Refactorización de `identity-and-accounts` y `authentication`.
- Más código de entidades y de traducción explícita.

### Riesgos

- Cambios de comportamiento al refactorizar (bloqueos, mapeo de restricciones, orden) → **Mitigación**: pruebas de contrato contra PostgreSQL antes y después.

## Cumplimiento

- Toda tabla a la que acceda un adaptador tiene su entidad SeaORM en `infrastructure/postgres/entity/`.
- Cada sentencia SQL escrita a mano en un adaptador lleva un comentario que justifica por qué SeaORM no la expresa.
- Se verifica mediante revisión humana de cambios y PRs.

## Notas

| Campo | Valor |
| --- | --- |
| Versión | 0.2 |
| Autor | `briancastro-bc` |

### Preguntas abiertas

- Ninguna.

### Puntos de acción

| Acción | Responsable | Estado |
| --- | --- | --- |
| Revisar y aceptar o rechazar esta ADR | `briancastro-bc` | cerrado |
| Migrar `identity-and-accounts` y `authentication` a entidades | `briancastro-bc` | abierto |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2026-12-16 | Propuesta inicial |
| 0.2 | 2026-12-16 | Aceptación |
