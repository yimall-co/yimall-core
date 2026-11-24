# US-011 — Catálogo de algoritmos para `client-registry`

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-030, BR-001, BR-002, BR-011 |
| Depende de | ninguna |

## Historia

**Como** contexto `client-registry`
**quiero** consultar el catálogo de algoritmos de firma y cifrado que admite el Identity Provider
**para** validar los metadatos de los clientes contra una única fuente de verdad.

## Contexto

`client-registry` valida `id_token_signed_response_alg`, `token_endpoint_auth_signing_alg`, `userinfo_signed_response_alg`, `request_object_signing_alg` y los metadatos de cifrado (sus FR-027, FR-028, FR-042, FR-045, FR-047 y FR-049). Hoy lo hace con su propia política de algoritmos; con este catálogo deja de duplicar la regla (sección 16 del SPEC).

## Criterios de aceptación

```gherkin
# language: es
Característica: Catálogo de algoritmos

	@FR-030 @BR-001 @BR-011
	Escenario: Algoritmos de firma
		Cuando "client-registry" consulta el catálogo
		Entonces la firma de ID token y de "private_key_jwt" admite ["RS256", "ES256", "EdDSA"]
		Y la firma de userinfo y de request objects admite ["none", "RS256", "ES256", "EdDSA"]

	@FR-030 @BR-002
	Escenario: Algoritmos de cifrado
		Cuando "client-registry" consulta el catálogo
		Entonces el cifrado "alg" admite ["RSA-OAEP", "RSA-OAEP-256"]
		Y el cifrado "enc" admite ["A128CBC-HS256", "A256GCM"]
```

## Reglas de negocio aplicadas

- BR-001, BR-002, BR-011: catálogo de algoritmos.

## Notas de UX/UI

N/A — el contexto no tiene interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Catálogo (interno) | listas de BR-001, BR-002 y BR-011 | Coincide con el documento de descubrimiento (US-003) |

## Fuera del alcance de esta historia

- Validar los metadatos de los clientes → [US-004](../../client-registry/user-stories/US-004-client-authentication-methods.md), [US-006](../../client-registry/user-stories/US-006-oidc-signing-and-subject.md) y [US-007](../../client-registry/user-stories/US-007-oidc-encryption-and-request-objects.md) de `client-registry`

## Preguntas abiertas

- Ninguna.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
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
