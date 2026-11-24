# US-004 — Firmar contenidos para `authorization`

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-021, FR-022, FR-013, BR-001, BR-004, BR-011 |
| Depende de | US-001 |

## Historia

**Como** contexto `authorization`
**quiero** pedir la firma de un contenido indicando el algoritmo y recibir un JWS con el `kid` de la clave activa
**para** emitir ID tokens y access tokens firmados sin manejar claves privadas.

## Contexto

`authorization` decide qué firmar y con qué algoritmo (por ejemplo, el `id_token_signed_response_alg` del cliente). El gestor firma con la clave activa de ese algoritmo (BR-004) y pone `alg` y `kid` en la cabecera (FR-021). `none` no es una firma: si un contenido no se firma, `authorization` no llama al gestor (FR-022, BR-011). Si no hay clave activa para ese algoritmo (FR-012), la firma se rechaza (FR-013).

## Criterios de aceptación

```gherkin
# language: es
Característica: Firma para authorization

	@FR-021
	Esquema del escenario: Firma con la clave activa del algoritmo
		Dado que la clave activa de "<alg>" tiene "kid" igual a "<kid>"
		Cuando "authorization" pide firmar el contenido {"sub":"u-1"} con "<alg>"
		Entonces el gestor devuelve un JWS cuya cabecera tiene "alg" igual a "<alg>" y "kid" igual a "<kid>"
		Y la firma se verifica con la clave pública "<kid>" del JWKS

		Ejemplos:
			| alg   | kid  |
			| RS256 | rs-1 |
			| ES256 | es-1 |
			| EdDSA | ed-1 |

	@FR-022 @BR-011
	Esquema del escenario: Algoritmos no admitidos se rechazan
		Cuando "authorization" pide firmar un contenido con "<alg>"
		Entonces el gestor rechaza la solicitud

		Ejemplos:
			| alg   |
			| none  |
			| HS256 |
			| PS256 |

	@FR-013
	Escenario: Sin clave activa la firma se rechaza
		Dado que el algoritmo "ES256" quedó sin clave activa por superar los 97 días sin rotar
		Cuando "authorization" pide firmar un contenido con "ES256"
		Entonces el gestor rechaza la solicitud

	@FR-021
	Escenario: Firma durante una rotación
		Dado que la clave "rs-1" de RS256 pasa a retirada y "rs-2" pasa a activa
		Cuando "authorization" pide firmar con "RS256" después de la activación
		Entonces el JWS tiene "kid" igual a "rs-2"
```

## Reglas de negocio aplicadas

- BR-001: algoritmos de firma admitidos.
- BR-004: se firma con la clave activa del algoritmo.
- BR-011: `none` no es una firma del gestor.

## Notas de UX/UI

N/A — el contexto no tiene interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Solicitud de firma (interna) | contenido + `alg` de BR-001 | Respuesta: JWS compacto (RFC 7515) |
| Rendimiento | p95 ≤ 50 ms a 100 solicitudes/s | NFR-003, verificado en US-014 |

## Fuera del alcance de esta historia

- Decidir el contenido y la vida útil de los tokens → contexto `authorization`
- Cifrar ID tokens con claves del cliente → contexto `authorization`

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
