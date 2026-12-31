# US-014 — Medir visitas y contactos

| Campo | Valor |
| --- | --- |
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-046, FR-047 |
| Depende de | US-007, US-008 |

## Historia

**Como** miembro del equipo de Yimall
**quiero** saber cuántas visitas terminan en contacto y desde qué página
**para** mejorar lo que no funciona.

## Contexto

La analítica no usa cookies de seguimiento, por lo que no reconoce a la misma persona entre visitas.

## Criterios de aceptación

```gherkin
# language: es
Característica: Medición

	@FR-046
	Escenario: Visitas sin cookies
		Cuando una persona abre "/"
		Entonces se registra la visita a esa página
		Y el navegador no guarda cookies de seguimiento

	@FR-047
	Esquema del escenario: Contactos
		Dado que la persona está en "/en/services/marketing"
		Cuando "<acción>"
		Entonces se registra el evento "<evento>" con la página, el idioma y el servicio
		Y el evento no contiene datos personales

		Ejemplos:
			| acción                              | evento            |
			| el envío del formulario se confirma | contact_submitted |
			| activa WhatsApp                     | whatsapp_opened   |

	@FR-047
	Escenario: Envío fallido
		Cuando el envío del formulario falla
		Entonces no se registra "contact_submitted"
```

## Reglas de negocio aplicadas

N/A — ninguna regla específica.

## Notas de UX/UI

N/A — no tiene interfaz en el portal.

## Datos e interfaces

| Evento | Datos permitidos |
| --- | --- |
| `contact_submitted` | página, idioma, servicio |
| `whatsapp_opened` | página, idioma, servicio |

## Fuera del alcance de esta historia

- Google Analytics 4 → PROP-004

## Preguntas abiertas

- Ninguna.
