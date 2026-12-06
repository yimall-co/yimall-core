# US-008 — Cambiar mi contraseña

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-023, FR-027, FR-028, FR-029, BR-011, BR-013 |
| Depende de | [US-004](US-004-profile-and-password-validation.md), [US-006](US-006-view-and-edit-profile.md) |

## Historia

**Como** usuario final
**quiero** cambiar mi contraseña estando autenticado
**para** expulsar a quien pudiera estar usando mi cuenta.

## Contexto

La recuperación por olvido es de `authentication`. Aquí el usuario ya entró. El cambio cierra todas las sesiones, incluida la actual, y `authorization` revoca sus tokens.

## Criterios de aceptación

```gherkin
# language: es
Característica: Cambio de contraseña

	Antecedentes:
		Dado la cuenta activa "u-42" con las sesiones "s-1" (actual) y "s-2"

	@FR-023 @BR-011
	Escenario: Autenticación antigua
		Dado el "auth_time" del usuario fue hace 20 minutos
		Cuando inicia el cambio de contraseña
		Entonces se pide a "authorization" una autenticación nueva con "max_age=300"

	@FR-027 @BR-013
	Escenario: Contraseña nueva válida
		Cuando envía la contraseña válida "Ruta#Nueva26"
		Entonces la verificación de "u-42" acepta "Ruta#Nueva26"
		Y rechaza la contraseña anterior

	@FR-028 @BR-013
	Escenario: Cierre de todas las sesiones
		Cuando la contraseña cambia
		Entonces se pide a "authentication" cerrar todas las sesiones de "u-42" con la causa "cambio de contraseña"
		Y "s-1" y "s-2" quedan cerradas

	@FR-029 @BR-013
	Escenario: Contraseña nueva inválida
		Cuando envía "corta"
		Entonces se rechaza indicando las reglas incumplidas
		Y no se cierra ninguna sesión
```

## Reglas de negocio aplicadas

- BR-011: una operación sensible exige una autenticación de 5 minutos o menos, con el segundo factor si lo hay.
- BR-013: toda contraseña cumple la BR-010 de `authentication`; cambiarla cierra todas las sesiones.

## Notas de UX/UI

«Mi cuenta» → cambiar contraseña, con las reglas visibles.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Petición de cierre a `authentication` | `sub` y causa `cambio de contraseña` | BR-013 |

## Fuera del alcance de esta historia

- Reglas de la contraseña → [US-004](US-004-profile-and-password-validation.md)
- Recuperación por olvido → `authentication`, [US-009](../../authentication/user-stories/US-009-password-recovery.md)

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
