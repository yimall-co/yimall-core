# US-001 — Recibir la solicitud pendiente y devolver el resultado a `authorization`

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-001, FR-002, FR-003, FR-004, FR-005, BR-005, BR-019 |
| Depende de | ninguna |

## Historia

**Como** `authorization`
**quiero** entregar al servicio de autenticación una solicitud pendiente por redirección y recibir de vuelta un resultado de autenticación estable
**para** poder continuar el flujo OAuth 2.0 / OpenID Connect (consentimiento y emisión del código) sin saber cómo se autenticó el usuario.

## Contexto

`authorization` valida la solicitud, la guarda como pendiente (vive 10 minutos, BR-026 de `authorization`) y redirige el navegador a la pantalla de inicio de sesión con el identificador opaco de esa solicitud (BR-019). El servicio de autenticación lee de ella `prompt`, `max_age`, los `acr_values` admitidos, `login_hint` y el `sub` de `id_token_hint`, y al terminar registra el resultado en la solicitud pendiente y redirige al punto de retorno de `authorization` ("devolver a `authorization`", convenciones del SPEC).

El resultado es `sub`, `auth_time`, `acr`, `amr` y `sid`, o un resultado sin usuario: `cancelado`, `login_required`, `account_selection_required` o `interaction_required` (glosario y sección 15 del SPEC). Esta historia fija el contrato; cuándo se produce cada error con `prompt=none` lo detalla [US-002](US-002-account-resolution-sso-and-prompt.md).

## Criterios de aceptación

```gherkin
# language: es
Característica: Contrato con authorization

	Antecedentes:
		Dado el cliente "app-web"
		Y la cuenta "u-42" con correo "ana@trucker.co"

	@FR-001 @BR-019
	Escenario: Se leen los parámetros de la solicitud pendiente
		Dado una solicitud pendiente "req-1" creada hace 1 minuto con "prompt=login", "max_age=300", "acr_values=mfa", "login_hint=ana@trucker.co" y un "id_token_hint" con "sub" igual a "u-42"
		Cuando "authorization" redirige el navegador a la pantalla de inicio de sesión con el identificador "req-1"
		Entonces el servicio de autenticación usa "prompt=login", "max_age=300", "acr_values=mfa", "login_hint=ana@trucker.co" y el "sub" esperado "u-42"

	@FR-002
	Esquema del escenario: Solicitud pendiente inexistente o expirada
		Dado <situación>
		Cuando el navegador llega a la pantalla de inicio de sesión con el identificador "req-9"
		Entonces se muestra la página de error
		Y el usuario no queda autenticado

		Ejemplos:
			| situación                                          |
			| que no existe ninguna solicitud pendiente "req-9" |
			| la solicitud pendiente "req-9" creada hace 11 minutos |

	@FR-003 @BR-005
	Escenario: Resultado de un usuario autenticado
		Dado una solicitud pendiente "req-1" vigente
		Cuando el usuario "u-42" queda autenticado a las 10:00:00 UTC con contraseña y TOTP en la sesión "s-1"
		Entonces se registra en "req-1" el resultado con "sub=u-42", "auth_time" 10:00:00 UTC, "acr=mfa", "amr=[\"pwd\",\"otp\",\"mfa\"]" y "sid=s-1"
		Y el navegador se redirige al punto de retorno de "authorization"

	@FR-004
	Esquema del escenario: El usuario cancela en cualquier pantalla
		Dado una solicitud pendiente "req-1" vigente
		Cuando el usuario cancela en la pantalla "<pantalla>"
		Entonces se devuelve a "authorization" el resultado "cancelado"
		Y el usuario no queda autenticado

		Ejemplos:
			| pantalla              |
			| inicio de sesión      |
			| selección de cuenta   |
			| segundo factor        |
			| inscripción de factor |

	@FR-005
	Escenario: Con prompt=none no se muestran pantallas
		Dado una solicitud pendiente "req-2" con "prompt=none"
		Y el navegador no tiene ninguna sesión válida
		Cuando el navegador llega a la pantalla de inicio de sesión con el identificador "req-2"
		Entonces se devuelve a "authorization" el error "login_required"
		Y no se muestra ninguna pantalla al usuario
```

## Reglas de negocio aplicadas

- BR-005: `acr` y `amr` según los métodos usados; `amr` se entrega a `authorization`.
- BR-019: el control se pasa por redirección del navegador con el identificador opaco de la solicitud pendiente.
- BR-026 de `authorization`: la solicitud pendiente vive 10 minutos.

## Notas de UX/UI

Ninguna pantalla propia; la página de error es la de la BR-020 de `authorization` (mensaje genérico e identificador de correlación). Todas las pantallas del flujo ofrecen cancelar.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Identificador de la solicitud pendiente | opaco | Llega en la redirección de `authorization` |
| Parámetros leídos | `prompt`, `max_age`, `acr_values` admitidos, `login_hint`, `sub` de `id_token_hint` | Ya validados por `authorization` (sección 8 del SPEC) |
| Resultado con usuario | `sub`, `auth_time`, `acr` (`pwd` \| `mfa`), `amr`, `sid` | Sección 15 del SPEC |
| Resultado sin usuario | `cancelado`, `login_required`, `account_selection_required`, `interaction_required` | Sección 15 del SPEC |

## Fuera del alcance de esta historia

- Decidir la cuenta, el SSO y los errores de `prompt=none` → [US-002](US-002-account-resolution-sso-and-prompt.md)
- `authorization` no responde al leer la solicitud → [US-014](US-014-fail-closed-dependencies.md)
- Traducir el resultado a errores OAuth (`access_denied`, etc.) → contexto `authorization`

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — es la base del contrato; no depende de otras historias.
- [x] **Negociable** — describe el contrato, no su implementación.
- [x] **Valiosa** — desbloquea la parte de `authentication` de la OQ-001 de `authorization`.
- [x] **Estimable** — los campos del contrato están definidos.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio se verifica con pruebas.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (división MVP aprobada el 2026-11-26).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
