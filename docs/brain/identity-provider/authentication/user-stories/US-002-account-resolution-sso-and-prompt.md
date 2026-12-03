# US-002 — Determinar la cuenta, reutilizar la sesión (SSO) y respetar `prompt`

| Campo | Valor |
|---|---|
| Estado | `draft` (aprobada el 2026-11-26; pendiente de OQ-004 para el formato del teléfono en FR-015) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-006, FR-007, FR-008, FR-009, FR-010, FR-011, FR-012, FR-013, FR-014, FR-015, FR-016, FR-018, FR-019, FR-020, FR-021, FR-092, BR-003, BR-018, BR-023, BR-029 |
| Depende de | [US-001](US-001-authorization-contract.md), [US-006](US-006-session-lifecycle.md) |

## Historia

**Como** usuario final
**quiero** que, si ya inicié sesión en este navegador, las aplicaciones me reconozcan sin pedirme otra vez las credenciales, salvo cuando la aplicación lo exige
**para** iniciar sesión una sola vez en todas las aplicaciones de Trucker y elegir con qué cuenta entro cuando tengo varias.

## Contexto

Al recibir una solicitud pendiente, el servicio de autenticación determina la cuenta en este orden: `sub` de `id_token_hint`, cuenta de `login_hint`, única sesión válida del navegador (BR-023). Después decide si basta la sesión (SSO), si hay que reautenticar (`prompt=login`, `max_age` superado), si hay que mostrar la selección de cuenta (`prompt=select_account` o varias sesiones sin hint) o, con `prompt=none`, qué error devolver a `authorization`. Si la solicitud no pide `acr`, cualquier `acr` de la sesión sirve para el SSO (FR-007). Si la sesión es `pwd`, el usuario tiene al menos un factor, la solicitud pide `mfa` y `prompt` no es `none`, solo se pide el segundo factor y la sesión sube a `mfa` sin cambiar `auth_time` (FR-092, BR-029). El diagrama "Decisión al recibir una solicitud pendiente" de la sección 11 del SPEC resume el flujo.

El formato válido de un teléfono como identificador es la OQ-004: mientras siga abierta, solo se verifica que un `login_hint` sin formato de correo ni de teléfono se ignora usando un correo válido y un valor claramente mal formado; el criterio para teléfonos queda pendiente. El caso de sesión `pwd` de un usuario sin factor con `mfa` pedido (FR-017) está en [US-005](US-005-factor-enrollment-during-login.md).

## Criterios de aceptación

```gherkin
# language: es
Característica: Cuenta de la solicitud, SSO y prompt

	Antecedentes:
		Dado la cuenta "u-42" con correo "ana@trucker.co"
		Y la cuenta "u-7" con correo "luis@trucker.co"
		Y una solicitud pendiente "req-1" vigente del cliente "app-web"

	@FR-006 @BR-023
	Esquema del escenario: Orden para determinar la cuenta
		Dado el navegador tiene sesiones válidas de "u-42" y de "u-7"
		Y "req-1" trae <hints>
		Cuando se procesa "req-1"
		Entonces la cuenta de la solicitud es "<cuenta>"

		Ejemplos:
			| hints                                                                     | cuenta |
			| un "id_token_hint" con "sub=u-7" y "login_hint=ana@trucker.co"            | u-7    |
			| "login_hint=ana@trucker.co" y ningún "id_token_hint"                      | u-42   |

	@FR-006 @BR-023
	Escenario: La única sesión del navegador determina la cuenta
		Dado el navegador solo tiene la sesión válida "s-1" de "u-42"
		Y "req-1" no trae hints
		Cuando se procesa "req-1"
		Entonces la cuenta de la solicitud es "u-42"

	@FR-007
	Escenario: SSO con una sesión válida suficiente
		Dado la sesión válida "s-1" de "u-42" con "acr=pwd" autenticada hace 120 segundos
		Y "req-1" trae "max_age=300", "acr_values=pwd" y ningún "prompt"
		Cuando se procesa "req-1"
		Entonces se devuelve a "authorization" el resultado de "s-1" sin mostrar pantallas

	@FR-007 @BR-029
	Escenario: Sin acr pedido cualquier acr de la sesión sirve para SSO
		Dado la sesión válida "s-1" de "u-42" con "acr=pwd" autenticada hace 120 segundos
		Y "req-1" no trae "acr_values" ni "prompt"
		Cuando se procesa "req-1"
		Entonces se devuelve a "authorization" el resultado de "s-1" con "acr=pwd" sin mostrar pantallas

	@FR-092 @BR-029
	Escenario: Una sesión pwd de un usuario con factor sube a mfa pidiendo solo el segundo factor
		Dado la sesión válida "s-1" de "u-42" con "acr=pwd", "amr=[\"pwd\"]" y "auth_time" 09:00 UTC
		Y "u-42" tiene inscrito un TOTP
		Y "req-1" trae "acr_values=mfa" y ningún "prompt"
		Cuando se procesa "req-1"
		Entonces se pide solo el segundo factor, sin pedir la contraseña
		Y al verificar el TOTP la sesión "s-1" queda con "acr=mfa", "amr=[\"pwd\",\"otp\",\"mfa\"]" y "auth_time" 09:00 UTC
		Y se devuelve a "authorization" el resultado de "s-1"

	@FR-008
	Escenario: prompt=login fuerza la reautenticación
		Dado la sesión válida "s-1" de "u-42" autenticada hace 60 segundos
		Y "req-1" trae "prompt=login"
		Cuando se procesa "req-1"
		Entonces se muestra la pantalla de inicio de sesión

	@FR-009
	Esquema del escenario: max_age superado fuerza la reautenticación
		Dado la sesión válida "s-1" de "u-42" autenticada hace <transcurrido> segundos
		Y "req-1" trae "max_age=<max_age>"
		Cuando se procesa "req-1"
		Entonces <resultado>

		Ejemplos:
			| transcurrido | max_age | resultado                                          |
			| 301          | 300     | se muestra la pantalla de inicio de sesión         |
			| 300          | 300     | se devuelve el resultado de "s-1" sin pantallas    |
			| 1            | 0       | se muestra la pantalla de inicio de sesión         |

	@FR-010
	Escenario: prompt=select_account muestra la selección de cuenta
		Dado el navegador solo tiene la sesión válida "s-1" de "u-42"
		Y "req-1" trae "prompt=select_account"
		Cuando se procesa "req-1"
		Entonces se muestra la selección de cuenta con "ana@trucker.co" y la opción "usar otra cuenta"

	@FR-011
	Escenario: Varias sesiones sin hint muestran la selección de cuenta
		Dado el navegador tiene sesiones válidas de "u-42" y de "u-7"
		Y "req-1" no trae hints ni "prompt"
		Cuando se procesa "req-1"
		Entonces se muestra la selección de cuenta con "ana@trucker.co", "luis@trucker.co" y "usar otra cuenta"

	@FR-012
	Esquema del escenario: Elegir una cuenta con sesión aplica las reglas de SSO
		Dado se muestra la selección de cuenta para "req-1" con "max_age=300"
		Y la sesión válida "s-1" de "u-42" se autenticó hace <transcurrido> segundos
		Cuando el usuario elige "ana@trucker.co"
		Entonces <resultado>

		Ejemplos:
			| transcurrido | resultado                                       |
			| 100          | se devuelve el resultado de "s-1" sin pantallas |
			| 400          | se muestra la pantalla de inicio de sesión      |

	@FR-013
	Escenario: Usar otra cuenta muestra el inicio de sesión vacío
		Dado se muestra la selección de cuenta para "req-1"
		Cuando el usuario elige "usar otra cuenta"
		Entonces se muestra la pantalla de inicio de sesión sin identificador prellenado

	@FR-014 @BR-018
	Escenario: login_hint de una cuenta sin sesión prellena el identificador
		Dado el navegador no tiene sesión de "u-42"
		Y "req-1" trae "login_hint=ana@trucker.co"
		Cuando se procesa "req-1"
		Entonces se muestra la pantalla de inicio de sesión con el identificador "ana@trucker.co" prellenado

	@FR-015 @BR-018
	Escenario: login_hint mal formado se ignora
		Dado el navegador no tiene sesiones
		Y "req-1" trae "login_hint=%%no-es-un-identificador%%"
		Cuando se procesa "req-1"
		Entonces se muestra la pantalla de inicio de sesión sin identificador prellenado

	@FR-016
	Escenario: id_token_hint de una cuenta sin sesión prellena su identificador
		Dado el navegador no tiene sesión de "u-42"
		Y "req-1" trae un "id_token_hint" con "sub=u-42" y ningún "prompt"
		Cuando se procesa "req-1"
		Entonces se muestra la pantalla de inicio de sesión con el identificador "ana@trucker.co" prellenado

	@FR-018
	Esquema del escenario: prompt=none sin sesión utilizable devuelve login_required
		Dado <situación>
		Y "req-1" trae "prompt=none", "login_hint=ana@trucker.co" y "max_age=300"
		Cuando se procesa "req-1"
		Entonces se devuelve a "authorization" el error "login_required" sin mostrar pantallas

		Ejemplos:
			| situación                                                      |
			| el navegador no tiene sesión de "u-42"                         |
			| la sesión válida "s-1" de "u-42" se autenticó hace 301 segundos |

	@FR-019
	Escenario: prompt=none con id_token_hint de una cuenta sin sesión
		Dado el navegador solo tiene la sesión válida de "u-7"
		Y "req-1" trae "prompt=none" y un "id_token_hint" con "sub=u-42"
		Cuando se procesa "req-1"
		Entonces se devuelve a "authorization" el error "login_required" sin mostrar pantallas

	@FR-020
	Escenario: prompt=none con varias sesiones y sin hint
		Dado el navegador tiene sesiones válidas de "u-42" y de "u-7"
		Y "req-1" trae "prompt=none" y ningún hint
		Cuando se procesa "req-1"
		Entonces se devuelve a "authorization" el error "account_selection_required" sin mostrar pantallas

	@FR-021
	Escenario: prompt=none cuando hace falta el segundo factor o la inscripción
		Dado la sesión válida "s-1" de "u-42" con "acr=pwd"
		Y "req-1" trae "prompt=none" y "acr_values=mfa"
		Cuando se procesa "req-1"
		Entonces se devuelve a "authorization" el error "interaction_required" sin mostrar pantallas
```

## Reglas de negocio aplicadas

- BR-003: el identificador es el correo o el teléfono de la cuenta.
- BR-018: `login_hint` prellena el identificador y elige la sesión de esa cuenta; uno mal formado se ignora.
- BR-023: orden `id_token_hint` → `login_hint` → única sesión válida del navegador.
- BR-029: sin `acr_values` cualquier `acr` de la sesión sirve para SSO; una sesión `pwd` de un usuario con factor sube a `mfa` pidiendo solo el segundo factor, sin cambiar `auth_time`.

## Notas de UX/UI

- Selección de cuenta: sesiones válidas del navegador (hasta 5) y «usar otra cuenta»; ofrece cancelar (US-001).
- Pantalla de inicio de sesión con identificador prellenado cuando hay hint (FR-014, FR-016).
- Con `prompt=none` nunca se muestra ninguna pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| `login_hint` | correo o teléfono; si no, se ignora | Formato del teléfono: OQ-004 |
| `sub` de `id_token_hint` | ya validado por `authorization` | — |
| `max_age` | segundos; `0` siempre reautentica | Se compara con `auth_time` de la sesión |
| Errores devueltos | `login_required`, `account_selection_required`, `interaction_required` | Solo con `prompt=none` |

## Fuera del alcance de esta historia

- Inicio de sesión con contraseña → [US-003](US-003-password-login.md)
- Sesión `pwd` sin factor con `mfa` pedido (FR-017) → [US-005](US-005-factor-enrollment-during-login.md)
- Verificación del segundo factor en sí (TOTP, código por correo, código de respaldo) → [US-004](US-004-second-factor.md)
- Creación y vida de la sesión → [US-006](US-006-session-lifecycle.md)

## Preguntas abiertas

- OQ-004: formato válido del teléfono como identificador. Bloquea solo la parte de FR-015 referida a teléfonos; los escenarios de correo y de valor mal formado no dependen de ella.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe decisiones, no la implementación.
- [x] **Valiosa** — el usuario inicia sesión una vez para todas las aplicaciones.
- [x] **Estimable** — el flujo de decisión está definido en el SPEC.
- [x] **Pequeña** — cabe en una iteración.
- [ ] **Comprobable** — FR-015 para teléfonos no se puede verificar hasta resolver OQ-004.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [ ] Ninguna pregunta abierta bloquea esta historia (OQ-004 bloquea solo la parte de teléfonos de FR-015).
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (división MVP aprobada el 2026-11-26).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
