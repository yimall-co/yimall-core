# US-006 — Validar metadatos OIDC de firma, subject_type y URLs informativas

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-041, FR-042, FR-043, FR-044, FR-052, BR-013, BR-014 |
| Depende de | US-001 |

## Historia

**Como** integrador
**quiero** que el registro complete y valide los metadatos de OpenID Connect sobre la firma del ID token, el `subject_type` y las URLs informativas de mi cliente
**para** que mi biblioteca de OpenID Connect funcione con valores conocidos y que la información pública de mi cliente apunte a direcciones válidas.

## Contexto

El registro admite los metadatos de OpenID Connect Dynamic Client Registration 1.0 (sección 2). En el MVP el ID token se firma con RS256 (por defecto), ES256 o EdDSA (BR-014, catálogo de `key-management`) y el único `subject_type` admitido es `public` (BR-013): el mismo `sub` para todos los clientes. `pairwise` queda en [PROP-003](../proposals/PROP-003-pairwise-subject-type.md).

Los metadatos `logo_uri`, `client_uri`, `policy_uri`, `tos_uri`, `jwks_uri` y `sector_identifier_uri` deben ser URLs absolutas (FR-052).

## Criterios de aceptación

```gherkin
# language: es
Característica: Metadatos de OpenID Connect de firma, subject_type y URLs

	Antecedentes:
		Dado un integrador con la redirect URI "https://panel.ejemplo.co/callback" y el resto de metadatos válidos

	@FR-041 @BR-014
	Escenario: Sin id_token_signed_response_alg se asigna RS256
		Dado que la solicitud no incluye "id_token_signed_response_alg"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
		Y la respuesta incluye "id_token_signed_response_alg" igual a "RS256"

	@FR-042 @BR-014
	Esquema del escenario: id_token_signed_response_alg admite solo RS256, ES256 y EdDSA
		Dado que la solicitud incluye "id_token_signed_response_alg" igual a "<alg>"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código <resultado>

		Ejemplos:
			| alg   | resultado                                |
			| RS256 | 201                                      |
			| ES256 | 201                                      |
			| EdDSA | 201                                      |
			| HS256 | 400 y el error "invalid_client_metadata" |
			| PS256 | 400 y el error "invalid_client_metadata" |
			| none  | 400 y el error "invalid_client_metadata" |

	@FR-043 @BR-013
	Escenario: Sin subject_type se asigna public
		Dado que la solicitud no incluye "subject_type"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
		Y la respuesta incluye "subject_type" igual a "public"

	@FR-044 @BR-013
	Escenario: Un subject_type pairwise se rechaza
		Dado que la solicitud incluye "subject_type" igual a "pairwise"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"
		Y no se crea ningún cliente

	@FR-052
	Esquema del escenario: Las URLs informativas absolutas se aceptan
		Dado que la solicitud incluye "<metadato>" igual a "<url>"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201

		Ejemplos:
			| metadato   | url                                 |
			| logo_uri   | https://panel.ejemplo.co/logo.png   |
			| client_uri | https://panel.ejemplo.co            |
			| policy_uri | https://panel.ejemplo.co/privacidad |
			| tos_uri    | https://panel.ejemplo.co/terminos   |

	@FR-052
	Esquema del escenario: Una URL que no es absoluta se rechaza
		Dado que la solicitud incluye "<metadato>" igual a "<valor>"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"

		Ejemplos:
			| metadato              | valor            |
			| logo_uri              | /logo.png        |
			| client_uri            | panel.ejemplo.co |
			| policy_uri            | privacidad.html  |
			| tos_uri               | terminos         |
			| jwks_uri              | /jwks.json       |
			| sector_identifier_uri | sector.json      |
```

## Reglas de negocio aplicadas

- BR-013: el único `subject_type` admitido es `public`.
- BR-014: algoritmos de firma admitidos para el ID token: RS256, ES256 y EdDSA.

## Notas de UX/UI

N/A — API sin interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| `id_token_signed_response_alg` | RS256 (por defecto), ES256 o EdDSA | FR-041, FR-042 |
| `subject_type` | `public` (por defecto y único valor) | FR-043, FR-044 |
| `logo_uri`, `client_uri`, `policy_uri`, `tos_uri`, `jwks_uri`, `sector_identifier_uri` | URL absoluta | FR-052 |
| Error | 400 `invalid_client_metadata` | Todos los rechazos de esta historia |

## Fuera del alcance de esta historia

- Metadatos de cifrado, de userinfo y de request objects → [US-007](US-007-oidc-encryption-and-request-objects.md)
- Reglas de `jwks_uri` con `private_key_jwt` → [US-004](US-004-client-authentication-methods.md)
- `subject_type` pairwise → [PROP-003](../proposals/PROP-003-pairwise-subject-type.md)
- Metadatos con etiqueta de idioma, como `client_name#es`, que se tratan como no reconocidos (BR-020) → [US-001](US-001-open-registration.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — solo necesita el endpoint de registro de US-001.
- [x] **Negociable** — describe reglas, no implementación.
- [x] **Valiosa** — el integrador obtiene valores OIDC predecibles.
- [x] **Estimable** — reglas explícitas en el SPEC.
- [x] **Pequeña** — un conjunto acotado de validaciones.
- [x] **Comprobable** — ejemplos concretos aceptados y rechazados.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (2026-11-24, tras los cambios de EdDSA de la v0.4.0).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
