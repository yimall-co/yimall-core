# US-017 — Efecto de la suspensión del cliente y de la baja de la cuenta

| Campo | Valor |
|---|---|
| Estado | `draft` (aprobada el 2026-11-24 y de nuevo el 2026-12-06; bloqueada por OQ-004 para los clientes suspendidos) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-105, FR-106, FR-107, BR-012, BR-013, BR-014, FR-128, FR-129 |
| Depende de | US-008, US-009 |

## Historia

**Como** administrador
**quiero** que suspender o revocar un cliente, o desactivar o borrar una cuenta, corte de inmediato el acceso de sus tokens
**para** contener un cliente comprometido o una cuenta dada de baja sin esperar a que sus tokens expiren.

## Contexto

En cada solicitud de autorización, de token, de revocación, de userinfo o de introspección, el servidor consulta a `client-registry` el estado del cliente en ese momento (FR-105): un cliente revocado pierde el acceso desde ese instante (BR-013). Suspender un cliente revoca para siempre sus tokens emitidos, que siguen revocados aunque se reactive (BR-012). Desactivar o borrar una cuenta revoca sus tokens y bloquea la emisión de tokens nuevos (BR-014). Cómo se entera el servidor de la suspensión o de la baja (aviso o consulta) es la pregunta OQ-004, que bloquea FR-106 y FR-107.

## Criterios de aceptación

```gherkin
# language: es
Característica: Suspensión del cliente y baja de la cuenta

	Antecedentes:
		Dado el cliente "app-web" activo
		Y el usuario "u-1" con la cuenta activa

	@FR-105 @BR-013
	Esquema del escenario: El estado del cliente se consulta en cada solicitud
		Dado que "client-registry" pasa "app-web" a revocado a las 10:00:00
		Cuando a las 10:00:01 llega una solicitud de "<tipo>" de "app-web"
		Entonces el servidor consulta a "client-registry" el estado de "app-web" en ese momento
		Y la solicitud se trata como de un cliente revocado

		Ejemplos:
			| tipo           |
			| autorización   |
			| token          |
			| revocación     |
			| userinfo       |
			| introspección  |

	@FR-106 @BR-012
	Escenario: Suspender un cliente revoca sus tokens para siempre (pendiente de OQ-004)
		Dado que "app-web" tiene el access token "at-1" y la familia "f-1" emitidos el 2026-11-20
		Cuando "app-web" queda suspendido el 2026-11-24
		Entonces "at-1" y "f-1" quedan revocados

	@FR-106 @BR-012
	Escenario: La reactivación no recupera los tokens revocados (pendiente de OQ-004)
		Dado que "app-web" quedó suspendido y sus tokens "at-1" y "f-1" se revocaron
		Cuando "app-web" se reactiva
		Entonces "at-1" y "f-1" siguen revocados

	@FR-107 @BR-014
	Esquema del escenario: La baja de la cuenta revoca sus tokens
		Dado que "u-1" tiene tokens emitidos para "app-web" y "app-otra"
		Cuando la cuenta "u-1" queda "<estado>"
		Entonces todos los tokens de "u-1" quedan revocados

		Ejemplos:
			| estado      |
			| desactivada |
			| en borrado  |
			| borrada     |

	@FR-128 @FR-129 @BR-014
	Escenario: No se emiten tokens nuevos para una cuenta dada de baja
		Dado que la cuenta "u-1" está desactivada y el aviso todavía no llegó
		Cuando se intenta refrescar un token de "u-1"
		Entonces se consulta a "identity-and-accounts" el estado de "u-1"
		Y la respuesta tiene el error "invalid_grant" y no se emite ningún token

	@FR-129 @BR-014
	Escenario: Cuenta dada de baja durante la autorización
		Dado que la cuenta "u-1" queda en borrado después de autenticarse
		Cuando el servidor va a emitir el código
		Entonces el navegador se redirige con "error=access_denied"

	@FR-107 @BR-014
	Escenario: Aviso repetido
		Dado que ya se procesó el aviso de baja de "u-1"
		Cuando llega otra vez
		Entonces se confirma
```

## Reglas de negocio aplicadas

- BR-012: suspender un cliente bloquea la emisión y revoca para siempre lo emitido.
- BR-013: un cliente revocado pierde el acceso desde ese momento.
- BR-014: una cuenta desactivada o borrada pierde sus tokens y no recibe nuevos.

## Notas de UX/UI

N/A — no hay pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Consulta a `client-registry` | síncrona, en cada solicitud | FR-105; BR-019 de `client-registry` |
| Suspensión del cliente | por definir | OQ-004 |
| Aviso de baja y consulta de la cuenta | `sub` y estado | FR-046, FR-049 y FR-050 de `identity-and-accounts` |
| Estado del token | revocado, con causa e instante | Sección 12 del SPEC |

## Fuera del alcance de esta historia

- Respuestas de cada endpoint ante un cliente suspendido o revocado → [US-001](US-001-client-and-redirect-uri-validation.md), [US-008](US-008-token-endpoint-client-authentication.md), [US-015](US-015-token-introspection.md)
- Revocación manual por el administrador → [US-020](US-020-admin-token-revocation-and-queries.md)
- Suspender clientes o dar de baja cuentas → contextos `client-registry` e `identity-and-accounts`

## Preguntas abiertas

- OQ-004 (parte de clientes): cómo se entera el servidor de autorización de que un cliente se suspendió; bloquea FR-106.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el administrador contiene incidentes sin esperar la expiración.
- [ ] **Estimable** — falta el mecanismo de la suspensión de clientes (OQ-004).
- [x] **Pequeña** — cabe en una iteración.
- [ ] **Comprobable** — FR-106 no se puede verificar sin OQ-004.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [ ] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (2026-11-24; re-aprobada el 2026-12-06). Sigue en `draft` por OQ-004.

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
