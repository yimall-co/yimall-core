# US-008 — Cerrar todas las sesiones de una cuenta dada de baja

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-058, FR-103, BR-014 |
| Depende de | [US-006](US-006-session-lifecycle.md), [US-007](US-007-logout.md) |

## Historia

**Como** `identity-and-accounts`
**quiero** que, al avisar la desactivación o el borrado de una cuenta, se cierren todas sus sesiones
**para** que una cuenta dada de baja no pueda seguir usando ninguna aplicación de Yimall desde ningún navegador.

## Contexto

`identity-and-accounts` es dueño de las cuentas y avisa sus bajas (sección 15 del SPEC). Al recibir el aviso, el servicio de autenticación cierra todas las sesiones de esa cuenta, en todos los navegadores, con la causa `baja de cuenta` (BR-014). Cada cierre se avisa a `authorization` para revocar sus tokens (FR-052, en [US-007](US-007-logout.md)). Si la baja ocurre mientras el usuario está en el segundo factor, `identity-and-accounts` informa la cuenta como no activa y no se autentica (sección 13 del SPEC).

## Criterios de aceptación

```gherkin
# language: es
Característica: Baja de cuenta

	Antecedentes:
		Dado la cuenta "u-42" con la sesión "s-1" en el navegador A y la sesión "s-2" en el navegador B
		Y la cuenta "u-7" con la sesión "s-3" en el navegador A

	@FR-058 @BR-014
	Esquema del escenario: La baja cierra todas las sesiones de la cuenta
		Cuando "identity-and-accounts" avisa que la cuenta "u-42" <evento>
		Entonces "s-1" y "s-2" quedan cerradas
		Y se avisa a "authorization" "s-1" y "s-2" con la causa "baja de cuenta"
		Y "s-3" sigue siendo válida

		Ejemplos:
			| evento          |
			| se desactivó    |
			| quedó en borrado |
			| se borró        |

	@FR-058 @BR-014
	Escenario: Baja mientras el usuario está en el segundo factor
		Dado el usuario de "u-42" introdujo su contraseña en el navegador C y está en la pantalla de segundo factor
		Y "identity-and-accounts" avisa que "u-42" se desactivó
		Cuando el usuario envía un código TOTP correcto
		Entonces el usuario no queda autenticado
		Y no se crea ninguna sesión para "u-42"

	@FR-103 @BR-014
	Escenario: Un aviso de baja repetido se confirma de nuevo
		Dado "identity-and-accounts" avisó que "u-42" se desactivó y el aviso ya se procesó
		Cuando "identity-and-accounts" repite el mismo aviso
		Entonces el aviso se confirma
		Y no se avisa otra vez a "authorization"
```

## Reglas de negocio aplicadas

- BR-014: el aviso de baja (desactivación o borrado) cierra todas las sesiones de la cuenta; un aviso repetido se confirma de nuevo (FR-103).
- BR-026: cada sesión cerrada se avisa a `authorization` para revocar sus tokens.

## Notas de UX/UI

N/A — se dispara por un aviso entre contextos, sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Aviso de baja de `identity-and-accounts` | `sub` y tipo (desactivación \| inicio del borrado \| borrado) | FR-049 y FR-050 de `identity-and-accounts`; puede repetirse y se confirma de nuevo (FR-103) |
| Aviso a `authorization` | `sid` y causa `baja de cuenta` | FR-052 |

## Fuera del alcance de esta historia

- Desactivar o borrar cuentas → contexto `identity-and-accounts`
- Cerrar sesiones de un usuario a petición del administrador → [PROP-002 de `identity-and-accounts`](../../identity-and-accounts/proposals/PROP-002-admin-close-user-sessions.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — una cuenta dada de baja deja de tener acceso.
- [x] **Estimable** — comportamiento definido.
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
