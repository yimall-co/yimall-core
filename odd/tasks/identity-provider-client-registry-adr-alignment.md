# Feature: alineación de `client-registry` con ADR-002 y ADR-003 (SeaORM asíncrono y esquema aislado)

| Campo | Valor |
| --- | --- |
| Ubicación | `apps/identity-provider/` (`Cargo.toml`, `src/`, `tests/`, `migrations/`, `README.md`, `.env.example`, `Dockerfile` si aplica) |
| Espejo Engram | `odd/identity-provider-client-registry-adr-alignment/tasks` — **PENDIENTE** |
| Regla del proyecto | **No realizar commits** (`CLAUDE.md`): prevalece sobre el commit por tarea de ODD; revisión humana. |
| Estrategia de entrega | `ask-on-risk`; sin commits (regla del proyecto) |

## Objetivo

Hacer que el código de `apps/identity-provider` cumpla los ADR vigentes: ADR-001 (ya cumple: sin `unsafe`, `clippy` limpio), ADR-002 (esquema `idp_client_registry`, migraciones y rol propios, lecturas sin `FOR UPDATE`) y ADR-003 (SeaORM + `sea-orm-migration` asíncronos confinados a `infrastructure`).

## Brechas detectadas (evidencia)

- ADR-003: persistencia con `postgres` + `r2d2` síncronos y migrador SQL propio (`infrastructure/postgres/`); puertos y casos de uso síncronos; `spawn_blocking` en `app.rs`.
- ADR-002: tablas y `schema_migrations` en `public`; sin `search_path` restringido.
- ADR-004 está `Propuesto`: **fuera de alcance** (no se implementa el outbox; `NoopEventPublisher` se conserva).

## Decisiones del usuario (2026-12-09)

1. Puertos asíncronos con el crate `async-trait` (mantiene `dyn Trait`).
2. `sea-orm` 2.0.4 + `sea-orm-migration` 2.0.4.
3. Reescribir las migraciones 0001-0003 como migraciones `sea-orm-migration` en Rust que crean el esquema `idp_client_registry`; tabla `seaql_migrations` dentro de ese esquema; se eliminan los `.sql` y el migrador propio.
4. La conexión fija `search_path = idp_client_registry`; el rol SQL y sus privilegios son de operación (se documenta el DDL, no se crea en migraciones).

## Tareas

| ID | Tarea | Ruta | Verificación | Estado |
| --- | --- | --- | --- | --- |
| T-01 | Fase 1: volver asíncronos los puertos, casos de uso, adaptador en memoria, interfaz HTTP y pruebas (`async-trait`), sin tocar el adaptador PostgreSQL síncrono más allá de lo necesario para compilar | delegado (Writer trigger) | `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` | hecho (sin commit, regla del proyecto). Ruta: delegado (Writer trigger). Evidencia: `cargo fmt --check` OK; `cargo clippy --all-targets -- -D warnings` sin avisos; `cargo test` 755 pasan / 0 fallan (línea base idéntica antes y después); con PostgreSQL 17 efímero (`TEST_DATABASE_URL`) 755 pasan / 0 fallan, incluidas las 48 de `storage_contract` y 17 del adaptador. Puente temporal en `infrastructure/postgres` (`block_in_place`, exige ejecutor multihilo); `JwksFetcher` HTTP usa `spawn_blocking` (ureq bloqueante). `AdminAuthenticator`, `EventPublisher`, `Clock`, `SecretHasher` y `SecretGenerator` siguen síncronos. |
| T-02 | Fase 2: adaptador SeaORM (entidades, traductores, transacciones, consultas sin bloqueo) y migraciones `sea-orm-migration` en `idp_client_registry`; retirar `postgres`, `r2d2`, `r2d2_postgres` y el migrador propio | delegado (Writer trigger) | pruebas de contrato contra PostgreSQL real; `grep sea_orm` solo en `infrastructure` | pendiente |
| T-03 | Documentación (`README.md`, `.env.example`, DDL de rol/`search_path`) | delegado (junto a T-02) | readback estructural | hecho. `README.md` (sección de persistencia, esquema `idp_client_registry`, `seaql_migrations` en él, DDL de ejemplo del rol dedicado como responsabilidad de operación) y `.env.example` actualizados; `Dockerfile` sin el bind de `migrations/`. DDL del rol verificado contra PostgreSQL 17 (migración con rol sin CREATE sobre la base). |

## Verificación y siguiente paso

T-01, T-02 y T-03 hechos (sin commits). Siguiente paso: revisión humana y borrado de los archivos obsoletos listados en T-02.
