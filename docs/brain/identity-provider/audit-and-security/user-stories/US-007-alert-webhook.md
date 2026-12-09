# US-007 — Envío de alertas a un webhook firmado

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-018, FR-019, FR-020, FR-021, FR-022, FR-074, FR-075, FR-076, BR-007, BR-021, BR-028 |
| Depende de | US-003 |

## Historia

**Como** administrador
**quiero** que cada alerta se envíe a un webhook firmado que configura el operador
**para** recibirla en mis herramientas de guardia sin consultar la API continuamente.

## Contexto

Donde el operador configuró la URL y el secreto HMAC, cada alerta nueva se envía por POST con un cuerpo JSON (id, tipo de detección, sujeto, ventana en las de umbral, instante) (FR-018). La cabecera `X-Yimall-Signature` lleva el HMAC-SHA256 del cuerpo en hexadecimal (FR-019) y `X-Yimall-Timestamp` el instante del envío (FR-020). Si no se confirma, se reintenta desde 1 segundo duplicando hasta 5 minutos, sin límite (FR-021). La alerta sigue en la API pase lo que pase (FR-022). El formato es el de BR-021 (responde OQ-006): campos `id`, `type` (FR-074), `subject`, `window_start`, `window_end` y `occurred_at`, con instantes RFC 3339 en UTC (FR-075); `X-Yimall-Timestamp` en segundos Unix; firma sobre `<timestamp>.<cuerpo>`; cualquier respuesta 2xx confirma y cada intento espera 10 segundos (FR-076).

## Criterios de aceptación

```gherkin
# language: es
Característica: Webhook de alertas

	Antecedentes:
		Dado que el operador configuró la URL "https://guardia.yimall.co/alertas" y un secreto HMAC

	@FR-018 @BR-007
	Escenario: Una alerta nueva se envía al webhook
		Cuando se crea una alerta "una IP, muchas cuentas" para "203.0.113.7"
		Entonces se envía un POST a "https://guardia.yimall.co/alertas" con un cuerpo JSON que contiene el id de la alerta, el tipo de detección, el sujeto "203.0.113.7", la ventana y el instante

	@FR-019 @BR-007
	Escenario: El cuerpo va firmado
		Cuando se envía una alerta al webhook
		Entonces la cabecera "X-Yimall-Signature" es el HMAC-SHA256 en hexadecimal, con el secreto configurado, de la cadena formada por el valor de "X-Yimall-Timestamp", un punto y el cuerpo enviado

	@FR-020
	Escenario: El envío lleva su instante
		Cuando se envía una alerta al webhook
		Entonces la cabecera "X-Yimall-Timestamp" contiene el instante del envío en segundos Unix

	@FR-021 @BR-007
	Escenario: Reintentos con intervalo creciente sin límite
		Dado que el webhook responde con código 500
		Cuando pasan los reintentos
		Entonces los intervalos entre intentos son 1 s, 2 s, 4 s y siguen duplicándose hasta 5 minutos
		Y los intentos continúan cada 5 minutos hasta que el webhook confirma

	@FR-022
	Escenario: La alerta sigue en la API aunque el webhook falle
		Dado que el webhook no confirma la recepción de la alerta "al-1"
		Cuando el administrador consulta las alertas
		Entonces la alerta "al-1" aparece

	@FR-018
	Escenario: Sin webhook configurado no se envía nada
		Dado que el operador no configuró el webhook
		Cuando se crea una alerta
		Entonces no se envía ninguna petición
		Y la alerta aparece en la consulta del administrador

	@FR-018 @FR-074 @FR-075 @BR-021
	Esquema del escenario: Cuerpo del webhook por tipo de detección
		Cuando se crea una alerta "<detección>" con sujeto "<valor>" por un evento de "<origen>"
		Entonces el cuerpo enviado tiene "type" igual a "<type>" y "subject" con el campo "<campo>" igual a "<valor>"
		Y "occurred_at" está en formato RFC 3339 en UTC

		Ejemplos:
			| detección              | origen                       | type                  | campo     | valor        |
			| una IP, muchas cuentas | fallos de inicio de sesión   | ip_many_accounts      | ip        | 203.0.113.7  |
			| muchas IP, una cuenta  | fallos de inicio de sesión   | account_many_ips      | sub       | 7f3c…        |
			| reuso de credenciales  | rechazo por reuso de código  | credential_reuse      | client_id | app-fletes   |
			| fallos operativos      | fallo de rotación            | key_rotation_failure  | kid       | k-2026-12    |
			| fallos operativos      | deshabilitación por límite   | key_disabled_by_limit | kid       | k-2026-12    |

	@FR-018 @FR-075
	Escenario: Ventana en las detecciones de umbral
		Cuando se crea una alerta "una IP, muchas cuentas" con ventana de 10:00:00 a 10:15:00 UTC del 2026-12-07
		Entonces el cuerpo enviado tiene "window_start" "2026-12-07T10:00:00Z" y "window_end" "2026-12-07T10:15:00Z"

	@FR-021 @BR-021
	Esquema del escenario: Cualquier 2xx confirma
		Cuando el webhook responde con código <código>
		Entonces el envío queda confirmado y no se reintenta

		Ejemplos:
			| código |
			| 200    |
			| 202    |
			| 204    |

	@FR-076 @BR-021
	Escenario: Un intento sin respuesta en 10 segundos se reintenta
		Dado que el webhook no responde en 10 segundos
		Cuando se envía una alerta
		Entonces el intento cuenta como no confirmado
		Y se reintenta según los intervalos de FR-021
```

## Reglas de negocio aplicadas

- BR-007: canales API y webhook; firma HMAC-SHA256; reintentos sin límite; la alerta permanece en la API.
- BR-021: formato del webhook, firma, confirmación 2xx y 10 segundos por intento.
- BR-028: el webhook usa POST.

## Notas de UX/UI

N/A — integración entre sistemas, sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| POST al webhook | POST; cuerpo JSON: `id`, `type`, `subject` (`ip`, `sub`, `client_id`, `kid`), `window_start`, `window_end`, `occurred_at` | FR-018, FR-074, FR-075 |
| `X-Yimall-Signature` | HMAC-SHA256 hexadecimal de `<timestamp>.<cuerpo>` | FR-019; RFC 2104 |
| `X-Yimall-Timestamp` | segundos Unix | FR-020 |

## Fuera del alcance de esta historia

- Alertas por correo → [PROP-003](../proposals/PROP-003-admin-email-alerts.md)
- Auditoría de envíos fallidos y confirmados → [US-022](US-022-own-audit-trail.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — necesita alertas de cualquier detección.
- [x] **Negociable** — el formato exacto está abierto (OQ-006).
- [x] **Valiosa** — alertas en tiempo real para el equipo de guardia.
- [x] **Estimable** — formato definido en BR-021.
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
