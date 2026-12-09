# US-003 — Detección «una IP, muchas cuentas» y bloqueo de la IP

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-009, FR-010, FR-014, FR-023, FR-024, FR-082, BR-004, BR-005, BR-008, BR-009, BR-024 |
| Depende de | US-001 |

## Historia

**Como** administrador
**quiero** que el Identity Provider detecte a una IP que prueba credenciales contra muchas cuentas y la bloquee 1 hora
**para** frenar ataques de relleno de credenciales sin tener que intervenir a mano.

## Contexto

La detección cuenta, en una ventana deslizante de 15 minutos, los inicios de sesión fallidos (evento «fallo de credenciales o de factor» de `authentication`) con `sub` conocido desde una misma IP; con al menos 50 fallos contra al menos 20 `sub` distintos crea una alerta con la IP como sujeto (FR-009). Los fallos sin `sub` conocido no cuentan (FR-010). Una IP no recibe otra alerta del mismo tipo hasta 15 minutos después de la anterior (FR-014). Cada alerta de este tipo bloquea la IP 1 hora (FR-023), y el bloqueo expira solo (FR-024). Los valores son fijos (BR-004). La aplicación del bloqueo en los puntos de entrada está en US-008; el webhook en US-007. Una nueva alerta para una IP que ya está bloqueada reinicia el bloqueo para que expire 1 hora después de esa alerta (FR-082; BR-024).

## Criterios de aceptación

```gherkin
# language: es
Característica: Detección «una IP, muchas cuentas» y bloqueo

	@FR-009 @FR-023 @BR-004 @BR-008 @BR-009
	Escenario: Se alcanza el umbral y la IP queda bloqueada
		Dado que en los últimos 15 minutos hubo 49 inicios de sesión fallidos con "sub" conocido desde la IP "203.0.113.7" contra 20 "sub" distintos
		Cuando llega un fallo más desde "203.0.113.7" con "sub" conocido
		Entonces se crea una alerta "una IP, muchas cuentas" con sujeto "203.0.113.7" y su ventana de 15 minutos
		Y la IP "203.0.113.7" queda bloqueada durante 1 hora

	@FR-009 @BR-004
	Esquema del escenario: Por debajo del umbral no hay alerta
		Dado que en los últimos 15 minutos hubo <fallos> inicios de sesión fallidos con "sub" conocido desde "203.0.113.7" contra <cuentas> "sub" distintos
		Cuando se evalúa la detección
		Entonces no se crea ninguna alerta
		Y la IP no queda bloqueada

		Ejemplos:
			| fallos | cuentas |
			| 49     | 20      |
			| 50     | 19      |

	@FR-009
	Escenario: Los fallos fuera de la ventana no cuentan
		Dado que hubo 30 fallos con "sub" conocido desde "203.0.113.7" hace 20 minutos y 25 fallos en los últimos 10 minutos, contra 25 "sub" distintos
		Cuando se evalúa la detección
		Entonces no se crea ninguna alerta

	@FR-010 @BR-004
	Escenario: Los fallos contra identificadores inexistentes no cuentan
		Dado que en los últimos 15 minutos hubo 45 fallos con "sub" conocido contra 20 "sub" distintos y 100 fallos sin "sub" conocido desde "203.0.113.7"
		Cuando se evalúa la detección
		Entonces no se crea ninguna alerta

	@FR-014 @BR-005
	Escenario: Una alerta por IP en cada ventana
		Dado que hace 5 minutos se creó una alerta "una IP, muchas cuentas" para "203.0.113.7"
		Cuando la detección se vuelve a cumplir para "203.0.113.7"
		Entonces no se crea otra alerta

	@FR-014 @BR-005
	Escenario: Pasada la ventana se puede volver a alertar
		Dado que hace 16 minutos se creó una alerta "una IP, muchas cuentas" para "203.0.113.7"
		Cuando la detección se vuelve a cumplir para "203.0.113.7"
		Entonces se crea una nueva alerta

	@FR-024 @BR-009
	Escenario: El bloqueo expira a la hora
		Dado que "203.0.113.7" se bloqueó a las 10:00:00
		Cuando son las 11:00:00
		Entonces el bloqueo está expirado
		Y "203.0.113.7" ya no está bloqueada

	@FR-082 @BR-024
	Escenario: Una nueva alerta reinicia el bloqueo vigente
		Dado que "203.0.113.7" está bloqueada desde las 10:00:00 hasta las 11:00:00
		Cuando a las 10:20:00 se crea otra alerta "una IP, muchas cuentas" para "203.0.113.7"
		Entonces el bloqueo de "203.0.113.7" expira a las 11:20:00
```

## Reglas de negocio aplicadas

- BR-004: detección (1) con umbrales fijos; solo cuentan fallos con `sub` conocido.
- BR-005: como máximo una alerta por IP en cada ventana.
- BR-008: el bloqueo de IP es una de las dos acciones automáticas.
- BR-009: solo esta detección bloquea; 1 hora; expira solo.
- BR-024: una nueva alerta para una IP bloqueada reinicia el bloqueo a 1 hora.

## Notas de UX/UI

N/A — proceso interno, sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Alerta | tipo «una IP, muchas cuentas», sujeto IP, ventana, instante | FR-009 |
| Bloqueo de IP | IP, alerta de origen, inicio, expiración = inicio + 1 hora | FR-023 |

## Fuera del alcance de esta historia

- Respuesta 429 en los puntos de entrada → [US-008](US-008-blocked-ip-check-by-contexts.md)
- Listado y desbloqueo por el administrador → [US-009](US-009-admin-blocked-ip-list-and-unblock.md)
- Bloqueo manual → [PROP-004](../proposals/PROP-004-manual-ip-block.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — solo necesita la copia central (US-001).
- [x] **Negociable** — describe la regla, no el algoritmo.
- [x] **Valiosa** — corta ataques de relleno de credenciales.
- [x] **Estimable** — umbrales y duración fijos.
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
