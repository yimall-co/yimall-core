# US-011 — Calidad y requisitos no funcionales

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | NFR-001, NFR-002, NFR-003, NFR-004, NFR-005, NFR-006, NFR-007, NFR-008, NFR-009, NFR-010 |
| Depende de | US-001, US-004 |

## Historia

**Como** usuario final
**quiero** que la decisión y la pantalla de consentimiento sean rápidas, seguras, accesibles y en español, y que mis datos sensibles no queden en registros
**para** autorizar aplicaciones sin esperas, sin riesgo de engaño y sin barreras de accesibilidad.

## Contexto

Requisitos transversales de la sección 14 del SPEC, en la línea de `authentication`. Afectan a la decisión (US-001), a la pantalla (US-004 y US-005), a las API (US-006, US-007, US-010) y a la auditoría (US-010). Las pantallas se sirven en español, WCAG 2.2 AA, sin depender de JavaScript y sin poder embeberse en marcos (sección 9 del SPEC). La disponibilidad se verifica por análisis y la accesibilidad, los textos y la auditoría por inspección.

## Criterios de aceptación

```gherkin
# language: es
Característica: Calidad y requisitos no funcionales

	@NFR-001
	Escenario: Tiempo de respuesta de la decisión
		Dado una carga sostenida de 50 solicitudes por segundo de decisiones de consentimiento
		Cuando se mide el tiempo de respuesta en el servidor
		Entonces el percentil 95 es de 50 ms o menos

	@NFR-002
	Esquema del escenario: Tiempo de respuesta de la pantalla y de la recepción de la decisión
		Dado una carga sostenida de 50 solicitudes por segundo de "<operación>"
		Cuando se mide el tiempo de respuesta en el servidor
		Entonces el percentil 95 es de 200 ms o menos

		Ejemplos:
			| operación                         |
			| mostrar la pantalla               |
			| recibir la decisión del usuario   |

	@NFR-003
	Escenario: Disponibilidad mensual
		Dado los registros de disponibilidad de un mes
		Cuando se analiza el tiempo en servicio
		Entonces la disponibilidad es del 99,9 % o más

	@NFR-004
	Escenario: Solo TLS
		Cuando se hace una petición por HTTP sin TLS a cualquier interfaz del servicio de consentimiento
		Entonces no se atiende la petición
		Y hay 0 respuestas por HTTP sin TLS

	@NFR-005
	Escenario: Accesibilidad WCAG 2.2 AA
		Cuando se revisan la pantalla de consentimiento y la página de error con una herramienta automática y de forma manual
		Entonces hay 0 incumplimientos de nivel AA

	@NFR-006
	Escenario: Textos en español
		Cuando se inspeccionan las pantallas y las descripciones de scopes y claims
		Entonces el 100 % de los textos está en español

	@NFR-007
	Escenario: Protección CSRF y funcionamiento sin JavaScript
		Dado un navegador con JavaScript desactivado
		Cuando el usuario completa el flujo de la solicitud pendiente "req-1" y pulsa «Permitir»
		Entonces el flujo se completa
		Y el formulario lleva protección CSRF
		Y la respuesta lleva una Content Security Policy que no permite scripts en línea

	@NFR-007
	Escenario: Decisión sin token CSRF válido
		Cuando llega una decisión para "req-1" sin protección CSRF válida
		Entonces la decisión no se acepta

	@NFR-008
	Escenario: Las pantallas no se pueden embeber en marcos
		Cuando se pide la pantalla de consentimiento o la página de error
		Entonces la respuesta HTML lleva "Content-Security-Policy: frame-ancestors 'none'"

	@NFR-009
	Escenario: Auditoría indefinida e inmutable
		Cuando se inspecciona el almacenamiento de auditoría
		Entonces no existe política de expiración
		Y hay 0 eventos borrados o modificados

	@NFR-010
	Escenario: Sin secretos en logs ni auditoría
		Dado las pruebas ejecutadas con el access token "at-1", una cookie de sesión y la solicitud pendiente "req-1"
		Cuando se buscan esos valores en los logs y en la auditoría
		Entonces hay 0 apariciones
```

## Reglas de negocio aplicadas

- Ninguna propia; los NFR aplican a todas las historias.

## Notas de UX/UI

- Pantallas en español, WCAG 2.2 AA, sin depender de JavaScript, con protección CSRF, CSP sin scripts en línea y `frame-ancestors 'none'`.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Cabecera `Content-Security-Policy` | sin scripts en línea; `frame-ancestors 'none'` | NFR-007, NFR-008 |
| Formularios de la pantalla | protección CSRF | NFR-007; RFC 6749, sección 10.12 |

## Fuera del alcance de esta historia

- Comportamiento funcional de la pantalla → [US-004](US-004-consent-screen.md), [US-005](US-005-accept-or-reject-consent.md)
- Contenido de los eventos de auditoría → [US-010](US-010-audit-trail-and-admin-query.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — dependencias listadas (US-001, US-004).
- [x] **Negociable** — fija umbrales, no la implementación.
- [x] **Valiosa** — rapidez, seguridad y accesibilidad para el usuario.
- [x] **Estimable** — umbrales medibles en la sección 14 del SPEC.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada umbral tiene un método de verificación.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [ ] Aprobada por el usuario o responsable de producto.

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
