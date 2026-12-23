# US-007 — Confirmar y cerrar la sesión pedida por `authorization`

| Campo | Valor |
|---|---|
| Estado | `ready` (re-aprobada el 2026-12-16) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-052, FR-054, FR-055, FR-056, FR-057, BR-015, BR-020, BR-026, BR-030 |
| Depende de | [US-006](US-006-session-lifecycle.md) |

## Historia

**Como** usuario final
**quiero** confirmar el cierre de sesión que pide una aplicación y que se cierre solo la sesión que corresponde
**para** salir de mi cuenta en este navegador sin cerrar por error las sesiones de otras cuentas que uso aquí.

## Contexto

`authorization` atiende el cierre de sesión iniciado por el cliente (RP-Initiated Logout) y pide a este contexto confirmar y cerrar una sesión. El cierre afecta solo a la sesión indicada (`sid`, `sub` de `id_token_hint` o `logout_hint`); sin indicación y con varias sesiones válidas, el usuario elige cuál (BR-015). Si rechaza, se devuelve a `authorization` el resultado `cierre_rechazado`. Toda sesión cerrada se borra (BR-020) y se avisa a `authorization` con su `sid` y la causa para que revoque sus tokens (FR-052, BR-026). FR-052 también se aplica a las causas `baja de cuenta` ([US-008](US-008-account-deactivation-closes-sessions.md)) y `recuperación de contraseña` ([US-009](US-009-password-recovery.md)).

## Criterios de aceptación

```gherkin
# language: es
Característica: Cierre de sesión

	Antecedentes:
		Dado la sesión válida "s-1" de "u-42" ("ana@yimall.co") en el navegador

	@FR-054
	Escenario: authorization pide confirmar el cierre
		Cuando "authorization" pide confirmar el cierre de la sesión "s-1"
		Entonces se muestra la confirmación «¿Cerrar sesión?»

	@FR-055 @BR-015
	Escenario: Varias sesiones sin indicación: el usuario elige
		Dado el navegador también tiene la sesión válida "s-2" de "u-7" ("luis@yimall.co")
		Cuando "authorization" pide confirmar un cierre sin "sid", sin "id_token_hint" y sin "logout_hint"
		Entonces la confirmación pide elegir entre "ana@yimall.co" y "luis@yimall.co"

	@FR-056 @BR-015
	Escenario: Se cierra solo la sesión indicada
		Dado el navegador también tiene la sesión válida "s-2" de "u-7"
		Cuando el usuario confirma el cierre de "s-1"
		Entonces "s-1" queda cerrada
		Y sus datos se borran al confirmar "authorization" el aviso
		Y "s-2" sigue siendo válida

	@FR-056
	Escenario: Cierre mientras otra pestaña usa la sesión
		Dado "s-1" se cerró a petición de "authorization"
		Cuando otra pestaña del navegador llega con una solicitud pendiente para "u-42"
		Entonces se muestra la pantalla de inicio de sesión en lugar de hacer SSO

	@FR-057 @BR-015
	Escenario: El usuario rechaza el cierre
		Cuando "authorization" pide confirmar el cierre de "s-1"
		Y el usuario rechaza la confirmación
		Entonces se devuelve a "authorization" el resultado "cierre_rechazado"
		Y ninguna sesión se cierra

	@FR-052 @BR-026
	Escenario: Se avisa a authorization de la sesión cerrada
		Cuando el usuario confirma el cierre de "s-1"
		Entonces se avisa a "authorization" el "sid" "s-1" con la causa "cierre de sesión"

	@FR-052 @BR-030
	Escenario: Aviso con la causa cambio de contraseña
		Dado la sesión "s-1" se cierra por un cambio de contraseña
		Entonces se avisa a "authorization" el "sid" "s-1" con la causa "cambio de contraseña"
```

## Reglas de negocio aplicadas

- BR-015: el cierre de sesión cierra solo la sesión indicada; sin indicación, el usuario elige.
- BR-020: una sesión cerrada se borra al confirmarse el aviso a `authorization`.
- BR-026: toda sesión que termina se avisa a `authorization`, que revoca sus tokens.
- BR-030: el cambio de contraseña es otra causa de cierre.

## Notas de UX/UI

Pantalla «Confirmación de cierre de sesión» (sección 9 del SPEC): «¿Cerrar sesión?»; con varias cuentas y sin hint, elegir cuál; confirmar o rechazar.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Petición de `authorization` | `sid`, `sub` de `id_token_hint` o `logout_hint` (opcionales) | FR-100 y FR-101 de `authorization` |
| Resultado a `authorization` | sesión cerrada \| `cierre_rechazado` | — |
| Aviso de sesión cerrada | `sid` y causa (`cierre de sesión`, `baja de cuenta`, `recuperación de contraseña`, `cambio de contraseña`) | BR-015 de `authorization` |

## Fuera del alcance de esta historia

- Avisar del cierre a los demás clientes (front-/back-channel) → [PROP-001 de `authorization`](../../authorization/proposals/PROP-001-front-and-back-channel-logout.md)
- Cierre por expiración → [US-006](US-006-session-lifecycle.md)
- Cierre de sesiones por un administrador → [PROP-002 de `identity-and-accounts`](../../identity-and-accounts/proposals/PROP-002-admin-close-user-sessions.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el usuario sale de su cuenta sin afectar a las demás.
- [x] **Estimable** — comportamiento y resultados definidos.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio se verifica con pruebas.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (2026-12-16).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
