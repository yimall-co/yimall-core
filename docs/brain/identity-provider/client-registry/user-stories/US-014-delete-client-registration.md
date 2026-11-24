# US-014 — Eliminar el propio registro (RFC 7592)

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-065, FR-066, FR-068, BR-009, BR-010 |
| Depende de | US-001 |

## Historia

**Como** cliente registrado
**quiero** eliminar mi registro en mi endpoint de configuración del cliente
**para** dar de baja mi aplicación cuando deja de usarse, de modo que nadie pueda volver a operar con sus credenciales.

## Contexto

Eliminarse por la RFC 7592 (sección 2.3) no borra al cliente: lo deja en estado **revocado**, que es definitivo (BR-009). El registro invalida su registration access token y conserva el cliente indefinidamente para auditoría; su `client_id` nunca se reutiliza (BR-010). Para la RFC 7592, un cliente revocado deja de existir, así que cualquier operación posterior en su endpoint de configuración recibe 401 `invalid_token` (FR-068).

## Criterios de aceptación

```gherkin
# language: es
Característica: Eliminación del propio registro

	Antecedentes:
		Dado un cliente activo con "client_id" "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" y registration access token vigente "rat-a1"

	@FR-065 @BR-009
	Escenario: Eliminarse deja al cliente revocado y responde 204
		Cuando el cliente pide eliminar su registro con "rat-a1"
		Entonces el registro responde con código 204
		Y el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" queda en estado revocado

	@FR-066
	Escenario: Al revocarse, el registration access token deja de valer
		Dado que el cliente eliminó su registro con "rat-a1"
		Cuando el cliente lee su endpoint de configuración con "rat-a1"
		Entonces el registro responde con código 401 y el error "invalid_token"

	@FR-065 @FR-068
	Escenario: Eliminar un cliente ya revocado responde 401
		Dado que el cliente eliminó su registro con "rat-a1"
		Cuando el cliente vuelve a pedir eliminar su registro con "rat-a1"
		Entonces el registro responde con código 401 y el error "invalid_token"

	@BR-010
	Escenario: El cliente eliminado se conserva y su client_id no se reutiliza
		Dado que el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" eliminó su registro
		Cuando un integrador registra un cliente nuevo con metadatos válidos
		Entonces el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" se sigue conservando en estado revocado
		Y el nuevo "client_id" es distinto de "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
```

## Reglas de negocio aplicadas

- BR-009: activo o suspendido → revocado es definitivo; eliminarse por la RFC 7592 deja al cliente revocado.
- BR-010: un `client_id` nunca se reutiliza; los clientes revocados se conservan indefinidamente.

## Notas de UX/UI

N/A — API sin interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Endpoint de configuración del cliente | Eliminación según RFC 7592, sección 2.3 | Reglas de acceso en US-011 |
| Respuesta | 204 sin cuerpo | FR-065 |
| Estado resultante | revocado | Definitivo (BR-009) |

## Fuera del alcance de esta historia

- Eliminación de un cliente suspendido (403) y reglas de acceso → [US-011](US-011-read-client-registration.md)
- Revocación por el administrador → [US-017](US-017-admin-client-status.md)
- Negación del acceso a un cliente revocado desde ese momento en la consulta síncrona de los contextos internos (BR-019) → [US-020](US-020-internal-client-lookup.md); la aplica el contexto `authorization`.
- Evento de auditoría de la eliminación → [US-021](US-021-audit-trail.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — solo necesita un cliente creado por US-001.
- [x] **Negociable** — describe la necesidad, no una implementación.
- [x] **Valiosa** — el cliente se da de baja por sí solo y de forma segura.
- [x] **Estimable** — RFC 7592 y SPEC lo definen.
- [x] **Pequeña** — una operación.
- [x] **Comprobable** — códigos y estados concretos.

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
