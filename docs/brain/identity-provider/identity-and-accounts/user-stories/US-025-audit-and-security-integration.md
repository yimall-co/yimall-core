# US-025 — Publicar los eventos de seguridad de las cuentas para `audit-and-security` y aplicar las cabeceras comunes

| Campo | Valor |
| --- | --- |
| Estado | `draft` (creada el 2026-12-07; pendiente de aprobación) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-107, FR-108, BR-033, BR-034 |
| Depende de | [US-022](US-022-audit-trail-and-admin-query.md), [US-021](US-021-admin-account-lifecycle.md) |

## Historia

**Como** administrador del Identity Provider
**quiero** que los cambios de correo, contraseña, factor, estado y rol de las cuentas lleguen a `audit-and-security` aunque el proceso se caiga, y que las respuestas del servicio de cuentas lleven las cabeceras de seguridad comunes
**para** investigar incidentes en un solo lugar, que los clientes reciban las señales de cambio de credencial y de cuenta, y proteger las pantallas y las API sin configurarlas contexto por contexto.

## Contexto

`audit-and-security` guarda una copia central de los eventos de seguridad de los seis contextos y, a partir de los de este contexto, emite señales a los clientes: `credential-change` por cambio de contraseña (incluida la recuperación) o alta o baja de un factor, y `account-enabled` por la reactivación o la cancelación del borrado de una cuenta ([SPEC de audit-and-security](../../audit-and-security/SPEC.md) v0.2.0, BR-001, FR-053, FR-056 y FR-081). El servicio de cuentas publica en el `EventBus` con Transactional Outbox los eventos de auditoría de cambio de correo, contraseña, factor, estado y rol: el evento se guarda en el esquema propio en la misma transacción que la auditoría local, con un identificador del evento de origen único, y se entrega al menos una vez ([ADR-004](../../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Aceptado) (FR-107, BR-033). Los avisos de baja con reintentos (BR-019) no cambian.

Todas las respuestas HTTP, también las pantallas, llevan las cabeceras comunes de FR-030 a FR-035 de `audit-and-security`; una pantalla puede endurecer su `Content-Security-Policy`, nunca relajarla (FR-108, BR-034).

## Criterios de aceptación

```gherkin
# language: es
Característica: Integración con audit-and-security

	Antecedentes:
		Dado una cuenta activa con `sub` "3f2b8c1e-7a4d-4e9b-b6c5-0d1e2f3a4b5c"

	@FR-107 @BR-033
	Esquema del escenario: Los eventos de seguridad de la cuenta se publican con outbox
		Cuando el servicio de cuentas registra el evento de auditoría de <evento> de la cuenta "3f2b8c1e-7a4d-4e9b-b6c5-0d1e2f3a4b5c"
		Entonces en la misma transacción queda en el outbox del esquema "idp_identity_and_accounts" un evento de <evento> con un identificador del evento de origen único
		Y el evento se publica en el "EventBus"

		Ejemplos:
			| evento                                  |
			| cambio de correo                        |
			| cambio de contraseña                    |
			| alta de un factor                       |
			| baja de un factor                       |
			| cambio de estado a `desactivada`        |
			| cambio de estado por reactivación       |
			| cambio de estado por cancelar el borrado |
			| cambio de rol                           |

	@FR-107 @BR-033
	Esquema del escenario: La cancelación del borrado indica a qué estado volvió la cuenta
		Dado que la cuenta estaba "<antes>" cuando se borró
		Cuando se cancela el borrado
		Entonces el evento publicado indica el estado "<antes>"

		Ejemplos:
			| antes       |
			| activa      |
			| desactivada |

	@FR-107 @BR-033
	Escenario: Un evento confirmado no se pierde si el proceso termina antes de entregarlo
		Dado que el usuario cambió su contraseña y la transacción se confirmó
		Y el proceso terminó antes de entregar el evento
		Cuando el proceso vuelve a arrancar
		Entonces el evento de cambio de contraseña se entrega a "audit-and-security"

	@FR-108 @BR-034
	Escenario: Las respuestas llevan las cabeceras de seguridad comunes
		Cuando el servicio de cuentas responde una pantalla o una petición de su API
		Entonces la respuesta incluye las cabeceras de FR-030 a FR-034 de "audit-and-security"
		Y si contiene tokens, códigos o datos personales incluye "Cache-Control: no-store" (FR-035 de "audit-and-security")
```

## Reglas de negocio aplicadas

- BR-033: publicación con Transactional Outbox, al menos una vez, con identificador único; la auditoría local sigue siendo la fuente de verdad.
- BR-034: cabeceras de seguridad comunes; las pantallas pueden endurecer la CSP, nunca relajarla.

## Notas de UX/UI

Las cabeceras no cambian lo que el usuario ve; `frame-ancestors 'none'` impide mostrar las pantallas dentro de marcos de otros sitios.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
| --- | --- | --- |
| Evento publicado | Campos del evento de auditoría (FR-074) e identificador del evento de origen único | FR-107; BR-001 de `audit-and-security` |
| Cabeceras | FR-030 a FR-035 de `audit-and-security` | FR-108 |

## Fuera del alcance de esta historia

- Emitir las señales a los clientes → `audit-and-security` (US-015 a US-017 de ese contexto)
- Avisos de baja con reintentos → [US-014](US-014-account-deactivation-notices.md)

## Preguntas abiertas

- ninguna (la política de reintentos del relay y los eventos envenenados son preguntas abiertas de [ADR-004](../../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md))

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — el contrato del evento se define en el diseño.
- [x] **Valiosa** — visión central y señales a los clientes.
- [x] **Estimable** — los tipos de evento y las cabeceras están definidos.
- [x] **Pequeña** — un mecanismo de publicación y un conjunto de cabeceras.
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
