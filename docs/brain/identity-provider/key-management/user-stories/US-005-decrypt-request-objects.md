# US-005 — Descifrar request objects para `authorization`

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-023, FR-024, FR-025, BR-002, BR-013 |
| Depende de | US-001 |

## Historia

**Como** contexto `authorization`
**quiero** pedir el descifrado de un request object cifrado con una clave pública del Identity Provider
**para** aceptar solicitudes de autorización cifradas sin manejar claves privadas.

## Contexto

Los clientes cifran los request objects con las claves de cifrado publicadas del Identity Provider (OpenID Connect Core, sección 6.3.1). Pueden usar cualquier clave publicada: siguiente, activa o retirada (FR-023). El JWE debe indicar su `kid` (FR-025, BR-013). Se rechazan `kid` no vigentes, `alg` o `enc` fuera del catálogo y JWE que no se pueden descifrar (FR-024).

## Criterios de aceptación

```gherkin
# language: es
Característica: Descifrado de request objects

	@FR-023
	Esquema del escenario: Descifrado con una clave publicada
		Dado una clave de cifrado "<estado>" de "RSA-OAEP-256" con "kid" igual a "enc-<n>"
		Y un request object cifrado con esa clave, "alg" igual a "RSA-OAEP-256", "enc" igual a "<enc>" y "kid" igual a "enc-<n>"
		Cuando "authorization" pide descifrarlo
		Entonces el gestor devuelve el contenido original

		Ejemplos:
			| estado    | n | enc           |
			| activa    | 1 | A256GCM       |
			| siguiente | 2 | A128CBC-HS256 |
			| retirada  | 0 | A256GCM       |

	@FR-024
	Esquema del escenario: Rechazos al descifrar
		Dado un request object con <condición>
		Cuando "authorization" pide descifrarlo
		Entonces el gestor rechaza la solicitud

		Ejemplos:
			| condición                                             |
			| "kid" de una clave expirada                           |
			| "kid" de una clave revocada                           |
			| "kid" igual a "desconocido"                           |
			| "alg" igual a "RSA1_5"                                |
			| "enc" igual a "A192GCM"                               |
			| un texto cifrado alterado                             |

	@FR-025 @BR-013
	Escenario: JWE sin kid se rechaza
		Dado un request object cifrado con la clave activa de "RSA-OAEP" pero sin "kid" en la cabecera
		Cuando "authorization" pide descifrarlo
		Entonces el gestor rechaza la solicitud
```

## Reglas de negocio aplicadas

- BR-002: `alg` RSA-OAEP y RSA-OAEP-256; `enc` A128CBC-HS256 y A256GCM.
- BR-013: ciclo de vida de las claves de cifrado; todo JWE indica su `kid`.

## Notas de UX/UI

N/A — el contexto no tiene interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Solicitud de descifrado (interna) | JWE compacto (RFC 7516) con `kid` | Respuesta: contenido descifrado |

## Fuera del alcance de esta historia

- Validar la firma del request object descifrado → contexto `authorization`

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
