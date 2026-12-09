# US-015 — Introspección de tokens (RFC 7662)

| Campo | Valor |
|---|---|
| Estado | `draft` (era `ready`; BR-017, FR-095 y FR-097 modificados y FR-137 añadido el 2026-12-06; BR-017 y FR-137 modificados el 2026-12-07 para cubrir a `audit-and-security`; pendiente de re-aprobación) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-094, FR-095, FR-096, FR-097, FR-137, BR-012, BR-013, BR-014, BR-017 |
| Depende de | US-008, US-012 |

## Historia

**Como** resource-server
**quiero** preguntar al servidor de autorización si un access token dirigido a mí sigue activo
**para** rechazar de inmediato los tokens revocados aunque su firma y su `exp` sigan siendo válidos.

## Contexto

Solo los resource-servers del catálogo y los contextos internos del Identity Provider (por ejemplo `consent-and-grants`, FR-026 de ese contexto, y `audit-and-security`, FR-037 de ese contexto) pueden consultar la introspección, autenticados como clientes registrados igual que en el endpoint de token (BR-017). A un contexto interno no se le aplica la comprobación de `aud` (FR-137). Un cliente autenticado que no es resource-server ni contexto interno recibe 403 `unauthorized_client` (respuesta a OQ-011). Cualquier token que no deba aceptarse (inexistente, expirado, revocado, refresh token, de otra audiencia, de un cliente suspendido o revocado, o de una cuenta desactivada o borrada) se informa solo como `{"active": false}`, sin revelar el motivo.

## Criterios de aceptación

```gherkin
# language: es
Característica: Introspección de tokens

	Antecedentes:
		Dado el catálogo de resource-servers con "https://api.yimall.co" (client_id "rs-api") y "https://billing.yimall.co" (client_id "rs-billing")
		Y "rs-api" es un cliente confidencial con "client_secret_basic"
		Y el access token "at-1" vigente de "app-web" para "u-1" con "aud" igual a ["https://api.yimall.co", "https://idp.yimall.co"] y "scope" igual a "openid profile"

	@FR-094
	Escenario: La introspección exige autenticar al llamante
		Cuando "rs-api" consulta "at-1" con un secreto incorrecto
		Entonces la respuesta tiene el error "invalid_client"

	@FR-095 @BR-017
	Escenario: Un cliente que no es resource-server no puede consultar
		Dado el cliente confidencial "app-web" autenticado correctamente
		Cuando "app-web" consulta "at-1"
		Entonces la respuesta tiene código 403 y el error "unauthorized_client"

	@FR-137 @BR-017
	Esquema del escenario: Un contexto interno consulta un token sin comprobar el aud
		Dado "<contexto>" autenticado como contexto interno del Identity Provider
		Cuando "<contexto>" consulta "at-1", cuyo "aud" no lo incluye
		Entonces la respuesta tiene código 200 con "active" igual a true
		Y incluye "scope", "client_id" igual a "app-web", "sub" igual a "u-1", "aud", "iss", "exp", "iat", "jti" y "token_type"

		Ejemplos:
			| contexto           |
			| consent-and-grants |
			| audit-and-security |

	@FR-096 @BR-017
	Escenario: Token activo dirigido al resource-server
		Cuando "rs-api", autenticado, consulta "at-1"
		Entonces la respuesta tiene código 200 con "active" igual a true
		Y incluye "scope" igual a "openid profile", "client_id" igual a "app-web", "sub" igual a "u-1", "aud", "iss", "exp", "iat", "jti" y "token_type"

	@FR-097 @BR-012 @BR-013 @BR-014 @BR-017
	Esquema del escenario: Token inactivo sin revelar el motivo
		Dado que "<situación>"
		Cuando "<resource-server>", autenticado, consulta el token
		Entonces la respuesta tiene código 200 y el cuerpo es exactamente {"active": false}

		Ejemplos:
			| situación                                               | resource-server |
			| el token no existe                                      | rs-api          |
			| "at-1" expiró hace 1 segundo                            | rs-api          |
			| "at-1" fue revocado                                     | rs-api          |
			| el token consultado es un refresh token de "app-web"    | rs-api          |
			| se consulta "at-1", cuyo "aud" no incluye a "rs-billing" | rs-billing      |
			| "app-web" está suspendido                               | rs-api          |
			| "app-web" está revocado                                 | rs-api          |
			| la cuenta "u-1" está desactivada                        | rs-api          |
			| la cuenta "u-1" está borrada                            | rs-api          |
```

## Reglas de negocio aplicadas

- BR-012: los tokens de un cliente suspendido quedan revocados.
- BR-013: un cliente revocado pierde el acceso desde ese momento.
- BR-014: los tokens de una cuenta desactivada o borrada quedan revocados.
- BR-017: solo los resource-servers del catálogo y los contextos internos consultan; los resource-servers solo ven activos los tokens dirigidos a ellos.

## Notas de UX/UI

N/A — es una API.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Endpoint de introspección | POST con `token`; autenticación como en el endpoint de token | RFC 7662, sección 2.1 |
| Respuesta activa | `active: true`, `scope`, `client_id`, `sub`, `aud`, `iss`, `exp`, `iat`, `jti`, `token_type` | FR-096 |
| Respuesta inactiva | 200 con `{"active": false}` únicamente | FR-097 |
| Rendimiento | p95 ≤ 200 ms a 100 solicitudes/s | NFR-001, verificado en US-023 |

## Fuera del alcance de esta historia

- Cómo se entera el servidor de la suspensión o de la baja → [US-017](US-017-client-suspension-and-account-deactivation.md) (OQ-004)
- Dependencias que no responden → [US-022](US-022-fail-closed-dependencies.md)

## Preguntas abiertas

- Ninguna.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el resource-server rechaza tokens revocados.
- [x] **Estimable** — las reglas y los valores están definidos en el SPEC.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio tiene valores concretos.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [ ] Aprobada por el usuario o responsable de producto (2026-11-24). Pendiente de re-aprobación por los cambios de BR-017 (2026-12-06 y 2026-12-07).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
