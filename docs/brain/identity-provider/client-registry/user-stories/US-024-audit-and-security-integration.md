# US-024 — Integrar el registro con `audit-and-security`: eventos, avisos, bloqueo de IP y cabeceras

| Campo | Valor |
|---|---|
| Estado | `draft` (creada el 2026-12-07; pendiente de aprobación) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-102, FR-103, FR-104, FR-105, FR-106, BR-023, BR-024, BR-025 |
| Depende de | [US-014](US-014-delete-client-registration.md), [US-017](US-017-admin-client-status.md), [US-018](US-018-admin-trust-level.md), [US-019](US-019-admin-secret-rotation.md), [US-021](US-021-audit-trail.md) |

## Historia

**Como** administrador del Identity Provider
**quiero** que los cambios de seguridad de los clientes lleguen a `audit-and-security` aunque el proceso se caiga, que una IP bloqueada no pueda registrar clientes y que las respuestas del registro lleven las cabeceras de seguridad comunes
**para** investigar incidentes en un solo lugar, frenar a un atacante en todos los puntos de entrada a la vez y proteger las respuestas sin configurarlas contexto por contexto.

## Contexto

`audit-and-security` guarda una copia central de los eventos de seguridad de los seis contextos ([SPEC de audit-and-security](../../audit-and-security/SPEC.md) v0.2.0, BR-001 y BR-002). El registro publica en el `EventBus` con Transactional Outbox los eventos de auditoría de suspensión, reactivación, revocación, promoción, degradación, eliminación y rotación de `client_secret`: el evento se guarda en el esquema propio en la misma transacción que la auditoría local, con un identificador del evento de origen único, y se entrega al menos una vez ([ADR-004](../../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Propuesto) (FR-102, BR-023). Los eventos de suspensión, reactivación, revocación y eliminación son también los avisos con los que `audit-and-security` pausa, reanuda o elimina el stream del cliente (FR-103; FR-063 a FR-066 y FR-073 de ese contexto). Los avisos a `consent-and-grants` (FR-097 a FR-099) no cambian.

Antes de procesar una petición al endpoint de registro, el registro pregunta «¿IP bloqueada?» con 2 segundos de espera (FR-104, BR-024). Si la consulta falla o no responde, falla abierto (FR-105). El límite propio de 5 registros por hora (BR-005) se conserva. Todas las respuestas HTTP llevan las cabeceras comunes de FR-030 a FR-035 de `audit-and-security` (FR-106, BR-025).

## Criterios de aceptación

```gherkin
# language: es
Característica: Integración con audit-and-security

	Antecedentes:
		Dado un cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" en estado activo, con nivel de confianza tercero

	@FR-102 @BR-023
	Esquema del escenario: Los eventos de seguridad se publican con outbox
		Cuando el registro guarda el evento de auditoría de <evento> del cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Entonces en la misma transacción queda en el outbox del esquema "idp_client_registry" un evento de <evento> con un identificador del evento de origen único
		Y el evento se publica en el "EventBus"

		Ejemplos:
			| evento                       |
			| suspensión                   |
			| reactivación                 |
			| revocación                   |
			| promoción                    |
			| degradación                  |
			| eliminación                  |
			| rotación de `client_secret`  |

	@FR-102 @BR-023
	Escenario: Un evento confirmado no se pierde si el proceso termina antes de entregarlo
		Dado que el administrador suspendió el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" y la transacción se confirmó
		Y el proceso terminó antes de entregar el evento
		Cuando el proceso vuelve a arrancar
		Entonces el evento de suspensión se entrega a "audit-and-security"

	@FR-103
	Esquema del escenario: Los cambios de ciclo de vida se avisan a audit-and-security
		Dado que el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" está en estado <estado previo>
		Cuando <operación>
		Entonces "audit-and-security" recibe el aviso de <aviso> con el "client_id" "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"

		Ejemplos:
			| estado previo | operación                                                   | aviso        |
			| activo        | el administrador suspende el cliente                        | suspensión   |
			| suspendido    | el administrador reactiva el cliente                        | reactivación |
			| activo        | el administrador revoca el cliente                          | revocación   |
			| activo        | el cliente elimina su registro por la RFC 7592              | eliminación  |

	@FR-104 @BR-024
	Escenario: Una IP bloqueada no puede registrar clientes
		Dado que "audit-and-security" responde que la IP "203.0.113.7" está bloqueada y faltan 1800 segundos
		Cuando la IP "203.0.113.7" envía un registro abierto válido
		Entonces el registro responde con código 429 y la cabecera "Retry-After: 1800"
		Y no se crea ningún cliente

	@FR-105 @BR-024
	Esquema del escenario: Si la consulta falla, el registro falla abierto
		Dado que la consulta «¿IP bloqueada?» para la IP "198.51.100.20" <fallo>
		Cuando la IP "198.51.100.20" envía un registro abierto válido
		Entonces el registro responde con código 201 y crea el cliente
		Y registra el fallo de la consulta en su log

		Ejemplos:
			| fallo                             |
			| no responde en 2 segundos         |
			| devuelve un error                 |

	@FR-106 @BR-025
	Escenario: Las respuestas llevan las cabeceras de seguridad comunes
		Cuando el registro responde cualquier petición
		Entonces la respuesta incluye las cabeceras de FR-030 a FR-034 de "audit-and-security"
		Y si contiene tokens, códigos o datos personales incluye "Cache-Control: no-store" (FR-035 de "audit-and-security")
```

## Reglas de negocio aplicadas

- BR-023: publicación con Transactional Outbox, al menos una vez, con identificador único; la auditoría local sigue siendo la fuente de verdad.
- BR-024: bloqueo global de IP con falla abierta; BR-005 se conserva.
- BR-025: cabeceras de seguridad comunes.

## Notas de UX/UI

N/A — interfaz interna entre contextos y cabeceras HTTP, sin interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Evento publicado | Campos del evento de auditoría (FR-089) e identificador del evento de origen único | FR-102; BR-001 de `audit-and-security` |
| Aviso de ciclo de vida | `client_id` | FR-103; FR-063 a FR-066 y FR-073 de `audit-and-security` |
| «¿IP bloqueada?» | `bloqueada` con segundos restantes o `no_bloqueada`; espera de 2 s | FR-104, FR-105; FR-025 de `audit-and-security` |
| Respuesta a IP bloqueada | 429 con `Retry-After` | FR-104 |

## Fuera del alcance de esta historia

- Detectar ataques y decidir el bloqueo → `audit-and-security`
- Pausar, reanudar o eliminar el stream del cliente → `audit-and-security` (US-021 de ese contexto)
- Excepción de `ssf.manage` → [US-025](US-025-ssf-manage-exception.md)

## Preguntas abiertas

- ninguna (la política de reintentos del relay y los eventos envenenados son preguntas abiertas de [ADR-004](../../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md))

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — el contrato del evento se define en el diseño.
- [x] **Valiosa** — el administrador tiene una visión central y el bloqueo de IP cubre el registro.
- [x] **Estimable** — los eventos, el bloqueo y las cabeceras están definidos en el SPEC.
- [ ] **Pequeña** — agrupa publicación, avisos, bloqueo y cabeceras; puede dividirse si el equipo lo pide.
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
