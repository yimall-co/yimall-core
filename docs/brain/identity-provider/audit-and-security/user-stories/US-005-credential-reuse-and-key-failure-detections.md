# US-005 — Detecciones de reuso de credenciales y fallos operativos de claves

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-012, FR-013, FR-015, BR-004, BR-005 |
| Depende de | US-001 |

## Historia

**Como** administrador
**quiero** recibir una alerta por cada reuso de un código o refresh token y por cada fallo de rotación o deshabilitación de una clave
**para** reaccionar a posibles robos de tokens y a problemas que comprometen la firma del Identity Provider.

## Contexto

«Reuso de credenciales» se dispara con los rechazos de `authorization` por reuso de código o reuso de refresh token (FR-117 de `authorization`) y señala el `client_id` (FR-012). «Fallos operativos» se dispara con los eventos de `key-management` de fallo de rotación o deshabilitación por límite (FR-037 de `key-management`) y señala el `kid` (FR-013). Ambas crean exactamente una alerta por hecho (FR-015); un evento repetido no crea otra porque la ingesta es idempotente (US-001).

## Criterios de aceptación

```gherkin
# language: es
Característica: Reuso de credenciales y fallos operativos

	@FR-012 @BR-004
	Esquema del escenario: Rechazo por reuso crea una alerta
		Cuando el servicio de seguridad guarda un rechazo de "authorization" por "<motivo>" con "client_id" "app-fletes"
		Entonces se crea una alerta "reuso de credenciales" con sujeto "app-fletes"

		Ejemplos:
			| motivo                  |
			| reuso de código         |
			| reuso de refresh token  |

	@FR-012
	Escenario: Otros rechazos no crean alerta de reuso
		Cuando el servicio de seguridad guarda un rechazo de "authorization" por "fallo de PKCE" con "client_id" "app-fletes"
		Entonces no se crea ninguna alerta "reuso de credenciales"

	@FR-013 @BR-004
	Esquema del escenario: Fallo operativo de una clave crea una alerta
		Cuando el servicio de seguridad guarda un evento de "key-management" de "<tipo>" con "kid" "k-2026-12"
		Entonces se crea una alerta "fallos operativos" con sujeto "k-2026-12"

		Ejemplos:
			| tipo                        |
			| fallo de rotación           |
			| deshabilitación por límite  |

	@FR-015 @BR-005
	Escenario: Dos hechos seguidos crean dos alertas
		Dado que hace 1 minuto se creó una alerta "reuso de credenciales" para "app-fletes" por el evento "ev-1"
		Cuando el servicio de seguridad guarda otro rechazo por reuso de código de "app-fletes" con identificador "ev-2"
		Entonces existen dos alertas "reuso de credenciales" para "app-fletes"

	@FR-015
	Escenario: El mismo hecho recibido dos veces crea una sola alerta
		Dado que el evento "ev-1" ya creó una alerta
		Cuando el servicio de seguridad recibe otra vez el evento "ev-1"
		Entonces sigue existiendo una única alerta por "ev-1"
```

## Reglas de negocio aplicadas

- BR-004: detecciones (3) y (4).
- BR-005: exactamente una alerta por hecho.

## Notas de UX/UI

N/A — proceso interno, sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Alerta «reuso de credenciales» | sujeto `client_id`, instante | FR-012 |
| Alerta «fallos operativos» | sujeto `kid`, instante | FR-013 |

## Fuera del alcance de esta historia

- Señal `session-revoked` por reuso → [US-014](US-014-set-format-and-session-revoked.md)
- Envío al webhook → [US-007](US-007-alert-webhook.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — solo necesita la copia central (US-001).
- [x] **Negociable** — describe la regla, no la implementación.
- [x] **Valiosa** — avisa de robos de tokens y de fallos de claves.
- [x] **Estimable** — disparadores concretos.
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
