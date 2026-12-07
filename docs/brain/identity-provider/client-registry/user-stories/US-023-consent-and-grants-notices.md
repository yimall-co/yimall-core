# US-023 — Avisar a `consent-and-grants` la revocación y el cambio de nivel de confianza de un cliente

| Campo | Valor |
|---|---|
| Estado | `draft` (creada el 2026-12-06; pendiente de aprobación) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-097, FR-098, FR-099 |
| Depende de | [US-014](US-014-delete-client-registration.md), [US-017](US-017-admin-client-status.md), [US-018](US-018-admin-trust-level.md) |

## Historia

**Como** `consent-and-grants`
**quiero** recibir un aviso cuando un cliente queda revocado o cambia de nivel de confianza, aunque yo estuviera caído
**para** revocar o recortar sus concesiones sin esperar a la siguiente consulta del cliente.

## Contexto

`consent-and-grants` guarda las concesiones de los usuarios a los clientes de nivel tercero. Un cliente revocado pierde todas sus concesiones y un cambio de nivel de confianza las recorta a los scopes registrados vigentes (BR-008 de `consent-and-grants`; [SPEC de consent-and-grants](../../consent-and-grants/SPEC.md) v0.2.0, FR-040, FR-042, FR-051 y FR-052). El registro avisa con el `client_id` cuando un cliente pasa a revocado, sea por el administrador (FR-077) o porque el cliente se eliminó a sí mismo (FR-065) (FR-097), y avisa con el `client_id` y el nuevo nivel cuando el administrador lo promueve o lo degrada (FR-098). Si `consent-and-grants` no confirma, el registro reintenta con el mismo criterio que los avisos de baja de `identity-and-accounts` (FR-099; FR-050 de ese contexto). `consent-and-grants` confirma sin reaplicar los avisos repetidos (FR-043 de ese contexto). Las concesiones de un cliente suspendido se conservan (FR-041 de `consent-and-grants`), por eso estos avisos solo cubren la revocación y el cambio de nivel de confianza.

## Criterios de aceptación

```gherkin
# language: es
Característica: Avisos a consent-and-grants

	Antecedentes:
		Dado un cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" en estado activo, con nivel de confianza tercero

	@FR-097
	Esquema del escenario: La revocación de un cliente se avisa
		Cuando <origen>
		Entonces "consent-and-grants" recibe el aviso de revocación con el "client_id" "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"

		Ejemplos:
			| origen                                                                     |
			| el administrador revoca el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"      |
			| el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" elimina su registro por la RFC 7592 |

	@FR-098
	Esquema del escenario: El cambio de nivel de confianza se avisa
		Dado que el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" tiene nivel de confianza "<nivel anterior>"
		Cuando el administrador lo <operación>
		Entonces "consent-and-grants" recibe el aviso con el "client_id" "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" y el nivel de confianza "<nivel nuevo>"

		Ejemplos:
			| nivel anterior | operación | nivel nuevo |
			| tercero        | promueve  | propio      |
			| propio         | degrada   | tercero     |

	@FR-099
	Escenario: Reintentos con intervalo creciente
		Dado que "consent-and-grants" no confirma el aviso de revocación de "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Cuando pasa el tiempo
		Entonces se reintenta a 1, 2, 4 y 8 segundos, y así hasta un intervalo máximo de 5 minutos, sin límite de intentos

	@FR-099
	Escenario: La confirmación detiene los reintentos
		Dado que el registro reintenta el aviso de cambio de nivel de confianza de "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Cuando "consent-and-grants" confirma el aviso
		Entonces el registro deja de reintentarlo
```

## Reglas de negocio aplicadas

- BR-001: solo el administrador promueve o degrada un cliente.
- BR-009: la revocación es definitiva, por el administrador o al eliminarse el cliente.

## Notas de UX/UI

N/A — interfaz interna entre contextos, sin interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Aviso de revocación | `client_id` | FR-097; FR-040 de `consent-and-grants` |
| Aviso de cambio de nivel de confianza | `client_id`, nuevo nivel (`propio` o `tercero`) | FR-098; FR-042 y FR-051 de `consent-and-grants` |
| Reintentos | 1 s, duplicando hasta 5 min, sin límite, hasta confirmarse | FR-099; quien recibe debe tolerar duplicados (FR-043 de `consent-and-grants`) |

## Fuera del alcance de esta historia

- Revocar o recortar las concesiones → `consent-and-grants` ([US-009](../../consent-and-grants/user-stories/US-009-client-lifecycle-notices.md) de ese contexto)
- Cambiar el estado o el nivel de confianza de un cliente → [US-017](US-017-admin-client-status.md), [US-018](US-018-admin-trust-level.md)
- Consulta síncrona del cliente → [US-020](US-020-internal-client-lookup.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — el canal del aviso se define en el diseño.
- [x] **Valiosa** — las concesiones se revocan o recortan sin esperar a otra operación.
- [x] **Estimable** — los avisos y los reintentos están definidos en el SPEC.
- [x] **Pequeña** — dos avisos con el mismo mecanismo de reintento.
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
