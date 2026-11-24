# US-002 — Publicar el JWKS del Identity Provider

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-026, FR-027, BR-012 |
| Depende de | US-001 |

## Historia

**Como** verificador (el `resource-server` o un cliente)
**quiero** descargar un JWKS con la parte pública de todas las claves vigentes, cacheable 1 hora
**para** verificar las firmas de los tokens del Identity Provider y cifrar request objects con la clave correcta.

## Contexto

El JWKS publica la parte pública de toda clave siguiente, activa o retirada, de firma y de cifrado (FR-026). Nunca incluye material privado (FR-032, cubierto en US-012). Los verificadores pueden cachearlo 1 hora (BR-012, FR-027); esto, junto con la pre-publicación de 24 horas, garantiza que conocen la clave nueva antes de que firme.

## Criterios de aceptación

```gherkin
# language: es
Característica: Publicación del JWKS

	Antecedentes:
		Dado un Identity Provider con una clave activa por algoritmo
		Y una clave siguiente de RS256 con "kid" igual a "rs-2"
		Y una clave retirada de ES256 con "kid" igual a "es-1"

	@FR-026
	Escenario: El JWKS incluye las claves siguiente, activa y retirada
		Cuando un verificador pide el JWKS
		Entonces la respuesta tiene código 200
		Y incluye las claves activas de RS256, ES256, EdDSA, RSA-OAEP y RSA-OAEP-256
		Y incluye las claves con "kid" igual a "rs-2" y "es-1"

	@FR-026
	Esquema del escenario: Cada clave publicada tiene sus parámetros
		Cuando un verificador pide el JWKS
		Entonces la clave de "<alg>" incluye "kid", "kty" igual a "<kty>", "use" igual a "<use>" y "alg" igual a "<alg>"

		Ejemplos:
			| alg          | kty | use |
			| RS256        | RSA | sig |
			| ES256        | EC  | sig |
			| EdDSA        | OKP | sig |
			| RSA-OAEP     | RSA | enc |
			| RSA-OAEP-256 | RSA | enc |

	@FR-026
	Escenario: Las claves expiradas, revocadas y descartadas no se publican
		Dado una clave expirada con "kid" igual a "rs-0", una revocada con "kid" igual a "ed-0" y una descartada con "kid" igual a "es-9"
		Cuando un verificador pide el JWKS
		Entonces la respuesta no incluye ninguna clave con "kid" igual a "rs-0", "ed-0" ni "es-9"

	@FR-027 @BR-012
	Escenario: El JWKS se puede cachear 1 hora
		Cuando un verificador pide el JWKS
		Entonces la respuesta incluye la cabecera "Cache-Control" con "max-age=3600"
```

## Reglas de negocio aplicadas

- BR-012: los verificadores pueden cachear el JWKS como máximo 1 hora.

## Notas de UX/UI

N/A — el contexto no tiene interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| JWKS (`jwks_uri`) | RFC 7517; `kid`, `kty`, `use`, `alg`, `crv` en EC y OKP | Solo por TLS (NFR-002) |
| `Cache-Control` | `max-age=3600` | FR-027 |

## Fuera del alcance de esta historia

- Ausencia de material privado → [US-012](US-012-encrypted-private-key-custody.md)
- Documento de descubrimiento → [US-003](US-003-publish-discovery-document.md)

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
