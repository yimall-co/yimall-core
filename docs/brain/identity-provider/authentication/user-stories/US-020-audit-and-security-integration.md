# US-020 — Integrar la autenticación con `audit-and-security`: eventos, bloqueo global de IP y cabeceras

| Campo | Valor |
| --- | --- |
| Estado | `draft` (OQ-016 respondida el 2026-12-08; pendiente de OQ-005 para la parte de verificación de dispositivo de FR-107 y de aprobación del usuario) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-106, FR-107, FR-108, FR-109, BR-034, BR-035, BR-036 |
| Depende de | [US-003](US-003-password-login.md), [US-004](US-004-second-factor.md), [US-005](US-005-factor-enrollment-during-login.md), [US-009](US-009-password-recovery.md), [US-010](US-010-failed-attempts-lockout.md), [US-012](US-012-device-verification-page.md), [US-013](US-013-audit-trail-and-admin-query.md) |

## Historia

**Como** administrador del Identity Provider
**quiero** que los eventos de inicio de sesión lleguen a `audit-and-security` aunque el proceso se caiga, que una IP que ataca muchas cuentas no pueda seguir probando credenciales y que las pantallas lleven las cabeceras de seguridad comunes
**para** detectar relleno de credenciales y fuerza bruta distribuida, frenar al atacante en todos los puntos de entrada a la vez y proteger las pantallas sin configurarlas contexto por contexto.

## Contexto

`audit-and-security` detecta ataques sobre los inicios de sesión fallidos de este contexto, que incluyen la IP y, si el identificador corresponde a una cuenta, el `sub` (FR-086; [SPEC de audit-and-security](../../audit-and-security/SPEC.md) v0.2.0, FR-009 y FR-010). El servicio de autenticación publica en el `EventBus` con Transactional Outbox los eventos de auditoría de inicio de sesión exitoso, fallo de credenciales o de factor, bloqueo, inscripción de factor, generación de códigos de respaldo, cambio de contraseña y cierre de sesión con causa: el evento se guarda en el esquema propio en la misma transacción que la auditoría local, con un identificador del evento de origen único, y se entrega al menos una vez ([ADR-004](../../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Propuesto) (FR-106, BR-034).

Cuando la detección «una IP, muchas cuentas» se cumple, `audit-and-security` bloquea la IP 1 hora. Antes de procesar una petición a los endpoints de inicio de sesión del usuario final, el servicio de autenticación pregunta «¿IP bloqueada?» con 2 segundos de espera y, si lo está, responde 429 con `Retry-After` (FR-107, BR-035); si la consulta falla, falla abierto (FR-108). El bloqueo por par (identificador, IP) de BR-011 se conserva. El bloqueo aplica al envío de identificador y contraseña, al segundo factor, a la inscripción de factor, a la recuperación de contraseña y a la verificación de dispositivo, y el usuario ve la pantalla de bloqueo de FR-071 con el código 429 y `Retry-After` (respuesta a OQ-016, Usuario, 2026-12-08). La parte de verificación de dispositivo depende de OQ-005, como el resto del flujo de dispositivo.

Todas las respuestas HTTP, también las pantallas, llevan las cabeceras comunes de FR-030 a FR-035 de `audit-and-security` (FR-109, BR-036).

## Criterios de aceptación

```gherkin
# language: es
Característica: Integración con audit-and-security

	@FR-106 @BR-034
	Esquema del escenario: Los eventos de seguridad se publican con outbox
		Cuando el servicio de autenticación registra el evento de auditoría de <evento>
		Entonces en la misma transacción queda en el outbox del esquema "idp_authentication" un evento de <evento> con un identificador del evento de origen único
		Y el evento se publica en el "EventBus"

		Ejemplos:
			| evento                                   |
			| inicio de sesión exitoso                 |
			| fallo de credenciales                    |
			| fallo de factor                          |
			| bloqueo de un par (identificador, IP)    |
			| inscripción de factor                    |
			| generación de códigos de respaldo        |
			| cambio de contraseña                     |
			| cierre de sesión con causa «expiración»  |

	@FR-106 @BR-034
	Escenario: Un evento confirmado no se pierde si el proceso termina antes de entregarlo
		Dado que un inicio de sesión falló por contraseña incorrecta desde la IP "203.0.113.7" y la transacción se confirmó
		Y el proceso terminó antes de entregar el evento
		Cuando el proceso vuelve a arrancar
		Entonces el evento de fallo de credenciales con la IP "203.0.113.7" se entrega a "audit-and-security"

	@FR-107 @BR-035
	Esquema del escenario: Una IP bloqueada ve la pantalla de bloqueo en los endpoints de inicio de sesión
		Dado que "audit-and-security" responde que la IP "203.0.113.7" está bloqueada y faltan 2400 segundos
		Cuando la IP "203.0.113.7" <acción>
		Entonces el servicio de autenticación responde con código 429 y la cabecera "Retry-After: 2400"
		Y muestra la pantalla de bloqueo
		Y no procesa la petición

		Ejemplos:
			| acción                                                  |
			| envía identificador y contraseña en el inicio de sesión |
			| envía el código del segundo factor                      |
			| envía la inscripción de un factor                       |
			| pide la recuperación de contraseña                      |

	@FR-107 @BR-035
	Escenario: Una IP bloqueada no puede confirmar un dispositivo (pendiente de OQ-005)
		Dado que "audit-and-security" responde que la IP "203.0.113.7" está bloqueada y faltan 2400 segundos
		Cuando la IP "203.0.113.7" envía un "user_code" en la página de verificación de dispositivo
		Entonces el servicio de autenticación responde con código 429, la cabecera "Retry-After: 2400" y la pantalla de bloqueo

	@FR-108 @BR-035
	Esquema del escenario: Si la consulta falla, el inicio de sesión falla abierto
		Dado que la consulta «¿IP bloqueada?» para la IP "198.51.100.20" <fallo>
		Cuando la IP "198.51.100.20" envía identificador y contraseña correctos de una cuenta activa sin factor
		Entonces el servicio de autenticación autentica al usuario
		Y registra el fallo de la consulta en su log

		Ejemplos:
			| fallo                      |
			| no responde en 2 segundos  |
			| devuelve un error          |

	@FR-109 @BR-036
	Escenario: Las pantallas llevan las cabeceras de seguridad comunes
		Cuando el servicio de autenticación responde la pantalla de inicio de sesión
		Entonces la respuesta incluye las cabeceras de FR-030 a FR-034 de "audit-and-security"
		Y si contiene tokens, códigos o datos personales incluye "Cache-Control: no-store" (FR-035 de "audit-and-security")
```

## Reglas de negocio aplicadas

- BR-034: publicación con Transactional Outbox, al menos una vez, con identificador único; la auditoría local sigue siendo la fuente de verdad.
- BR-035: bloqueo global de IP con falla abierta; BR-011 se conserva.
- BR-036: cabeceras de seguridad comunes; las pantallas pueden endurecer la CSP, nunca relajarla.

## Notas de UX/UI

Con la respuesta 429 del bloqueo global de IP se muestra la pantalla de bloqueo de FR-071 (respuesta a OQ-016).

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
| --- | --- | --- |
| Evento publicado | Campos de FR-086 e identificador del evento de origen único | FR-106; BR-001 de `audit-and-security` |
| «¿IP bloqueada?» | `bloqueada` con segundos restantes o `no_bloqueada`; espera de 2 s | FR-107, FR-108; FR-025 de `audit-and-security` |
| Respuesta a IP bloqueada | 429 con `Retry-After` y pantalla de bloqueo de FR-071 | FR-107; dispositivo: OQ-005 |

## Fuera del alcance de esta historia

- Detectar ataques y decidir el bloqueo → `audit-and-security` (US-003 y US-004 de ese contexto)
- Bloqueo por par (identificador, IP) → [US-010](US-010-failed-attempts-lockout.md)

## Preguntas abiertas

- OQ-005 (existente): flujo de dispositivo, para la parte de verificación de dispositivo de FR-107.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — el contrato del evento se define en el diseño.
- [x] **Valiosa** — detección de ataques y bloqueo en todos los puntos de entrada.
- [x] **Estimable** — OQ-016 respondida; la parte de dispositivo sigue a OQ-005.
- [ ] **Pequeña** — agrupa publicación, bloqueo y cabeceras; puede dividirse si el equipo lo pide.
- [x] **Comprobable** — cada criterio tiene valores concretos.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [ ] Ninguna pregunta abierta bloquea esta historia (OQ-005 en la parte de dispositivo).
- [x] Las dependencias están identificadas.
- [ ] Aprobada por el usuario o responsable de producto.

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
