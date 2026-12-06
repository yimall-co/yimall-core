# US-007 — Cambiar mi correo

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-008, FR-023, FR-024, FR-025, FR-026, FR-086, FR-101, BR-002, BR-004, BR-006, BR-011, BR-012 |
| Depende de | [US-002](US-002-email-verification.md), [US-006](US-006-view-and-edit-profile.md) |

## Historia

**Como** usuario final
**quiero** cambiar el correo de mi cuenta verificando el nuevo
**para** seguir entrando y recibiendo avisos si cambio de correo, sin que otro lo haga por mí.

## Contexto

Es una operación sensible. El correo actual sigue vigente hasta verificar el nuevo. Las sesiones se conservan.

## Criterios de aceptación

```gherkin
# language: es
Característica: Cambio de correo

	Antecedentes:
		Dado la cuenta activa "u-42" con correo "ana@yimall.co" y una sesión en dos navegadores

	@FR-023 @BR-011
	Esquema del escenario: Autenticación reciente
		Dado el "auth_time" del usuario fue hace <segundos> segundos
		Cuando inicia el cambio de correo
		Entonces <resultado>

		Ejemplos:
			| segundos | resultado                                                        |
			| 300      | continúa sin volver a autenticarse                               |
			| 301      | se pide a "authorization" una autenticación con "max_age=300"    |

	@FR-024 @BR-004 @BR-012
	Escenario: Pedir el cambio
		Cuando pide cambiar a "ana@nuevo.co"
		Entonces se envía un código a "ana@nuevo.co"
		Y el correo de la cuenta sigue siendo "ana@yimall.co"

	@FR-025 @BR-012
	Escenario: Verificar el correo nuevo
		Dado el usuario pidió cambiar a "ana@nuevo.co"
		Cuando envía el código válido
		Entonces el correo de la cuenta es "ana@nuevo.co" con "email_verified" verdadero

	@FR-086 @BR-012
	Escenario: Aviso y sesiones
		Cuando se aplica el cambio a "ana@nuevo.co"
		Entonces "ana@yimall.co" recibe un aviso
		Y las dos sesiones siguen siendo válidas

	@FR-026 @BR-006 @BR-012
	Escenario: El correo nuevo es de otra cuenta
		Dado la cuenta "u-7" tiene el correo "luis@yimall.co"
		Cuando el usuario pide cambiar a "luis@yimall.co"
		Entonces ve la misma pantalla que con un correo libre
		Y el cambio no se aplica
		Y "luis@yimall.co" recibe un aviso del intento

	@FR-101 @BR-002 @BR-012
	Escenario: El correo se ocupa antes de confirmarlo
		Dado el usuario pidió cambiar a "ana@nuevo.co" y otra cuenta se registró después con ese correo
		Cuando envía el código válido
		Entonces ve el mensaje «no se pudo cambiar el correo; inténtalo con otro»
		Y el correo de la cuenta sigue siendo "ana@yimall.co"
		Y "ana@nuevo.co" no recibe ningún aviso

	@BR-004
	Escenario: Reenviar el código del correo nuevo
		Dado el usuario pidió cambiar a "ana@nuevo.co" y recibió el código "111111"
		Cuando pide reenviar el código
		Entonces se envía un código nuevo a "ana@nuevo.co"
		Y el código "111111" deja de ser válido

	@FR-008 @BR-004
	Escenario: Límite de 3 envíos en 15 minutos
		Dado ya se enviaron 3 códigos a "ana@nuevo.co" en los últimos 15 minutos
		Cuando el usuario pide reenviar el código
		Entonces ve la misma pantalla
		Y no se envía otro código a "ana@nuevo.co"
```

## Reglas de negocio aplicadas

- BR-002: el correo es único.
- BR-004: código de 6 dígitos, 10 minutos, un solo uso, 5 fallos y 3 envíos cada 15 minutos por correo de destino.
- BR-006: las pantallas públicas no revelan si un correo tiene cuenta; el dueño recibe un aviso.
- BR-011: una operación sensible exige una autenticación de 5 minutos o menos, con el segundo factor si lo hay.
- BR-012: un correo nuevo solo se aplica tras verificarlo; se avisa al anterior y se conservan las sesiones.

## Notas de UX/UI

«Mi cuenta» → cambiar correo → campo del código.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Código | BR-004 | Propósito: cambio de correo |
| `max_age` | 300 | OpenID Connect Core, sección 3.1.2.1 |

## Fuera del alcance de esta historia

- Cambio de correo por el administrador → [US-020](US-020-admin-edit-account-and-factors.md)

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
