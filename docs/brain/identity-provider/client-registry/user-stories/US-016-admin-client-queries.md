# US-016 — Consultar clientes y eventos de auditoría como administrador

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-070, FR-073, FR-074, FR-091, FR-094, BR-018, BR-022, FR-096 |
| Depende de | US-001; US-021 para los eventos de auditoría que se consultan |

## Historia

**Como** administrador
**quiero** consultar la lista de clientes, el detalle de cada uno y los eventos de auditoría
**para** supervisar quién está registrado, con qué nivel de confianza, en qué estado y por qué vía, y decidir sobre cada cliente con información completa.

## Contexto

La API de administración ofrece tres consultas (SPEC, secciones 10.8 y 10.11): la lista de clientes, con un resumen por cliente; el detalle de un cliente por `client_id`, con sus metadatos, su estado, su nivel de confianza y su origen del registro; y los eventos de auditoría, cada uno con su tipo, su fecha y hora, su actor y el `client_id` o el identificador del initial access token afectado (FR-091, FR-089). Ninguna consulta devuelve el `client_secret`, que solo se guarda como hash (NFR-002).

El administrador consulta, pero no modifica los metadatos de un cliente: solo el propio cliente los cambia por la RFC 7592 (BR-018).

Todas las operaciones de la API de administración exigen que la solicitud esté autenticada como administrador por el contexto `identity-and-accounts`; si no lo está, el registro responde 401 `unauthenticated` o 403 `forbidden` sin ejecutar la operación (FR-070). La consulta de un `client_id` inexistente responde 404 `not_found` (FR-094). Códigos de BR-022.

## Criterios de aceptación

```gherkin
# language: es
Característica: Consultas de clientes del administrador

	Antecedentes:
		Dado un administrador autenticado por el contexto "identity-and-accounts"
		Y los clientes registrados:
			| client_id                          | client_name     | estado     | nivel de confianza | origen del registro | fecha de registro    |
			| c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d | Panel de flota  | activo     | propio             | abierto             | 2026-11-20T09:00:00Z |
			| e51c90f3b7d2a8e6c4f0b9d1a5e3c7f2b8 | Bot de WhatsApp | suspendido | tercero            | con token           | 2026-11-21T15:30:00Z |

	@FR-073
	Escenario: La lista de clientes muestra el resumen de cada cliente
		Cuando el administrador consulta la lista de clientes
		Entonces el registro devuelve para "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" su client_name "Panel de flota", estado activo, nivel de confianza propio, origen del registro abierto y fecha de registro 2026-11-20T09:00:00Z
		Y devuelve para "e51c90f3b7d2a8e6c4f0b9d1a5e3c7f2b8" su client_name "Bot de WhatsApp", estado suspendido, nivel de confianza tercero, origen del registro con token y fecha de registro 2026-11-21T15:30:00Z

	@FR-074
	Escenario: El detalle de un cliente incluye metadatos, estado, nivel y origen
		Cuando el administrador consulta el cliente "e51c90f3b7d2a8e6c4f0b9d1a5e3c7f2b8"
		Entonces el registro devuelve sus metadatos registrados
		Y devuelve su estado suspendido, su nivel de confianza tercero y su origen del registro con token

	@FR-074
	Escenario: El detalle de un cliente nunca incluye el client_secret
		Dado que el cliente "e51c90f3b7d2a8e6c4f0b9d1a5e3c7f2b8" usa el método "client_secret_basic"
		Cuando el administrador consulta el cliente "e51c90f3b7d2a8e6c4f0b9d1a5e3c7f2b8"
		Entonces la respuesta no incluye "client_secret"

	@FR-091
	Escenario: El administrador consulta los eventos de auditoría con sus datos
		Dado que el registro guardó estos eventos de auditoría:
			| tipo de evento                  | fecha y hora         | actor         | afectado                           |
			| registro                        | 2026-11-21T15:30:00Z | integrador    | e51c90f3b7d2a8e6c4f0b9d1a5e3c7f2b8 |
			| suspensión                      | 2026-11-22T08:00:00Z | administrador | e51c90f3b7d2a8e6c4f0b9d1a5e3c7f2b8 |
			| emisión de initial access token | 2026-11-23T10:00:00Z | administrador | iat-id-0042                        |
		Cuando el administrador consulta los eventos de auditoría
		Entonces el registro devuelve los tres eventos
		Y cada evento incluye su tipo, su fecha y hora, su actor y el "client_id" o el identificador del initial access token afectado

	@BR-018
	Escenario: El administrador no puede modificar los metadatos de un cliente
		Cuando el administrador intenta cambiar el client_name del cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" a "Panel nuevo" por la API de administración
		Entonces el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" conserva el client_name "Panel de flota"
		Y conserva el resto de sus metadatos registrados

	@FR-070
	Esquema del escenario: Una consulta que no está autenticada como administrador se rechaza
		Dado una solicitud a la API de administración sin ninguna credencial
		Cuando la solicitud pide <consulta>
		Entonces el registro responde con código 401 y el error "unauthenticated" sin ejecutar la operación
		Y no devuelve <datos>

		Ejemplos:
			| consulta                                        | datos                      |
			| la lista de clientes                            | ningún cliente             |
			| el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" | los datos de ese cliente   |
			| los eventos de auditoría                        | ningún evento de auditoría |

	@FR-070 @BR-022
	Escenario: Una consulta de alguien que no es administrador se rechaza
		Dado una solicitud autenticada por el contexto "identity-and-accounts" como un usuario que no es administrador
		Cuando la solicitud pide la lista de clientes
		Entonces el registro responde con código 403 y el error "forbidden" sin ejecutar la operación

	@FR-094 @BR-022
	Escenario: La consulta de un client_id inexistente responde 404
		Cuando el administrador consulta el cliente "zzzz0000000000000000000000000000zz"
		Entonces el registro responde con código 404 y el error "not_found"

	@FR-096 @BR-022
	Escenario: Administrador autenticado sin mfa
		Dado un access token válido con "acr=pwd" de una cuenta administradora activa
		Cuando consulta la lista de clientes o los eventos de auditoría
		Entonces se responde 401 con el error "insufficient_user_authentication"
		Y la cabecera "WWW-Authenticate" contiene "insufficient_user_authentication" y 'acr_values="mfa"'
		Y no se devuelve ningún dato
```

## Reglas de negocio aplicadas

- BR-018: el administrador no modifica los metadatos de un cliente; solo el propio cliente los cambia (RFC 7592).
- Los valores de estado (BR-009) y nivel de confianza (BR-001) se consultan aquí; sus cambios están en otras historias.
- BR-022 y FR-096: un administrador autenticado sin `mfa` recibe 401 `insufficient_user_authentication` (RFC 9470).

## Notas de UX/UI

N/A — el MVP solo ofrece la API de administración; la consola web es [PROP-002](../proposals/PROP-002-admin-web-console.md).

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| API de administración: lista de clientes | Por cliente: `client_id`, `client_name`, estado, nivel de confianza, origen del registro, fecha de registro | FR-073 |
| API de administración: cliente por `client_id` | Metadatos, estado, nivel de confianza, origen del registro; sin `client_secret` | FR-074 |
| API de administración: eventos de auditoría | Por evento: tipo, fecha y hora, actor y `client_id` o identificador del initial access token | FR-091, FR-089 |
| Autenticación | Administrador autenticado por `identity-and-accounts` | FR-070; 401 `unauthenticated` o 403 `forbidden`; `client_id` inexistente: 404 `not_found` (FR-094, BR-022) |

## Fuera del alcance de esta historia

- Cambios de estado → [US-017](US-017-admin-client-status.md)
- Cambios de nivel de confianza → [US-018](US-018-admin-trust-level.md)
- Registro de los eventos de auditoría → [US-021](US-021-audit-trail.md)
- Cambio de metadatos por el propio cliente → [US-012](US-012-update-client-registration.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — solo necesita clientes creados por US-001 y eventos guardados por US-021.
- [x] **Negociable** — describe la necesidad, no el contrato de la API.
- [x] **Valiosa** — da al administrador visibilidad sobre todos los clientes y su historial.
- [x] **Estimable** — el comportamiento está definido en el SPEC; la autenticación la resuelve `identity-and-accounts`.
- [x] **Pequeña** — tres consultas.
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
