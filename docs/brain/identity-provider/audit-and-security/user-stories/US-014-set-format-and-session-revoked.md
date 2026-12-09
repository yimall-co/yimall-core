# US-014 — Formato del SET y señal `session-revoked`

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-049, FR-050, FR-051, FR-052, FR-084, BR-014, BR-015, BR-016, BR-025, BR-028 |
| Depende de | US-001, US-012 |

## Historia

**Como** cliente receptor
**quiero** recibir un SET `session-revoked` firmado cuando se revoca la sesión o los tokens de un usuario conmigo
**para** cerrar de inmediato la sesión local de ese usuario.

## Contexto

Cada SET lo firma `key-management` con RS256, lleva `typ` `secevent+jwt` y los claims `iss`, `iat`, `jti`, `aud` (el `client_id` destinatario) y `events` (FR-049); identifica al usuario con `iss_sub` (FR-050). Solo se genera para destinatarios con stream `enabled` (FR-051). `session-revoked` se genera con los eventos de revocación de `authorization` con causa cierre de sesión, expiración de la sesión, administrador, revocación de concesión, reuso de código o reuso de refresh token, para cada par (`sub`, `client_id`) que traiga el evento (FR-052; BR-016). Requiere que `authorization` incluya los `client_id` afectados (sección 16 del SPEC). Si la consulta de pertenencia o la firma de `key-management` fallan, se reintentan desde 1 segundo, duplicando hasta 5 minutos, dentro de 24 horas; después el SET se descarta y se audita (FR-084; BR-025). La entrega está en US-019 y US-020.

## Criterios de aceptación

```gherkin
# language: es
Característica: SET y session-revoked

	Antecedentes:
		Dado que "app-fletes" y "app-rutas" tienen un stream en estado "enabled" que pide "session-revoked"

	@FR-052 @BR-015 @BR-016
	Esquema del escenario: Causas que generan session-revoked
		Cuando el servicio de seguridad guarda un evento de revocación de "authorization" con causa "<causa>" para el "sub" "7f3c…" y el "client_id" "app-fletes"
		Entonces se genera un SET "session-revoked" para "app-fletes" con sujeto "7f3c…"

		Ejemplos:
			| causa                     |
			| cierre de sesión          |
			| expiración de la sesión   |
			| administrador             |
			| revocación de concesión   |
			| reuso de código           |
			| reuso de refresh token    |

	@FR-052 @BR-016
	Esquema del escenario: Causas que no generan session-revoked
		Cuando el servicio de seguridad guarda un evento de revocación de "authorization" con causa "<causa>" para "7f3c…" y "app-fletes"
		Entonces no se genera ningún SET "session-revoked"

		Ejemplos:
			| causa                     |
			| cliente (RFC 7009)        |
			| suspensión del cliente    |
			| recuperación de contraseña |

	@FR-052
	Escenario: Un SET por cada par afectado
		Cuando el servicio de seguridad guarda una revocación con causa "administrador" que afecta a ("7f3c…", "app-fletes") y ("7f3c…", "app-rutas")
		Entonces se genera un SET para "app-fletes" y otro para "app-rutas"

	@FR-049 @BR-014
	Escenario: Contenido y firma del SET
		Cuando se genera un SET "session-revoked" para "app-fletes"
		Entonces su cabecera tiene "alg" "RS256" y "typ" "secevent+jwt"
		Y su firma se verifica con una clave publicada por "key-management"
		Y tiene "iss", "iat", "jti", "aud" igual a "app-fletes" y "events"

	@FR-050 @BR-014
	Escenario: Sujeto en formato iss_sub
		Cuando se genera un SET para el "sub" "7f3c…"
		Entonces el sujeto tiene "format" "iss_sub", "iss" igual al issuer del Identity Provider y "sub" "7f3c…"

	@FR-051 @BR-015
	Escenario: Sin stream habilitado no hay SET
		Dado que el stream de "app-rutas" está en estado "disabled"
		Cuando el servicio de seguridad guarda una revocación con causa "cierre de sesión" para ("7f3c…", "app-rutas")
		Entonces no se entrega ningún SET a "app-rutas"

	@FR-084 @BR-025
	Escenario: La firma no responde y luego se recupera
		Dado que "key-management" no responde a la firma durante 3 minutos
		Cuando se genera un SET "session-revoked" para "app-fletes"
		Entonces la firma se reintenta a 1 s, 2 s, 4 s y con intervalos que se duplican hasta 5 minutos
		Y cuando "key-management" responde, el SET se firma y se entrega

	@FR-084 @BR-025
	Escenario: La emisión agota las 24 horas
		Dado que la consulta de pertenencia no responde durante 24 horas
		Cuando se cumple el plazo
		Entonces el SET se descarta
		Y se guarda un evento de auditoría de SET descartado
```

## Reglas de negocio aplicadas

- BR-014: sujeto `iss_sub`; firma RS256 de `key-management`.
- BR-015: destinatarios según la relación del usuario con el cliente antes del cambio.
- BR-016: mapeo de `session-revoked`.
- BR-025: reintentos de emisión dentro de 24 horas; después, descarte auditado.
- BR-028: un SET por par (`sub`, `client_id`).

## Notas de UX/UI

N/A — interfaz entre sistemas, sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| SET | JWS RS256, `typ` `secevent+jwt`; `iss`, `iat`, `jti`, `aud`, `events` | FR-049; RFC 8417 |
| Sujeto | `iss_sub` | FR-050; RFC 9493 |

## Fuera del alcance de esta historia

- Otros eventos CAEP → [US-015](US-015-credential-change-signal.md), [PROP-007](../proposals/PROP-007-additional-caep-risc-events.md)
- Cierre de sesión front-channel o back-channel → PROP-001 de `authorization`

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — necesita la copia central y un stream.
- [x] **Negociable** — sigue CAEP 1.0; detalles con el equipo.
- [x] **Valiosa** — los clientes cierran sesiones revocadas.
- [x] **Estimable** — mapeo y formato definidos.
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
