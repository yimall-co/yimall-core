# Feature: identity-provider / authentication (documentación SPEC)

| Campo | Valor |
|---|---|
| Ubicación | `docs/brain/identity-provider/authentication/` (más ajustes en `authorization/` y propuestas en `identity-and-accounts/proposals/`) |
| Skill | `spec-definition` (entrevista interactiva) |
| Espejo Engram | `odd/identity-provider-authentication-spec/tasks` — **PENDIENTE** (no hay herramienta de memoria disponible en esta sesión) |
| Regla del proyecto | **No se hacen commits**: todo cambio lo revisa y aprueba una persona. Reemplaza la regla ODD de "un commit por tarea". |
| Estrategia de entrega | `ask-on-risk` (sin commits; la persona decide al revisar) |

## Objetivo

Documentar el bounded context `authentication` (inicio de sesión, segundo factor, sesión del Identity Provider, SSO, recuperación de contraseña, verificación de dispositivo RFC 8628, cierre de sesión y auditoría) y responder la OQ-001 de `authorization` en su parte de `authentication`.

## Alcance autorizado

- Solo documentación. Sin código.
- `authentication/SPEC.md`, `authentication/user-stories/`, `authentication/proposals/`.
- Propuestas sin planificar en `identity-and-accounts/proposals/` (capacidades de administrador sobre sesiones; pedido por el usuario 2026-11-26).
- Evolución de `authorization/SPEC.md` (y sus historias afectadas) por los cambios que exige este contexto (pedido por el usuario 2026-11-26).

## Tareas

| ID | Tarea | Ruta | Estado |
|---|---|---|---|
| T-01 | Entrevista (rondas 1-10) | inline | hecho (2026-11-26) |
| T-02 | Borrador SPEC v0.2.0 con preguntas abiertas | inline (un archivo, contexto ya en el hilo) | hecho (2026-11-26) |
| T-03 | Revisión del SPEC, respuestas a OQ, aprobación de la división MVP / fuera de alcance | inline | hecho (2026-11-26): v0.3.0, división aprobada; v0.4.0 tras aclaraciones |
| T-04 | Historias de usuario y propuestas de `authentication` | delegado (escritor único; 2+ archivos) | hecho (2026-11-26): 15 US, 6 PROP |
| T-05 | Propuestas sin planificar en `identity-and-accounts` | delegado junto con T-04 | hecho (2026-11-26): 3 PROP |
| T-06 | Evolución de `authorization` a v0.5.0 + sincronizar historias de `authentication` con v0.4.0 | delegado (escritor único; 2+ archivos) | hecho (2026-11-26): `authorization` v0.5.1; `authentication` v0.5.0 |
| T-07 | Checklist de revisión y reporte | inline | hecho (2026-11-26): 103/103 requisitos cubiertos, 0 etiquetas desconocidas, 0 enlaces rotos |

## Verificación

Documentación pasiva: lectura estructural y `references/review-checklist.md` de la skill. No hay pruebas ejecutables.

## Próximo paso

Revisión humana de los cambios (sin commits). Pendientes externos: OQ-001, OQ-002, OQ-004, OQ-005 de `authentication`; OQ-014, OQ-015, OQ-016 de `authorization` (la OQ-016 requiere entrevista del flujo de dispositivo).
