# US-003 — Proteger el autorregistro de suplantación y abuso

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-003, FR-009, FR-010, FR-011, FR-012, BR-005, BR-006, BR-007 |
| Depende de | [US-001](US-001-self-registration.md), [US-002](US-002-email-verification.md) |

## Historia

**Como** usuario final
**quiero** que nadie pueda ocupar mi correo ni averiguar si tengo cuenta
**para** que mi identidad y mi cuenta no queden en manos de otra persona.

## Contexto

Las pantallas públicas responden igual exista o no la cuenta. Un alta nueva sobre una pendiente creada por autorregistro la reemplaza por completo, incluida la contraseña, para cortar el pre-hijacking. Una pendiente que creó o invitó el administrador no se reemplaza: se trata como una cuenta existente (FR-009).

## Criterios de aceptación

```gherkin
# language: es
Característica: Altas repetidas y límite por IP

	@FR-009 @BR-006
	Esquema del escenario: Correo con una cuenta que no está pendiente
		Dado la cuenta "u-42" con correo "ana@yimall.co" en estado "<estado>"
		Cuando un visitante se registra con "ana@yimall.co"
		Entonces ve la misma pantalla que en un alta nueva
		Y "u-42" no cambia y no se crea otra cuenta

		Ejemplos:
			| estado      |
			| activa      |
			| desactivada |
			| en borrado  |

	@FR-009 @FR-010 @BR-005 @BR-006
	Esquema del escenario: Correo de una cuenta pendiente creada por el administrador
		Dado la cuenta pendiente "u-50" con correo "luis@yimall.co" creada por <origen>
		Cuando un visitante se registra con "luis@yimall.co"
		Entonces ve la misma pantalla que en un alta nueva
		Y "u-50" no cambia, su enlace de alta sigue válido y no se crea otra cuenta
		Y "luis@yimall.co" recibe un aviso del intento

		Ejemplos:
			| origen                             |
			| un alta del administrador          |
			| una invitación del administrador   |

	@FR-010 @BR-006
	Escenario: Aviso al dueño
		Dado la cuenta activa "u-42" con correo "ana@yimall.co"
		Cuando un visitante se registra con "ana@yimall.co"
		Entonces "ana@yimall.co" recibe un aviso del intento

	@FR-011 @BR-005
	Escenario: El alta nueva reemplaza a la pendiente creada por autorregistro
		Dado una cuenta pendiente creada por autorregistro con correo "ana@yimall.co", alias "intruso" y una contraseña del atacante
		Cuando la dueña del correo se registra con el alias "ana.gomez" y otra contraseña
		Entonces la cuenta tiene solo los datos, la contraseña, el alias y la aceptación del alta nueva
		Y los códigos y enlaces anteriores dejan de ser válidos
		Y el alias "intruso" queda libre

	@FR-011 @FR-003 @BR-005
	Escenario: Tras el reemplazo se envía un código nuevo
		Dado una cuenta pendiente creada por autorregistro con correo "ana@yimall.co" y el código "111111" enviado
		Cuando la dueña del correo se registra de nuevo con "ana@yimall.co"
		Entonces se envía un código nuevo de 6 dígitos a "ana@yimall.co"
		Y el código "111111" deja de ser válido

	@FR-011 @BR-005
	Escenario: Altas simultáneas con el mismo correo
		Cuando dos visitantes se registran a la vez con "ana@yimall.co"
		Entonces existe una sola cuenta pendiente con ese correo

	@FR-012 @BR-007
	Escenario: Límite por IP
		Dado la IP "203.0.113.7" envió 10 autorregistros en la última hora
		Cuando envía otro
		Entonces recibe 429 con la cabecera "Retry-After"
		Y no se crea ni cambia ninguna cuenta
```

## Reglas de negocio aplicadas

- BR-005: un alta nueva reemplaza a la pendiente creada por autorregistro; la que creó o invitó el administrador se trata como una cuenta existente; el código solo vale en el navegador que hizo el alta.
- BR-006: las pantallas públicas no revelan si un correo tiene cuenta; el dueño recibe un aviso.
- BR-007: máximo 10 autorregistros por hora y por IP, sin CAPTCHA.

## Notas de UX/UI

La pantalla tras el envío es siempre la del código. La respuesta 429 indica que se intente más tarde.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| `Retry-After` | segundos | FR-012 |

## Fuera del alcance de esta historia

- CAPTCHA → [PROP-007](../proposals/PROP-007-registration-captcha.md)
- Tiempo equivalente al verificar contraseñas → [US-024](US-024-quality-and-non-functional.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — aporta el beneficio descrito al actor.
- [x] **Estimable** — reglas y límites definidos.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio se verifica con pruebas, inspección, análisis o demostración.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (2026-12-06).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
