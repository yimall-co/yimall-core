# US-021 — Desactivar, reactivar y borrar cuentas

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-075, FR-076, FR-077, FR-078, FR-079, FR-092, FR-093, FR-094, BR-014, BR-024, BR-028, BR-030 |
| Depende de | [US-010](US-010-personal-data-erasure.md), [US-014](US-014-account-deactivation-notices.md), [US-017](US-017-administrator-check.md) |

## Historia

**Como** administrador
**quiero** desactivar, reactivar, borrar y cancelar el borrado de una cuenta
**para** cortar un abuso o atender una petición de baja con margen para corregir errores.

## Contexto

El usuario recibe un aviso, pero no un enlace para cancelar un borrado hecho por el administrador. Borrar una cuenta pendiente no se avisa por correo, porque ese correo nunca se verificó (FR-079). Las restricciones sobre uno mismo y el último administrador están en [US-018](US-018-administrator-role-management.md).

## Criterios de aceptación

```gherkin
# language: es
Característica: Ciclo de vida de la cuenta por el administrador

	Antecedentes:
		Dado un administrador autenticado con "mfa"

	@FR-075 @FR-076 @FR-077 @BR-024
	Esquema del escenario: Cambio de estado
		Dado "u-42" está "<antes>"
		Cuando el administrador la <acción>
		Entonces queda "<después>"

		Ejemplos:
			| antes       | acción     | después     |
			| activa      | desactiva  | desactivada |
			| desactivada | reactiva   | activa      |
			| activa      | borra      | en borrado  |
			| desactivada | borra      | en borrado  |

	@FR-077 @BR-014
	Escenario: Gracia sin enlace para el usuario
		Cuando borra la cuenta activa "u-42"
		Entonces su eliminación queda fijada 30 días después
		Y el correo que recibe el usuario no contiene un enlace de cancelación

	@FR-078 @BR-014
	Esquema del escenario: Cancelar el borrado
		Dado "u-42" estaba "<antes>" y la borró <quién>
		Cuando el administrador cancela el borrado
		Entonces queda "<antes>"

		Ejemplos:
			| antes       | quién             |
			| activa      | el propio usuario |
			| activa      | un administrador  |
			| desactivada | un administrador  |

	@FR-094 @FR-079 @BR-014 @BR-028
	Escenario: Borrar una cuenta pendiente
		Dado la cuenta pendiente "u-50" con correo "eva@yimall.co" y alias "eva"
		Cuando el administrador la borra
		Entonces "u-50" queda "borrada" al instante y conserva su "sub"
		Y sus datos se eliminan al instante
		Y "eva@yimall.co" y "eva" quedan libres
		Y "eva@yimall.co" no recibe ningún aviso

	@FR-079 @BR-024
	Escenario: Aviso al usuario
		Cuando desactiva, reactiva o borra "u-42"
		Entonces el usuario recibe un aviso por correo

	@FR-093 @BR-030
	Esquema del escenario: Transición no permitida
		Dado "u-42" está "<estado>"
		Cuando el administrador la <acción>
		Entonces recibe 409 con el error "invalid_state_transition" y la cuenta no cambia

		Ejemplos:
			| estado     | acción     |
			| activa     | reactiva   |
			| pendiente  | desactiva  |
			| en borrado | desactiva  |

	@FR-092 @BR-030
	Escenario: Cuenta borrada
		Cuando reactiva una cuenta "borrada"
		Entonces recibe 404 con el error "not_found"
```

## Reglas de negocio aplicadas

- BR-014: el borrado desactiva al instante y tiene 30 días de gracia; quién lo cancela depende de quién lo pidió; una cuenta pendiente borrada por el administrador pasa al instante a `borrada`, sin aviso.
- BR-024: el administrador gestiona las cuentas y el usuario recibe un aviso de cada cambio, salvo al borrar una cuenta pendiente.
- BR-028: correo y alias quedan libres al eliminar los datos; la aceptación se conserva; las copias caducan a los 90 días.
- BR-030: errores JSON `{error, error_description}` con los códigos comunes de las API de administración.

## Notas de UX/UI

N/A — API sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Errores | 404 `not_found`; 409 `invalid_state_transition` | BR-030 |

## Fuera del alcance de esta historia

- Cerrar sesiones sin desactivar → [PROP-002](../proposals/PROP-002-admin-close-user-sessions.md)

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
