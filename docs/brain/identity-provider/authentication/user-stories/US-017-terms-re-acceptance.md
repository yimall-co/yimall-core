# US-017 — Exigir los términos vigentes antes de autenticar

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-096, FR-097, FR-098, FR-099, FR-100, BR-031 |
| Depende de | [US-001](US-001-authorization-contract.md), [US-002](US-002-account-resolution-sso-and-prompt.md), [US-003](US-003-password-login.md) |

## Historia

**Como** usuario final
**quiero** que se me pida aceptar los términos nuevos antes de continuar
**para** que nadie use mis datos con condiciones que no acepté.

## Contexto

La consulta se hace tras completar las credenciales y también cuando sirve una sesión existente (SSO). `identity-and-accounts` muestra la pantalla y guarda la respuesta.

## Criterios de aceptación

```gherkin
# language: es
Característica: Términos vigentes

	Antecedentes:
		Dado la solicitud pendiente vigente "req-1" y la cuenta activa "u-42"

	@FR-096 @BR-031
	Esquema del escenario: Términos ya aceptados
		Dado "u-42" aceptó las versiones vigentes
		Cuando <situación>
		Entonces se devuelve el resultado a "authorization" sin mostrar la re-aceptación

		Ejemplos:
			| situación                              |
			| completa sus credenciales              |
			| una sesión válida sirve para "req-1"   |

	@FR-097 @BR-031
	Esquema del escenario: Falta una aceptación
		Dado "u-42" no aceptó la versión vigente de la política de datos
		Cuando <situación>
		Entonces el control pasa a la re-aceptación de "identity-and-accounts"
		Y todavía no se devuelve ningún resultado

		Ejemplos:
			| situación                              |
			| completa sus credenciales              |
			| una sesión válida sirve para "req-1"   |

	@FR-098 @BR-031
	Escenario: Aceptar
		Cuando el control vuelve indicando la aceptación
		Entonces se devuelve el resultado a "authorization" sin volver a pedir credenciales

	@FR-099 @BR-031
	Escenario: Rechazar
		Dado "u-42" completó sus credenciales sin sesión previa
		Cuando el control vuelve indicando el rechazo
		Entonces se devuelve a "authorization" el resultado "cancelado"
		Y no se crea ninguna sesión

	@FR-099 @FR-097 @BR-031
	Escenario: Rechazar con una sesión existente
		Dado una sesión válida de "u-42" que sirve para "req-1" y falta una aceptación
		Cuando el control vuelve indicando el rechazo
		Entonces se devuelve a "authorization" el resultado "cancelado"
		Y la sesión sigue válida y sus tokens no se revocan
		Y la siguiente solicitud de "u-42" vuelve a pedir la aceptación

	@FR-100 @BR-031
	Escenario: prompt=none
		Dado "req-1" trae "prompt=none", una sesión válida de "u-42" y falta una aceptación
		Cuando se procesa "req-1"
		Entonces se devuelve a "authorization" el error "interaction_required" sin mostrar pantallas
```

## Reglas de negocio aplicadas

- BR-031: los términos nuevos se aceptan antes de devolver un resultado, también con SSO.

## Notas de UX/UI

La pantalla es de `identity-and-accounts`.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Consulta de términos | `sub` → sí o no | FR-058 de `identity-and-accounts` |
| Retorno | aceptación o rechazo | FR-060 y FR-061 de `identity-and-accounts` |

## Fuera del alcance de esta historia

- Pantalla y registro de la aceptación → `identity-and-accounts`, [US-016](../../identity-and-accounts/user-stories/US-016-terms-re-acceptance.md)

## Preguntas abiertas

Ninguna. OQ-015 se respondió el 2026-12-03.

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
