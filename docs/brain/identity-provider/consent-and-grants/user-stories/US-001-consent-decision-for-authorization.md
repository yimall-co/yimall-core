# US-001 — Decisión de consentimiento para `authorization`

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-001, FR-003, FR-004, FR-007, FR-008, FR-044, FR-046, BR-008, BR-009, BR-010, BR-011, BR-014 |
| Depende de | ninguna |

## Historia

**Como** `authorization` (sistema)
**quiero** consultar de forma síncrona si un usuario final ya concedió a un cliente lo que pide
**para** emitir el código sin volver a preguntar lo ya aceptado, o saber que debo llevar al usuario a la pantalla de consentimiento.

## Contexto

Esta historia implementa el primer paso del contrato con `authorization` (BR-014), que responde la OQ-014 de `authorization`. `authorization` consulta la decisión después de recortar los scopes y de obtener el `sub` de `authentication` (sección 8 del SPEC). La consulta lleva `sub`, `client_id`, scopes recortados, claims pedidos con el parámetro `claims`, la indicación de si `prompt` incluye `consent` y el id de la solicitud pendiente (FR-001). La respuesta es exactamente una de `concedido` con scopes y claims, `requerido` o `cliente_no_activo`, o el error `temporarily_unavailable` si `client-registry` no responde (FR-046; sección 15).

En cada decisión se consulta el cliente a `client-registry` en ese momento (FR-044; FR-085 de `client-registry`). La decisión es una consulta pura: no muestra pantallas ni modifica concesiones (FR-008), lo que permite usarla con `prompt=none`; el error `consent_required` lo genera `authorization` (FR-038 de `authorization`).

Los casos de clientes propios (US-002), `prompt=consent` y `offline_access` (US-003) se cubren en sus historias. Cambios exigidos en `authorization` (sección 16 del SPEC): tratar la decisión `cliente_no_activo` y el error `temporarily_unavailable` (FR-121 de `authorization`).

## Criterios de aceptación

```gherkin
# language: es
Característica: Decisión de consentimiento para authorization

	Antecedentes:
		Dado el cliente "app-fletes" activo con nivel de confianza "tercero"
		Y "app-fletes" tiene los scopes registrados "openid profile email"
		Y el usuario final con "sub" "7f3c…" tiene una cuenta activa

	@FR-001 @FR-003 @BR-014
	Escenario: La concesión cubre lo pedido y se responde concedido
		Dado que la concesión de "7f3c…" para "app-fletes" contiene "openid profile email"
		Cuando "authorization" consulta la decisión con "sub" "7f3c…", "client_id" "app-fletes", scopes "openid profile", sin claims, sin "prompt=consent" y la solicitud pendiente "req-1"
		Entonces la respuesta es "concedido" con los scopes "openid profile" y sin claims

	@FR-001 @FR-004
	Escenario: Sin concesión se responde requerido
		Dado que "7f3c…" no tiene concesión para "app-fletes"
		Cuando "authorization" consulta la decisión con scopes "openid profile" y sin "prompt=consent"
		Entonces la respuesta es "requerido"

	@FR-004
	Escenario: Falta un scope en la concesión
		Dado que la concesión de "7f3c…" para "app-fletes" contiene "openid profile"
		Cuando "authorization" consulta la decisión con scopes "openid profile email" y sin "prompt=consent"
		Entonces la respuesta es "requerido"

	@FR-003 @FR-004 @BR-010
	Esquema del escenario: Los claims pedidos cuentan igual que los scopes
		Dado que la concesión de "7f3c…" para "app-fletes" contiene los scopes "openid profile" y los claims "<claims en la concesión>"
		Cuando "authorization" consulta la decisión con scopes "openid profile" y el parámetro "claims" igual a {"userinfo":{"phone_number":null}}
		Entonces la respuesta es "<decisión>"

		Ejemplos:
			| claims en la concesión | decisión                                              |
			| phone_number           | concedido con "openid profile" y el claim "phone_number" |
			| ninguno                | requerido                                             |

	@FR-001
	Escenario: Una solicitud sin claims solo evalúa scopes
		Dado que la concesión de "7f3c…" para "app-fletes" contiene "openid profile" y ningún claim
		Cuando "authorization" consulta la decisión con scopes "openid profile" y sin el parámetro "claims"
		Entonces la respuesta es "concedido" con los scopes "openid profile" y sin claims

	@FR-001 @BR-009
	Escenario: El parámetro resource no forma parte de la decisión
		Dado que la concesión de "7f3c…" para "app-fletes" contiene "openid profile"
		Cuando "authorization" consulta la decisión con scopes "openid profile" para una solicitud que llevaba "resource=https://api.fletes.co"
		Entonces la respuesta es "concedido" con los scopes "openid profile"
		Y la concesión no guarda ningún valor de "resource"

	@FR-007 @FR-044 @BR-008
	Esquema del escenario: Cliente no activo en el momento de la decisión
		Dado que la concesión de "7f3c…" para "app-fletes" contiene "openid profile"
		Y "client-registry" responde en ese momento que "app-fletes" está "<estado>"
		Cuando "authorization" consulta la decisión con scopes "openid profile"
		Entonces la respuesta es "cliente_no_activo"
		Y no se concede ningún scope ni claim

		Ejemplos:
			| estado     |
			| suspendido |
			| revocado   |

	@FR-008
	Escenario: Responder la decisión no modifica concesiones ni muestra pantallas
		Dado que la concesión de "7f3c…" para "app-fletes" contiene "openid profile"
		Cuando "authorization" consulta la decisión con scopes "openid profile email"
		Entonces la respuesta es "requerido"
		Y la concesión sigue conteniendo exactamente "openid profile"
		Y no se muestra ninguna pantalla al usuario

	@FR-046 @BR-011
	Escenario: client-registry no responde a tiempo
		Dado que "client-registry" no responde en 2 segundos
		Cuando "authorization" consulta la decisión con scopes "openid profile"
		Entonces la respuesta a "authorization" es el error "temporarily_unavailable"
		Y no se concede ningún scope ni claim
```

## Reglas de negocio aplicadas

- BR-008: un cliente no activo no recibe consentimiento; el estado se consulta en el momento.
- BR-009: el parámetro `resource` no forma parte del consentimiento ni de la concesión.
- BR-010: los claims pedidos con `claims` se evalúan igual que los scopes; uno ausente de la concesión cuenta como nuevo.
- BR-011: se espera 2 segundos a cada dependencia; si no responde, no se concede nada.
- BR-014: contrato con `authorization`, paso (1): consulta síncrona de la decisión.

## Notas de UX/UI

N/A — interfaz entre sistemas, sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Entrada de la decisión | `sub`, `client_id`, scopes recortados, claims pedidos, indicación de `prompt=consent`, id de la solicitud pendiente | FR-001 |
| Salida de la decisión | `concedido` (scopes y claims) \| `requerido` \| `cliente_no_activo` \| error `temporarily_unavailable` | FR-001, FR-046; sección 15 del SPEC |
| Consulta a `client-registry` | estado, nivel de confianza, metadatos, scopes registrados | FR-044; FR-085 de `client-registry` |

## Fuera del alcance de esta historia

- Clientes de nivel `propio` → [US-002](US-002-first-party-clients-skip-consent.md)
- `prompt=consent` y `offline_access` → [US-003](US-003-prompt-consent-and-offline-access.md)
- Decisión tras una revocación (FR-037) → [US-006](US-006-end-user-grant-management.md)
- Flujo de dispositivo → [US-012](US-012-device-flow-consent.md)
- Consentimiento por `resource` → [PROP-002](../proposals/PROP-002-resource-consent.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — no depende de otras historias de este contexto.
- [x] **Negociable** — describe el contrato, no la implementación.
- [x] **Valiosa** — `authorization` puede cerrar el flujo con consentimiento recordado.
- [x] **Estimable** — el contrato está definido en BR-014 y FR-001.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio es una prueba automatizable.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [ ] Aprobada por el usuario o responsable de producto.

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
