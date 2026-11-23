# US-015 — Emitir y revocar initial access tokens

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-070, FR-071, FR-072, FR-090, BR-004, NFR-009 |
| Depende de | ninguna (el administrador se autentica mediante el contexto `identity-and-accounts`) |

## Historia

**Como** administrador
**quiero** emitir un initial access token de un solo uso y con vencimiento, y revocarlo si todavía no se ha usado
**para** autorizar de forma explícita y acotada en el tiempo cada registro de un cliente máquina a máquina, y retirar esa autorización si ya no procede.

## Contexto

El initial access token es la única forma de registrar un cliente con `client_credentials` ([US-008](US-008-token-registration.md)). Solo el administrador lo emite, por la API de administración. Sirve para un solo intento de registro y expira 24 horas después de emitido (BR-004). La respuesta devuelve su valor y su fecha y hora de expiración. El registro guarda el token solo como hash (NFR-009). Mientras el token no se haya usado, el administrador puede revocarlo; desde ese momento queda invalidado y un registro que lo presente recibe 401 `invalid_token` (FR-090, FR-010).

Todas las operaciones de la API de administración exigen que la solicitud esté autenticada como administrador por el contexto `identity-and-accounts`, fuera del alcance de este documento; si no lo está, el registro la rechaza sin ejecutar la operación (FR-070). El código de respuesta de ese rechazo es la pregunta OQ-026, que no bloquea esta historia.

## Criterios de aceptación

```gherkin
# language: es
Característica: Emisión y revocación de initial access tokens

	@FR-071 @FR-072 @BR-004
	Escenario: El administrador emite un initial access token que expira en 24 horas
		Dado un administrador autenticado por el contexto "identity-and-accounts"
		Cuando el administrador solicita un initial access token el 2026-11-23 a las 10:00:00 UTC
		Entonces el registro emite el token
		Y devuelve su valor
		Y devuelve como fecha y hora de expiración el 2026-11-24 a las 10:00:00 UTC

	@NFR-009
	Escenario: El initial access token se guarda solo como hash
		Dado un administrador autenticado por el contexto "identity-and-accounts"
		Cuando el administrador solicita un initial access token y recibe el valor "iat-7Q2x"
		Entonces el almacenamiento guarda solo el hash de "iat-7Q2x"
		Y el valor "iat-7Q2x" en claro no aparece en el almacenamiento

	@FR-090 @BR-004
	Escenario: El administrador revoca un initial access token sin usar y deja de servir para registrar
		Dado un administrador autenticado por el contexto "identity-and-accounts"
		Y un initial access token "iat-7Q2x" emitido el 2026-11-23 a las 10:00:00 UTC y sin usar
		Cuando el administrador revoca "iat-7Q2x" el 2026-11-23 a las 12:00:00 UTC
		Entonces el registro invalida "iat-7Q2x"
		Y un registro que presente "iat-7Q2x" el 2026-11-23 a las 13:00:00 UTC recibe código 401 y el error "invalid_token"
		Y no se crea ningún cliente

	# El código de respuesta del rechazo es la pregunta OQ-026.
	@FR-070
	Esquema del escenario: Una solicitud que no está autenticada como administrador no emite ningún token
		Dado una solicitud a la API de administración <credencial>
		Cuando la solicitud pide un initial access token
		Entonces el registro la rechaza sin ejecutar la operación
		Y no se emite ningún initial access token

		Ejemplos:
			| credencial                                                                                  |
			| sin ninguna credencial                                                                      |
			| autenticada por el contexto "identity-and-accounts" como un usuario que no es administrador |

	# El código de respuesta del rechazo es la pregunta OQ-026.
	@FR-070 @FR-090
	Escenario: Una solicitud sin credenciales de administrador no revoca el token
		Dado un initial access token "iat-7Q2x" emitido y sin usar
		Y una solicitud a la API de administración sin ninguna credencial
		Cuando la solicitud pide revocar "iat-7Q2x"
		Entonces el registro la rechaza sin ejecutar la operación
		Y "iat-7Q2x" sigue siendo válido para un registro con token
```

> **Nota (OQ-026):** el código y el error con que la API de administración rechaza una solicitud no autenticada como administrador es la pregunta OQ-026. No bloquea la historia: los escenarios exigen el rechazo sin ejecutar la operación, no un código concreto. El SPEC tampoco define la respuesta si el administrador intenta revocar un token ya usado; BR-004 solo permite revocarlo mientras no se haya usado.

## Reglas de negocio aplicadas

- BR-004: un initial access token sirve para un solo intento de registro, aunque ese intento falle en la validación, y expira 24 horas después de emitido. El administrador puede revocarlo mientras no se haya usado.

## Notas de UX/UI

N/A — el MVP solo ofrece la API de administración; la consola web es [PROP-002](../proposals/PROP-002-admin-web-console.md).

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| API de administración: emitir initial access token | Solicitud autenticada como administrador por `identity-and-accounts` | Contrato por definir en el diseño (SPEC, sección 15) |
| API de administración: revocar initial access token | Solicitud autenticada como administrador; token sin usar | FR-090 |
| Respuesta | Valor del token y fecha y hora de expiración | FR-071 |
| Expiración | Emisión + 24 horas | FR-072; el instante exacto de las 24 h es la pregunta OQ-025 |
| Almacenamiento del token | Solo el hash | NFR-009 |
| Rechazo por falta de autenticación | Sin ejecutar la operación | FR-070; código: OQ-026 |

## Fuera del alcance de esta historia

- Uso del token en el registro y su marca de usado → [US-008](US-008-token-registration.md)
- Rechazo en el registro de un token revocado (FR-010) → [US-008](US-008-token-registration.md)
- Eventos de auditoría de la emisión y de la revocación (FR-088) → [US-021](US-021-audit-trail.md)

## Preguntas abiertas

- ninguna (OQ-025 y OQ-026, sobre el instante exacto de expiración y el código de rechazo, no bloquean esta historia)

## Verificación INVEST

- [x] **Independiente** — no depende de otras historias del registro.
- [x] **Negociable** — describe la necesidad, no el contrato de la API.
- [x] **Valiosa** — habilita el registro controlado de clientes máquina a máquina.
- [x] **Estimable** — el comportamiento está definido en el SPEC; la autenticación la resuelve `identity-and-accounts`.
- [x] **Pequeña** — dos operaciones acotadas.
- [x] **Comprobable** — cada criterio de aceptación es verificable.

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
