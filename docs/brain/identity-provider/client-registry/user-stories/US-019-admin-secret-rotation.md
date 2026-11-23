# US-019 — Rotar el client_secret como administrador

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-070, FR-083, FR-084, BR-007 |
| Depende de | US-001 |

## Historia

**Como** administrador
**quiero** rotar el `client_secret` de un cliente confidencial
**para** dejar sin valor de inmediato un secreto comprometido, aunque el cliente no pueda o no sepa rotarlo por sí mismo.

## Contexto

El `client_secret` no expira (BR-007); solo se reemplaza por rotación. El administrador puede rotar el secreto de los clientes con método `client_secret_basic` o `client_secret_post`: el registro genera uno nuevo, lo devuelve una sola vez y el anterior deja de valer de inmediato. Los clientes con `none` o `private_key_jwt` no tienen secreto, así que la rotación se rechaza (FR-084). El administrador se autentica mediante el contexto `identity-and-accounts`; una solicitud que no esté autenticada como administrador se rechaza sin ejecutar la operación (FR-070). Qué ocurre al rotar el secreto de un cliente suspendido o revocado es la pregunta OQ-027; los escenarios usan clientes activos.

## Criterios de aceptación

```gherkin
# language: es
Característica: Rotación del client_secret por el administrador

	Antecedentes:
		Dado un administrador autenticado por el contexto "identity-and-accounts"

	@FR-083 @BR-007
	Esquema del escenario: La rotación genera un secreto nuevo y deja sin valor el anterior
		Dado un cliente activo "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" con método "<método>" y client_secret vigente "sec-viejo"
		Cuando el administrador rota el client_secret del cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Entonces el registro devuelve un client_secret nuevo distinto de "sec-viejo"
		Y "sec-viejo" deja de coincidir con el client_secret vigente de inmediato

		Ejemplos:
			| método              |
			| client_secret_basic |
			| client_secret_post  |

	@FR-083 @FR-074
	Escenario: El secreto rotado se entrega una sola vez
		Dado que el administrador rotó el client_secret del cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Cuando el administrador consulta después el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Entonces la respuesta no incluye "client_secret"

	@FR-084
	Esquema del escenario: La rotación se rechaza en clientes sin secreto
		Dado un cliente activo "d93b07e2a8c4f1b6d0e9a3c7f5b2d8e4a1" con método "<método>"
		Cuando el administrador intenta rotar el client_secret del cliente "d93b07e2a8c4f1b6d0e9a3c7f5b2d8e4a1"
		Entonces el registro rechaza la operación
		Y no se genera ningún client_secret

		Ejemplos:
			| método          |
			| none            |
			| private_key_jwt |

	# El código de respuesta del rechazo es la pregunta OQ-026.
	@FR-070
	Escenario: Una rotación sin credenciales de administrador se rechaza
		Dado un cliente activo "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" con método "client_secret_basic" y client_secret vigente "sec-viejo"
		Y una solicitud a la API de administración sin ninguna credencial que pide rotar su client_secret
		Cuando el registro procesa la solicitud
		Entonces el registro la rechaza sin ejecutar la operación
		Y "sec-viejo" sigue siendo el client_secret vigente
```

> **Nota (OQ-026):** el código y el error con que la API de administración rechaza una solicitud no autenticada como administrador, y el rechazo de FR-084, son la pregunta OQ-026. No bloquea la historia: los escenarios exigen el rechazo sin ejecutar la operación, no un código concreto.
>
> **Nota (OQ-027):** qué ocurre al rotar el `client_secret` de un cliente suspendido o revocado es la pregunta OQ-027. No bloquea la historia; ningún escenario cubre ese caso.

## Reglas de negocio aplicadas

- BR-007: el `client_secret` no expira; lo rotan el cliente o el administrador, y el anterior deja de valer de inmediato.

## Notas de UX/UI

N/A — el MVP solo ofrece la API de administración; la consola web es [PROP-002](../proposals/PROP-002-admin-web-console.md).

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| API de administración: rotar `client_secret` | Solo clientes con `client_secret_basic` o `client_secret_post` | FR-083, FR-084 |
| Respuesta | `client_secret` nuevo, entregado una sola vez | Se guarda solo como hash (NFR-002) |
| Autenticación | Administrador autenticado por `identity-and-accounts` | FR-070; código del rechazo: OQ-026 |

## Fuera del alcance de esta historia

- Rotación pedida por el propio cliente (OQ-007) → [US-013](US-013-client-secret-rotation-by-client.md)
- Verificación del secreto por otros contextos → [US-020](US-020-internal-client-lookup.md)
- Evento de auditoría de la rotación → [US-021](US-021-audit-trail.md)

## Preguntas abiertas

- ninguna (OQ-026, sobre el código de los rechazos, y OQ-027, sobre clientes suspendidos o revocados, no bloquean esta historia)

## Verificación INVEST

- [x] **Independiente** — solo necesita clientes de US-001.
- [x] **Negociable** — describe la necesidad, no el contrato de la API.
- [x] **Valiosa** — el administrador neutraliza un secreto comprometido.
- [x] **Estimable** — el comportamiento está definido en el SPEC; la autenticación la resuelve `identity-and-accounts`.
- [x] **Pequeña** — una operación.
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
