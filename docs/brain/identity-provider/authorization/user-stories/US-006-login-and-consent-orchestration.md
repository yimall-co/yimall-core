# US-006 — Orquestar el inicio de sesión y el consentimiento

| Campo | Valor |
|---|---|
| Estado | `draft` (aprobada el 2026-11-24 y de nuevo el 2026-12-06; bloqueada por OQ-014 para el consentimiento) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-032, FR-033, FR-034, FR-035, FR-036, FR-037, FR-038, FR-039, FR-040, FR-041, FR-042, FR-119, FR-125, BR-009, BR-016, BR-022, BR-026, FR-127, BR-030 |
| Depende de | US-001, US-002, US-003, US-004, US-005 |

## Historia

**Como** usuario final
**quiero** que, al iniciar un flujo desde un cliente, se me pida iniciar sesión y consentir solo cuando hace falta
**para** autorizar al cliente con el menor número de pasos sin perder el control de lo que comparto.

## Contexto

El servidor de autorización solo orquesta (BR-022): guarda la solicitud pendiente, delega la autenticación en `authentication` y el consentimiento en `consent-and-grants`, y luego concede los scopes. Respeta `prompt`, `max_age`, `acr_values` (ya filtrados en US-005), `login_hint` e `id_token_hint`. La solicitud pendiente vive 10 minutos (BR-026). El contrato con `authentication` está acordado ([SPEC de authentication](../../authentication/SPEC.md) v0.8.0, BR-019): el servidor de autorización redirige el navegador con el identificador opaco de la solicitud pendiente, `authentication` lee de ella `prompt`, `max_age`, `acr_values`, `login_hint` y el `sub` de `id_token_hint`, y devuelve `sub`, `auth_time`, `acr`, `amr` y `sid`, o `cancelado`, `login_required`, `account_selection_required` o `interaction_required`. El contrato con `consent-and-grants` es la pregunta abierta OQ-014, que bloquea FR-036, FR-038, FR-042 y la parte de consentimiento de FR-040; por eso la historia sigue en borrador. FR-119 solo se puede probar de extremo a extremo desde `consent-and-grants` con ese contrato.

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
	Esquema del escenario: Se pide el consentimiento tras la autenticación
		Dado que el usuario "u-1" quedó autenticado para una solicitud con "scope=openid profile" y "<prompt>"
		Cuando el servidor de autorización continúa el flujo
		Entonces pide a "consent-and-grants" el consentimiento de "openid profile" y de los claims pedidos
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
		Y "consent-and-grants" indica que hace falta el consentimiento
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
			| cancela el inicio de sesión    |
			| rechaza el consentimiento      |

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
	Escenario: Se conceden solo los scopes recortados y consentidos
		Dado una solicitud cuyo recorte dejó "openid profile email"
		Cuando "consent-and-grants" devuelve como consentidos "openid profile"
		Entonces los scopes concedidos son "openid profile"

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
| Petición y resultado de `consent-and-grants` | scopes y claims; indicación de `prompt=consent` / scopes y claims consentidos | Contrato en OQ-014 |

## Fuera del alcance de esta historia

- Emitir el código tras autenticar y consentir → [US-007](US-007-authorization-code-issuance.md)
- Mostrar o guardar el login y el consentimiento → contextos `authentication` y `consent-and-grants`

## Preguntas abiertas

- OQ-014: contrato con `consent-and-grants`; bloquea FR-036, FR-038, FR-042 y la parte de consentimiento de FR-040. También deja sin definir el comportamiento cuando `consent-and-grants` no responde (sección 13 del SPEC). La parte de `authentication` de OQ-001 está respondida (2026-11-26).

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el usuario autoriza con los pasos mínimos y controla lo que comparte.
- [ ] **Estimable** — falta el contrato con `consent-and-grants` (OQ-014).
- [x] **Pequeña** — cabe en una iteración.
- [ ] **Comprobable** — FR-036, FR-038, FR-042 y la parte de consentimiento de FR-040 no se pueden verificar sin OQ-014.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [ ] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (2026-11-24; re-aprobada el 2026-12-06). Sigue en `draft` por OQ-014.

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
