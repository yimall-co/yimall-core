# US-015 — Crear e invitar cuentas como administrador

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-051, FR-052, FR-053, FR-054, FR-055, FR-056, FR-057, FR-091, BR-001, BR-002, BR-003, BR-015, BR-020, BR-030 |
| Depende de | [US-004](US-004-profile-and-password-validation.md), [US-017](US-017-administrator-check.md) |

## Historia

**Como** administrador
**quiero** crear una cuenta o invitar a una persona por correo
**para** incorporar personas sin conocer ni fijar su contraseña.

## Contexto

Crear: el administrador da los datos obligatorios y la persona solo fija su contraseña. Invitar: da solo el correo y la persona completa todo. En ambos casos la persona acepta los términos, puede dar alias y teléfono como datos opcionales, igual que en el autorregistro, y el enlace verifica su correo.

## Criterios de aceptación

```gherkin
# language: es
Característica: Alta por el administrador e invitación

	Antecedentes:
		Dado un administrador autenticado con "mfa"

	@FR-051 @BR-001 @BR-020
	Escenario: Crear una cuenta
		Cuando crea "luis@yimall.co" con nombre, apellidos y fecha de nacimiento válidos
		Entonces la cuenta queda "pendiente"
		Y "luis@yimall.co" recibe un enlace de alta válido 72 horas

	@FR-052 @BR-001 @BR-020
	Escenario: Invitar
		Cuando invita a "eva@yimall.co"
		Entonces existe una cuenta "pendiente" solo con ese correo
		Y "eva@yimall.co" recibe un enlace de alta válido 72 horas

	@FR-053 @BR-015
	Esquema del escenario: Datos que pide el enlace
		Cuando la persona abre el enlace de una cuenta <origen>
		Entonces se le piden <datos>
		Y se le ofrecen alias y teléfono como datos opcionales

		Ejemplos:
			| origen   | datos                                                                              |
			| creada   | la contraseña y la aceptación de términos y política de datos                      |
			| invitada | nombre, apellidos, fecha de nacimiento, contraseña y aceptación de ambos documentos |

	@FR-054 @BR-020
	Escenario: Completar el alta
		Cuando la persona envía datos válidos desde el enlace
		Entonces la cuenta queda "activa" con "email_verified" verdadero
		Y el enlace deja de ser válido

	@FR-053 @FR-054 @BR-002 @BR-015
	Escenario: Datos incompletos
		Cuando la persona invitada no acepta la política de datos
		Entonces el alta se rechaza
		Y el enlace sigue siendo válido

	@FR-055 @BR-020
	Esquema del escenario: Enlace no válido
		Cuando se abre un enlace que <situación>
		Entonces se muestra la página de error y la cuenta no cambia

		Ejemplos:
			| situación                         |
			| se envió hace más de 72 horas     |
			| ya se usó                         |
			| fue sustituido por un reenvío     |

	@FR-056 @BR-003
	Escenario: Reenviar el enlace
		Dado la cuenta pendiente de "eva@yimall.co" con el enlace caducado
		Cuando el administrador lo reenvía
		Entonces "eva@yimall.co" recibe un enlace nuevo válido 72 horas

	@FR-091 @BR-030
	Esquema del escenario: Datos de alta inválidos
		Cuando el administrador crea una cuenta con <dato>
		Entonces recibe 400 con el error "invalid_request"
		Y no se crea ninguna cuenta ni se envía ningún enlace

		Ejemplos:
			| dato                                         |
			| el correo "luis@"                            |
			| la fecha de nacimiento sin informar          |

	@FR-057 @BR-002 @BR-030
	Escenario: Correo con cuenta
		Dado existe una cuenta con "ana@yimall.co"
		Cuando el administrador la crea o invita con "ana@yimall.co"
		Entonces recibe 409 con el error "conflict"
```

## Reglas de negocio aplicadas

- BR-001: una cuenta nace por autorregistro, por alta del administrador o por invitación.
- BR-002: correo, nombre, apellidos y fecha de nacimiento son obligatorios en una cuenta activa; el correo es único.
- BR-003: sin verificar el correo no se puede iniciar sesión; las cuentas pendientes se conservan sin límite.
- BR-015: se aceptan términos y política de datos en el alta y en cada versión nueva, también con SSO.
- BR-020: enlace de alta de un solo uso, válido 72 horas, que verifica el correo.
- BR-030: errores JSON `{error, error_description}` con los códigos comunes de las API de administración.

## Notas de UX/UI

Pantalla «Completar alta» para la persona. El administrador usa la API.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Enlace de alta | un solo uso; 72 horas | Se guarda solo su hash |
| Error 400 | `invalid_request` | FR-091, BR-030 |
| Error 409 | `conflict` | BR-030 |

## Fuera del alcance de esta historia

- Alta por otras aplicaciones → [PROP-004](../proposals/PROP-004-account-creation-by-applications.md)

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
