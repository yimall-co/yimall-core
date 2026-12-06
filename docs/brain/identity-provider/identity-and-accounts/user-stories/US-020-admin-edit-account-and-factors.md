# US-020 — Corregir datos y quitar factores de una cuenta

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-070, FR-071, FR-072, FR-079, FR-086, FR-091, FR-092, FR-093, FR-097, FR-098, FR-099, FR-102, BR-002, BR-012, BR-024, BR-030 |
| Depende de | [US-007](US-007-change-email.md), [US-017](US-017-administrator-check.md), [US-019](US-019-admin-account-queries.md) |

## Historia

**Como** administrador
**quiero** corregir los datos de una cuenta y quitar los factores perdidos
**para** que una persona que no puede hacerlo por sí misma recupere el uso de su cuenta.

## Contexto

El administrador no puede fijar contraseñas. Editar el perfil, cambiar el correo y quitar los factores solo se admiten en cuentas `activa` o `desactivada` (FR-102). Quitar los factores permite entrar solo con contraseña o inscribir otro factor en el siguiente inicio de sesión que pida `mfa`.

## Criterios de aceptación

```gherkin
# language: es
Característica: Edición de una cuenta por el administrador

	Antecedentes:
		Dado un administrador autenticado con "mfa"
		Y la cuenta activa "u-42" con correo "ana@yimall.co" y un factor TOTP

	@FR-070 @BR-024
	Escenario: Editar el perfil
		Cuando cambia los apellidos de "u-42" a "Gómez Ruiz"
		Entonces la cuenta tiene esos apellidos

	@FR-071 @BR-012
	Escenario: Cambiar el correo exige verificarlo
		Cuando cambia el correo de "u-42" a "ana@nuevo.co"
		Entonces "ana@nuevo.co" recibe un enlace de verificación de un solo uso válido 72 horas
		Y el correo de la cuenta sigue siendo "ana@yimall.co"

	@FR-097 @FR-086 @BR-012
	Escenario: Confirmar el correo nuevo sin iniciar sesión
		Dado el administrador cambió el correo a "ana@nuevo.co" hace 71 horas
		Cuando la persona confirma desde el enlace sin haber iniciado sesión
		Entonces el correo de la cuenta es "ana@nuevo.co" con "email_verified" verdadero
		Y "ana@yimall.co" recibe un aviso

	@FR-098 @BR-002 @BR-012
	Esquema del escenario: El enlace no aplica el cambio
		Dado el administrador cambió el correo a "ana@nuevo.co"
		Cuando la persona confirma desde el enlace y <caso>
		Entonces ve la página de error
		Y el correo de la cuenta no cambia

		Ejemplos:
			| caso                                              |
			| pasaron más de 72 horas                           |
			| el enlace ya se usó                               |
			| el enlace no existe                               |
			| "ana@nuevo.co" ya pertenece a otra cuenta         |

	@FR-099 @BR-002 @BR-030
	Escenario: El correo nuevo ya tiene cuenta
		Dado la cuenta "u-7" con correo "luis@yimall.co"
		Cuando cambia el correo de "u-42" a "luis@yimall.co"
		Entonces recibe 409 con el error "conflict"
		Y no se envía ningún enlace

	@FR-072 @BR-024
	Escenario: Quitar los factores
		Cuando quita los factores de "u-42"
		Entonces "u-42" no tiene factores ni códigos de respaldo

	@FR-079 @BR-024
	Esquema del escenario: Aviso al usuario
		Cuando el administrador <acción>
		Entonces "ana@yimall.co" recibe un aviso

		Ejemplos:
			| acción                     |
			| edita el perfil            |
			| cambia el correo           |
			| quita los factores         |

	@FR-091 @BR-030
	Escenario: Datos inválidos
		Dado hoy es 2026-12-06
		Cuando envía la fecha de nacimiento 2008-12-07, de una persona que cumple 18 años mañana
		Entonces recibe 400 con el error "invalid_request"
		Y la cuenta no cambia

	@FR-102 @BR-024
	Esquema del escenario: Estados en los que se admite la edición
		Dado la cuenta "u-50" en estado "<estado>"
		Cuando el administrador <acción> de "u-50"
		Entonces la operación se aplica

		Ejemplos:
			| estado      | acción                         |
			| activa      | cambia los apellidos           |
			| desactivada | cambia los apellidos           |
			| desactivada | cambia el correo               |
			| desactivada | quita los factores             |

	@FR-102 @FR-093 @BR-030
	Esquema del escenario: Estados en los que no se admite la edición
		Dado la cuenta "u-50" en estado "<estado>"
		Cuando el administrador <acción> de "u-50"
		Entonces recibe 409 con el error "invalid_state_transition"
		Y "u-50" no cambia

		Ejemplos:
			| estado     | acción                 |
			| pendiente  | cambia los apellidos   |
			| pendiente  | cambia el correo       |
			| pendiente  | quita los factores     |
			| en borrado | cambia los apellidos   |
			| en borrado | cambia el correo       |
			| en borrado | quita los factores     |

	@FR-092 @BR-030
	Esquema del escenario: Sin cuenta
		Cuando edita una cuenta <caso>
		Entonces recibe 404 con el error "not_found"

		Ejemplos:
			| caso        |
			| inexistente |
			| borrada     |
```

## Reglas de negocio aplicadas

- BR-002: el correo es único.
- BR-012: un correo nuevo solo se aplica tras verificarlo, aquí con un enlace de 72 horas; se avisa al anterior y se conservan las sesiones.
- BR-024: el administrador gestiona las cuentas y el usuario recibe un aviso de cada cambio; editar, cambiar el correo y quitar factores solo se admiten en cuentas activas o desactivadas.
- BR-030: errores JSON `{error, error_description}` con los códigos comunes de las API de administración.

## Notas de UX/UI

API sin pantalla para el administrador. La persona confirma el correo nuevo en una pantalla que abre desde el enlace.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Perfil | sección 12 del SPEC | — |
| Enlace de verificación del correo | un solo uso, 72 horas | Se guarda solo su hash |

## Fuera del alcance de esta historia

- Desactivar, reactivar y borrar → [US-021](US-021-admin-account-lifecycle.md)
- Levantar el bloqueo temporal → [PROP-003](../proposals/PROP-003-admin-unlock-user.md)

## Preguntas abiertas

Ninguna. OQ-016 se respondió el 2026-12-03.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — aporta el beneficio descrito al actor.
- [x] **Estimable** — reglas y contratos definidos.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio se verifica con pruebas.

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
