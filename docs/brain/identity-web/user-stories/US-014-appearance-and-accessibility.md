# US-014 — Usar la cuenta con la marca y de forma accesible

| Campo | Valor |
| --- | --- |
| Estado | `ready` (aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-056, FR-057, FR-058, NFR-001, NFR-002, NFR-005, BR-005, BR-006 |
| Depende de | US-001 a US-013 |

## Historia

**Como** usuario final
**quiero** pantallas claras, en español, que respeten las preferencias de mi sistema
**para** usar mi cuenta con cualquier dispositivo o tecnología de apoyo.

## Contexto

Historia transversal: se verifica sobre todas las pantallas. El estilo lo fija [IDW-ADR-002](../../../adr/identity-web/IDW-ADR-002-compose-a-sober-ui-with-few-dependencies.md).

## Criterios de aceptación

```gherkin
# language: es
Característica: Apariencia y accesibilidad

	@FR-056 @BR-006
	Escenario: Tema del sistema
		Dado un sistema en tema oscuro
		Cuando se abre una pantalla
		Entonces se muestra en tema oscuro con la marca de Yimall

	@FR-057
	Escenario: Menos movimiento
		Dado un sistema con movimiento reducido
		Cuando cambia el paso
		Entonces no hay animaciones

	@FR-058
	Escenario: Cambio de paso con lector de pantalla
		Cuando se pasa de la contraseña al segundo factor
		Entonces cambia el título de la página
		Y el foco va al encabezado nuevo

	@NFR-001
	Escenario: WCAG 2.2 AA
		Cuando se revisan todas las pantallas en los dos temas
		Entonces hay 0 incumplimientos de nivel AA

	@NFR-002 @BR-005
	Escenario: Español
		Cuando se inspeccionan los textos
		Entonces el 100 % está en español

	@NFR-005
	Escenario: Navegadores
		Cuando se recorren los flujos en las 2 últimas versiones de Chrome, Edge, Firefox y Safari
		Entonces todos se completan en computador y en móvil
```

## Reglas de negocio aplicadas

- BR-005: solo español.
- BR-006: marca sobria, clara y oscura, sin 3D, intro ni sonido.

## Notas de UX/UI

El inicio de sesión, el consentimiento y «Mi cuenta» siguen sus mockups aprobados.

## Datos e interfaces

| Dato / operación | Validación | Notas |
| --- | --- | --- |
| Tokens de marca | `docs/brand/DESIGN.md` | — |

## Fuera del alcance de esta historia

- Elegir el tema a mano → PROP-007
- Otros idiomas → PROP-001

## Preguntas abiertas

Ninguna.
