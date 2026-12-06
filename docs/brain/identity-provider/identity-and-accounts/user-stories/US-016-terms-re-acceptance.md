# US-016 — Aceptar una versión nueva de los términos

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-058, FR-059, FR-060, FR-061, BR-015 |
| Depende de | [US-001](US-001-self-registration.md); [US-017 de `authentication`](../../authentication/user-stories/US-017-terms-re-acceptance.md) (consulta, cesión del control y continuación) |

## Historia

**Como** usuario final
**quiero** leer y aceptar o rechazar cada versión nueva de los términos y de la política de datos
**para** decidir con conocimiento cómo se tratan mis datos.

## Contexto

`authentication` pregunta en cada solicitud de autorización, también con SSO, y cede el control si falta aceptar. Con `prompt=none`, `authentication` devuelve `interaction_required` sin llegar aquí. Las versiones vigentes y sus URL son configuración del despliegue que fija el operador de despliegue; no hay API para cambiarlas (sección 8 del SPEC). Si el usuario rechaza, se cancela solo esa solicitud y su sesión SSO existente se conserva (BR-031 de `authentication`).

## Criterios de aceptación

```gherkin
# language: es
Característica: Re-aceptación de términos

	Antecedentes:
		Dado la versión vigente de la política de datos es "2027-01"

	@FR-058 @BR-015
	Esquema del escenario: Consulta de la aceptación
		Dado "u-42" aceptó la versión vigente de los términos y la versión "<aceptada>" de la política de datos
		Cuando "authentication" pregunta en una solicitud <tipo>
		Entonces recibe "<respuesta>"

		Ejemplos:
			| aceptada | tipo                   | respuesta |
			| 2027-01  | con credenciales       | sí        |
			| 2026-12  | con credenciales       | no        |
			| 2026-12  | con sesión existente   | no        |

	@FR-058 @BR-015
	Escenario: La configuración cambia la versión vigente y se exige re-aceptación
		Dado "u-42" aceptó la versión "2027-01" de la política de datos
		Y la configuración del despliegue cambia la versión vigente de la política de datos a "2027-06"
		Cuando "authentication" pregunta en la siguiente solicitud de "u-42"
		Entonces recibe "no"

	@FR-059 @BR-015
	Escenario: Mostrar la pantalla
		Dado "u-42" no aceptó la versión "2027-01"
		Cuando "authentication" cede el control
		Entonces se muestra la pantalla con el enlace a la versión "2027-01", aceptar y rechazar

	@FR-060 @BR-015
	Escenario: Aceptar
		Cuando el usuario acepta
		Entonces se registran la versión "2027-01" y el instante
		Y el control vuelve a "authentication" indicando la aceptación

	@FR-061 @BR-015
	Escenario: Rechazar
		Cuando el usuario rechaza
		Entonces el control vuelve a "authentication" indicando el rechazo
		Y no se registra ninguna aceptación
```

## Reglas de negocio aplicadas

- BR-015: se aceptan términos y política de datos en el alta y en cada versión nueva, también con SSO; rechazar cancela solo esa solicitud y la sesión SSO existente se conserva (BR-031 de `authentication`).

## Notas de UX/UI

Pantalla «Re-aceptación» de la sección 9 del SPEC.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Aceptación | `sub`, documento, versión, instante | Se conserva tras borrar la cuenta (BR-028) |

## Fuera del alcance de esta historia

- Aceptación en el alta → [US-001](US-001-self-registration.md) y [US-015](US-015-admin-creation-and-invitation.md)
- Consentimiento a un cliente → `consent-and-grants`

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
