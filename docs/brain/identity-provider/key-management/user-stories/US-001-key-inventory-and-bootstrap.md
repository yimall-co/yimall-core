# US-001 — Inventario de claves y generación inicial

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-001, FR-002, FR-003, FR-004, FR-005, BR-003, BR-004, NFR-007 |
| Depende de | US-012 (custodia del material privado) |

## Historia

**Como** contexto `authorization`
**quiero** que siempre exista exactamente una clave activa por algoritmo de firma y de cifrado, generada con el tamaño o la curva correctos
**para** poder firmar y descifrar desde el primer arranque sin configurar claves a mano.

## Contexto

El Identity Provider admite RS256, ES256 y EdDSA para firma y RSA-OAEP y RSA-OAEP-256 para cifrado (BR-001, BR-002). Por cada uno hay exactamente una clave activa (BR-004). En el primer arranque no hay claves: se genera una por algoritmo y se activa sin pre-publicación, porque no hay tokens previos que verificar (FR-003). Tamaños y curvas en BR-003. El `kid` nunca se repite (FR-005). Con varias instancias del Identity Provider la invariante debe mantenerse (NFR-007).

## Criterios de aceptación

```gherkin
# language: es
Característica: Inventario de claves y generación inicial

	@FR-003 @FR-001 @FR-002
	Escenario: Primer arranque sin claves
		Dado un Identity Provider sin ninguna clave guardada y con la clave maestra configurada
		Cuando el Identity Provider arranca
		Entonces existe exactamente una clave activa para cada algoritmo: RS256, ES256, EdDSA, RSA-OAEP y RSA-OAEP-256
		Y no existe ninguna clave siguiente

	@FR-004 @BR-003
	Esquema del escenario: Tamaño y curva según el algoritmo
		Dado un Identity Provider sin ninguna clave guardada
		Cuando el Identity Provider arranca
		Entonces la clave activa de "<alg>" tiene "kty" igual a "<kty>" y <tamaño>

		Ejemplos:
			| alg          | kty | tamaño                     |
			| RS256        | RSA | un módulo de 2048 bits     |
			| RSA-OAEP     | RSA | un módulo de 2048 bits     |
			| RSA-OAEP-256 | RSA | un módulo de 2048 bits     |
			| ES256        | EC  | "crv" igual a "P-256"      |
			| EdDSA        | OKP | "crv" igual a "Ed25519"    |

	@FR-001
	Escenario: Un arranque posterior no genera claves nuevas
		Dado un Identity Provider con una clave activa por algoritmo
		Cuando el Identity Provider se reinicia
		Entonces las claves activas son las mismas que antes del reinicio

	@FR-005
	Escenario: Los kid nunca se repiten
		Dado un Identity Provider que ha generado, rotado, revocado y expirado claves
		Cuando se comparan los "kid" de todas las claves generadas
		Entonces no hay dos claves con el mismo "kid"

	@NFR-007
	Escenario: Dos instancias arrancan a la vez sin claves
		Dado dos instancias del Identity Provider que comparten la base de datos vacía
		Cuando ambas arrancan al mismo tiempo
		Entonces existe exactamente una clave activa por algoritmo
```

## Reglas de negocio aplicadas

- BR-003: RSA de 2048 bits, P-256 para ES256, Ed25519 para EdDSA.
- BR-004: una clave activa por algoritmo.

## Notas de UX/UI

N/A — el contexto no tiene interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Clave | `kid` único, `alg`, `use`, `kty`, `crv` | Sección 12 del SPEC |

## Fuera del alcance de esta historia

- Rotación de las claves → [US-006](US-006-automatic-rotation.md)
- Cifrado del material privado → [US-012](US-012-encrypted-private-key-custody.md)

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
