# US-006 — Orquestar el inicio de sesión y el consentimiento

| Campo | Valor |
|---|---|
| Estado | `draft` (aprobada el 2026-11-24 y de nuevo el 2026-12-06; actualizada el 2026-12-06 con el contrato de `consent-and-grants`, pendiente de re-aprobación; ninguna pregunta abierta la bloquea) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-032, FR-033, FR-034, FR-035, FR-036, FR-037, FR-038, FR-039, FR-040, FR-041, FR-042, FR-119, FR-125, BR-009, BR-016, BR-022, BR-026, FR-127, BR-030, FR-131, FR-132, FR-133, FR-134, FR-135 |
| Depende de | US-001, US-002, US-003, US-004, US-005 |

## Historia

**Como** usuario final
**quiero** que, al iniciar un flujo desde un cliente, se me pida iniciar sesión y consentir solo cuando hace falta
**para** autorizar al cliente con el menor número de pasos sin perder el control de lo que comparto.

## Contexto

El servidor de autorización solo orquesta (BR-022): guarda la solicitud pendiente, delega la autenticación en `authentication` y el consentimiento en `consent-and-grants`, y luego concede los scopes. Respeta `prompt`, `max_age`, `acr_values` (ya filtrados en US-005), `login_hint` e `id_token_hint`. La solicitud pendiente vive 10 minutos (BR-026). El contrato con `authentication` está acordado ([SPEC de authentication](../../authentication/SPEC.md) v0.8.0, BR-019): el servidor de autorización redirige el navegador con el identificador opaco de la solicitud pendiente, `authentication` lee de ella `prompt`, `max_age`, `acr_values`, `login_hint` y el `sub` de `id_token_hint`, y devuelve `sub`, `auth_time`, `acr`, `amr` y `sid`, o `cancelado`, `login_required`, `account_selection_required` o `interaction_required`. El contrato con `consent-and-grants` también está acordado ([SPEC de consent-and-grants](../../consent-and-grants/SPEC.md) v0.2.0, BR-014; responde OQ-014): el servidor de autorización consulta de forma síncrona la decisión de consentimiento (`concedido`, `requerido` o `cliente_no_activo`); si es `requerido` y no hay `prompt=none`, redirige el navegador a la pantalla de consentimiento con el id opaco de la solicitud pendiente y, al volver, lee el resultado por ese id (`aceptado`, `rechazado`, `sin_decisión` o `no_encontrado`). El consentimiento es todo o nada (BR-001 de `consent-and-grants`): se conceden los scopes recortados que vienen en la respuesta. Con `sin_decisión` se muestra la página de error sin emitir el código (FR-134, respuesta a OQ-017). La historia sigue en borrador solo hasta que el usuario la re-apruebe.

## Criterios de aceptación

```gherkin
# language: es
Característica: Inicio de sesión y consentimiento

	Antecedentes:
		Dado el cliente "app-web" activo con "redirect_uri" registrada "https://app.yimall.co/callback"
		Y "app-web" tiene los scopes registrados "openid profile email"

	@FR-032 @BR-022
	Escenario: Una solicitud válida queda pendiente y se redirige a authentication
		Cuando llega una solicitud válida con "prompt=login", "max_age=300", "acr_values=mfa gold", "login_hint=ana@yimall.co" y un "id_token_hint" con "sub" igual a "u-1"
		Entonces se guarda una solicitud pendiente "req-1" con "prompt=login", "max_age=300", "acr_values=mfa", "login_hint=ana@yimall.co" y "sub" de "id_token_hint" "u-1"
		Y el navegador se redirige a "authentication" con el identificador opaco "req-1"

	@FR-033
	Escenario: Con sesión válida no se vuelve a pedir el inicio de sesión
		Dado que el usuario "u-1" tiene una sesión válida autenticada hace 120 segundos
		Cuando llega una solicitud válida sin "prompt" y con "max_age=300"
		Entonces el flujo continúa sin pedir al usuario que vuelva a autenticarse

	@FR-034
	Esquema del escenario: Reautenticación forzada
		Dado que el usuario "u-1" tiene una sesión válida autenticada hace 600 segundos
		Cuando llega una solicitud válida con "<parámetro>"
		Entonces se pide a "authentication" que vuelva a autenticar al usuario

		Ejemplos:
			| parámetro    |
			| prompt=login |
			| max_age=300  |

	@FR-035
	Escenario: Elección de cuenta
		Cuando llega una solicitud válida con "prompt=select_account"
		Entonces se pide a "authentication" que el usuario elija la cuenta

	@FR-036
	Esquema del escenario: Se consulta la decisión de consentimiento tras la autenticación
		Dado que el usuario "u-1" quedó autenticado para la solicitud pendiente "req-1" de "app-web" con "scope=openid profile" y "<prompt>"
		Cuando el servidor de autorización continúa el flujo
		Entonces consulta a "consent-and-grants" la decisión de consentimiento con "sub" "u-1", "client_id" "app-web", los scopes "openid profile", los claims pedidos y el id "req-1"
		Y le indica que la solicitud "<indicación>" "prompt=consent"

		Ejemplos:
			| prompt          | indicación |
			| prompt=consent  | incluye    |
			| sin prompt      | no incluye |

	@FR-037
	Esquema del escenario: prompt=none sin sesión utilizable
		Dado que "<situación>"
		Cuando llega una solicitud válida con "prompt=none" y "max_age=300"
		Entonces el navegador se redirige con "error=login_required"

		Ejemplos:
			| situación                                                     |
			| el usuario no tiene sesión                                    |
			| el usuario "u-1" tiene una sesión autenticada hace 600 segundos |

	@FR-038
	Escenario: prompt=none cuando falta el consentimiento
		Dado que el usuario "u-1" tiene una sesión válida
		Y la decisión de "consent-and-grants" es "requerido"
		Cuando llega una solicitud válida con "prompt=none"
		Entonces el navegador se redirige con "error=consent_required"

	@FR-039
	Escenario: prompt=none con otro usuario en la sesión
		Dado que la sesión es del usuario "u-2"
		Cuando llega una solicitud válida con "prompt=none" y un "id_token_hint" con "sub" igual a "u-1"
		Entonces el navegador se redirige con "error=login_required"

	@FR-039 @BR-016
	Escenario: prompt=none cuando hace falta otra interacción
		Dado que el usuario "u-1" tiene una sesión válida con ACR "pwd"
		Y subir a "mfa" requiere interacción del usuario
		Cuando llega una solicitud válida con "prompt=none" que exige "mfa"
		Entonces el navegador se redirige con "error=interaction_required"

	@FR-040
	Esquema del escenario: El usuario cancela o rechaza
		Cuando el usuario "<acción>"
		Entonces el navegador se redirige con "error=access_denied"

		Ejemplos:
			| acción                         |
			| cancela el inicio de sesión                                    |
			| rechaza el consentimiento y el resultado leído es "rechazado" |

	@FR-041 @BR-016
	Escenario: ACR esencial no obtenido
		Dado una solicitud con "claims" igual a {"id_token": {"acr": {"essential": true, "values": ["mfa"]}}}
		Cuando "authentication" devuelve el ACR "pwd"
		Entonces el navegador se redirige con "error=access_denied"

	@FR-125
	Escenario: prompt=none con varias cuentas posibles
		Dado una solicitud válida con "prompt=none" y ningún hint
		Cuando "authentication" devuelve "account_selection_required"
		Entonces el navegador se redirige con "error=account_selection_required"

	@FR-042 @BR-009
	Esquema del escenario: Se conceden los scopes recortados que vienen en la respuesta (todo o nada)
		Dado una solicitud cuyo recorte dejó "openid profile email"
		Cuando "consent-and-grants" <respuesta> con los scopes "openid profile email"
		Entonces los scopes concedidos son "openid profile email"

		Ejemplos:
			| respuesta                                                              |
			| responde la decisión "concedido"                                       |
			| devuelve el resultado "aceptado" porque el usuario aceptó todo lo pedido |

	@FR-042 @BR-009
	Escenario: offline_access excluido por consent-and-grants no se concede
		Dado una solicitud de un cliente tercero sin "prompt=consent" cuyo recorte dejó "openid offline_access"
		Cuando la decisión de "consent-and-grants" es "concedido" con los scopes "openid"
		Entonces los scopes concedidos son "openid"
		Y no se concede "offline_access"

	@FR-131 @BR-022
	Escenario: Hace falta el consentimiento y no hay prompt=none
		Dado que el usuario "u-1" quedó autenticado para la solicitud pendiente "req-1" sin "prompt=none"
		Cuando la decisión de "consent-and-grants" es "requerido"
		Entonces el navegador se redirige a la pantalla de consentimiento con el id opaco "req-1"

	@FR-132
	Esquema del escenario: Se lee el resultado al volver de la pantalla de consentimiento
		Dado una solicitud pendiente "req-1" cuyo recorte dejó "openid profile email"
		Cuando el navegador vuelve de "consent-and-grants" con el id "req-1"
		Y el resultado leído para "req-1" es "<resultado>"
		Entonces <efecto>

		Ejemplos:
			| resultado                                    | efecto                                                       |
			| aceptado con los scopes "openid profile email" | los scopes concedidos son "openid profile email"             |
			| rechazado                                    | el navegador se redirige con "error=access_denied"            |

	@FR-133 @BR-026
	Escenario: Resultado no encontrado
		Cuando el navegador vuelve de "consent-and-grants" con el id "req-1"
		Y el resultado leído para "req-1" es "no_encontrado"
		Entonces se muestra la página de error
		Y no se emite ningún código

	@FR-134
	Escenario: Resultado sin decisión
		Cuando el navegador vuelve de "consent-and-grants" con el id "req-1"
		Y el resultado leído para "req-1" es "sin_decisión"
		Entonces se muestra la página de error
		Y no se emite ningún código

	@FR-135
	Escenario: El cliente deja de estar activo antes de la decisión de consentimiento
		Dado que el usuario "u-1" quedó autenticado para la solicitud pendiente "req-1" de "app-web"
		Cuando la decisión de "consent-and-grants" es "cliente_no_activo"
		Entonces se muestra la página de error con código 400
		Y el navegador no se redirige

	@FR-119 @BR-026
	Esquema del escenario: La solicitud pendiente caducada o inexistente no emite código
		Dado una solicitud pendiente "<situación>"
		Cuando el usuario vuelve de "<contexto>"
		Entonces se muestra la página de error
		Y no se emite ningún código

		Ejemplos:
			| situación                    | contexto           |
			| creada hace 10 minutos       | authentication     |
			| creada hace 11 minutos       | consent-and-grants |
			| que ya no existe             | authentication     |

	@FR-127 @BR-030
	Escenario: prompt=create con una sesión válida
		Dado una sesión válida del usuario "u-1"
		Cuando llega una solicitud válida con "prompt=create"
		Entonces se guarda la solicitud pendiente con "prompt=create"
		Y el navegador se redirige a "authentication" sin usar la sesión

	@FR-039
	Escenario: prompt=none con términos nuevos sin aceptar
		Dado una solicitud válida con "prompt=none"
		Cuando "authentication" devuelve "interaction_required" porque falta aceptar los términos
		Entonces el navegador se redirige con "error=interaction_required"
```

## Reglas de negocio aplicadas

- BR-009: solo se conceden scopes que sobrevivieron al recorte.
- BR-016: ACR admitidos `pwd` y `mfa`.
- BR-022: el servidor de autorización solo orquesta; no muestra login ni consentimiento ni guarda sesiones.
- BR-026: la solicitud pendiente vive 10 minutos.
- BR-030: `prompt=create` abre el autorregistro.

## Notas de UX/UI

Las pantallas de inicio de sesión, de elección de cuenta y de consentimiento son de `authentication` y `consent-and-grants`. Este contexto solo muestra la página de error de BR-020 (FR-119).

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Solicitud pendiente | identificador aleatorio (NFR-007); vive 10 minutos | Sección 12 del SPEC |
| Redirección a `authentication` | identificador opaco de la solicitud pendiente; `authentication` lee `prompt`, `max_age`, `acr_values`, `login_hint`, `sub` de `id_token_hint` | BR-019 de `authentication` |
| Resultado de `authentication` | `sub`, `auth_time`, `acr`, `amr`, `sid`; o `cancelado`, `login_required`, `account_selection_required`, `interaction_required` | FR-003 a FR-005 de `authentication` |
| Decisión de `consent-and-grants` | entrada: `sub`, `client_id`, scopes recortados, claims pedidos, indicación de `prompt=consent`, id de la solicitud pendiente; salida: `concedido` con scopes y claims, `requerido`, `cliente_no_activo` o el error `temporarily_unavailable` | FR-001 y FR-046 de `consent-and-grants`; BR-014 de ese contexto |
| Redirección a la pantalla de consentimiento | id opaco de la solicitud pendiente | FR-131; BR-014 de `consent-and-grants` |
| Resultado de `consent-and-grants` | lectura por id de la solicitud pendiente: `aceptado` con scopes y claims, `rechazado`, `sin_decisión` o `no_encontrado` | FR-021 y FR-053 de `consent-and-grants`; BR-015 de ese contexto |

## Fuera del alcance de esta historia

- Emitir el código tras autenticar y consentir → [US-007](US-007-authorization-code-issuance.md)
- Mostrar o guardar el login y el consentimiento → contextos `authentication` y `consent-and-grants`
- `consent-and-grants` que no responde o responde `temporarily_unavailable` → [US-022](US-022-fail-closed-dependencies.md)
- Revocación de los tokens de un par al revocarse una concesión → [US-024](US-024-grant-revocation-notice.md)

## Preguntas abiertas

- Ninguna bloquea esta historia. OQ-017 respondida (2026-12-06): con `sin_decisión`, página de error sin código (FR-134).
- OQ-014 respondida (2026-12-06) con el contrato de BR-014 de `consent-and-grants`. La parte de `authentication` de OQ-001 está respondida (2026-11-26).

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el usuario autoriza con los pasos mínimos y controla lo que comparte.
- [x] **Estimable** — los contratos con `authentication` y `consent-and-grants` están acordados.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio tiene valores concretos.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [ ] Aprobada por el usuario o responsable de producto (2026-11-24; re-aprobada el 2026-12-06). Pendiente de re-aprobación por el contrato con `consent-and-grants` (2026-12-06); sigue en `draft` solo por esa re-aprobación.

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
