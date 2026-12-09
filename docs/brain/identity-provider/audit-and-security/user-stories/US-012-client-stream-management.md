# US-012 — Gestión del stream por el cliente receptor

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-037, FR-038, FR-039, FR-040, FR-041, FR-042, FR-043, FR-044, FR-045, FR-046, FR-070, FR-071, FR-083, BR-012, BR-013, BR-020, BR-027, BR-028 |
| Depende de | US-011 |

## Historia

**Como** cliente receptor
**quiero** crear, consultar, cambiar, verificar y eliminar mi stream de señales
**para** recibir solo los eventos que me interesan por el método que mejor me sirve.

## Contexto

El cliente presenta un access token obtenido con `client_credentials` y el scope `ssf.manage`, que se valida con la introspección de `authorization` (FR-137 de `authorization`); su cliente debe ser confidencial y estar activo según `client-registry` (FR-037). Crea un único stream con método push o poll y los eventos pedidos, en estado `enabled` (FR-038); un segundo intento responde 409 (FR-039). Puede leer (FR-040), actualizar (FR-041) y eliminar (FR-042) la configuración, leer el estado (FR-043), cambiarlo (FR-044) y pedir un evento de verificación con `state` (FR-045). Solo recibe los eventos que pidió y que el transmisor emite (FR-046). El scope `ssf.manage` sigue la excepción de BR-020 (responde OQ-001): cualquier cliente confidencial activo, `propio` o `tercero`, puede pedirlo y usar `client_credentials` solo con ese scope. Mientras el stream está en `paused` o `disabled`, los SETs se descartan y se auditan (FR-070); el cliente no puede volver a `enabled` un stream que deshabilitó el administrador (FR-071). Si la introspección o `client-registry` no responden en 2 segundos, la API responde 503 `temporarily_unavailable` (FR-083).

## Criterios de aceptación

```gherkin
# language: es
Característica: Gestión del stream por el cliente

	Antecedentes:
		Dado el cliente confidencial "app-fletes" en estado activo
		Y un access token de "app-fletes" obtenido con "client_credentials" y el scope "ssf.manage"

	@FR-038 @BR-012 @BR-013
	Escenario: Crear el stream
		Dado que "app-fletes" no tiene stream
		Cuando pide crear su stream con entrega push a "https://fletes.co/ssf" y los eventos "session-revoked" y "account-disabled"
		Entonces se crea un stream para "app-fletes" en estado "enabled"
		Y la respuesta devuelve su configuración

	@FR-039 @BR-012
	Escenario: Solo un stream por cliente
		Dado que "app-fletes" ya tiene un stream
		Cuando pide crear otro
		Entonces la respuesta tiene código 409
		Y "app-fletes" sigue teniendo un único stream

	@FR-037
	Esquema del escenario: Acceso rechazado
		Dado <situación>
		Cuando se pide crear un stream
		Entonces la respuesta tiene código <código> y el error "<error>"
		Y no se crea ningún stream

		Ejemplos:
			| situación                                           | código | error           |
			| una petición sin access token                       | 401    | unauthenticated |
			| un token que la introspección declara inactivo      | 401    | unauthenticated |
			| un token sin el scope "ssf.manage"                  | 403    | forbidden       |
			| un token de un cliente público                      | 403    | forbidden       |
			| un token de un cliente suspendido                   | 403    | forbidden       |

	@FR-040 @FR-041 @FR-043
	Escenario: Leer y actualizar la configuración y leer el estado
		Dado que "app-fletes" tiene un stream push
		Cuando pide cambiar la entrega a poll
		Y lee la configuración de su stream
		Entonces la configuración muestra entrega poll
		Y el estado leído es "enabled"

	@FR-040
	Escenario: Leer sin stream
		Dado que "app-fletes" no tiene stream
		Cuando pide leer la configuración
		Entonces la respuesta tiene código 404 y el error "not_found"

	@FR-042
	Escenario: Eliminar el stream
		Dado que "app-fletes" tiene un stream con 3 SETs pendientes
		Cuando pide eliminarlo
		Entonces la respuesta tiene código 204
		Y los 3 SETs pendientes se descartan

	@FR-044
	Escenario: Cambiar el estado del stream
		Dado que "app-fletes" tiene un stream en estado "enabled"
		Cuando pide cambiar el estado a "paused"
		Entonces el estado leído es "paused"

	@FR-045
	Escenario: Evento de verificación
		Dado que "app-fletes" tiene un stream en estado "enabled"
		Cuando pide un evento de verificación con "state" "abc123"
		Entonces recibe por su stream un SET de verificación con "state" "abc123"

	@FR-046
	Escenario: Solo se entregan los eventos pedidos
		Dado que "app-fletes" pidió solo "session-revoked"
		Cuando se genera un evento "account-enabled" para un usuario con concesión en "app-fletes"
		Entonces "app-fletes" no recibe ningún SET "account-enabled"

	@FR-038 @BR-020
	Escenario: Un cliente confidencial tercero gestiona su stream
		Dado el cliente confidencial "app-rutas" de nivel "tercero", en estado activo y registrado sin initial access token
		Y un access token de "app-rutas" obtenido con "client_credentials" y solo el scope "ssf.manage"
		Cuando pide crear su stream con entrega poll
		Entonces se crea un stream para "app-rutas" en estado "enabled"

	@FR-070 @BR-027
	Esquema del escenario: Stream pausado o deshabilitado descarta y audita
		Dado que el stream de "app-fletes" está en estado "<estado>"
		Cuando se genera un evento "session-revoked" del que "app-fletes" es destinatario
		Entonces el SET se descarta sin acumularse
		Y se guarda un evento de auditoría de SET descartado
		Y al volver a "enabled" no recibe ese SET

		Ejemplos:
			| estado   |
			| paused   |
			| disabled |

	@FR-071 @BR-027
	Escenario: El cliente no reactiva un stream deshabilitado por el administrador
		Dado que el administrador deshabilitó el stream de "app-fletes"
		Cuando "app-fletes" pide cambiar el estado a "enabled"
		Entonces la respuesta tiene código 403 y el error "forbidden"
		Y el estado sigue siendo "disabled"

	@FR-044 @BR-027
	Escenario: El cliente reactiva un stream que él mismo pausó
		Dado que "app-fletes" pausó su propio stream
		Cuando pide cambiar el estado a "enabled"
		Entonces el estado leído es "enabled"

	@FR-083
	Escenario: La introspección no responde
		Dado que la introspección de "authorization" no responde en 2 segundos
		Cuando "app-fletes" pide leer su stream
		Entonces la respuesta tiene código 503 y el error "temporarily_unavailable"
```

## Reglas de negocio aplicadas

- BR-012: un stream por `client_id`; clientes confidenciales activos; push o poll.
- BR-013: el cliente gestiona su stream con `ssf.manage`; sin endpoints de sujetos.
- BR-020: excepción de `ssf.manage` para clientes confidenciales activos.
- BR-027: SETs descartados y auditados mientras el stream no está `enabled`; el cliente no reactiva un stream deshabilitado por el administrador.
- BR-028: un segundo stream responde 409; eliminar el stream descarta sus SETs pendientes.

## Notas de UX/UI

N/A — API sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Configuración del stream | método de entrega, endpoint push, eventos pedidos | FR-038, FR-041; OpenID Shared Signals Framework 1.0 |
| Estado | `enabled` \| `paused` \| `disabled` | FR-043, FR-044 |
| Verificación | `state` | FR-045 |

## Fuera del alcance de esta historia

- Gestión por el administrador → [US-013](US-013-admin-stream-management.md)
- Recepción por poll → [US-020](US-020-poll-delivery.md)
- Varios streams por cliente → [PROP-009](../proposals/PROP-009-multiple-streams-per-client.md)
- Otros formatos de sujeto → [PROP-008](../proposals/PROP-008-additional-subject-formats.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — solo necesita los metadatos de US-011.
- [x] **Negociable** — sigue SSF 1.0; los detalles se refinan con el equipo.
- [x] **Valiosa** — el cliente decide cómo recibir señales.
- [x] **Estimable** — OQ-001, OQ-003 y OQ-004 respondidas (BR-020, BR-027).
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
