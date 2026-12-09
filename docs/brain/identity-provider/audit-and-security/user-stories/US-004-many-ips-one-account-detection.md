# US-004 — Detección «muchas IP, una cuenta»

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-010, FR-011, FR-014, BR-004, BR-005 |
| Depende de | US-001 |

## Historia

**Como** administrador
**quiero** que el Identity Provider detecte una cuenta atacada desde muchas IP distintas
**para** enterarme de ataques distribuidos de fuerza bruta contra una cuenta concreta.

## Contexto

La detección cuenta, en una ventana deslizante de 60 minutos, los inicios de sesión fallidos contra un mismo `sub`; con al menos 50 fallos desde al menos 10 IP distintas crea una alerta con el `sub` como sujeto (FR-011). Los fallos sin `sub` conocido no cuentan (FR-010). Una cuenta no recibe otra alerta del mismo tipo hasta 60 minutos después de la anterior (FR-014). Esta detección no bloquea IP (BR-009); su otra acción automática, la señal `credential-compromise`, está en US-018.

## Criterios de aceptación

```gherkin
# language: es
Característica: Detección «muchas IP, una cuenta»

	@FR-011 @BR-004
	Escenario: Se alcanza el umbral y se crea la alerta
		Dado que en los últimos 60 minutos hubo 49 inicios de sesión fallidos contra el "sub" "7f3c…" desde 10 IP distintas
		Cuando llega un fallo más contra "7f3c…"
		Entonces se crea una alerta "muchas IP, una cuenta" con sujeto "7f3c…" y su ventana de 60 minutos
		Y ninguna IP queda bloqueada

	@FR-011 @BR-004
	Esquema del escenario: Por debajo del umbral no hay alerta
		Dado que en los últimos 60 minutos hubo <fallos> fallos contra "7f3c…" desde <ips> IP distintas
		Cuando se evalúa la detección
		Entonces no se crea ninguna alerta

		Ejemplos:
			| fallos | ips |
			| 49     | 10  |
			| 50     | 9   |

	@FR-011
	Escenario: Los fallos fuera de la ventana no cuentan
		Dado que hubo 30 fallos contra "7f3c…" hace 70 minutos y 25 en los últimos 30 minutos, desde 12 IP distintas
		Cuando se evalúa la detección
		Entonces no se crea ninguna alerta

	@FR-010
	Escenario: Fallos sin sub conocido no cuentan
		Dado que en los últimos 60 minutos hubo 200 fallos sin "sub" conocido desde 30 IP distintas
		Cuando se evalúa la detección
		Entonces no se crea ninguna alerta "muchas IP, una cuenta"

	@FR-014 @BR-005
	Esquema del escenario: Una alerta por cuenta en cada ventana
		Dado que hace <minutos> minutos se creó una alerta "muchas IP, una cuenta" para "7f3c…"
		Cuando la detección se vuelve a cumplir para "7f3c…"
		Entonces <resultado>

		Ejemplos:
			| minutos | resultado                     |
			| 30      | no se crea otra alerta        |
			| 61      | se crea una nueva alerta      |
```

## Reglas de negocio aplicadas

- BR-004: detección (2) con umbrales fijos; solo cuentan fallos con `sub` conocido.
- BR-005: como máximo una alerta por cuenta en cada ventana.

## Notas de UX/UI

N/A — proceso interno, sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Alerta | tipo «muchas IP, una cuenta», sujeto `sub`, ventana, instante | FR-011 |

## Fuera del alcance de esta historia

- Señal `credential-compromise` → [US-018](US-018-credential-compromise-signal.md)
- Revocación automática de sesiones → [PROP-005](../proposals/PROP-005-automatic-session-revocation-on-detection.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — solo necesita la copia central (US-001).
- [x] **Negociable** — describe la regla, no el algoritmo.
- [x] **Valiosa** — revela ataques distribuidos contra una cuenta.
- [x] **Estimable** — umbrales fijos.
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
