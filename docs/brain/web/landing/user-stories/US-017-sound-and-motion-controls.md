# US-017 — Decidir si quiero sonido y animaciones

| Campo | Valor |
| --- | --- |
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-057, FR-058, FR-059, FR-060, BR-010, BR-011 |
| Depende de | US-003 |

## Historia

**Como** cliente potencial
**quiero** activar o desactivar el sonido y las animaciones cuando quiera
**para** usar el portal a mi gusto en cualquier lugar.

## Contexto

Las animaciones empiezan según la preferencia del sistema. El sonido empieza apagado. Ver [WEB-ADR-011](../../../../adr/web/WEB-ADR-011-offer-sound-and-motion-with-visible-controls.md).

## Criterios de aceptación

```gherkin
# language: es
Característica: Controles de sonido y animaciones

	@FR-057
	Escenario: Controles a la vista
		Cuando la persona abre cualquier página
		Entonces encuentra los controles "Sonido" y "Animaciones" con su estado

	@FR-057
	Escenario: Desactivar las animaciones durante la intro
		Dado que la intro está en curso
		Cuando la persona desactiva las animaciones
		Entonces la intro termina
		Y ninguna animación posterior se reproduce

	@FR-058 @BR-011
	Escenario: La elección se recuerda
		Dado un sistema con movimiento reducido
		Y que la persona activó las animaciones en el portal
		Cuando vuelve a abrir el portal
		Entonces las animaciones están activadas

	@FR-059
	Escenario: Sonido al avanzar
		Dado que el sonido está activado
		Cuando la persona avanza un paso del formulario
		Entonces oye un sonido de 0,5 segundos o menos

	@FR-060
	Escenario: Sonido apagado al llegar
		Dado que la persona nunca eligió una preferencia de sonido
		Cuando abre "/", ve la intro y avanza un paso del formulario
		Entonces el control "Sonido" aparece apagado
		Y el portal no reproduce ningún sonido

	@FR-059 @BR-010
	Escenario: Sonido desactivado
		Dado que el sonido está desactivado
		Cuando ocurre un error en el formulario
		Entonces no suena nada
		Y el mensaje de error está visible
```

## Reglas de negocio aplicadas

- BR-010: el sonido nunca es el único aviso.
- BR-011: la elección en el portal prevalece sobre la del sistema.

## Notas de UX/UI

Ver [mockups](../../../../assets/web/mockups/README.md). Iconos de Lucide con nombre accesible; en el menú móvil se repiten como interruptores con texto.

## Datos e interfaces

| Preferencia | Valores | Dónde |
| --- | --- | --- |
| Sonido, animaciones e intro vista | sí / no | Navegador de la persona |

## Fuera del alcance de esta historia

- Preferencia de transparencia → US-015

## Preguntas abiertas

- Ninguna.
