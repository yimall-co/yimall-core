# US-018 — Definir y gestionar los administradores

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-065, FR-066, FR-067, FR-068, FR-103, FR-104, BR-022, BR-023, BR-030 |
| Depende de | [US-017](US-017-administrator-check.md) |

## Historia

**Como** administrador
**quiero** nombrar y retirar a otros administradores
**para** repartir la operación sin que el Identity Provider se quede sin nadie que lo administre.

## Contexto

El operador de despliegue define el primer administrador; el mecanismo se decide en el diseño. Nadie puede actuar contra sí mismo. Solo se nombra administradora a una cuenta activa. Una cuenta administradora desactivada o en borrado conserva el rol, aunque no puede iniciar sesión ni cuenta como administrador activo; lo recupera al reactivarse o al cancelar el borrado, y lo pierde al eliminarse sus datos ([US-010](US-010-personal-data-erasure.md)).

## Criterios de aceptación

```gherkin
# language: es
Característica: Rol admin

	@FR-065 @BR-022
	Escenario: Primer administrador
		Dado un despliegue sin ningún administrador
		Cuando el operador de despliegue define el primero
		Entonces esa cuenta tiene el rol "admin"

	@FR-066 @BR-022
	Esquema del escenario: Gestionar el rol de otra cuenta
		Dado los administradores activos "a-1" y "a-2", y la cuenta activa "u-42"
		Cuando "a-1" <acción>
		Entonces <resultado>

		Ejemplos:
			| acción                        | resultado                      |
			| otorga el rol "admin" a "u-42" | "u-42" tiene el rol "admin"    |
			| retira el rol "admin" a "a-2"  | "a-2" no tiene el rol "admin"  |

	@FR-103 @BR-022 @BR-030
	Esquema del escenario: Otorgar el rol a una cuenta no activa
		Dado el administrador activo "a-1" y la cuenta "u-50" en estado "<estado>"
		Cuando "a-1" otorga el rol "admin" a "u-50"
		Entonces recibe 409 con el error "invalid_state_transition"
		Y "u-50" no tiene el rol "admin"

		Ejemplos:
			| estado      |
			| pendiente   |
			| desactivada |
			| en borrado  |

	@FR-104 @BR-023
	Esquema del escenario: El rol se conserva mientras la cuenta no está activa
		Dado los administradores activos "a-1" y "a-2"
		Cuando "a-1" <baja> la cuenta de "a-2"
		Entonces "a-2" conserva el rol "admin"
		Y "a-1" es el único administrador activo
		Cuando "a-1" <vuelta>
		Entonces "a-2" vuelve a ser administrador activo

		Ejemplos:
			| baja                 | vuelta                        |
			| desactiva            | reactiva la cuenta de "a-2"   |
			| borra                | cancela el borrado de "a-2"   |

	@FR-068 @BR-023 @BR-030
	Esquema del escenario: Contra sí mismo en la API
		Dado los administradores activos "a-1" y "a-2"
		Cuando "a-1" intenta <acción>
		Entonces recibe 409 con el error "conflict"

		Ejemplos:
			| acción             |
			| retirarse el rol   |
			| desactivarse       |
			| borrarse           |

	@FR-068 @BR-023
	Escenario: Contra sí mismo desde «Mi cuenta»
		Cuando "a-1" pide borrar su cuenta desde «Mi cuenta»
		Entonces se rechaza y su cuenta sigue "activa"

	@FR-067 @FR-104 @BR-023 @BR-030
	Escenario: Retiro mutuo simultáneo
		Dado "a-1" y "a-2" son los únicos administradores activos
		Y la cuenta desactivada "a-3" conserva el rol "admin"
		Cuando cada uno retira el rol al otro a la vez
		Entonces solo se aplica una operación
		Y la otra recibe 409 con el error "conflict"
		Y queda un administrador activo
```

## Reglas de negocio aplicadas

- BR-022: el primer administrador se define al desplegar; a los demás los gestionan los administradores; solo se nombra administradora a una cuenta activa.
- BR-023: siempre queda un administrador activo (solo cuentan las cuentas activas) y ninguno actúa contra sí mismo; una cuenta administradora desactivada o en borrado conserva el rol.
- BR-030: errores JSON `{error, error_description}` con los códigos comunes de las API de administración.

## Notas de UX/UI

Sin pantalla propia. «Mi cuenta» muestra por qué no se puede borrar una cuenta administradora.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Rol `admin` | booleano | No es un claim |
| Error 409 | `conflict` (FR-067, FR-068) o `invalid_state_transition` (FR-103) | BR-030 |

## Fuera del alcance de esta historia

- Desactivar o borrar a otras cuentas → [US-021](US-021-admin-account-lifecycle.md)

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
