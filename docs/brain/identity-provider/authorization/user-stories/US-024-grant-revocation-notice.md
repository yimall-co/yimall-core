# US-024 — Revocar los tokens de un par al revocarse una concesión

| Campo | Valor |
|---|---|
| Estado | `draft` (creada el 2026-12-06; pendiente de aprobación) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-136, FR-116 |
| Depende de | US-009, US-010 |

## Historia

**Como** usuario final
**quiero** que, al retirar el acceso de una aplicación a mi cuenta, esa aplicación deje de tener tokens válidos para mí
**para** que la revocación tenga efecto inmediato y no dependa de que sus tokens expiren.

## Contexto

`consent-and-grants` guarda las concesiones de cada par (`sub`, `client_id`). Cuando una concesión se revoca, por el usuario, por el administrador o porque el cliente quedó revocado, `consent-and-grants` avisa al servidor de autorización con el `sub`, el `client_id` y la causa, y reintenta el aviso hasta que se confirme ([SPEC de consent-and-grants](../../consent-and-grants/SPEC.md) v0.2.0, BR-006, FR-035 y FR-036). El servidor de autorización revoca todos los access tokens y familias de refresh tokens de ese par, y solo de ese par (FR-136). Como el aviso se repite hasta confirmarse, un aviso ya aplicado se confirma sin volver a aplicarlo, con el mismo criterio que los avisos de baja de cuenta (FR-107). La revocación queda en la auditoría con la causa «revocación de concesión» (FR-116).

## Criterios de aceptación

```gherkin
# language: es
Característica: Aviso de revocación de una concesión

	Antecedentes:
		Dado el usuario "u-1" con la cuenta activa
		Y "u-1" tiene el access token "at-1" y la familia de refresh tokens "f-1" emitidos para "app-fletes"
		Y "u-1" tiene el access token "at-2" emitido para "app-otra"
		Y el usuario "u-2" tiene el access token "at-3" emitido para "app-fletes"

	@FR-136
	Esquema del escenario: La revocación de una concesión revoca los tokens del par
		Cuando "consent-and-grants" avisa la revocación de la concesión de "u-1" para "app-fletes" con la causa "<causa>"
		Entonces "at-1" y "f-1" quedan revocados
		Y "at-2" y "at-3" siguen activos
		Y se confirma el aviso

		Ejemplos:
			| causa            |
			| usuario          |
			| administrador    |
			| cliente revocado |

	@FR-136
	Escenario: Aviso repetido
		Dado que ya se aplicó el aviso de revocación de la concesión de "u-1" para "app-fletes"
		Cuando llega otra vez
		Entonces se confirma sin volver a aplicarlo

	@FR-136
	Escenario: La introspección informa los tokens del par como inactivos
		Dado que se aplicó el aviso de revocación de la concesión de "u-1" para "app-fletes"
		Cuando un resource-server del catálogo consulta la introspección de "at-1"
		Entonces la respuesta es {"active": false}

	@FR-116 @FR-136
	Escenario: La revocación queda en la auditoría con su causa
		Cuando se aplica el aviso de revocación de la concesión de "u-1" para "app-fletes"
		Entonces se guarda un evento con "at-1" y "f-1", el instante y la causa "revocación de concesión"
```

## Reglas de negocio aplicadas

- BR-006 de `consent-and-grants`: revocar una concesión revoca todos los access tokens y familias de refresh tokens del par mediante un aviso a `authorization`.
- BR-011 de `consent-and-grants`: los avisos se reintentan hasta confirmarse.

## Notas de UX/UI

N/A — interfaz interna sin pantalla. La pantalla «Aplicaciones con acceso» es de las páginas de cuenta (`identity-and-accounts`) y la API, de `consent-and-grants`.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Aviso de revocación de concesión | `sub`, `client_id`, causa (usuario, administrador o cliente revocado) | FR-035 y FR-036 de `consent-and-grants`; se repite hasta confirmarse |
| Estado del token | revocado, con causa e instante | Sección 12 del SPEC |

## Fuera del alcance de esta historia

- Revocar o listar concesiones → `consent-and-grants` ([US-006](../../consent-and-grants/user-stories/US-006-end-user-grant-management.md) y [US-007](../../consent-and-grants/user-stories/US-007-admin-grant-query-and-revocation.md) de ese contexto)
- Revocación de todos los tokens de un cliente o de un usuario por el administrador → [US-020](US-020-admin-token-revocation-and-queries.md)
- Resto de causas de revocación en la auditoría → [US-021](US-021-audit-trail.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — la revocación de una concesión corta el acceso de inmediato.
- [x] **Estimable** — el aviso y su efecto están definidos en ambos SPEC.
- [x] **Pequeña** — cabe en una iteración.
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
