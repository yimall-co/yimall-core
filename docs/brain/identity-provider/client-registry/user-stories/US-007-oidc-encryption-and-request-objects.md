# US-007 — Validar metadatos OIDC de cifrado y de request objects

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-045, FR-046, FR-047, FR-048, FR-049, FR-050, FR-051, FR-093 |
| Depende de | US-001, US-004 (reglas de `jwks` y `jwks_uri`) |

## Historia

**Como** integrador
**quiero** que el registro valide los metadatos de cifrado del ID token y de userinfo, y los de firma, cifrado y URIs de request objects y de cierre de sesión
**para** registrar un cliente que pida cifrado o request objects solo cuando el Identity Provider pueda cumplirlo, y no descubrir el problema en producción.

## Contexto

OpenID Connect Dynamic Client Registration 1.0 (sección 2) define metadatos para cifrar el ID token y la respuesta de userinfo (`*_encrypted_response_alg` y `*_encrypted_response_enc`), para firmar y cifrar request objects (`request_object_signing_alg`, `request_object_encryption_alg`, `request_object_encryption_enc`) y para registrar `request_uris` y `post_logout_redirect_uris`. El MVP los incluye (SPEC, sección 5).

Reglas ya definidas en el SPEC:

- Un `*_enc` sin su `*_alg` correspondiente se rechaza (FR-046).
- El cifrado del ID token y de userinfo exige claves del cliente (`jwks` o `jwks_uri`), porque el servidor cifra esas respuestas con ellas (FR-048). Los request objects, en cambio, los cifra el cliente con las claves del servidor (OpenID Connect Core, sección 6.3.1), así que `request_object_encryption_alg` no exige claves del cliente.
- Algoritmos de cifrado admitidos, según el catálogo de `key-management` (respuesta a OQ-003): `alg` RSA-OAEP y RSA-OAEP-256; `enc` A128CBC-HS256 y A256GCM (FR-045). Un `*_alg` sin su `*_enc` recibe `A128CBC-HS256` (FR-047).
- Algoritmos de firma admitidos para `userinfo_signed_response_alg` y `request_object_signing_alg`: `none`, RS256, ES256 y EdDSA (FR-049, respuesta a OQ-004).
- Cada valor de `request_uris` debe ser una URL absoluta y usar `https` mientras `request_object_signing_alg` sea `none` o no esté registrado (FR-050).
- Cada valor de `post_logout_redirect_uris` debe ser una URI absoluta; se admiten `https` y esquemas alternativos, y `http` se rechaza en un cliente público (FR-051). En el SPEC, un cliente público es el que se registra con el método `none`.
- Un cliente confidencial sí puede registrar `http` en `post_logout_redirect_uris` (FR-093, respuesta a OQ-030).

## Criterios de aceptación

```gherkin
# language: es
Característica: Metadatos de OpenID Connect de cifrado y de request objects

	Antecedentes:
		Dado un integrador con la redirect URI "https://panel.ejemplo.co/callback" y el resto de metadatos válidos

	@FR-046
	Esquema del escenario: Un metadato enc sin su alg correspondiente se rechaza
		Dado que la solicitud incluye "<metadato enc>" igual a "A128CBC-HS256"
		Y que no incluye "<metadato alg>"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"
		Y no se crea ningún cliente

		Ejemplos:
			| metadato enc                    | metadato alg                    |
			| id_token_encrypted_response_enc | id_token_encrypted_response_alg |
			| userinfo_encrypted_response_enc | userinfo_encrypted_response_alg |
			| request_object_encryption_enc   | request_object_encryption_alg   |

	@FR-048
	Esquema del escenario: Pedir cifrado del ID token o de userinfo sin claves del cliente se rechaza
		Dado que la solicitud incluye "<metadato alg>" igual a "RSA-OAEP"
		Y que no incluye "jwks" ni "jwks_uri"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"
		Y no se crea ningún cliente

		Ejemplos:
			| metadato alg                    |
			| id_token_encrypted_response_alg |
			| userinfo_encrypted_response_alg |

	@FR-048
	Escenario: Pedir cifrado de request objects sin claves del cliente no se rechaza por esa falta
		Dado que la solicitud incluye "request_object_encryption_alg" igual a "RSA-OAEP-256" y "request_object_encryption_enc" igual a "A256GCM"
		Y que no incluye "jwks" ni "jwks_uri"
		Y que no pide cifrado del ID token ni de userinfo
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro no rechaza la solicitud por no incluir claves del cliente
		Y responde con código 201

	@FR-045
	Esquema del escenario: Algoritmos de cifrado fuera del catálogo se rechazan
		Dado que la solicitud incluye "jwks_uri" igual a "https://panel.ejemplo.co/jwks.json" con claves válidas
		Y que incluye "<metadato>" igual a "<valor>"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"
		Y no se crea ningún cliente

		Ejemplos:
			| metadato                        | valor        |
			| id_token_encrypted_response_alg | RSA1_5       |
			| userinfo_encrypted_response_alg | ECDH-ES      |
			| request_object_encryption_alg   | A128KW       |

	@FR-045
	Esquema del escenario: Algoritmos enc fuera del catálogo se rechazan
		Dado que la solicitud incluye "jwks_uri" igual a "https://panel.ejemplo.co/jwks.json" con claves válidas
		Y que incluye "id_token_encrypted_response_alg" igual a "RSA-OAEP"
		Y que incluye "id_token_encrypted_response_enc" igual a "<enc>"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"

		Ejemplos:
			| enc           |
			| A192GCM       |
			| A256CBC-HS512 |

	@FR-045
	Esquema del escenario: Combinaciones admitidas de cifrado se registran
		Dado que la solicitud incluye "jwks_uri" igual a "https://panel.ejemplo.co/jwks.json" con claves válidas
		Y que incluye "userinfo_encrypted_response_alg" igual a "<alg>"
		Y que incluye "userinfo_encrypted_response_enc" igual a "<enc>"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
		Y la respuesta incluye "userinfo_encrypted_response_alg" igual a "<alg>" y "userinfo_encrypted_response_enc" igual a "<enc>"

		Ejemplos:
			| alg          | enc           |
			| RSA-OAEP     | A128CBC-HS256 |
			| RSA-OAEP     | A256GCM       |
			| RSA-OAEP-256 | A128CBC-HS256 |
			| RSA-OAEP-256 | A256GCM       |

	@FR-047
	Escenario: Un alg de cifrado sin enc recibe A128CBC-HS256
		Dado que la solicitud incluye "request_object_encryption_alg" igual a "RSA-OAEP"
		Y que no incluye "request_object_encryption_enc"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
		Y la respuesta incluye "request_object_encryption_enc" igual a "A128CBC-HS256"

	@FR-049
	Esquema del escenario: Firma de userinfo y request objects según el catálogo
		Dado que la solicitud incluye "<metadato>" igual a "<valor>"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código <código>

		Ejemplos:
			| metadato                     | valor | código                                   |
			| userinfo_signed_response_alg | RS256 | 201                                      |
			| userinfo_signed_response_alg | ES256 | 201                                      |
			| request_object_signing_alg   | EdDSA | 201                                      |
			| request_object_signing_alg   | HS256 | 400 y el error "invalid_client_metadata" |
			| userinfo_signed_response_alg | PS256 | 400 y el error "invalid_client_metadata" |

	@FR-049
	Esquema del escenario: El algoritmo de firma none se admite para userinfo y request objects
		Dado que la solicitud incluye "<metadato>" igual a "none"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
		Y la respuesta incluye "<metadato>" igual a "none"

		Ejemplos:
			| metadato                     |
			| userinfo_signed_response_alg |
			| request_object_signing_alg   |

	@FR-050
	Esquema del escenario: Un valor de request_uris que no es una URL absoluta se rechaza
		Dado que la solicitud incluye "request_object_signing_alg" igual a "none"
		Y que incluye "request_uris" igual a [<valor>]
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"
		Y no se crea ningún cliente

		Ejemplos:
			| valor                        |
			| "/solicitudes/req-1.jwt"     |
			| "panel.ejemplo.co/req-1.jwt" |

	@FR-050
	Esquema del escenario: Un valor de request_uris sin https se rechaza si el request object no tiene firma verificable
		Dado que la solicitud <firma registrada>
		Y que incluye "request_uris" igual a ["http://panel.ejemplo.co/solicitudes/req-1.jwt"]
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"
		Y no se crea ningún cliente

		Ejemplos:
			| firma registrada                                    |
			| incluye "request_object_signing_alg" igual a "none" |
			| no incluye "request_object_signing_alg"             |

	@FR-050
	Esquema del escenario: Un valor de request_uris con https se registra
		Dado que la solicitud <firma registrada>
		Y que incluye "request_uris" igual a ["https://panel.ejemplo.co/solicitudes/req-1.jwt"]
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
		Y la respuesta incluye "request_uris" igual a ["https://panel.ejemplo.co/solicitudes/req-1.jwt"]

		Ejemplos:
			| firma registrada                                    |
			| incluye "request_object_signing_alg" igual a "none" |
			| no incluye "request_object_signing_alg"             |

	@FR-051
	Escenario: Un valor de post_logout_redirect_uris que no es una URI absoluta se rechaza
		Dado que la solicitud incluye "post_logout_redirect_uris" igual a ["/sesion-cerrada"]
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"
		Y no se crea ningún cliente

	@FR-051
	Escenario: Un cliente público no puede registrar http en post_logout_redirect_uris
		Dado un integrador de una app móvil con "application_type" igual a "native", la redirect URI "co.trucker.app:/callback" y "token_endpoint_auth_method" igual a "none"
		Y que la solicitud incluye "post_logout_redirect_uris" igual a ["http://app.ejemplo.co/sesion-cerrada"]
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"
		Y no se crea ningún cliente

	@FR-051
	Esquema del escenario: Un cliente público puede registrar https o un esquema alternativo en post_logout_redirect_uris
		Dado un integrador de una app móvil con "application_type" igual a "native", la redirect URI "co.trucker.app:/callback" y "token_endpoint_auth_method" igual a "none"
		Y que la solicitud incluye "post_logout_redirect_uris" igual a [<valor>]
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
		Y la respuesta incluye "post_logout_redirect_uris" igual a [<valor>]

		Ejemplos:
			| valor                                   |
			| "https://app.ejemplo.co/sesion-cerrada" |
			| "co.trucker.app:/sesion-cerrada"        |

	@FR-093
	Esquema del escenario: Un cliente confidencial puede registrar http en post_logout_redirect_uris
		Dado que la solicitud incluye "token_endpoint_auth_method" igual a "<método>"
		Y que incluye "post_logout_redirect_uris" igual a ["http://panel.ejemplo.co/sesion-cerrada"]
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
		Y la respuesta incluye "post_logout_redirect_uris" igual a ["http://panel.ejemplo.co/sesion-cerrada"]

		Ejemplos:
			| método              |
			| client_secret_basic |
			| client_secret_post  |
```


## Reglas de negocio aplicadas

- Ninguna regla de negocio propia. Los algoritmos admitidos vienen del catálogo de `key-management` ([SPEC](../../key-management/SPEC.md), BR-001, BR-002 y BR-011 de ese contexto). `http` en `post_logout_redirect_uris` se admite solo en clientes confidenciales (FR-051, FR-093).

## Notas de UX/UI

N/A — API sin interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| `id_token_encrypted_response_alg` / `_enc` | `alg` RSA-OAEP o RSA-OAEP-256; `enc` A128CBC-HS256 o A256GCM (por defecto A128CBC-HS256); `enc` exige `alg`; exige `jwks` o `jwks_uri` | FR-045, FR-046, FR-047, FR-048 |
| `userinfo_encrypted_response_alg` / `_enc` | `alg` RSA-OAEP o RSA-OAEP-256; `enc` A128CBC-HS256 o A256GCM (por defecto A128CBC-HS256); `enc` exige `alg`; exige `jwks` o `jwks_uri` | FR-045, FR-046, FR-047, FR-048 |
| `request_object_encryption_alg` / `_enc` | `alg` RSA-OAEP o RSA-OAEP-256; `enc` A128CBC-HS256 o A256GCM (por defecto A128CBC-HS256); `enc` exige `alg`; no exige claves del cliente | FR-045, FR-046, FR-047, FR-048 |
| `userinfo_signed_response_alg`, `request_object_signing_alg` | `none`, RS256, ES256 o EdDSA | FR-049 |
| `request_uris` | URL absoluta; `https` obligatorio mientras `request_object_signing_alg` sea `none` o no esté registrado | FR-050 |
| `post_logout_redirect_uris` | URI absoluta; `https` o esquema alternativo; `http` rechazado en clientes públicos; `http` admitido en clientes confidenciales | FR-051, FR-093 |
| `jwks` / `jwks_uri` | Obligatorio uno de los dos si se pide cifrado del ID token o de userinfo | FR-048 |
| Error | 400 `invalid_client_metadata` | Todos los rechazos de esta historia |

## Fuera del alcance de esta historia

- Firma del ID token y `subject_type` → [US-006](US-006-oidc-signing-and-subject.md)
- Exclusión mutua de `jwks` y `jwks_uri`, y validación del contenido de `jwks_uri` → [US-004](US-004-client-authentication-methods.md) (FR-026, FR-092)
- Definir el catálogo de algoritmos del Identity Provider → [SPEC de key-management](../../key-management/SPEC.md) (FR-030).

## Preguntas abiertas

- Ninguna.

## Verificación INVEST

- [ ] **Independiente** — depende de US-001, de US-004 y del catálogo de `key-management` (US-011 de ese contexto).
- [x] **Negociable** — describe reglas, no implementación.
- [x] **Valiosa** — evita registrar clientes con capacidades que el Identity Provider no cumple.
- [x] **Estimable** — todas las reglas y valores están definidos.
- [x] **Pequeña** — un conjunto acotado de validaciones.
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
