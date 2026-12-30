# Feature: identity-provider / identity-and-accounts (documentación SPEC)

| Campo | Valor |
|---|---|
| Ubicación | `docs/brain/identity-provider/identity-and-accounts/` (más ajustes en `authentication/`, `authorization/`, `client-registry/` y `key-management/`) |
| Skill | `spec-definition` (entrevista interactiva) |
| Espejo Engram | `odd/identity-provider-identity-and-accounts-spec/tasks` — **PENDIENTE** (no hay herramienta de memoria disponible en esta sesión) |
| Regla del proyecto | **No se hacen commits**: todo cambio lo revisa y aprueba una persona. |
| Estrategia de entrega | `ask-on-risk` (sin commits; la persona decide al revisar) |

## Objetivo

Documentar el bounded context `identity-and-accounts` y responder OQ-001 y OQ-004 de `authentication`, y OQ-004 y OQ-005 de `authorization`.

## Alcance autorizado

- Solo documentación. Sin código.
- `identity-and-accounts/`: SPEC, historias y propuestas. El usuario pidió "identity-and-grants" y confirmó este contexto (2026-12-02).
- Cambios en los SPEC de `authentication` y `authorization` y sus historias, después de aprobar este SPEC (pedido por el usuario, 2026-12-02).
- 401 de RFC 9470 en los SPEC de `client-registry` y `key-management` y sus historias (pedido por el usuario, 2026-12-03). Sin código.

## Tareas

| ID | Tarea | Ruta | Estado |
|---|---|---|---|
| T-01 | Entrevista (rondas 1-10) | inline | hecho (2026-12-02) |
| T-02 | Borrador del SPEC v0.2.0 con preguntas abiertas | inline (un archivo, contexto ya en el hilo) | hecho (2026-12-02) |
| T-03 | Respuestas a OQ y aprobación de la división MVP / fuera del alcance | inline | hecho (2026-12-02): v0.3.0, división aprobada |
| T-04 | Historias de usuario y propuestas | delegado (escritor único; 2+ archivos) | hecho (2026-12-03): 24 historias `draft`, 8 propuestas, SPEC v0.5.0; OQ-016 abierta (bloquea FR-071) |
| T-05 | Evolución de `authentication` y `authorization` | delegado (escritor único, mismo que T-04, después) | hecho (2026-12-03): `authentication` v0.6.0 (FR-093 a FR-102, US-016 a US-018, OQ-015 abierta) y `authorization` v0.6.0 (FR-127 a FR-130; OQ-004 sigue abierta en la parte de clientes) |
| T-07 | 401 de RFC 9470 en `client-registry` y `key-management` | delegado (mismo escritor, después de T-05) | hecho (2026-12-03): `client-registry` v0.8.0 (FR-096) y `key-management` v0.7.0 (FR-039). El código de `client-registry` lo cubre desde el 2026-12-30 |
| T-06 | Respuestas a OQ-016 y a OQ-015 de `authentication`, checklist y reporte | inline | hecho (2026-12-03): `identity-and-accounts` v0.6.0 y `authentication` v0.7.0 |
| T-08 | Revisión interactiva de historias en draft y aprobación | delegado (escritor único; disparador: 2+ archivos no triviales) | hecho (2026-12-06): `identity-and-accounts` v0.7.0 (FR-100 a FR-106; FR-106 añadido inline tras confirmar el usuario: sin solicitud pendiente, «ya tengo cuenta» lleva a «Mi cuenta»), `authentication` v0.8.0 (FR-103, FR-104), `authorization` v0.6.1, `client-registry` v0.8.1 (lista por estado corregida y bloque duplicado de trazabilidad eliminado) y `key-management` v0.7.1. 24 + 10 + 7 + 5 + 3 historias pasan a `ready`; siguen en `draft` por preguntas abiertas US-013 de `authentication` (OQ-005), US-006 (OQ-014) y US-017 (OQ-004) de `authorization` |

## Verificación

Documentación pasiva: lectura estructural y `references/review-checklist.md` de la skill. No hay pruebas ejecutables.

## Próximo paso

El usuario confirmó (2026-12-06): 404 para cuentas `borrada` (FR-092 prevalece sobre FR-102) y FR-104 de `authentication`. Cambios en el repositorio (`b44da2c`, 2026-12-06). Siguen abiertas (2026-12-30): OQ-005 de `authentication` y OQ-004 (clientes suspendidos) de `authorization`; la OQ-014 se respondió el 2026-12-06.
