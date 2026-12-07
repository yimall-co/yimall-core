# US-021 — Registro de auditoría

| Campo | Valor |
|---|---|
| Estado | `draft` (aprobada el 2026-12-06; FR-116 modificado el 2026-12-06 con la causa «revocación de concesión», pendiente de re-aprobación) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-115, FR-116, FR-117, FR-118, BR-023, NFR-004, NFR-008 |
| Depende de | US-009, US-014, US-019, US-020 |

## Historia

**Como** administrador
**quiero** que cada emisión, revocación, rechazo de seguridad y consulta administrativa quede en un registro de auditoría sin valores de tokens
**para** reconstruir qué pasó durante un incidente sin crear una nueva fuente de filtraciones.

## Contexto

El servidor guarda cuatro tipos de eventos: emisión de tokens (FR-115), revocación con su causa (FR-116), rechazos de seguridad (FR-117) y operaciones del administrador (FR-118). Ningún evento contiene valores de códigos, tokens, secretos, `client_assertion` ni `code_verifier` (NFR-004). Los eventos se conservan indefinidamente (BR-023, NFR-008). La consulta de la auditoría está fuera del MVP de este contexto (matriz CRUD del SPEC).

## Criterios de aceptación

```gherkin
# language: es
Característica: Auditoría

	@FR-115 @NFR-004
	Esquema del escenario: Evento de emisión de cada token
		Cuando el servidor emite un "<tipo>" para "app-web" y "u-1" con los scopes "openid profile" y "aud" "https://api.yimall.co"
		Entonces se guarda un evento con el tipo "<tipo>", "client_id" "app-web", "sub" "u-1", "<identificador>", los scopes, el "aud" y el instante
		Y el evento no contiene el valor del token

		Ejemplos:
			| tipo          | identificador              |
			| access token  | el jti                     |
			| ID token      | el jti                     |
			| refresh token | el identificador de familia |

	@FR-116
	Esquema del escenario: Evento de revocación con su causa
		Cuando se revocan tokens por "<causa>"
		Entonces se guarda un evento con los tokens o familias afectados, el instante y la causa "<causa>"

		Ejemplos:
			| causa                     |
			| cliente (RFC 7009)        |
			| administrador             |
			| suspensión del cliente    |
			| baja de la cuenta         |
			| cierre de sesión          |
			| recuperación de contraseña |
			| cambio de contraseña      |
			| expiración de la sesión   |
			| revocación de concesión   |
			| reuso de código           |
			| reuso de refresh token    |

	@FR-117 @NFR-004
	Esquema del escenario: Evento de rechazo de seguridad
		Cuando el servidor rechaza una solicitud de "app-web" desde la IP "203.0.113.10" por "<motivo>"
		Entonces se guarda un evento con el motivo "<motivo>", el "client_id" recibido "app-web", la IP "203.0.113.10" y el instante
		Y el evento no contiene el código, el refresh token, el secreto, el client_assertion ni el code_verifier recibidos

		Ejemplos:
			| motivo                          |
			| reuso de código                 |
			| reuso de refresh token          |
			| fallo de PKCE                   |
			| fallo de autenticación del cliente |
			| límite de intentos              |

	@FR-118
	Esquema del escenario: Evento de operación del administrador
		Cuando "admin-1" "<operación>" de "<filtro>"
		Entonces se guarda un evento con el administrador "admin-1", la operación, el filtro "<filtro>" y el instante

		Ejemplos:
			| operación                    | filtro                  |
			| consulta los tokens activos  | "client_id" = "app-web" |
			| revoca los tokens            | "sub" = "u-1"           |

	@NFR-008 @BR-023
	Escenario: Los eventos no expiran
		Dado un evento de auditoría guardado el 2026-11-24
		Cuando pasan 5 años
		Entonces el evento sigue guardado
```

## Reglas de negocio aplicadas

- BR-023: los registros de tokens y los eventos de auditoría se conservan indefinidamente.

## Notas de UX/UI

N/A — no hay pantalla; la consulta de la auditoría está fuera del MVP de este contexto.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Evento de auditoría | tipo, actor, `client_id`, `sub`, tokens afectados, causa, IP, instante | Sección 12 del SPEC |
| Datos prohibidos | valores de códigos, tokens, secretos, `client_assertion`, `code_verifier` | NFR-004 |

## Fuera del alcance de esta historia

- Consultar o exportar la auditoría → fuera del MVP de este contexto (matriz CRUD del SPEC)
- Verificación global de NFR-004 y NFR-008 por inspección → [US-023](US-023-quality-and-conformance.md)

## Preguntas abiertas

- Ninguna.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — permite investigar incidentes.
- [x] **Estimable** — las reglas y los valores están definidos en el SPEC.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio tiene valores concretos.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [ ] Aprobada por el usuario o responsable de producto (2026-12-06). Pendiente de re-aprobación por el cambio de FR-116 (2026-12-06).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
