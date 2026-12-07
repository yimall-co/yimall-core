# Feature: interventoría inicial de arquitectura y gobernanza de agentes

| Campo | Valor |
| --- | --- |
| Ubicación | `docs/audit/`, `CLAUDE.md`, `AGENTS.md` |
| Espejo Engram | `odd/architecture-audit-and-agent-governance/tasks` — **PENDIENTE** (herramienta Engram no disponible en esta sesión) |
| Modo TDD | Desactivado (alcance exclusivamente documental/normativo; verificación estructural de formato, enlaces y consistencia) |
| Regla del proyecto | **No realizar commits**: todo cambio requiere revisión y aprobación humana (`CLAUDE.md`). |
| Estrategia de entrega | `ask-on-risk` (sin commits automáticos; revisión humana del diff; estimación ~320 líneas autoradas) |

## Objetivo

Formalizar en `./docs/audit/` el informe de la primera interventoría arquitectónica (`AUDIT-001`) junto con su tabla de trazabilidad por fecha para futuras auditorías; actualizar `./CLAUDE.md` con los lineamientos arquitectónicos clave del proyecto (DDD táctico, Arquitectura Hexagonal y comunicación entre Bounded Contexts internos mediante eventos de dominio en un `EventBus`); y crear `./AGENTS.md` alineado con `./CLAUDE.md` para estandarizar las reglas en agentes distintos de Claude.

## Problema y justificación

- Las conclusiones de la interventoría inicial requieren persistencia versionada y trazabilidad cronológica en `docs/audit/`.
- `CLAUDE.md` solo documentaba convenciones preliminares, la base de datos global (`Postgres lts`) y reglas de Git, omitiendo la arquitectura DDD/Hexagonal, el flujo Spec-First/ODD/TDD y la integración por `EventBus` entre contextos internos.
- Otros agentes de IA requieren `AGENTS.md` en la raíz con las mismas reglas no negociables y convenciones arquitectónicas.

## Alcance autorizado y restricciones

- Crear `docs/audit/README.md` (índice maestro con tabla de trazabilidad por fecha) y `docs/audit/AUDIT-001-arquitectura-inicial.md` (informe completo de la Interventoría `AUDIT-001` realizada el `2026-12-06`).
- Modificar `CLAUDE.md` en español preservando sus secciones actuales (`Convenciones`, `Stack`, `Reglas no negociables`) e incorporando la arquitectura general, DDD + Hexagonal, `EventBus` entre contextos internos y flujo de trabajo.
- Crear `AGENTS.md` en español totalmente alineado con `CLAUDE.md`.
- Restricciones: no modificar código fuente en `apps/`, respetar `.editorconfig` (LF, salto de línea final) y **no ejecutar commits**.

## Tareas

| ID | Tarea | Ruta elegida y evidencia de disparador | Criterio de aceptación y verificación | Estado |
| --- | --- | --- | --- | --- |
| T-01 | Crear `docs/audit/README.md` y `docs/audit/AUDIT-001-arquitectura-inicial.md` con número de interventoría, tabla de trazabilidad con fecha (`2026-12-06`) y el dictamen completo | `delegado` — Disparador obligatorio *Writer trigger* (2+ archivos no triviales en el trabajo actual) | Existe tabla de trazabilidad con fecha en el índice y en `AUDIT-001`; incluye evaluación documental, arquitectura, buenas prácticas, riesgos y plan P0/P1/P2 | hecho (2026-12-06) |
| T-02 | Actualizar `CLAUDE.md` agregando arquitectura general, DDD/Hexagonal, comunicación por `EventBus` entre contextos internos y flujo Spec-First/ODD/TDD | `delegado` — Disparador obligatorio *Writer trigger* (mismo escritor acotado para coherencia normativa) | Conserva intactas las reglas previas (`UI/UX`, `Postgres lts`, no commits, `.gitignore`), redactado en español con el estilo existente y detalla `EventBus` + DDD | hecho (2026-12-06) |
| T-03 | Crear `AGENTS.md` alineado con `CLAUDE.md` para agentes distintos de Claude | `delegado` — Disparador obligatorio *Writer trigger* (mismo escritor acotado) | Contenido 100 % consistente con `CLAUDE.md` sin contradicciones en arquitectura, convenciones ni reglas no negociables | hecho (2026-12-06) |

## Progreso y evidencia de verificación

- Exploración previa completada sobre `CodeGraph`, `docs/brain/`, `apps/identity-provider/`, `CLAUDE.md` y `.editorconfig`.
- Escritura delegada verificada en disco (285 líneas totales en 4 archivos):
	- `docs/audit/README.md` (29 líneas): tabla maestra de trazabilidad de interventorías con fecha `2026-12-06`, commit `b44da2c` y ciclo de vida para futuras auditorías.
	- `docs/audit/AUDIT-001-arquitectura-inicial.md` (128 líneas): informe completo de la Interventoría `AUDIT-001` con ficha de trazabilidad, evaluación documental, arquitectura DDD/Hexagonal, matriz de riesgos `R-01..R-07` y plan `P0`/`P1`/`P2`.
	- `CLAUDE.md` (64 líneas) y `AGENTS.md` (64 líneas): paridad normativa 1:1 verificada, conservando las secciones existentes e integrando Spec-First → ODD → TDD, DDD + Arquitectura Hexagonal e integración entre contextos internos por `EventBus` + ACL.
- Verificación estructural: `0` enlaces Markdown relativos rotos, formato `LF` con salto de línea final conforme a `.editorconfig`, y `git status --short` confirmado sin commits realizados.
- Evaluación nativa RDD: omitida/pendiente de commit porque la regla no negociable del repositorio prohíbe realizar commits automáticos (`--committed-only` requiere revisión y commit humano previo).
- Espejo Engram marcado como **PENDIENTE** por ausencia del servidor MCP Engram en el entorno actual.

## Próximo paso

Revisión y aprobación humana del `git diff` y de los archivos nuevos antes de decidir el commit correspondiente.
