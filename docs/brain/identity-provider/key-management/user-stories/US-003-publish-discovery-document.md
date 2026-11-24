# US-003 — Publicar el documento de descubrimiento de OpenID Connect

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-028, FR-029, FR-038, BR-001, BR-002, BR-011 |
| Depende de | US-002; campos de `authorization` y `client-registry` |

## Historia

**Como** verificador (un cliente o una biblioteca de OpenID Connect)
**quiero** descargar `/.well-known/openid-configuration` con el `jwks_uri`, los algoritmos admitidos y los campos de los demás contextos
**para** configurar mi integración de forma automática, sin copiar valores a mano.

## Contexto

OpenID Connect Discovery 1.0 define el documento de descubrimiento. El gestor de claves lo publica: aporta `jwks_uri` y las listas de algoritmos (FR-028), y lo compone con los campos que expone cada contexto, como `issuer` y los endpoints de `authorization` o el `registration_endpoint` de `client-registry` (FR-029). Si un contexto no entrega sus campos, se usan los últimos que entregó y, si nunca los entregó, se responde 503 (FR-038).

## Criterios de aceptación

```gherkin
# language: es
Característica: Documento de descubrimiento

	@FR-028
	Escenario: Algoritmos de firma publicados
		Cuando un verificador pide "/.well-known/openid-configuration"
		Entonces la respuesta tiene código 200 e incluye "jwks_uri"
		Y "id_token_signing_alg_values_supported" es ["RS256", "ES256", "EdDSA"]
		Y "token_endpoint_auth_signing_alg_values_supported" es ["RS256", "ES256", "EdDSA"]
		Y "userinfo_signing_alg_values_supported" es ["none", "RS256", "ES256", "EdDSA"]
		Y "request_object_signing_alg_values_supported" es ["none", "RS256", "ES256", "EdDSA"]

	@FR-028
	Esquema del escenario: Algoritmos de cifrado publicados
		Cuando un verificador pide "/.well-known/openid-configuration"
		Entonces "<campo alg>" es ["RSA-OAEP", "RSA-OAEP-256"]
		Y "<campo enc>" es ["A128CBC-HS256", "A256GCM"]

		Ejemplos:
			| campo alg                                   | campo enc                                   |
			| id_token_encryption_alg_values_supported    | id_token_encryption_enc_values_supported    |
			| userinfo_encryption_alg_values_supported    | userinfo_encryption_enc_values_supported    |
			| request_object_encryption_alg_values_supported | request_object_encryption_enc_values_supported |

	@FR-028
	Escenario: El jwks_uri apunta al JWKS publicado
		Cuando un verificador pide el documento y luego el "jwks_uri" que contiene
		Entonces obtiene el JWKS de US-002

	@FR-029
	Escenario: Se incluyen los campos de los demás contextos
		Dado que "client-registry" expone "registration_endpoint" igual a "https://idp.trucker.co/register"
		Cuando un verificador pide "/.well-known/openid-configuration"
		Entonces la respuesta incluye "registration_endpoint" igual a "https://idp.trucker.co/register"

	@FR-038
	Escenario: Un contexto no entrega sus campos pero los entregó antes
		Dado que "client-registry" entregó antes "registration_endpoint" igual a "https://idp.trucker.co/register"
		Y que ahora no entrega sus campos
		Cuando un verificador pide "/.well-known/openid-configuration"
		Entonces la respuesta tiene código 200
		Y incluye "registration_endpoint" igual a "https://idp.trucker.co/register"

	@FR-038
	Escenario: Un contexto nunca entregó sus campos
		Dado que "authorization" no ha entregado nunca sus campos
		Cuando un verificador pide "/.well-known/openid-configuration"
		Entonces la respuesta tiene código 503
```

## Reglas de negocio aplicadas

- BR-001: firma RS256, ES256 y EdDSA.
- BR-002: cifrado RSA-OAEP y RSA-OAEP-256; A128CBC-HS256 y A256GCM.
- BR-011: `none` solo para userinfo y request objects.

## Notas de UX/UI

N/A — el contexto no tiene interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| `/.well-known/openid-configuration` | OpenID Connect Discovery 1.0, sección 3 | Solo por TLS (NFR-002) |

## Fuera del alcance de esta historia

- Valores de `issuer`, endpoints y `scopes_supported` → contextos `authorization` y `client-registry`

## Preguntas abiertas

- Ninguna.

## Verificación INVEST

- [ ] **Independiente** — depende de los campos que expongan `authorization` y `client-registry`.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — aporta valor por sí sola al actor.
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
