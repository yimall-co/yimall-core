# US-012 — Contenido y firma de los tokens

| Campo | Valor |
|---|---|
| Estado | `draft` (aprobada el 2026-11-24; pendiente de OQ-005) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-073, FR-074, FR-075, FR-076, FR-077, FR-078, FR-079, FR-080, BR-004, BR-005, BR-008, BR-011, BR-025, BR-029 |
| Depende de | US-009 |

## Historia

**Como** cliente
**quiero** recibir access tokens e ID tokens con el contenido estándar de RFC 9068 y OpenID Connect, firmados por el Identity Provider
**para** que mis librerías y el resource-server los verifiquen con el JWKS sin lógica propia.

## Contexto

El servidor decide el contenido de los tokens y pide la firma a `key-management` (FR-021 de ese contexto). El access token es un JWT firmado con RS256 y `typ` igual a `at+jwt` (BR-004, BR-025); su `aud` son los resource-servers resueltos más el issuer si se concedió `openid`, para que userinfo lo acepte (BR-011). El ID token se firma con el `id_token_signed_response_alg` del cliente y, si registró cifrado, se cifra con la clave del cliente. Ambos viven 15 minutos (BR-005, BR-008). Los claims del usuario y el `sub` dependen del contrato con `identity-and-accounts` (OQ-005), que bloquea FR-079 y FR-080.

## Criterios de aceptación

```gherkin
# language: es
Característica: Contenido y firma de los tokens

	Antecedentes:
		Dado el issuer "https://idp.trucker.co"
		Y el cliente "app-web" con "id_token_signed_response_alg" igual a "ES256"
		Y un canje válido de "app-web" para el usuario "u-1" con los scopes "openid profile", "resource=https://api.trucker.co", "auth_time" igual a 1795000000, ACR "mfa", "amr" igual a ["pwd","otp","mfa"] y "nonce=n-1"
		Y el token se emite con "iat" igual a 1795000060

	@FR-073 @BR-025
	Escenario: El access token es un JWT RS256 con typ at+jwt
		Cuando el servidor emite el access token
		Entonces pide a "key-management" que lo firme con "RS256"
		Y la cabecera del JWT tiene "typ" igual a "at+jwt" y "alg" igual a "RS256"

	@FR-074 @BR-004 @BR-008
	Escenario: Claims del access token con usuario
		Cuando el servidor emite el access token
		Entonces incluye "iss" igual a "https://idp.trucker.co", "sub" igual a "u-1", "client_id" igual a "app-web", "iat" igual a 1795000060, "exp" igual a 1795000960, un "jti" y "scope" igual a "openid profile"
		Y incluye "auth_time" igual a 1795000000 y "acr" igual a "mfa"

	@FR-074
	Escenario: Access token sin usuario
		Cuando el servidor emite un access token de "client_credentials" para "svc-sync"
		Entonces incluye "iss", "sub", "aud", "client_id", "iat", "exp" igual a "iat" + 900, "jti" y "scope"
		Y no incluye "auth_time" ni "acr"

	@FR-075 @BR-011
	Esquema del escenario: aud del access token
		Dado que los scopes concedidos son "<scopes>"
		Cuando el servidor emite el access token
		Entonces "aud" es <aud>

		Ejemplos:
			| scopes          | aud                                                     |
			| openid profile  | ["https://api.trucker.co", "https://idp.trucker.co"]    |
			| profile         | ["https://api.trucker.co"]                              |

	@FR-076 @BR-005 @BR-008 @BR-029
	Escenario: Claims del ID token
		Cuando el servidor emite el ID token
		Entonces incluye "iss" igual a "https://idp.trucker.co", "sub" igual a "u-1", "aud" igual a "app-web", "iat" igual a 1795000060, "exp" igual a 1795000960, "auth_time" igual a 1795000000, "acr" igual a "mfa", "amr" igual a ["pwd","otp","mfa"] y "nonce" igual a "n-1"

	@FR-076
	Escenario: ID token sin nonce cuando la solicitud no lo traía
		Dado que la solicitud de autorización no traía "nonce"
		Cuando el servidor emite el ID token
		Entonces el ID token no incluye "nonce"

	@FR-077
	Escenario: El ID token se firma con el algoritmo del cliente
		Cuando el servidor emite el ID token
		Entonces pide a "key-management" que lo firme con "ES256"

	@FR-078
	Escenario: ID token cifrado para el cliente
		Dado que "app-web" registró "id_token_encrypted_response_alg" igual a "RSA-OAEP-256" y "id_token_encrypted_response_enc" igual a "A256GCM"
		Cuando el servidor emite el ID token
		Entonces el ID token firmado se entrega cifrado con la clave de cifrado de "app-web", "alg" igual a "RSA-OAEP-256" y "enc" igual a "A256GCM"

	@FR-078
	Escenario: ID token sin cifrar cuando el cliente no registró cifrado
		Dado que "app-web" no registró "id_token_encrypted_response_alg"
		Cuando el servidor emite el ID token
		Entonces el ID token se entrega solo firmado

	@FR-079
	Escenario: Claims pedidos para el ID token (pendiente de OQ-005)
		Dado que "claims" pide "email" y "name" para el ID token
		Y el usuario consintió ambos y su cuenta solo tiene "email" igual a "ana@trucker.co"
		Cuando el servidor emite el ID token
		Entonces incluye "email" igual a "ana@trucker.co"
		Y no incluye "name"

	@FR-080
	Escenario: El sub es el mismo para todos los clientes (pendiente de OQ-005)
		Dado que el usuario "u-1" autoriza a "app-web" y a "app-otra"
		Cuando el servidor emite un ID token para cada cliente
		Entonces ambos tienen el mismo "sub", igual al identificador estable de la cuenta que entrega "identity-and-accounts"
```

## Reglas de negocio aplicadas

- BR-004: access token JWT de 15 minutos.
- BR-005: ID token de 15 minutos.
- BR-008: vida máxima de un token firmado: 15 minutos.
- BR-011: `aud` con los resource-servers resueltos y, con `openid`, el issuer.
- BR-025: access tokens firmados con RS256.
- BR-029: el `amr` del ID token lo da `authentication`: `["pwd"]` o `["pwd","otp","mfa"]`.

## Notas de UX/UI

N/A — no hay pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Access token | JWT RS256, `typ` `at+jwt`; `iss`, `sub`, `aud`, `client_id`, `iat`, `exp`, `jti`, `scope`, (`auth_time`, `acr`) | RFC 9068 |
| ID token | JWS con el `id_token_signed_response_alg` del cliente; opcionalmente JWE | OpenID Connect Core, secciones 2 y 10.2 |
| Firma | operación de `key-management` | FR-021 de `key-management` |
| Claims del usuario y `sub` | contrato con `identity-and-accounts` | OQ-005 |

## Fuera del alcance de esta historia

- Cuándo se emite cada token → [US-009](US-009-authorization-code-exchange.md), [US-010](US-010-refresh-token-rotation.md), [US-011](US-011-client-credentials-grant.md)
- Subject type `pairwise` → PROP-003 de `client-registry`

## Preguntas abiertas

- OQ-005: contrato con `identity-and-accounts` (identificador `sub`, claims disponibles y estado de la cuenta); bloquea FR-079 y FR-080.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — tokens estándar que cualquier librería verifica.
- [ ] **Estimable** — falta el contrato con `identity-and-accounts` (OQ-005).
- [x] **Pequeña** — cabe en una iteración.
- [ ] **Comprobable** — FR-079 y FR-080 no se pueden verificar sin OQ-005.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [ ] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (2026-11-24).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
