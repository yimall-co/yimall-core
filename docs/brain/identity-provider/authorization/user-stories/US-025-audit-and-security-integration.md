# US-025 — Integrar el servidor de autorización con `audit-and-security`: eventos, pertenencia, bloqueo de IP y cabeceras

| Campo | Valor |
|---|---|
| Estado | `ready` (OQ-018 respondida el 2026-12-08; pendiente de aprobación del usuario) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-138, FR-139, FR-140, FR-141, FR-142, FR-143, FR-144, FR-145, BR-031, BR-032, BR-033, BR-034 |
| Depende de | US-014, US-017, US-019, US-020, US-021, US-024 |

## Historia

**Como** cliente que recibe señales de seguridad de `audit-and-security`
**quiero** que el servidor de autorización publique sus revocaciones y rechazos con los `client_id` afectados, responda qué clientes tienen tokens activos de un usuario, bloquee en el endpoint de token a una IP atacante y responda con las cabeceras de seguridad comunes
**para** enterarme a tiempo de sesiones revocadas y cuentas deshabilitadas o borradas de mis usuarios, y para que un atacante no pueda seguir usando el endpoint de token.

## Contexto

`audit-and-security` copia los eventos de revocación, con cualquiera de las 11 causas de FR-116, y los rechazos de FR-117, y a partir de ellos detecta reuso de credenciales y emite las señales `session-revoked`, `account-disabled` y `account-purged` a los `client_id` que trae cada evento ([SPEC de audit-and-security](../../audit-and-security/SPEC.md) v0.2.0, BR-001, BR-016 y BR-023). El servidor de autorización publica esos eventos en el `EventBus` con Transactional Outbox: el evento se guarda en el esquema propio en la misma transacción que la auditoría local, con un identificador del evento de origen único, y se entrega al menos una vez ([ADR-004](../../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Propuesto) (FR-138, BR-031). Cada evento de revocación incluye los `client_id` afectados con su `sub` (FR-139) y, si la causa es «baja de la cuenta» por un aviso de `identity-and-accounts`, el estado alcanzado (FR-140). La misma causa originada por un aviso de cierre de sesión de `authentication` (FR-126) no lleva estado, y por eso no origina señales RISC `account-*` (respuesta a OQ-018, Usuario, 2026-12-08).

Un cliente registrado sin initial access token solo puede usar `client_credentials` con el scope `ssf.manage` (BR-003 de `client-registry`): si pide otro scope, el endpoint de token responde 400 `invalid_scope` (FR-145; RFC 6749, sección 5.2), con el origen del registro que informa `client-registry` (FR-107 de ese contexto).

Para las señales que no traen destinatarios en el evento, `audit-and-security` pregunta de forma síncrona qué `client_id` tienen tokens activos para un `sub` (FR-141, BR-034). El endpoint de token consulta «¿IP bloqueada?» con 2 segundos de espera y falla abierto (FR-142, FR-143, BR-032); el límite por par de BR-018 se conserva. Todas las respuestas HTTP llevan las cabeceras comunes de FR-030 a FR-035 de `audit-and-security` (FR-144, BR-033).

## Criterios de aceptación

```gherkin
# language: es
Característica: Integración con audit-and-security

	@FR-138 @BR-031
	Esquema del escenario: Los eventos de revocación y de rechazo se publican con outbox
		Cuando el servidor de autorización guarda el evento de auditoría de <evento>
		Entonces en la misma transacción queda en el outbox del esquema "idp_authorization" ese evento con un identificador del evento de origen único
		Y el evento se publica en el "EventBus"

		Ejemplos:
			| evento                                              |
			| revocación con causa «cierre de sesión»             |
			| revocación con causa «revocación de concesión»      |
			| revocación con causa «suspensión del cliente»       |
			| rechazo por reuso de refresh token                  |
			| rechazo por fallo de PKCE                           |
			| rechazo por límite de intentos                      |

	@FR-138 @BR-031
	Escenario: Un evento confirmado no se pierde si el proceso termina antes de entregarlo
		Dado que se revocaron los tokens del usuario "u-1" con causa «administrador» y la transacción se confirmó
		Y el proceso terminó antes de entregar el evento
		Cuando el proceso vuelve a arrancar
		Entonces el evento de revocación se entrega a "audit-and-security"

	@FR-139 @BR-031
	Escenario: El evento de revocación trae los client_id afectados con su sub
		Dado que el usuario "u-1" tiene tokens activos de los clientes "app-web" y "app-movil"
		Cuando el administrador revoca los tokens del usuario "u-1"
		Entonces el evento de revocación incluye los pares ("u-1", "app-web") y ("u-1", "app-movil")

	@FR-140 @BR-031
	Esquema del escenario: La baja de la cuenta indica el estado alcanzado
		Dado que el usuario "u-1" tiene tokens activos del cliente "app-web"
		Cuando "identity-and-accounts" avisa que la cuenta de "u-1" pasó a "<estado>"
		Entonces el evento de revocación con causa «baja de la cuenta» indica el estado "<estado>"

		Ejemplos:
			| estado      |
			| desactivada |
			| en borrado  |
			| borrada     |

	@FR-140 @BR-031
	Escenario: La baja de la cuenta avisada por authentication no lleva estado
		Dado que el usuario "u-1" tiene tokens activos del cliente "app-web" en la sesión "s-1"
		Cuando "authentication" avisa el cierre de la sesión "s-1" con causa «baja de cuenta»
		Entonces el evento de revocación con causa «baja de la cuenta» no indica ningún estado de la cuenta

	@FR-145
	Escenario: Un cliente de registro abierto pide un scope distinto de ssf.manage con client_credentials
		Dado el cliente confidencial "app-receptor", registrado sin initial access token con el grant type "client_credentials" y el scope "ssf.manage"
		Cuando "app-receptor" pide un token con "client_credentials" y el scope "openid"
		Entonces el servidor de autorización responde con código 400 y el error "invalid_scope"
		Y no emite ningún token

	@FR-141 @BR-034
	Escenario: Consulta de pertenencia con tokens activos
		Dado que el usuario "u-1" tiene un access token activo de "app-web" y una familia de refresh tokens activa de "app-movil"
		Y sus tokens de "app-tercera" están revocados
		Cuando "audit-and-security" consulta los "client_id" con tokens activos de "u-1"
		Entonces la respuesta contiene "app-web" y "app-movil" y no contiene "app-tercera"

	@FR-141 @BR-034
	Escenario: Consulta de pertenencia sin tokens activos
		Cuando "audit-and-security" consulta los "client_id" con tokens activos de un "sub" sin tokens activos
		Entonces la respuesta es una lista vacía

	@FR-142 @BR-032
	Escenario: Una IP bloqueada no puede usar el endpoint de token
		Dado que "audit-and-security" responde que la IP "203.0.113.7" está bloqueada y faltan 900 segundos
		Cuando la IP "203.0.113.7" pide un token
		Entonces el servidor de autorización responde con código 429 y la cabecera "Retry-After: 900"
		Y no procesa la solicitud

	@FR-143 @BR-032
	Esquema del escenario: Si la consulta falla, el endpoint de token falla abierto
		Dado que la consulta «¿IP bloqueada?» para la IP "198.51.100.20" <fallo>
		Cuando la IP "198.51.100.20" canjea un código de autorización válido
		Entonces el servidor de autorización emite los tokens
		Y registra el fallo de la consulta en su log

		Ejemplos:
			| fallo                      |
			| no responde en 2 segundos  |
			| devuelve un error          |

	@FR-144 @BR-033
	Escenario: Las respuestas llevan las cabeceras de seguridad comunes
		Cuando el servidor de autorización responde cualquier petición
		Entonces la respuesta incluye las cabeceras de FR-030 a FR-034 de "audit-and-security"
		Y si contiene tokens, códigos o datos personales incluye "Cache-Control: no-store" (FR-035 de "audit-and-security")
```

## Reglas de negocio aplicadas

- BR-031: publicación con Transactional Outbox, con `client_id` afectados y estado alcanzado en la baja de la cuenta.
- BR-032: bloqueo global de IP con falla abierta; BR-018 se conserva.
- BR-033: cabeceras de seguridad comunes.
- BR-034: consulta de pertenencia.

## Notas de UX/UI

N/A — interfaces entre contextos y cabeceras HTTP.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Evento de revocación publicado | Campos de FR-116, pares (`sub`, `client_id`) afectados, estado alcanzado en «baja de la cuenta», identificador del evento de origen único | FR-138 a FR-140 |
| Evento de rechazo publicado | Campos de FR-117 e identificador del evento de origen único | FR-138 |
| Consulta de pertenencia | Entrada: `sub`; salida: lista de `client_id` distintos | FR-141 |
| Respuesta a IP bloqueada | 429 con `Retry-After` | FR-142 |
| `client_credentials` de un cliente de registro abierto | Solo `ssf.manage`; otro scope → 400 `invalid_scope` | FR-145 |

## Fuera del alcance de esta historia

- Emitir las señales a los clientes → `audit-and-security` (US-014 y US-016 de ese contexto)
- Introspección para `audit-and-security` → [US-015](US-015-token-introspection.md)
- Límite por par (`client_id`, IP) → [US-019](US-019-token-endpoint-rate-limit.md)

## Preguntas abiertas

- ninguna (OQ-018 respondida el 2026-12-08)

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — el contrato del evento se define en el diseño.
- [x] **Valiosa** — los clientes reciben señales y el endpoint de token queda protegido.
- [x] **Estimable** — OQ-018 respondida.
- [ ] **Pequeña** — agrupa publicación, pertenencia, bloqueo y cabeceras; puede dividirse si el equipo lo pide.
- [x] **Comprobable** — cada criterio tiene valores concretos.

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
