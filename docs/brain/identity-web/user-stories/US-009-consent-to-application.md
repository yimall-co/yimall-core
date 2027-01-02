# US-009 — Autorizar una aplicación

| Campo | Valor |
| --- | --- |
| Estado | `ready` (aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-039, FR-040, FR-041, FR-042, FR-043 |
| Depende de | US-001; US-014 de `consent-and-grants` |

## Historia

**Como** usuario final
**quiero** ver qué pide una aplicación y decidir
**para** controlar lo que comparto.

## Contexto

Las reglas son de US-004 y US-005 de `consent-and-grants`.

## Criterios de aceptación

```gherkin
# language: es
Característica: Consentimiento

	@FR-039
	Escenario: Ver lo que se pide
		Dada la aplicación "Rutas" que pide el perfil y el correo
		Cuando se abre el consentimiento
		Entonces se muestran "Rutas", sus enlaces y la descripción de cada permiso

	@FR-040
	Escenario: Logo de la aplicación
		Dado que "Rutas" tiene un logo registrado
		Cuando se abre el consentimiento
		Entonces se muestra el logo, cargado por "https" desde su dirección, con un texto alternativo

	@FR-041 @FR-042
	Escenario: Permitir
		Cuando la persona pulsa "Permitir"
		Entonces el motor recibe la aceptación
		Y el navegador sigue la dirección de retorno

	@FR-041 @FR-042
	Escenario: Cancelar
		Cuando la persona pulsa "Cancelar"
		Entonces el motor recibe el rechazo
		Y el navegador sigue la dirección de retorno

	@FR-043
	Escenario: Solicitud que no se puede atender
		Dada una sesión de otro usuario
		Cuando se abre el consentimiento
		Entonces se muestra la pantalla de error sin decir la causa
		Y no se guarda ninguna decisión
```

## Reglas de negocio aplicadas

N/A — ninguna regla específica.

## Notas de UX/UI

«Permitir» y «Cancelar» tienen el mismo peso visual. Sigue el [prototipo](../../../assets/identity-web/mockups/README.md) aprobado. `offline_access` se muestra como «acceso cuando no estás presente».

## Datos e interfaces

| Dato / operación | Validación | Notas |
| --- | --- | --- |
| Aplicación y permisos | los entrega el motor | FR-058 de `consent-and-grants` |
| Logo | dirección `https` | el servidor del logo ve la IP de la persona |

## Fuera del alcance de esta historia

- Aceptar solo una parte → PROP-001 de `consent-and-grants`
- Retirar accesos → US-012

## Preguntas abiertas

Ninguna.
