# US-008 — Registrar un cliente máquina a máquina con initial access token

| Campo | Valor |
|---|---|
| Estado | `draft` (era `ready`; BR-003 modificada el 2026-12-07 por el SPEC de `audit-and-security` v0.2.0, pendiente de re-aprobación) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-008, FR-009, FR-010, FR-011, BR-003, BR-004 |
| Depende de | US-001, US-015 (emisión del initial access token) |

## Historia

**Como** integrador con token
**quiero** registrar un cliente confidencial con el grant type `client_credentials` presentando el initial access token que me dio el administrador
**para** que mi backend obtenga acceso máquina a máquina solo con la autorización explícita del administrador.

## Contexto

Un **registro con token** es una solicitud al endpoint de registro que presenta un initial access token válido como token Bearer (RFC 7591, sección 3; RFC 6750). La única capacidad extra que da el token es registrar `client_credentials`, y solo para clientes confidenciales (BR-003). El token sirve para un solo intento de registro, aunque ese intento falle en la validación, y expira 24 horas después de emitido (BR-004): al crear el cliente, el registro lo marca como usado (FR-009), y si la solicitud falla una validación de metadatos también lo marca como usado (FR-011). Un token inválido, expirado, ya usado o revocado por el administrador se rechaza con 401 `invalid_token` (FR-010).

El cliente creado guarda origen del registro "con token" (FR-006, [US-001](US-001-open-registration.md)). Un cliente máquina a máquina no usa `authorization_code`, así que no necesita `redirect_uris` y debe enviar `response_types: []` ([US-002](US-002-grant-and-response-types.md)).

Todo registro con token cuenta, igual que los abiertos, para el límite de 5 registros por hora por dirección IP (FR-054, BR-005); ese límite se verifica en [US-009](US-009-open-registration-rate-limit.md).

**Cambio 2026-12-07:** BR-003 cambia con la excepción de `ssf.manage` (BR-020 de `audit-and-security`): un cliente confidencial puede registrar `ssf.manage` sea cual sea su nivel y, sin initial access token, `client_credentials` para usarlo solo con ese scope. Esa excepción se verifica en [US-025](US-025-ssf-manage-exception.md); los escenarios de esta historia siguen valiendo fuera de ella.

## Criterios de aceptación

```gherkin
# language: es
Característica: Registro con initial access token

	Antecedentes:
		Dado un initial access token "iat-7Q2x" emitido por el administrador el 2026-11-23 a las 10:00:00 UTC y sin usar

	@FR-008 @BR-003
	Esquema del escenario: Un cliente confidencial con client_credentials se registra con token
		Dado un integrador con token que presenta "iat-7Q2x" como token Bearer el 2026-11-23 a las 11:00:00 UTC
		Y que la solicitud incluye "grant_types" igual a ["client_credentials"], "response_types" igual a [] y "token_endpoint_auth_method" igual a "<método>"
		Y que la solicitud incluye <claves>
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro la procesa como registro con token
		Y responde con código 201
		Y el cliente queda guardado con origen del registro "con token"

		Ejemplos:
			| método              | claves                                                |
			| client_secret_basic | ningún metadato de claves                             |
			| client_secret_post  | ningún metadato de claves                             |
			| private_key_jwt     | "jwks_uri" igual a "https://bot.ejemplo.co/jwks.json" |

	@FR-009 @BR-004
	Escenario: El initial access token queda marcado como usado tras crear el cliente
		Dado un integrador con token que presenta "iat-7Q2x" con metadatos válidos de un cliente máquina a máquina
		Cuando el registro crea el cliente
		Entonces el initial access token "iat-7Q2x" queda marcado como usado

	@FR-008
	Escenario: Un token antes de expirar sigue siendo válido
		Dado un integrador con token que presenta "iat-7Q2x" el 2026-11-24 a las 09:59:00 UTC
		Y metadatos válidos de un cliente máquina a máquina
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201

	@FR-010 @BR-004
	Esquema del escenario: Un initial access token inválido, expirado o usado se rechaza
		Dado un integrador que presenta <token> como token Bearer
		Y metadatos válidos de un cliente máquina a máquina
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 401 y el error "invalid_token"
		Y no se crea ningún cliente

		Ejemplos:
			| token                                                                   |
			| el valor "no-existe-123", que el registro nunca emitió                  |
			| "iat-7Q2x" el 2026-11-24 a las 10:00:01 UTC, 24 h y 1 s tras su emisión |
			| "iat-7Q2x" después de haber creado ya un cliente con él                 |
			| "iat-7Q2x" después de que el administrador lo revocara sin usar         |

	@FR-009 @FR-010
	Escenario: Dos registros simultáneos con el mismo token crean un solo cliente
		Dado dos solicitudes de registro simultáneas que presentan "iat-7Q2x" con metadatos válidos
		Cuando el registro procesa ambas solicitudes
		Entonces solo una crea un cliente y recibe código 201
		Y la otra recibe código 401 y el error "invalid_token"

	@FR-009
	Escenario: Si falla el almacenamiento, el token no se marca como usado
		Dado un integrador con token que presenta "iat-7Q2x" con metadatos válidos
		Y que el almacenamiento falla al guardar el cliente
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro no responde con código 201
		Y el initial access token "iat-7Q2x" no queda marcado como usado

	@FR-011 @BR-004
	Escenario: Un registro con token que falla la validación de metadatos consume el token
		Dado un integrador con token que presenta "iat-7Q2x" el 2026-11-23 a las 11:00:00 UTC
		Y que la solicitud incluye "grant_types" igual a ["authorization_code"] y la redirect URI "https://panel.ejemplo.co/callback#inicio"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_redirect_uri"
		Y no se crea ningún cliente
		Y el initial access token "iat-7Q2x" queda marcado como usado

	@FR-010 @FR-011 @BR-004
	Escenario: Un token consumido por un intento fallido no sirve para un segundo intento
		Dado que "iat-7Q2x" quedó marcado como usado porque un primer intento de registro falló la validación de metadatos
		Cuando el integrador presenta "iat-7Q2x" con metadatos válidos de un cliente máquina a máquina
		Entonces el registro responde con código 401 y el error "invalid_token"
		Y no se crea ningún cliente
```

> **Nota (OQ-025):** si un initial access token sigue siendo válido exactamente a las 24 h de emitido o expira en ese instante es la pregunta OQ-025; no bloquea la historia y ningún escenario usa ese instante exacto.

## Reglas de negocio aplicadas

- BR-003: `client_credentials` solo se admite en clientes confidenciales registrados con initial access token; es la única capacidad extra del token.
- BR-004: un initial access token sirve para un solo intento de registro, aunque ese intento falle en la validación, y expira 24 horas después de emitido. El administrador puede revocarlo mientras no se haya usado.

## Notas de UX/UI

N/A — API sin interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Cabecera `Authorization` | `Bearer <initial access token>` (RFC 6750) | Su ausencia convierte la solicitud en registro abierto (FR-007) |
| Initial access token | Válido, vigente (menos de 24 h desde la emisión), sin usar y sin revocar | FR-010; se consume también si falla la validación (FR-011) |
| Error de token | 401 `invalid_token` | Sin crear el cliente |
| Origen del registro | "con token" | FR-006 |

## Fuera del alcance de esta historia

- Emisión del initial access token por el administrador → [US-015](US-015-issue-initial-access-token.md)
- Rechazo de `client_credentials` en registro abierto → [US-002](US-002-grant-and-response-types.md)
- Rechazo de `client_credentials` con método `none` → [US-004](US-004-client-authentication-methods.md)
- Cómputo de los registros con token en el límite de 5 registros por hora por IP (FR-054) → [US-009](US-009-open-registration-rate-limit.md)
- Eventos de auditoría de uso y revocación del token → [US-021](US-021-audit-trail.md)
- Revocación de un initial access token sin usar por el administrador → [US-015](US-015-issue-initial-access-token.md) (FR-090)

## Preguntas abiertas

- ninguna (OQ-025, sobre el instante exacto de expiración, no bloquea esta historia)

## Verificación INVEST

- [ ] **Independiente** — necesita un initial access token emitido (US-015).
- [x] **Negociable** — describe la necesidad, no una implementación.
- [x] **Valiosa** — habilita el acceso máquina a máquina controlado por el administrador.
- [x] **Estimable** — el comportamiento está definido en el SPEC.
- [x] **Pequeña** — cabe en una iteración.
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
