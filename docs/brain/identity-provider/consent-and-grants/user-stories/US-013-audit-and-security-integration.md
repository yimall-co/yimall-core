# US-013 — Integrar el consentimiento con `audit-and-security`: eventos, pertenencia y cabeceras

| Campo | Valor |
| --- | --- |
| Estado | `draft` (creada el 2026-12-07; pendiente de aprobación) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-054, FR-055, FR-056, BR-017, BR-018, BR-019 |
| Depende de | [US-006](US-006-end-user-grant-management.md), [US-009](US-009-client-lifecycle-notices.md) |

## Historia

**Como** cliente que recibe señales de seguridad de `audit-and-security`
**quiero** que el servicio de consentimiento publique las revocaciones y recortes de concesiones y responda qué clientes tienen una concesión de un usuario
**para** recibir las señales de cambio de credencial y de cuenta de los usuarios que me autorizaron, y que el administrador vea esos cambios en la copia central.

## Contexto

`audit-and-security` copia los eventos de revocación de una concesión, de recorte por cambio de confianza y de eliminación de concesiones por cuenta borrada ([SPEC de audit-and-security](../../audit-and-security/SPEC.md) v0.2.0, BR-001). El servicio de consentimiento los publica en el `EventBus` con Transactional Outbox: el evento se guarda en el esquema propio en la misma transacción que la auditoría local, con un identificador del evento de origen único, y se entrega al menos una vez ([ADR-004](../../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Propuesto) (FR-054, BR-017). Los avisos a `authorization` con reintentos (BR-011) no cambian.

Para calcular los destinatarios de `credential-change`, `account-enabled` y `credential-compromise`, `audit-and-security` pregunta de forma síncrona qué `client_id` tienen una concesión vigente para un `sub` (FR-055, BR-018; BR-015 de ese contexto). Todas las respuestas HTTP llevan las cabeceras comunes de FR-030 a FR-035 de `audit-and-security`; las pantallas ya cumplen `frame-ancestors 'none'` (NFR-008) y pueden endurecer su `Content-Security-Policy`, nunca relajarla (FR-056, BR-019).

## Criterios de aceptación

```gherkin
# language: es
Característica: Integración con audit-and-security

	Antecedentes:
		Dado el usuario con "sub" "3f2b8c1e-7a4d-4e9b-b6c5-0d1e2f3a4b5c"

	@FR-054 @BR-017
	Esquema del escenario: Los eventos de seguridad se publican con outbox
		Cuando el servicio de consentimiento guarda el evento de auditoría de <evento>
		Entonces en la misma transacción queda en el outbox del esquema "idp_consent_and_grants" ese evento con un identificador del evento de origen único
		Y el evento se publica en el "EventBus"

		Ejemplos:
			| evento                                              |
			| revocación de la concesión por el usuario           |
			| revocación de la concesión por el administrador     |
			| revocación de la concesión por cliente revocado     |
			| recorte por cambio de confianza                     |
			| eliminación de concesiones por cuenta borrada       |

	@FR-054 @BR-017
	Escenario: Un evento confirmado no se pierde si el proceso termina antes de entregarlo
		Dado que el usuario revocó su concesión a "app-fletes" y la transacción se confirmó
		Y el proceso terminó antes de entregar el evento
		Cuando el proceso vuelve a arrancar
		Entonces el evento de revocación se entrega a "audit-and-security"

	@FR-055 @BR-018
	Escenario: Consulta de pertenencia con concesiones vigentes
		Dado que el usuario tiene concesiones vigentes para "app-fletes" y "app-mapas"
		Y su concesión para "app-pagos" fue revocada
		Cuando "audit-and-security" consulta los "client_id" con concesión del usuario
		Entonces la respuesta contiene "app-fletes" y "app-mapas" y no contiene "app-pagos"

	@FR-055 @BR-018
	Escenario: Consulta de pertenencia sin concesiones
		Dado que el usuario no tiene concesiones
		Cuando "audit-and-security" consulta los "client_id" con concesión del usuario
		Entonces la respuesta es una lista vacía

	@FR-056 @BR-019
	Escenario: La pantalla de consentimiento lleva las cabeceras de seguridad comunes
		Cuando el servicio de consentimiento responde la pantalla de consentimiento
		Entonces la respuesta incluye las cabeceras de FR-030 a FR-034 de "audit-and-security"
		Y su "Content-Security-Policy" conserva "frame-ancestors 'none'"
```

## Reglas de negocio aplicadas

- BR-017: publicación con Transactional Outbox, al menos una vez, con identificador único.
- BR-018: consulta de pertenencia.
- BR-019: cabeceras de seguridad comunes; NFR-008 se conserva.

## Notas de UX/UI

Las cabeceras no cambian lo que el usuario ve en la pantalla de consentimiento.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
| --- | --- | --- |
| Evento publicado | Campos de FR-049 e identificador del evento de origen único | FR-054; BR-001 de `audit-and-security` |
| Consulta de pertenencia | Entrada: `sub`; salida: lista de `client_id` | FR-055 |
| Cabeceras | FR-030 a FR-035 de `audit-and-security` | FR-056; NFR-008 |

## Fuera del alcance de esta historia

- Emitir las señales a los clientes → `audit-and-security` (US-015, US-017 y US-018 de ese contexto)
- Avisos de revocación a `authorization` → [US-006](US-006-end-user-grant-management.md)

## Preguntas abiertas

- ninguna (la política de reintentos del relay y los eventos envenenados son preguntas abiertas de [ADR-004](../../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md))

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — el contrato del evento y de la consulta se define en el diseño.
- [x] **Valiosa** — los clientes reciben señales y el administrador ve los cambios.
- [x] **Estimable** — los tipos de evento, la consulta y las cabeceras están definidos.
- [x] **Pequeña** — una publicación, una consulta y las cabeceras.
- [x] **Comprobable** — cada criterio tiene valores concretos.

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
