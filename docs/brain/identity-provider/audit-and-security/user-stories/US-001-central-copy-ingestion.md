# US-001 — Ingesta idempotente y retención de la copia central

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-001, FR-002, FR-003, FR-004, FR-005, BR-001, BR-002, BR-028 |
| Depende de | ninguna (depende de [ADR-004](../../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Propuesto), sección 8 del SPEC) |

## Historia

**Como** administrador
**quiero** que los eventos de seguridad de los seis contextos lleguen a una copia central sin duplicados y se conserven 90 días
**para** investigar incidentes recientes en un solo lugar sin depender de seis auditorías distintas.

## Contexto

Cada contexto de origen conserva su auditoría local (fuente de verdad) y publica sus eventos de seguridad por el `EventBus` con Transactional Outbox (BR-002). Solo se copian los tipos de BR-001. Como el outbox entrega al menos una vez, un evento puede llegar repetido; la ingesta reconoce el identificador del evento de origen y lo guarda una sola vez (FR-002). Cada evento copiado conserva los campos del evento de origen más el contexto de origen (FR-001), no se modifica (FR-004) y se elimina automáticamente a los 90 días de guardarse (FR-005). La evaluación de detecciones y señales sobre estos eventos se cubre en US-003 a US-005 y US-014 a US-018.

## Criterios de aceptación

```gherkin
# language: es
Característica: Ingesta idempotente y retención de la copia central

	@FR-001 @BR-001 @BR-002
	Escenario: Un evento aprobado se guarda con su contexto de origen
		Dado que "authentication" publica un evento "fallo de credenciales o de factor" con identificador "ev-100", "sub" "7f3c…", IP "203.0.113.7" e instante "2026-12-07T10:00:00Z"
		Cuando el servicio de seguridad recibe el evento del EventBus
		Entonces la copia central contiene el evento "ev-100" con contexto de origen "authentication"
		Y conserva el "sub", la IP, el instante y los demás campos del evento de origen

	@FR-002 @BR-002
	Escenario: Un evento recibido dos veces se guarda una sola vez
		Dado que la copia central ya contiene el evento "ev-100"
		Cuando el servicio de seguridad recibe otra vez el evento "ev-100"
		Entonces la copia central sigue teniendo un único evento "ev-100"

	@FR-003 @BR-001
	Escenario: Un tipo no aprobado no se copia
		Dado que llega un evento de "consent-and-grants" de tipo "concesión otorgada"
		Cuando el servicio de seguridad lo recibe
		Entonces la copia central no contiene ese evento

	@FR-001 @BR-001
	Esquema del escenario: Cada contexto aporta sus tipos aprobados
		Cuando el servicio de seguridad recibe de "<contexto>" un evento de tipo "<tipo>"
		Entonces la copia central lo contiene con contexto de origen "<contexto>"

		Ejemplos:
			| contexto              | tipo                               |
			| client-registry       | rotación de client_secret          |
			| identity-and-accounts | cambio de rol                      |
			| authentication        | generación de códigos de respaldo  |
			| authorization         | revocación por reuso de refresh token |
			| consent-and-grants    | recorte por cambio de confianza    |
			| key-management        | deshabilitación por límite         |

	@FR-004
	Escenario: Un evento de la copia central no se modifica
		Dado que la copia central contiene el evento "ev-100"
		Cuando se intenta modificar cualquier campo de "ev-100"
		Entonces el evento conserva sus valores originales

	@FR-005 @BR-028
	Esquema del escenario: Retención de 90 días
		Dado que el evento "ev-100" se guardó hace <días> días
		Cuando se ejecuta la eliminación automática
		Entonces el evento "ev-100" <resultado>

		Ejemplos:
			| días | resultado              |
			| 89   | sigue en la copia central |
			| 90   | ya no está en la copia central |
```

## Reglas de negocio aplicadas

- BR-001: lista cerrada de tipos copiados por contexto.
- BR-002: auditoría local como fuente de verdad; outbox con entrega al menos una vez; ingesta idempotente; copia inmutable de 90 días.
- BR-028: los 90 días se cuentan desde que el evento se guarda en la copia central.

## Notas de UX/UI

N/A — interfaz entre sistemas, sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Evento del `EventBus` | identificador del evento de origen, contexto de origen, tipo, campos del evento local | FR-001 |
| Evento de la copia central | identificador único; instante de guardado | FR-002, FR-005 |

## Fuera del alcance de esta historia

- Consulta de la copia central → [US-002](US-002-unified-admin-query.md)
- Exportación a un SIEM → [PROP-010](../proposals/PROP-010-siem-export.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — solo depende del mecanismo de `EventBus` (sección 8 del SPEC).
- [x] **Negociable** — describe el contrato, no la implementación.
- [x] **Valiosa** — sin copia central no hay consulta unificada ni detección.
- [x] **Estimable** — tipos, campos y plazo definidos en BR-001 y BR-002.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio es una prueba automatizable.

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
