# US-006 — Crear, mantener y expirar la sesión del Identity Provider

| Campo | Valor |
|---|---|
| Estado | `ready` (re-aprobada el 2026-12-16) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-046, FR-047, FR-048, FR-049, FR-050, FR-051, FR-053, FR-110, BR-006, BR-007, BR-020, BR-025, BR-026 |
| Depende de | [US-001](US-001-authorization-contract.md), [US-003](US-003-password-login.md) |

## Historia

**Como** usuario final
**quiero** que mi sesión dure lo que elegí («recordarme» o no) y termine sola cuando deja de usarse
**para** no tener que iniciar sesión a cada rato sin dejar sesiones abiertas indefinidamente en un navegador.

## Contexto

Al quedar autenticado, el servicio de autenticación crea una sesión con un `sid` nuevo y fija la cookie de sesión `__Host-idp_session`, cuyo valor es aleatorio y distinto del `sid` (glosario). Si la misma cuenta se reautentica en el mismo navegador, se conserva el `sid` (BR-025) y se rota la cookie. Vida de la sesión (BR-006): sin «recordarme», 30 minutos de inactividad o 12 horas de vida absoluta; con «recordarme», 7 días de inactividad o 30 días de vida absoluta. Cada uso de la sesión reinicia la inactividad. Un navegador tiene como máximo 5 sesiones válidas (BR-007). Una sesión cerrada o expirada se borra (BR-020) y, al expirar, se avisa a `authorization` para que revoque sus tokens (BR-026).

## Criterios de aceptación

```gherkin
# language: es
Característica: Ciclo de vida de la sesión

	Antecedentes:
		Dado la cuenta activa "u-42" con correo "ana@yimall.co"

	@FR-046
	Escenario: Primera autenticación en el navegador crea una sesión
		Dado el navegador no tiene sesión de "u-42"
		Cuando "u-42" queda autenticado
		Entonces se crea una sesión con un "sid" nuevo
		Y se fija la cookie de sesión "__Host-idp_session"

	@FR-047 @BR-025
	Escenario: La reautenticación conserva el sid y rota la cookie
		Dado la sesión válida "s-1" de "u-42" con "acr=pwd", "amr=[\"pwd\"]", "auth_time" 09:00 UTC y cookie "c-1"
		Cuando "u-42" se reautentica a las 10:00 UTC con contraseña y TOTP en el mismo navegador
		Entonces la sesión conserva "sid=s-1"
		Y su "auth_time" es 10:00 UTC, su "acr" es "mfa" y su "amr" es "[\"pwd\",\"otp\",\"mfa\"]"
		Y el valor de la cookie ya no es "c-1"

	@FR-047
	Escenario: Dos pestañas inician sesión con la misma cuenta
		Dado el navegador no tiene sesión de "u-42"
		Cuando "u-42" queda autenticado en una pestaña y luego en otra del mismo navegador
		Entonces el navegador tiene una sola sesión de "u-42"

	@FR-048 @BR-006
	Esquema del escenario: Expiración sin «recordarme»
		Dado una sesión sin «recordarme» creada hace <creada> y usada por última vez hace <último uso>
		Cuando se evalúa si la sesión es válida
		Entonces la sesión <estado>

		Ejemplos:
			| creada               | último uso            | estado          |
			| 2 horas              | 29 minutos            | es válida       |
			| 2 horas              | 30 minutos y 1 segundo | está expirada  |
			| 12 horas y 1 segundo | 1 minuto              | está expirada   |

	@FR-049 @BR-006
	Esquema del escenario: Expiración con «recordarme»
		Dado una sesión con «recordarme» creada hace <creada> y usada por última vez hace <último uso>
		Cuando se evalúa si la sesión es válida
		Entonces la sesión <estado>

		Ejemplos:
			| creada            | último uso        | estado        |
			| 10 días           | 6 días            | es válida     |
			| 10 días           | 7 días y 1 minuto | está expirada |
			| 30 días y 1 minuto | 1 hora           | está expirada |

	@FR-050 @BR-007
	Escenario: Sexta cuenta en un navegador
		Dado el navegador tiene 5 sesiones válidas de otras cuentas
		Cuando "u-42" introduce sus credenciales correctas
		Entonces se le pide cerrar una de las 5 sesiones antes de crear la nueva
		Y la sesión de "u-42" no se crea hasta que cierre una

	@FR-110 @BR-007
	Escenario: Reasociación de sesiones al perder la cookie de navegador
		Dado el navegador conserva la cookie de la sesión válida "s-1" y perdió la cookie de navegador
		Cuando se le asigna un nuevo identificador de navegador
		Entonces "s-1" queda asociada al nuevo identificador

	@FR-051 @BR-020
	Escenario: Una sesión expirada se borra
		Dado la sesión "s-1" de "u-42" con su IP y navegador guardados
		Cuando "s-1" expira
		Entonces "s-1" deja de ser válida
		Y al confirmar "authorization" el aviso se borran sus datos, incluidos IP y navegador

	@FR-053 @BR-026
	Escenario: Al expirar se avisa a authorization
		Dado la sesión "s-1" de "u-42" con tokens de "offline_access" emitidos
		Cuando "s-1" expira por inactividad
		Entonces se avisa a "authorization" el "sid" "s-1" con la causa "expiración"
```

## Reglas de negocio aplicadas

- BR-006: 30 min / 12 h sin «recordarme»; 7 días / 30 días con «recordarme».
- BR-007: máximo 5 sesiones válidas por navegador; sin límite por usuario entre navegadores.
- BR-020: una sesión cerrada o expirada deja de ser válida de inmediato y se borra al confirmarse el aviso a `authorization`.
- BR-025: reautenticar la misma cuenta en el mismo navegador conserva el `sid`.
- BR-026: toda sesión que termina se avisa a `authorization`, que revoca sus tokens, incluidos los de `offline_access`.

## Notas de UX/UI

Pantalla «Límite de cuentas» (sección 9 del SPEC): con 5 sesiones en el navegador, pedir cerrar una para iniciar otra. «Recordarme» es una casilla de la pantalla de inicio de sesión (US-003).

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| `sid` | ≥ 128 bits aleatorios | Se entrega a `authorization` |
| Cookie de sesión | `__Host-`, `HttpOnly`, `Secure`, `SameSite=Lax`; ≥ 128 bits; se guarda solo su hash | NFR-005 en [US-015](US-015-quality-and-non-functional.md) |
| Sesión | `sub`, `auth_time`, `acr`, `amr`, recordarme, creada, último uso, IP, navegador | Sección 12 del SPEC |
| Aviso a `authorization` | `sid` y causa `expiración` | Revoca también `offline_access` |

## Fuera del alcance de esta historia

- Cierre de sesión pedido por `authorization` y aviso con causa → [US-007](US-007-logout.md)
- Cierre por baja de cuenta → [US-008](US-008-account-deactivation-closes-sessions.md)
- Consultar o cerrar sesiones por un administrador → propuestas de `identity-and-accounts` ([PROP-001](../../identity-and-accounts/proposals/PROP-001-admin-query-user-sessions.md), [PROP-002](../../identity-and-accounts/proposals/PROP-002-admin-close-user-sessions.md))

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el usuario no repite el inicio de sesión y sus sesiones terminan solas.
- [x] **Estimable** — tiempos y límites definidos.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio se verifica con pruebas.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (división MVP aprobada el 2026-11-26; re-aprobada el 2026-12-16).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
