# US-013 — Endpoint userinfo

| Campo | Valor |
|---|---|
| Estado | `draft` (aprobada el 2026-11-24; pendiente de OQ-005) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-081, FR-082, FR-083, FR-084, FR-085, FR-086, FR-087, BR-011 |
| Depende de | US-012 |

## Historia

**Como** cliente
**quiero** consultar los datos del usuario con su access token en el endpoint userinfo
**para** mostrar y usar la información de perfil que el usuario me autorizó a ver.

## Contexto

userinfo acepta el access token en la cabecera `Authorization: Bearer` (GET o POST) o en el cuerpo del POST (RFC 6750). El token debe tener firma válida, no estar expirado ni revocado, incluir el issuer en `aud` (BR-011) y el scope `openid` (FR-081). Los errores siguen RFC 6750: sin token, 401 sin código de error; token inválido, 401 `invalid_token`; sin `openid`, 403 `insufficient_scope`. La respuesta es JSON o, si el cliente lo registró, un JWT firmado y/o cifrado. Qué claims tiene la cuenta depende del contrato con `identity-and-accounts` (OQ-005), que bloquea FR-085.

## Criterios de aceptación

```gherkin
# language: es
Característica: Endpoint userinfo

	Antecedentes:
		Dado el issuer "https://idp.trucker.co"
		Y un access token "at-1" vigente de "app-web" para "u-1" con "scope" igual a "openid profile email" y "aud" que incluye "https://idp.trucker.co"

	@FR-081
	Esquema del escenario: Formas admitidas de enviar el access token
		Cuando "app-web" llama a userinfo por "<método>" con "at-1" en "<ubicación>"
		Entonces la respuesta tiene código 200

		Ejemplos:
			| método | ubicación                         |
			| GET    | la cabecera Authorization: Bearer |
			| POST   | la cabecera Authorization: Bearer |
			| POST   | el cuerpo (access_token)          |

	@FR-082
	Escenario: Sin access token
		Cuando "app-web" llama a userinfo sin access token
		Entonces la respuesta tiene código 401 y la cabecera "WWW-Authenticate: Bearer" sin código de error

	@FR-083
	Esquema del escenario: Access token no aceptable
		Dado un access token que "<defecto>"
		Cuando "app-web" llama a userinfo con ese token
		Entonces la respuesta tiene código 401 y "WWW-Authenticate" con "error=invalid_token"

		Ejemplos:
			| defecto                                          |
			| tiene la firma alterada                          |
			| expiró hace 1 segundo                            |
			| fue revocado                                     |
			| tiene "aud" igual a ["https://api.trucker.co"]   |

	@FR-084
	Escenario: Access token sin openid
		Dado un access token vigente con "scope" igual a "profile" y el issuer en "aud"
		Cuando "app-web" llama a userinfo con ese token
		Entonces la respuesta tiene código 403 y el error "insufficient_scope"

	@FR-085
	Escenario: Claims de los scopes concedidos (pendiente de OQ-005)
		Dado que la cuenta "u-1" tiene "name" igual a "Ana Pérez" y "email" igual a "ana@trucker.co" y no tiene "picture"
		Cuando "app-web" llama a userinfo con "at-1"
		Entonces la respuesta incluye "sub" igual a "u-1", "name" y "email"
		Y no incluye "picture"

	@FR-085
	Escenario: Claims de la parte userinfo del parámetro claims (pendiente de OQ-005)
		Dado que la autorización de "at-1" pidió en "claims" el claim "phone_number" para "userinfo"
		Y la cuenta "u-1" tiene "phone_number" igual a "+573001112233"
		Cuando "app-web" llama a userinfo con "at-1"
		Entonces la respuesta incluye "phone_number" igual a "+573001112233"

	@FR-086
	Esquema del escenario: Formato de la respuesta
		Dado que "app-web" "<registro>"
		Cuando "app-web" llama a userinfo con "at-1"
		Entonces la respuesta tiene tipo de contenido "<tipo>"

		Ejemplos:
			| registro                                                   | tipo             |
			| no registró userinfo_signed_response_alg                   | application/json |
			| registró userinfo_signed_response_alg igual a RS256        | application/jwt  |

	@FR-086
	Escenario: userinfo firmado incluye iss y aud
		Dado que "app-web" registró "userinfo_signed_response_alg" igual a "RS256"
		Cuando "app-web" llama a userinfo con "at-1"
		Entonces la respuesta es un JWT firmado con "RS256" con "iss" igual a "https://idp.trucker.co" y "aud" igual a "app-web"

	@FR-087
	Escenario: userinfo cifrado
		Dado que "app-web" registró "userinfo_encrypted_response_alg" igual a "RSA-OAEP-256" y "userinfo_encrypted_response_enc" igual a "A256GCM"
		Cuando "app-web" llama a userinfo con "at-1"
		Entonces la respuesta está cifrada con la clave de cifrado de "app-web", "alg" igual a "RSA-OAEP-256" y "enc" igual a "A256GCM"
```

## Reglas de negocio aplicadas

- BR-011: el `aud` del access token incluye el issuer cuando se concedió `openid`, y userinfo lo exige.

## Notas de UX/UI

N/A — es una API.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Userinfo (GET/POST) | access token en `Authorization: Bearer` o en el cuerpo del POST | RFC 6750, secciones 2.1 y 2.2 |
| 401 | `WWW-Authenticate: Bearer` (sin error) o con `error="invalid_token"` | FR-082, FR-083 |
| 403 | `insufficient_scope` | FR-084 |
| Respuesta | JSON, o `application/jwt` firmado (`iss`, `aud`) y/o cifrado | FR-086, FR-087 |
| Rendimiento | p95 ≤ 200 ms a 100 solicitudes/s | NFR-001, verificado en US-023 |

## Fuera del alcance de esta historia

- Dependencias que no responden → [US-022](US-022-fail-closed-dependencies.md)
- Guardar los datos del usuario → contexto `identity-and-accounts`

## Preguntas abiertas

- OQ-005: contrato con `identity-and-accounts` (claims disponibles de la cuenta); bloquea FR-085.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el cliente obtiene los datos autorizados del usuario.
- [ ] **Estimable** — faltan los claims disponibles (OQ-005).
- [x] **Pequeña** — cabe en una iteración.
- [ ] **Comprobable** — FR-085 no se puede verificar sin OQ-005.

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
