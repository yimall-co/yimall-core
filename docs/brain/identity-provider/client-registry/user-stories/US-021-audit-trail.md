# US-021 — Auditar el ciclo de vida de clientes e initial access tokens

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-087, FR-088, FR-089, NFR-003, NFR-005 |
| Depende de | US-001, US-008, US-012, US-014, US-015, US-017, US-018, US-019 (cada evento se verifica cuando existe la operación que lo produce; la rotación por el cliente, cuando exista US-013) |

## Historia

**Como** administrador
**quiero** que cada cambio en el ciclo de vida de un cliente o de un initial access token quede registrado en un evento de auditoría inmutable y conservado indefinidamente
**para** reconstruir quién hizo qué, cuándo y sobre qué cliente ante cualquier incidente o revisión, sin exponer secretos.

## Contexto

La auditoría es la base de la trazabilidad del registro (SPEC, secciones 1 y 10.10). Cada evento incluye el tipo de evento, la fecha y hora, el actor (administrador, cliente o integrador) y el `client_id` o el identificador del initial access token afectado (FR-089). Los eventos son inmutables y se conservan indefinidamente (NFR-005). Nunca contienen `client_secret`, initial access tokens ni registration access tokens, ni en la auditoría ni en los registros de operación (NFR-003).

Los eventos de un initial access token son su emisión, su marca de usado (también cuando el intento de registro falla la validación de metadatos, FR-011) y su revocación por el administrador (FR-088, FR-090). Si falla el almacenamiento al crear un cliente, no se emite evento (SPEC, sección 13). La consulta de eventos por el administrador está en [US-016](US-016-admin-client-queries.md) (FR-091). Si las operaciones rechazadas (validación, límite, token inválido) generan evento propio es la pregunta OQ-028, que no bloquea esta historia.

## Criterios de aceptación

```gherkin
# language: es
Característica: Auditoría del ciclo de vida

	@FR-087 @FR-089
	Esquema del escenario: Cada evento del ciclo de vida de un cliente queda auditado
		Dado que se cumplen las condiciones previas de <operación> para el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Cuando <actor> realiza <operación> sobre el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" el 2026-11-23 a las 10:00:00 UTC
		Entonces el registro guarda un evento de auditoría de tipo <tipo>
		Y el evento incluye la fecha y hora 2026-11-23T10:00:00Z, el actor <actor> y el client_id "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"

		Ejemplos:
			| operación                    | actor            | tipo                      |
			| el registro                  | el integrador    | registro                  |
			| una actualización            | el cliente       | actualización             |
			| la eliminación               | el cliente       | eliminación               |
			| la suspensión                | el administrador | suspensión                |
			| la reactivación              | el administrador | reactivación              |
			| la revocación                | el administrador | revocación                |
			| la promoción                 | el administrador | promoción                 |
			| la degradación               | el administrador | degradación               |
			| la rotación de client_secret | el administrador | rotación de client_secret |

	@FR-088 @FR-089
	Esquema del escenario: Cada evento de un initial access token queda auditado
		Dado un initial access token con identificador "iat-0042"
		Cuando <hecho>
		Entonces el registro guarda un evento de auditoría de tipo <tipo>
		Y el evento incluye la fecha y hora, el actor <actor> y el identificador "iat-0042"

		Ejemplos:
			| hecho                                                                                    | tipo                               | actor            |
			| el administrador emite el token                                                          | emisión de initial access token    | el administrador |
			| un integrador con token crea un cliente y el token se marca como usado                   | initial access token usado         | el integrador    |
			| un registro con el token falla la validación de metadatos y el token se marca como usado | initial access token usado         | el integrador    |
			| el administrador revoca el token sin usar                                                | revocación de initial access token | el administrador |

	@FR-087
	Escenario: Si falla el almacenamiento al crear un cliente, no se emite evento
		Dado un integrador con metadatos válidos
		Y que el almacenamiento falla al guardar el cliente
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces no se guarda ningún evento de auditoría de registro

	@NFR-003
	Escenario: Ningún secreto ni token aparece en la auditoría ni en los registros de operación
		Dado una ejecución de prueba completa que registra clientes con secreto, usa initial access tokens, actualiza clientes y rota secretos
		Cuando se buscan los valores de todos los client_secret, initial access tokens y registration access tokens emitidos
		Entonces la búsqueda encuentra 0 apariciones en los eventos de auditoría
		Y encuentra 0 apariciones en los registros de operación

	@NFR-005
	Escenario: Los eventos de auditoría se conservan indefinidamente
		Dado eventos de auditoría guardados
		Cuando se inspecciona la configuración de retención de la auditoría
		Entonces no existe ninguna política de expiración ni de borrado de eventos
```

> **Nota (OQ-028):** si las operaciones rechazadas (validación, límite de registros, token inválido) generan un evento de auditoría propio es la pregunta OQ-028. No bloquea la historia: ningún escenario afirma ni descarta esos eventos, salvo la marca de usado del initial access token, que FR-088 sí exige.

## Reglas de negocio aplicadas

- BR-010: los clientes revocados se conservan indefinidamente, igual que sus eventos de auditoría (NFR-005).

## Notas de UX/UI

N/A — el MVP no tiene interfaz gráfica; la consulta de eventos es una operación de la API de administración ([US-016](US-016-admin-client-queries.md)).

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Evento de auditoría | Tipo, fecha y hora, actor, `client_id` o identificador del initial access token | FR-089; inmutable |
| Contenido prohibido | `client_secret`, initial access tokens, registration access tokens | NFR-003 |
| Retención | Indefinida | NFR-005 |

## Fuera del alcance de esta historia

- Consulta de eventos por la API de administración (FR-091) → [US-016](US-016-admin-client-queries.md)
- Revocación de un initial access token por el administrador (FR-090) → [US-015](US-015-issue-initial-access-token.md); aquí solo su evento.
- Rotación del `client_secret` pedida por el cliente (OQ-007) → [US-013](US-013-client-secret-rotation-by-client.md); su evento se verifica cuando exista esa historia.
- Políticas de seguridad del Identity Provider en su conjunto (contexto `audit-and-security`).

## Preguntas abiertas

- ninguna (OQ-028, sobre la auditoría de operaciones rechazadas, no bloquea esta historia)

## Verificación INVEST

- [ ] **Independiente** — cada evento se verifica cuando existe la operación que lo produce.
- [x] **Negociable** — describe qué se audita, no cómo se guarda.
- [x] **Valiosa** — da trazabilidad completa al administrador.
- [x] **Estimable** — los eventos y sus campos están enumerados.
- [x] **Pequeña** — un mecanismo transversal acotado.
- [x] **Comprobable** — cada evento tiene un escenario.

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
