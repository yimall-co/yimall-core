# US-017 — Suspender, reactivar y revocar clientes

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-066, FR-068, FR-070, FR-075, FR-076, FR-077, FR-078, FR-079, FR-094, BR-009, BR-022, FR-096 |
| Depende de | US-001 |

## Historia

**Como** administrador
**quiero** suspender, reactivar y revocar clientes
**para** cortar en cualquier momento a un cliente sospechoso o en desuso, de forma reversible o definitiva según el caso.

## Contexto

Estados del cliente (BR-009, SPEC, sección 11):

- activo ↔ suspendido: reversible; el administrador suspende y reactiva.
- activo o suspendido → revocado: definitivo; lo hace el administrador o el propio cliente al eliminarse ([US-014](US-014-delete-client-registration.md)).

Cualquier transición que no exista (por ejemplo, reactivar un cliente activo) se rechaza sin cambiar el estado, y un cliente revocado ya no admite cambios de estado. Cuando un cliente pasa a revocado, su registration access token se invalida (FR-066). Desde la revocación, el cliente no obtiene acceso, porque los contextos internos consultan su estado de forma síncrona (BR-019, [US-020](US-020-internal-client-lookup.md)); la suspensión también le quita el acceso de inmediato y revoca para siempre sus tokens ya emitidos (respuesta a OQ-029; BR-012 de `authorization`). El administrador se autentica mediante el contexto `identity-and-accounts`; una solicitud que no esté autenticada como administrador se rechaza sin ejecutar la operación (FR-070).

## Criterios de aceptación

```gherkin
# language: es
Característica: Cambios de estado de un cliente por el administrador

	Antecedentes:
		Dado un administrador autenticado por el contexto "identity-and-accounts"

	@FR-075 @BR-009
	Escenario: Suspender un cliente activo lo deja suspendido
		Dado un cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" en estado activo
		Cuando el administrador suspende el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Entonces el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" queda en estado suspendido

	@FR-076 @BR-009
	Escenario: Reactivar un cliente suspendido lo deja activo
		Dado un cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" en estado suspendido
		Cuando el administrador reactiva el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Entonces el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" queda en estado activo

	@FR-077 @FR-066 @BR-009
	Esquema del escenario: Revocar un cliente activo o suspendido lo deja revocado
		Dado un cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" en estado <estado inicial> con registration access token "rat-a1"
		Cuando el administrador revoca el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Entonces el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" queda en estado revocado
		Y una lectura de su endpoint de configuración con "rat-a1" recibe código 401 y el error "invalid_token"

		Ejemplos:
			| estado inicial |
			| activo         |
			| suspendido     |

	@FR-078 @BR-009
	Esquema del escenario: Un cliente revocado no admite cambios de estado
		Dado un cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" en estado revocado
		Cuando el administrador intenta <operación> el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Entonces el registro responde con código 409 y el error "invalid_state_transition"
		Y el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" sigue en estado revocado

		Ejemplos:
			| operación |
			| suspender |
			| reactivar |
			| revocar   |

	@FR-079 @BR-009
	Esquema del escenario: Una transición de estado inexistente se rechaza sin cambiar el estado
		Dado un cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" en estado <estado>
		Cuando el administrador intenta <operación> el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Entonces el registro responde con código 409 y el error "invalid_state_transition"
		Y el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" sigue en estado <estado>

		Ejemplos:
			| estado     | operación |
			| activo     | reactivar |
			| suspendido | suspender |

	@FR-077 @FR-068
	Escenario: Si el administrador revoca antes que una actualización del cliente, la actualización recibe 401
		Dado un cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" en estado activo con registration access token "rat-a1"
		Y que el administrador revoca el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" antes de que se procese una actualización enviada con "rat-a1"
		Cuando el registro procesa la actualización
		Entonces el registro responde a la actualización con código 401 y el error "invalid_token"

	@FR-070
	Escenario: Un cambio de estado sin credenciales de administrador se rechaza
		Dado un cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" en estado activo
		Y una solicitud a la API de administración sin ninguna credencial que pide suspender "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Cuando el registro procesa la solicitud
		Entonces el registro responde con código 401 y el error "unauthenticated" sin ejecutar la operación
		Y el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" sigue en estado activo

	@FR-094 @BR-022
	Escenario: Un cambio de estado de un client_id inexistente responde 404
		Cuando el administrador intenta suspender el cliente "zzzz0000000000000000000000000000zz"
		Entonces el registro responde con código 404 y el error "not_found"

	@FR-096 @BR-022
	Escenario: Administrador autenticado sin mfa
		Dado un access token válido con "acr=pwd" de una cuenta administradora activa
		Cuando pide suspender el cliente "app-web"
		Entonces se responde 401 con el error "insufficient_user_authentication"
		Y la cabecera "WWW-Authenticate" contiene "insufficient_user_authentication" y 'acr_values="mfa"'
		Y el estado del cliente no cambia
```

## Reglas de negocio aplicadas

- BR-009: activo ↔ suspendido (reversible); activo o suspendido → revocado (definitivo).
- BR-022 y FR-096: un administrador autenticado sin `mfa` recibe 401 `insufficient_user_authentication` (RFC 9470).

## Notas de UX/UI

N/A — el MVP solo ofrece la API de administración; la consola web es [PROP-002](../proposals/PROP-002-admin-web-console.md).

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| API de administración: suspender | Solo desde activo | FR-075 |
| API de administración: reactivar | Solo desde suspendido | FR-076 |
| API de administración: revocar | Desde activo o suspendido | FR-077 |
| Rechazo | Transición inexistente o cliente revocado | FR-078, FR-079; 409 `invalid_state_transition`; `client_id` inexistente: 404 `not_found` (FR-094, BR-022) |
| Autenticación | Administrador autenticado por `identity-and-accounts` | FR-070; 401 `unauthenticated` o 403 `forbidden` (BR-022) |

## Fuera del alcance de esta historia

- Bloqueo del endpoint de configuración para clientes suspendidos (403) → [US-011](US-011-read-client-registration.md)
- Revocación por eliminación del propio cliente → [US-014](US-014-delete-client-registration.md)
- Cambios de nivel de confianza, incluido su rechazo en clientes revocados → [US-018](US-018-admin-trust-level.md)
- Negación del acceso a un cliente revocado desde ese momento (BR-019) → [US-020](US-020-internal-client-lookup.md); revocación de los tokens de un cliente suspendido (BR-012 de `authorization`).
- Eventos de auditoría de los cambios de estado → [US-021](US-021-audit-trail.md)

## Preguntas abiertas

- ninguna (OQ-029 respondida el 2026-11-24)

## Verificación INVEST

- [x] **Independiente** — solo necesita clientes creados por US-001.
- [x] **Negociable** — describe la necesidad, no el contrato de la API.
- [x] **Valiosa** — el administrador corta clientes en cualquier momento.
- [x] **Estimable** — el comportamiento está definido en el SPEC; la autenticación la resuelve `identity-and-accounts`.
- [x] **Pequeña** — tres transiciones y sus rechazos.
- [x] **Comprobable** — cada criterio de aceptación es verificable.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (2026-12-06).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
