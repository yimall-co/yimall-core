# US-004 — Validar el método de autenticación y las claves del cliente

| Campo | Valor |
|---|---|
| Estado | `draft` (era `ready`; BR-003 modificada el 2026-12-07 por el SPEC de `audit-and-security` v0.2.0, pendiente de re-aprobación) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-022, FR-023, FR-024, FR-025, FR-026, FR-027, FR-028, FR-092, BR-003, BR-014, BR-015 |
| Depende de | US-001; US-008 solo para el escenario de `client_credentials` con `none` |

## Historia

**Como** integrador
**quiero** que el registro valide el método de autenticación de mi cliente y las claves públicas que lo respaldan
**para** que mi cliente pueda autenticarse ante el endpoint de token desde el primer uso, sin descubrir después que su configuración no es verificable.

## Contexto

Métodos admitidos: `none`, `client_secret_basic`, `client_secret_post` y `private_key_jwt` (BR-015); por defecto, `client_secret_basic` (RFC 7591, sección 2). Con `private_key_jwt` el cliente debe registrar sus claves públicas por valor (`jwks`) o por referencia (`jwks_uri`), nunca ambas, y los algoritmos de firma admitidos son RS256, ES256 y EdDSA (BR-014, catálogo de `key-management`). Si registra `jwks_uri`, el registro comprueba al registrar que esa URL es accesible y contiene un conjunto de claves JWK válido (FR-092). Un cliente público (`none`) no puede usar `client_credentials` (BR-003), porque no tendría forma de autenticarse sin usuario (SPEC, sección 10.2).

Como un registro abierto ya rechaza `client_credentials` (FR-021, [US-002](US-002-grant-and-response-types.md)), el caso de `client_credentials` con `none` se verifica en un registro con token ([US-008](US-008-token-registration.md)).

**Cambio 2026-12-07:** BR-003 cambia con la excepción de `ssf.manage` (BR-020 de `audit-and-security`): un cliente confidencial puede registrar `ssf.manage` sea cual sea su nivel y, sin initial access token, `client_credentials` para usarlo solo con ese scope. Esa excepción se verifica en [US-025](US-025-ssf-manage-exception.md); los escenarios de esta historia siguen valiendo fuera de ella.

## Criterios de aceptación

```gherkin
# language: es
Característica: Método de autenticación y claves del cliente

	Antecedentes:
		Dado un integrador con la redirect URI "https://panel.ejemplo.co/callback" y el resto de metadatos válidos
		Y que "https://panel.ejemplo.co/jwks.json" es accesible y publica un conjunto de claves JWK válido, salvo que el escenario indique lo contrario

	@FR-023
	Escenario: Sin token_endpoint_auth_method se asigna client_secret_basic
		Dado que la solicitud no incluye "token_endpoint_auth_method"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
		Y la respuesta incluye "token_endpoint_auth_method" igual a "client_secret_basic"
		Y la respuesta incluye un "client_secret"

	@FR-024 @BR-015
	Esquema del escenario: Un método de autenticación no admitido se rechaza
		Dado que la solicitud incluye "token_endpoint_auth_method" igual a "<método>"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"
		Y no se crea ningún cliente

		Ejemplos:
			| método            |
			| client_secret_jwt |
			| tls_client_auth   |
			| secreto           |

	@FR-025
	Escenario: private_key_jwt sin claves públicas se rechaza
		Dado que la solicitud incluye "token_endpoint_auth_method" igual a "private_key_jwt"
		Y que no incluye "jwks" ni "jwks_uri"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"

	@FR-025
	Esquema del escenario: private_key_jwt con claves por valor o por referencia se registra
		Dado que la solicitud incluye "token_endpoint_auth_method" igual a "private_key_jwt"
		Y que incluye <claves>
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
		Y la respuesta no incluye "client_secret"

		Ejemplos:
			| claves                                                  |
			| "jwks_uri" igual a "https://panel.ejemplo.co/jwks.json" |
			| "jwks" con una clave pública RSA                        |

	@FR-026
	Escenario: jwks y jwks_uri a la vez se rechazan
		Dado que la solicitud incluye "token_endpoint_auth_method" igual a "private_key_jwt"
		Y que incluye "jwks" con una clave pública RSA y "jwks_uri" igual a "https://panel.ejemplo.co/jwks.json"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"

	@FR-092
	Esquema del escenario: Un jwks_uri inaccesible o sin un conjunto de claves JWK válido se rechaza al registrar
		Dado que la solicitud incluye "token_endpoint_auth_method" igual a "private_key_jwt" y "jwks_uri" igual a "https://panel.ejemplo.co/jwks.json"
		Y que "https://panel.ejemplo.co/jwks.json" <situación>
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"
		Y no se crea ningún cliente

		Ejemplos:
			| situación                                                 |
			| no es accesible                                           |
			| devuelve un documento que no es un conjunto de claves JWK |
			| devuelve un objeto JSON sin el campo "keys"               |

	@FR-027 @BR-014
	Escenario: private_key_jwt sin algoritmo declarado acepta RS256, ES256 y EdDSA
		Dado que la solicitud incluye "token_endpoint_auth_method" igual a "private_key_jwt" y "jwks_uri" igual a "https://panel.ejemplo.co/jwks.json"
		Y que no incluye "token_endpoint_auth_signing_alg"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
		Y el cliente queda registrado aceptando los algoritmos RS256, ES256 y EdDSA para "private_key_jwt"

	@FR-028 @BR-014
	Esquema del escenario: token_endpoint_auth_signing_alg admite solo RS256, ES256 y EdDSA
		Dado que la solicitud incluye "token_endpoint_auth_method" igual a "private_key_jwt" y "jwks_uri" igual a "https://panel.ejemplo.co/jwks.json"
		Y que incluye "token_endpoint_auth_signing_alg" igual a "<alg>"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código <código>

		Ejemplos:
			| alg   | código                                   |
			| RS256 | 201                                      |
			| ES256 | 201                                      |
			| EdDSA | 201                                      |
			| HS256 | 400 y el error "invalid_client_metadata" |
			| PS256 | 400 y el error "invalid_client_metadata" |
			| none  | 400 y el error "invalid_client_metadata" |

	@FR-022 @BR-003
	Escenario: client_credentials con el método none se rechaza incluso con initial access token
		Dado un integrador con token que presenta un initial access token válido
		Y que la solicitud incluye "grant_types" igual a ["client_credentials"], "response_types" igual a [] y "token_endpoint_auth_method" igual a "none"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"
		Y no se crea ningún cliente
```

## Reglas de negocio aplicadas

- BR-003: `client_credentials` solo se admite en clientes confidenciales registrados con initial access token.
- BR-014: algoritmos de firma admitidos para `private_key_jwt`: RS256, ES256 y EdDSA.
- BR-015: métodos de autenticación admitidos: `none`, `client_secret_basic`, `client_secret_post` y `private_key_jwt`.

## Notas de UX/UI

N/A — API sin interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| `token_endpoint_auth_method` | Valores de BR-015; por defecto `client_secret_basic` | FR-023, FR-024 |
| `jwks` / `jwks_uri` | Obligatorio uno de los dos con `private_key_jwt`; excluyentes | FR-025, FR-026 |
| `jwks_uri` (contenido) | Accesible al registrar y con un conjunto de claves JWK válido | FR-092 |
| `token_endpoint_auth_signing_alg` | RS256, ES256 o EdDSA; sin valor se aceptan los tres | FR-027, FR-028 |
| Error | 400 `invalid_client_metadata` | Todos los rechazos de esta historia |

## Fuera del alcance de esta historia

- Generación o ausencia de `client_secret` según el método → [US-001](US-001-open-registration.md) (FR-003, FR-004)
- Validación de `jwks_uri` en una actualización → [US-012](US-012-update-client-registration.md) (FR-092)
- Formato de URL absoluta de `jwks_uri` → [US-006](US-006-oidc-signing-and-subject.md) (FR-052)
- Cambio de método en una actualización → [US-012](US-012-update-client-registration.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — solo necesita US-001; el escenario de `client_credentials` con `none` espera a US-008.
- [x] **Negociable** — describe reglas, no implementación.
- [x] **Valiosa** — el integrador sabe desde el registro si su cliente podrá autenticarse.
- [x] **Estimable** — reglas explícitas en el SPEC.
- [x] **Pequeña** — un conjunto acotado de validaciones.
- [x] **Comprobable** — ejemplos concretos aceptados y rechazados.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [ ] Aprobada por el usuario o responsable de producto (2026-11-24, tras los cambios de EdDSA de la v0.4.0).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
