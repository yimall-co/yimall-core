# US-001 — Crear mi cuenta por autorregistro

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-001, FR-002, FR-003, FR-013, FR-045, FR-083, FR-100, FR-106, BR-001, BR-003, BR-015, BR-017, BR-027 |
| Depende de | [US-004](US-004-profile-and-password-validation.md); [US-016 de `authentication`](../../authentication/user-stories/US-016-self-registration-handoff.md) (paso al autorregistro y vuelta) |

## Historia

**Como** visitante
**quiero** crear mi cuenta desde una página pública
**para** usar las aplicaciones de Yimall sin depender de que nadie me dé de alta.

## Contexto

El visitante llega desde el enlace «crear cuenta» de `authentication` o porque el cliente pidió `prompt=create`. La cuenta nace `pendiente` y no sirve para iniciar sesión hasta verificar el correo (BR-003).

## Criterios de aceptación

```gherkin
# language: es
Característica: Autorregistro

	Antecedentes:
		Dado la versión vigente "2026-12" de los términos y de la política de datos
		Y no existe ninguna cuenta con el correo "ana@yimall.co"

	@FR-001
	Escenario: Contenido de la página
		Cuando un visitante abre el autorregistro
		Entonces la página pide correo, nombre, apellidos, fecha de nacimiento y contraseña con sus reglas visibles
		Y ofrece alias y teléfono como opcionales y la aceptación de términos y política de datos
		Y ofrece el enlace «ya tengo cuenta / iniciar sesión»

	@FR-083 @BR-027
	Esquema del escenario: Llegada desde una solicitud pendiente
		Dado la solicitud pendiente "req-1"
		Cuando "authentication" cede el control porque <motivo>
		Entonces se muestra el autorregistro conservando "req-1"

		Ejemplos:
			| motivo                                |
			| el visitante eligió «crear cuenta»    |
			| "req-1" incluye "prompt=create"       |

	@FR-100 @BR-027
	Escenario: Volver al inicio de sesión con «ya tengo cuenta / iniciar sesión»
		Dado el visitante está en el autorregistro conservando la solicitud pendiente "req-1"
		Cuando elige «ya tengo cuenta / iniciar sesión»
		Entonces el control vuelve a "authentication" con "req-1"
		Y no se crea ni cambia ninguna cuenta

	@FR-106 @BR-027
	Escenario: «Ya tengo cuenta / iniciar sesión» sin solicitud pendiente
		Dado el visitante abrió el autorregistro directamente, sin solicitud pendiente vigente
		Cuando elige «ya tengo cuenta / iniciar sesión»
		Entonces se le lleva a «Mi cuenta», que pide iniciar sesión
		Y no se crea ni cambia ninguna cuenta

	@FR-002 @FR-045 @BR-001 @BR-003 @BR-017
	Escenario: Alta válida
		Cuando el visitante envía datos válidos con el correo "ana@yimall.co" y acepta los términos y la política de datos
		Entonces existe una cuenta "pendiente" con ese correo
		Y su "sub" es un UUID versión 4

	@FR-003
	Escenario: Envío del código de verificación
		Cuando se crea la cuenta pendiente de "ana@yimall.co"
		Entonces se envía un código de 6 dígitos a "ana@yimall.co"

	@FR-013 @BR-015
	Escenario: Sin aceptar los términos
		Cuando el visitante envía datos válidos sin aceptar los términos o la política de datos
		Entonces el alta se rechaza
		Y no se crea ninguna cuenta
```

## Reglas de negocio aplicadas

- BR-001: una cuenta nace por autorregistro, por alta del administrador o por invitación.
- BR-003: sin verificar el correo no se puede iniciar sesión; las cuentas pendientes se conservan sin límite.
- BR-015: se aceptan términos y política de datos en el alta y en cada versión nueva, también con SSO.
- BR-017: `sub` UUID versión 4 opaco, inmutable y nunca reutilizado.
- BR-027: se llega al alta por «crear cuenta» o `prompt=create`; el alta no crea una sesión; «ya tengo cuenta / iniciar sesión» vuelve al inicio de sesión de la misma solicitud.

## Notas de UX/UI

Pantalla «Autorregistro» de la sección 9 del SPEC, que dibuja `identity-web` ([US-007](../../../identity-web/user-stories/US-007-create-account.md)).

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Formulario de alta | sección 12 del SPEC | Las validaciones están en [US-004](US-004-profile-and-password-validation.md) |
| Aceptación | documento, versión e instante | BR-015 |

## Fuera del alcance de esta historia

- Verificar el correo → [US-002](US-002-email-verification.md)
- Correo ya registrado y límite por IP → [US-003](US-003-repeated-registration-and-rate-limit.md)
- CAPTCHA → [PROP-007](../proposals/PROP-007-registration-captcha.md)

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
