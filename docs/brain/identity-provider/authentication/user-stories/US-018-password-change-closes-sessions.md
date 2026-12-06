# US-018 — Cerrar todas las sesiones al cambiar la contraseña

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-101, FR-103, BR-030 |
| Depende de | [US-006](US-006-session-lifecycle.md), [US-007](US-007-logout.md) |

## Historia

**Como** usuario final
**quiero** que cambiar mi contraseña cierre todas mis sesiones
**para** expulsar a quien pudiera estar usando mi cuenta.

## Contexto

El cambio se hace en las páginas de cuenta de `identity-and-accounts`, que pide el cierre. Cada sesión cerrada se avisa a `authorization` (FR-052) para revocar sus tokens.

## Criterios de aceptación

```gherkin
# language: es
Característica: Cierre por cambio de contraseña

	Antecedentes:
		Dado la cuenta "u-42" con las sesiones "s-1" y "s-2" en dos navegadores
		Y la cuenta "u-7" con la sesión "s-3"

	@FR-101 @BR-030
	Escenario: Se cierran todas las sesiones de la cuenta
		Cuando "identity-and-accounts" pide cerrar las sesiones de "u-42" por un cambio de contraseña
		Entonces "s-1" y "s-2" quedan cerradas con la causa "cambio de contraseña"
		Y se avisa a "authorization" de ambas
		Y "s-3" sigue siendo válida

	@FR-101 @FR-103 @BR-030
	Escenario: Cuenta sin sesiones
		Dado "u-42" no tiene sesiones
		Cuando se pide cerrar sus sesiones
		Entonces la petición se confirma sin cerrar ninguna

	@FR-103 @BR-030
	Escenario: Una petición repetida se confirma de nuevo
		Dado "identity-and-accounts" pidió cerrar las sesiones de "u-42" por un cambio de contraseña y la petición ya se procesó
		Cuando "identity-and-accounts" repite la misma petición
		Entonces la petición se confirma
		Y no se avisa otra vez a "authorization"
```

## Reglas de negocio aplicadas

- BR-030: el cambio de contraseña cierra todas las sesiones, incluida la actual.

## Notas de UX/UI

N/A — petición entre contextos, sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Petición de cierre | `sub`, causa `cambio de contraseña` | FR-028 de `identity-and-accounts` |

## Fuera del alcance de esta historia

- Cambiar la contraseña → `identity-and-accounts`, [US-008](../../identity-and-accounts/user-stories/US-008-change-password.md)
- Recuperación por olvido → [US-009](US-009-password-recovery.md)

## Preguntas abiertas

- ninguna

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
