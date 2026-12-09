# US-020 — Entrega poll de SETs

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-061, FR-062, BR-017, BR-020 |
| Depende de | US-012, US-014 |

## Historia

**Como** cliente receptor con entrega poll
**quiero** recoger mis SETs pendientes y reconocerlos cuando quiera
**para** recibir señales sin exponer un endpoint público.

## Contexto

Con entrega poll, el cliente pide sus SETs pendientes según la RFC 8936 y deja de recibir los que reconoce (FR-061). Los que siguen sin reconocer 7 días después de su generación se descartan y se auditan (FR-062). El cliente se autentica con el mismo access token de `client_credentials` con `ssf.manage` que usa para gestionar su stream (FR-037; BR-020, responde OQ-001).

## Criterios de aceptación

```gherkin
# language: es
Característica: Entrega poll

	Antecedentes:
		Dado que "app-fletes" tiene un stream poll en estado "enabled"
		Y hay 2 SETs pendientes para "app-fletes" con "jti" "s-1" y "s-2"

	@FR-061 @BR-017
	Escenario: Recoger y reconocer
		Cuando "app-fletes" pide sus SETs
		Entonces recibe "s-1" y "s-2"
		Cuando "app-fletes" reconoce "s-1" y vuelve a pedir sus SETs
		Entonces recibe solo "s-2"

	@FR-061
	Escenario: Sin reconocer se vuelven a entregar
		Cuando "app-fletes" pide sus SETs dos veces sin reconocer ninguno
		Entonces recibe "s-1" y "s-2" las dos veces

	@FR-062 @BR-017
	Escenario: Descarte a los 7 días
		Dado que "s-2" se generó hace 7 días y no se ha reconocido
		Cuando se cumple el plazo
		Entonces "s-2" se descarta
		Y se guarda un evento de auditoría de SET descartado

	@FR-061 @BR-020
	Esquema del escenario: Autenticación en el endpoint de poll
		Cuando "app-fletes" pide sus SETs con <token>
		Entonces la respuesta tiene código <código> y el error "<error>"
		Y no recibe ningún SET

		Ejemplos:
			| token                                   | código | error           |
			| ningún access token                     | 401    | unauthenticated |
			| un access token sin el scope "ssf.manage" | 403    | forbidden       |
```

## Reglas de negocio aplicadas

- BR-017: SETs sin reconocer se conservan 7 días.
- BR-020: el poll usa el access token de `client_credentials` con `ssf.manage`.

## Notas de UX/UI

N/A — interfaz entre sistemas, sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Poll | petición de SETs y reconocimientos por `jti` | FR-061; RFC 8936, sección 2 |

## Fuera del alcance de esta historia

- Entrega push → [US-019](US-019-push-delivery.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — necesita un stream (US-012) y SETs (US-014).
- [x] **Negociable** — sigue la RFC 8936.
- [x] **Valiosa** — clientes sin endpoint público reciben señales.
- [x] **Estimable** — OQ-001 respondida (BR-020).
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio es una prueba automatizable.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [ ] Aprobada por el usuario o responsable de producto.

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
