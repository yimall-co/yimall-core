# US-014 — Revocar tokens (RFC 7009)

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-088, FR-089, FR-090, FR-091, FR-092, FR-093, BR-021 |
| Depende de | US-008, US-009 |

## Historia

**Como** cliente
**quiero** revocar mis propios access tokens y refresh tokens cuando ya no los necesito
**para** que dejen de servir de inmediato si el usuario cierra sesión en mi aplicación o sospecho que se filtraron.

## Contexto

El endpoint de revocación autentica al cliente igual que el endpoint de token (US-008). Revocar un refresh token revoca su familia completa y los access tokens emitidos con ella (BR-021). Revocar un token inexistente, expirado o ya revocado responde 200 sin cambios (RFC 7009). Un cliente no puede revocar tokens de otro: se responde 400 `invalid_request` (respuesta a OQ-010). `token_type_hint` solo cambia el orden de búsqueda.

## Criterios de aceptación

```gherkin
# language: es
Característica: Revocación de tokens

	Antecedentes:
		Dado el cliente "app-web" con "client_secret_basic"
		Y la familia "f-1" de "app-web" con el refresh token vigente "rt-2" y el access token "at-2" emitido con ella
		Y el access token "at-9" de "app-web" emitido por un canje sin refresh token

	@FR-088
	Escenario: La revocación exige autenticar al cliente como en el endpoint de token
		Cuando "app-web" pide revocar "at-9" con un secreto incorrecto en la cabecera "Authorization: Basic"
		Entonces la respuesta tiene código 401, el error "invalid_client" y la cabecera "WWW-Authenticate"
		Y "at-9" sigue activo

	@FR-089 @BR-021
	Escenario: Revocar un refresh token revoca la familia y sus access tokens
		Cuando "app-web", autenticado, pide revocar "rt-2"
		Entonces la respuesta tiene código 200
		Y la familia "f-1" queda revocada
		Y "at-2" queda revocado

	@FR-090
	Escenario: Revocar un access token
		Cuando "app-web", autenticado, pide revocar "at-9"
		Entonces la respuesta tiene código 200
		Y la introspección de "at-9" responde {"active": false}

	@FR-091
	Esquema del escenario: Revocar algo que no se puede revocar no cambia nada
		Cuando "app-web", autenticado, pide revocar "<token>"
		Entonces la respuesta tiene código 200
		Y ningún token cambia de estado

		Ejemplos:
			| token                                   |
			| un valor que no existe                  |
			| un access token que expiró hace 1 hora  |
			| "at-9" que ya revocó antes              |

	@FR-092
	Escenario: No se revocan tokens de otro cliente
		Dado el access token "at-x" emitido para "app-otra"
		Cuando "app-web", autenticado, pide revocar "at-x"
		Entonces la respuesta tiene código 400 y el error "invalid_request"
		Y "at-x" sigue activo

	@FR-093
	Esquema del escenario: token_type_hint solo ordena la búsqueda
		Cuando "app-web", autenticado, pide revocar "<token>" con "token_type_hint=<pista>"
		Entonces la respuesta tiene código 200
		Y "<token>" queda revocado

		Ejemplos:
			| token | pista         |
			| rt-2  | refresh_token |
			| rt-2  | access_token  |
			| at-9  | refresh_token |
```

## Reglas de negocio aplicadas

- BR-021: revocar un refresh token revoca su familia y los access tokens emitidos con ella.

## Notas de UX/UI

N/A — es una API.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Endpoint de revocación | POST con `token` y, opcional, `token_type_hint` | RFC 7009, sección 2.1 |
| Autenticación | igual que el endpoint de token | FR-048 a FR-052 |
| Respuestas | 200 (revocado o sin cambios); 400 `invalid_request` (token de otro cliente) | FR-089 a FR-092 |

## Fuera del alcance de esta historia

- Revocación por el administrador → [US-020](US-020-admin-token-revocation-and-queries.md)
- Auditoría de la revocación → [US-021](US-021-audit-trail.md)
- Dependencias que no responden → [US-022](US-022-fail-closed-dependencies.md)

## Preguntas abiertas

- Ninguna.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el cliente corta el acceso de sus tokens cuando quiere.
- [x] **Estimable** — las reglas y los valores están definidos en el SPEC.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio tiene valores concretos.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (2026-11-24).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
