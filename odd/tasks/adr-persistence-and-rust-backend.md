# Feature: definición de ADRs fundacionales de backend Rust, PostgreSQL general/CQRS y SeaORM

| Campo | Valor |
| --- | --- |
| Ubicación | `docs/adr/` (`README.md`, `ADR-001`, `ADR-002`, `ADR-003`), `CLAUDE.md`, `AGENTS.md`, `docs/brain/identity-provider/README.md`, `apps/identity-provider/README.md`, `docs/audit/` |
| Skill | `adr-definition` (proceso AWS ADR, entrevista completada en 7 preguntas interactivas) |
| Espejo Engram | `odd/adr-persistence-and-rust-backend/tasks` — **PENDIENTE** (herramienta Engram no disponible en esta sesión) |
| Modo TDD | Desactivado (alcance exclusivamente documental; verificación mediante `references/review-checklist.md` de `adr-definition`) |
| Regla del proyecto | **No realizar commits**: todo cambio requiere revisión y aprobación humana (`CLAUDE.md` / `AGENTS.md`). |
| Estrategia de entrega | `ask-on-risk` (sin commits automáticos; revisión humana; estimación ~360 líneas autoradas) |

## Objetivo

Registrar formalmente en `docs/adr/` los tres Registros de Decisiones de Arquitectura (`ADR-001`, `ADR-002` y `ADR-003`) en estado `Propuesto` (`v0.1`, fecha `2026-12-07`, propietario/autor `briancastro-bc`) junto con el índice maestro `docs/adr/README.md`, siguiendo todas las reglas de `adr-definition` a partir de las decisiones confirmadas por el usuario y los hallazgos de `AUDIT-001`.

## Problema y justificación

- `AUDIT-001` identificó la ausencia de `docs/adr/`, la colisión potencial de tablas en el esquema `public` de PostgreSQL (`R-03`), la contención por bloqueos en lecturas (`R-02`) y la contradicción entre `SeaORM` documentado y SQL nativo síncrono implementado en `client-registry`.
- Se requiere establecer el marco arquitectónico transversal para: (1) Rust como lenguaje predominante de backend, (2) una instancia y base de datos lógica PostgreSQL general en el MVP con aislamiento estricto por esquemas (`<app>_<contexto>`), sin `FK`/`JOIN` cruzados entre contextos/proyectos y con evolución escalonada a CQRS, y (3) SeaORM confinado a `infrastructure` en todos los servicios Rust (incluyendo la migración de `client-registry` antes del 2.º Bounded Context del IdP).

## Alcance autorizado y restricciones

- Solo documentación dentro de `docs/adr/`, incorporación de gobernanza ADR y sincronización posterior de todos los documentos dependientes (`CLAUDE.md`, `AGENTS.md`, `docs/brain/identity-provider/README.md`, `apps/identity-provider/README.md`, `docs/audit/README.md` y `docs/audit/AUDIT-001-arquitectura-inicial.md`) tras la aceptación por el usuario de `ADR-001..003` el `2026-12-07`. Cero modificación de código fuente ni edición sobre los ADRs ya aceptados (inmutables).
- Estado obligatorio de salida: `Propuesto` (`0.1`) — ningún ADR pasa a `Aceptado` sin revisión y confirmación explícita posterior del usuario sobre los borradores redactados.
- Prohibido inventar contexto, impulsores, opciones, mitigaciones, mecanismos de cumplimiento o interesados no confirmados en la entrevista.
- Prohibido realizar commits (`CLAUDE.md` / `AGENTS.md`).

## Tareas

| ID | Tarea | Ruta elegida y evidencia de disparador | Criterio de aceptación y verificación | Estado |
| --- | --- | --- | --- | --- |
| T-01 | Entrevista interactiva sección por sección con `ask_question` (ubicación, granularidad, opciones, impulsores, cumplimiento, mitigaciones y autor) | `inline` (decisiones de producto/arquitectura son propiedad del coordinador) | 7 rondas respondidas explícitamente por el usuario; 0 campos inventados | hecho (2026-12-07) |
| T-02 | Redactar `ADR-001` (Rust en backend), `ADR-002` (PostgreSQL general por esquemas y evolución CQRS), `ADR-003` (SeaORM en infraestructura Rust) y el índice `docs/adr/README.md` | `delegado` — Disparador obligatorio *Writer trigger* (4 archivos no triviales en `docs/adr/`) | Cumplimiento del 100 % de `references/review-checklist.md`, estado `Propuesto`, enlaces relativos válidos y formato `.editorconfig` (`LF` + salto final) | hecho (2026-12-07) |
| T-03 | Incorporar la gobernanza obligatoria de ADRs (`docs/adr/`) en `CLAUDE.md` y `AGENTS.md` manteniendo simetría normativa 1:1 | `delegado` — Disparador obligatorio *Writer trigger* (continuación en el mismo escritor acotado sobre 2 archivos normativos) | `CLAUDE.md` y `AGENTS.md` exigen consultar `docs/adr/README.md`, respetar estados (`Propuesto`, `Aceptado`, etc.) sin asumir aprobación automática y usar `adr-definition` para evolucionar decisiones; paridad 1:1 preservada | hecho (2026-12-07) |
| T-04 | Sincronizar documentos que referencian o dependen de `ADR-001..003` tras su paso a `Aceptado` (`CLAUDE.md`, `AGENTS.md`, `docs/brain/identity-provider/README.md`, `apps/identity-provider/README.md`, `docs/audit/README.md`, `docs/audit/AUDIT-001-arquitectura-inicial.md`) | `delegado` — Disparador obligatorio *Mapping/Preparation* (subagente de lectura `6a5efa5c`) + *Writer trigger* (6 archivos no triviales en el escritor acotado `526c43fe`) | Todos los documentos dependientes reflejan las reglas vinculantes de `ADR-001..003`, sin alterar ADRs aceptados, sin contaminar `SPEC.md` agnósticos y sin falsear el estado actual del código de `client-registry` | hecho (2026-12-07) |

## Progreso y evidencia de verificación

- `T-01` completada el `2026-12-07`: propietario/autor confirmado (`briancastro-bc`), granularidad de 3 ADRs atómicos en `docs/adr/` (español, nombres de archivo kebab-case en inglés), opciones, impulsores, mitigaciones y verificación por revisión humana de cambios/PRs confirmados.
- `T-02` completada el `2026-12-07` (301 líneas en 4 archivos bajo `docs/adr/`): redacción inicial en estado `Propuesto` (`v0.1`).
- `T-03` completada el `2026-12-07`: `CLAUDE.md` y `AGENTS.md` actualizados en paridad 1:1 con la sección `Gobernanza de Decisiones de Arquitectura (ADR)`.
- **Aceptación humana confirmada (`2026-12-07`)**: el usuario promovió `ADR-001`, `ADR-002` y `ADR-003` a estado `Aceptado` (con entrada `0.2 | 2026-12-07 | Aceptación` en el historial de cambios) y actualizó `docs/adr/README.md`.
- `T-04` completada el `2026-12-07`: sincronización verificada en los 6 documentos dependientes (`CLAUDE.md` y `AGENTS.md` a 74 líneas con paridad 1:1, `docs/brain/identity-provider/README.md` a 70 líneas con esquemas `idp_<contexto>` y reglas generales, `apps/identity-provider/README.md` a 79 líneas con bloque de alineación pendiente a SeaORM + `idp_client_registry`, `docs/audit/README.md` y `docs/audit/AUDIT-001-arquitectura-inicial.md` con trazabilidad post-ADR en `P0.1`, `P1.2` y `P1.3`); `70/70` enlaces relativos válidos; `docs/adr/*` y `SPEC.md` preservados sin modificaciones.
- Verificación `references/review-checklist.md` de `adr-definition`: estructura, enlaces e inmutabilidad respetadas; se informa al usuario que en `ADR-001..003` la tabla `Notas > Versión` mantiene `0.1` frente a `0.2` del historial de cambios y `Interesados: —` (no editados automáticamente por respeto estricto a la inmutabilidad de ADRs `Aceptado`).
- Evaluación nativa RDD: omitida/pendiente de commit por la regla no negociable del repositorio que prohíbe commits automáticos.
- Espejo Engram marcado como **PENDIENTE** por ausencia del servidor MCP Engram en el entorno actual.

## Próximo paso

Ninguno (2026-12-30): cambios en el repositorio (`c010b7a`, `45f3f54`) y migración hecha en `04ecdf3`. Texto original: ejecutar la migración bloqueante de `client-registry` en `apps/identity-provider` hacia `SeaORM` y el esquema `idp_client_registry` antes de iniciar el 2.º Bounded Context (`key-management`).
