# US-010 — Bloquear temporalmente tras intentos fallidos

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-070, FR-071, FR-072, BR-011, BR-016, BR-029 |
| Depende de | [US-003](US-003-password-login.md), [US-004](US-004-second-factor.md) |

## Historia

**Como** usuario final
**quiero** que tras muchos intentos fallidos desde una misma dirección se bloquee temporalmente ese intento y se me avise
**para** que nadie pueda adivinar mi contraseña o mis códigos por fuerza bruta.

## Contexto

10 fallos de contraseña, código por correo, TOTP o código de respaldo en los últimos 5 minutos para un mismo par (identificador, IP) bloquean ese par 300 segundos. La ventana es deslizante: en cada fallo se cuentan los fallos de los 5 minutos anteriores, no de bloques fijos de reloj (BR-011, BR-029, mismos valores que la BR-018 de `authorization`). Durante el bloqueo se responde 429 con `Retry-After: 300` y la pantalla de bloqueo, sin verificar credenciales. Si el identificador corresponde a una cuenta, se le envía un aviso de seguridad (BR-016). El bloqueo es por par, no por cuenta: la misma cuenta desde otra IP no queda bloqueada. Levantar el bloqueo antes de tiempo es una propuesta de `identity-and-accounts` ([PROP-003](../../identity-and-accounts/proposals/PROP-003-admin-unlock-user.md)).

## Criterios de aceptación

```gherkin
# language: es
Característica: Bloqueo por intentos fallidos

	Antecedentes:
		Dado la cuenta activa "u-42" con correo "ana@trucker.co"

	@FR-070 @BR-011
	Esquema del escenario: El décimo fallo en 5 minutos bloquea el par
		Dado el par ("ana@trucker.co", "203.0.113.5") acumuló 9 fallos de <tipo> entre las 10:00:00 y las 10:03:00 UTC
		Cuando a las 10:04:00 UTC se produce otro fallo de <tipo> desde "203.0.113.5"
		Entonces el par ("ana@trucker.co", "203.0.113.5") queda bloqueado hasta las 10:09:00 UTC

		Ejemplos:
			| tipo               |
			| contraseña         |
			| código por correo  |
			| TOTP               |
			| código de respaldo |

	@FR-070 @BR-011
	Escenario: Fallos fuera de la ventana de 5 minutos no bloquean
		Dado el par ("ana@trucker.co", "203.0.113.5") tuvo 9 fallos de contraseña a las 10:00:00 UTC
		Cuando a las 10:05:01 UTC se produce otro fallo de contraseña
		Entonces el par no queda bloqueado

	@FR-070 @BR-011 @BR-029
	Escenario: La ventana de 5 minutos es deslizante
		Dado el par ("ana@trucker.co", "203.0.113.5") tuvo 5 fallos de contraseña a las 10:03:00 UTC y 4 a las 10:06:00 UTC
		Cuando a las 10:07:00 UTC se produce otro fallo de contraseña
		Entonces el par ("ana@trucker.co", "203.0.113.5") queda bloqueado hasta las 10:12:00 UTC

	@FR-071 @BR-011
	Escenario: Intento durante el bloqueo
		Dado el par ("ana@trucker.co", "203.0.113.5") está bloqueado
		Cuando desde "203.0.113.5" se envía "ana@trucker.co" con la contraseña correcta
		Entonces se responde con código 429 y "Retry-After: 300"
		Y se muestra la pantalla de bloqueo con el tiempo restante
		Y no se pide a "identity-and-accounts" que verifique la contraseña

	@FR-071 @BR-011
	Escenario: Otra IP no está bloqueada
		Dado el par ("ana@trucker.co", "203.0.113.5") está bloqueado
		Cuando desde "198.51.100.7" se envía "ana@trucker.co" con la contraseña correcta
		Entonces la contraseña se verifica con normalidad

	@FR-072 @BR-016
	Esquema del escenario: Aviso de seguridad al bloquear
		Cuando se bloquea el par ("<identificador>", "203.0.113.5")
		Entonces <aviso>

		Ejemplos:
			| identificador     | aviso                                                       |
			| ana@trucker.co    | se envía un aviso de seguridad de bloqueo a "ana@trucker.co" |
			| nadie@trucker.co  | no se envía ningún aviso                                    |
```

## Reglas de negocio aplicadas

- BR-011: 10 fallos en 5 minutos por par (identificador, IP) → bloqueo de 300 segundos, 429 y `Retry-After: 300`.
- BR-016: aviso de seguridad por bloqueo.
- BR-029: la ventana de 10 fallos es deslizante.

## Notas de UX/UI

Pantalla «Bloqueo» (sección 9 del SPEC): mensaje de bloqueo temporal con el tiempo restante.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Intentos fallidos | identificador, IP, fallos, ventana, bloqueado hasta | 10 en los últimos 5 min (ventana deslizante) → 300 s (sección 12) |
| Respuesta bloqueada | HTTP 429, `Retry-After: 300` | Sin verificar credenciales |

## Fuera del alcance de esta historia

- Bloqueo de IP en la verificación de dispositivo (FR-080) → [US-012](US-012-device-verification-page.md)
- Envío y fallo del aviso de seguridad → [US-011](US-011-security-notifications.md)
- Desbloqueo por el administrador → [PROP-003 de `identity-and-accounts`](../../identity-and-accounts/proposals/PROP-003-admin-unlock-user.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — protege las cuentas ante fuerza bruta.
- [x] **Estimable** — umbrales definidos.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio se verifica con pruebas.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (división MVP aprobada el 2026-11-26; re-aprobada el 2026-11-26 tras v0.4.0).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
