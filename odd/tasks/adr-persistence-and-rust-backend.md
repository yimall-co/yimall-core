# Feature: definición de ADRs fundacionales de backend Rust, PostgreSQL general/CQRS y SeaORM

| Campo | Valor |
| --- | --- |
| Ubicación | `docs/adr/` (`README.md`, `ADR-001`, `ADR-002`, `ADR-003`), `CLAUDE.md`, `AGENTS.md` |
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

- Solo documentación dentro de `docs/adr/`, más la incorporación de la gobernanza de ADRs en `CLAUDE.md` y `AGENTS.md` (solicitada por el usuario el `2026-12-07`), y este archivo de seguimiento en `odd/tasks/`. Cero generación o modificación de código fuente.
- Estado obligatorio de salida: `Propuesto` (`0.1`) — ningún ADR pasa a `Aceptado` sin revisión y confirmación explícita posterior del usuario sobre los borradores redactados.
- Prohibido inventar contexto, impulsores, opciones, mitigaciones, mecanismos de cumplimiento o interesados no confirmados en la entrevista.
- Prohibido realizar commits (`CLAUDE.md` / `AGENTS.md`).

## Tareas

| ID | Tarea | Ruta elegida y evidencia de disparador | Criterio de aceptación y verificación | Estado |
| --- | --- | --- | --- | --- |
| T-01 | Entrevista interactiva sección por sección con `ask_question` (ubicación, granularidad, opciones, impulsores, cumplimiento, mitigaciones y autor) | `inline` (decisiones de producto/arquitectura son propiedad del coordinador) | 7 rondas respondidas explícitamente por el usuario; 0 campos inventados | hecho (2026-12-07) |
| T-02 | Redactar `ADR-001` (Rust en backend), `ADR-002` (PostgreSQL general por esquemas y evolución CQRS), `ADR-003` (SeaORM en infraestructura Rust) y el índice `docs/adr/README.md` | `delegado` — Disparador obligatorio *Writer trigger* (4 archivos no triviales en `docs/adr/`) | Cumplimiento del 100 % de `references/review-checklist.md`, estado `Propuesto`, enlaces relativos válidos y formato `.editorconfig` (`LF` + salto final) | hecho (2026-12-07) |
| T-03 | Incorporar la gobernanza obligatoria de ADRs (`docs/adr/`) en `CLAUDE.md` y `AGENTS.md` manteniendo simetría normativa 1:1 | `delegado` — Disparador obligatorio *Writer trigger* (continuación en el mismo escritor acotado sobre 2 archivos normativos) | `CLAUDE.md` y `AGENTS.md` exigen consultar `docs/adr/README.md`, respetar estados (`Propuesto`, `Aceptado`, etc.) sin asumir aprobación automática y usar `adr-definition` para evolucionar decisiones; paridad 1:1 preservada | hecho (2026-12-07) |

## Progreso y evidencia de verificación

- `T-01` completada el `2026-12-07`: propietario/autor confirmado (`briancastro-bc`), granularidad de 3 ADRs atómicos en `docs/adr/` (español, nombres de archivo kebab-case en inglés), opciones, impulsores, mitigaciones y verificación por revisión humana de cambios/PRs confirmados.
- `T-02` completada el `2026-12-07` (301 líneas en 4 archivos bajo `docs/adr/`):
	- `docs/adr/ADR-001-use-rust-for-backend-services.md` (89 líneas) — Estado `Propuesto` (`v0.1`).
	- `docs/adr/ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md` (97 líneas) — Estado `Propuesto` (`v0.1`).
	- `docs/adr/ADR-003-use-seaorm-in-rust-backend-services.md` (93 líneas) — Estado `Propuesto` (`v0.1`).
	- `docs/adr/README.md` (22 líneas) — Índice actualizado y sincronizado.
- `T-03` completada el `2026-12-07`: `CLAUDE.md` (72 líneas) y `AGENTS.md` (72 líneas) actualizados en paridad 1:1 (lectura inicial obligatoria de `docs/adr/README.md`, flujo `Spec-First & ADR → ODD → TDD`, sección `Gobernanza de Decisiones de Arquitectura (ADR)` distinguiendo `Propuesto` de `Aceptado`, y referencia transversal en `Stack`).
- Verificación `references/review-checklist.md` de `adr-definition`: **100 % superada** (Estructura 4/4, Contenido 6/6, Cero invención 2/2, Ciclo de vida 9/9, Índice y enlaces relativos 3/3, Idioma y consistencia 5/5; formato `.editorconfig` `LF` verificado; 0 commits realizados).
- Evaluación nativa RDD: omitida/pendiente de commit por la regla no negociable del repositorio que prohíbe commits automáticos.
- Espejo Engram marcado como **PENDIENTE** por ausencia del servidor MCP Engram en el entorno actual.

## Próximo paso

Revisión humana de los borradores `ADR-001`, `ADR-002` y `ADR-003` en estado `Propuesto`; si el usuario decide aprobarlos formalmente, registrar interesados (`Stakeholders`), pasar su estado a `Aceptado` (`v1.0`) y reflejarlo en `docs/adr/README.md`.
