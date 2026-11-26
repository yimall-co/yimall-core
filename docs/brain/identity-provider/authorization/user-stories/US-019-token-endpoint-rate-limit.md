# US-019 — Límite de intentos fallidos en el endpoint de token

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-109, BR-018 |
| Depende de | US-008 |

## Historia

**Como** administrador
**quiero** que el endpoint de token bloquee durante un tiempo a quien acumula fallos de autenticación o de grant
**para** frenar la fuerza bruta de secretos de cliente y de códigos de autorización.

## Contexto

El límite se cuenta por par (`client_id`, dirección IP). Solo cuentan las respuestas `invalid_client` e `invalid_grant`. Con 10 de ellas en los últimos 5 minutos, el par queda bloqueado 300 segundos: cada solicitud recibe 429 con `Retry-After: 300` y no se procesa (BR-018). El evento de auditoría del bloqueo está en US-021.

## Criterios de aceptación

```gherkin
# language: es
Característica: Límite de intentos en el endpoint de token

	Antecedentes:
		Dado el cliente "app-web" que llama desde la IP "203.0.113.10"

	@FR-109 @BR-018
	Escenario: Diez fallos en 5 minutos bloquean el par
		Dado que el par ("app-web", "203.0.113.10") recibió 10 respuestas "invalid_client" entre las 10:00:00 y las 10:04:00
		Cuando a las 10:04:30 llega otra solicitud del par, aunque sus credenciales sean correctas
		Entonces la respuesta tiene código 429 y la cabecera "Retry-After: 300"
		Y la solicitud no se procesa

	@FR-109 @BR-018
	Escenario: invalid_client e invalid_grant suman juntos
		Dado que el par recibió 6 respuestas "invalid_grant" y 4 "invalid_client" en los últimos 5 minutos
		Cuando llega otra solicitud del par
		Entonces la respuesta tiene código 429 y la cabecera "Retry-After: 300"

	@FR-109
	Escenario: Nueve fallos no bloquean
		Dado que el par recibió 9 respuestas "invalid_grant" en los últimos 5 minutos
		Cuando llega una solicitud válida del par
		Entonces la solicitud se procesa con normalidad

	@FR-109
	Escenario: Los fallos fuera de la ventana de 5 minutos no cuentan
		Dado que el par recibió 5 respuestas "invalid_client" a las 10:00 y 5 a las 10:06
		Cuando a las 10:06:30 llega otra solicitud del par
		Entonces la solicitud se procesa con normalidad

	@FR-109
	Escenario: Otros errores no cuentan para el límite
		Dado que el par recibió 10 respuestas "invalid_request" en los últimos 5 minutos
		Cuando llega una solicitud válida del par
		Entonces la solicitud se procesa con normalidad

	@FR-109 @BR-018
	Escenario: El bloqueo dura 300 segundos
		Dado que el par quedó bloqueado a las 10:04:00
		Cuando llega una solicitud válida del par a las "<hora>"
		Entonces "<resultado>"

		Ejemplos:
			| hora     | resultado                                              |
			| 10:08:59 | la respuesta tiene código 429 y "Retry-After: 300"     |
			| 10:09:00 | la solicitud se procesa con normalidad                 |

	@FR-109
	Escenario: El bloqueo afecta solo al par
		Dado que el par ("app-web", "203.0.113.10") está bloqueado
		Cuando "app-web" llama desde la IP "198.51.100.7"
		Entonces la solicitud se procesa con normalidad
```

## Reglas de negocio aplicadas

- BR-018: 10 respuestas `invalid_client` o `invalid_grant` en 5 minutos por par (`client_id`, IP) bloquean el par 300 segundos con 429 y `Retry-After: 300`.

## Notas de UX/UI

N/A — es una API.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Contador de intentos | par (`client_id`, IP), fallos, bloqueado hasta | Sección 12 del SPEC |
| Respuesta de bloqueo | código 429, `Retry-After: 300` | FR-109 |

## Fuera del alcance de esta historia

- Auditoría del rechazo por límite de intentos → [US-021](US-021-audit-trail.md)

## Preguntas abiertas

- Ninguna.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — frena ataques de fuerza bruta.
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
