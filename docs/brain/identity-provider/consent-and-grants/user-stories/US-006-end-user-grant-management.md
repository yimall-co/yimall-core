# US-006 — El usuario final ve y retira el acceso de sus aplicaciones

| Campo | Valor |
|---|---|
| Estado | `ready` (re-aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-026, FR-027, FR-028, FR-029, FR-030, FR-035, FR-036, FR-037, FR-047, BR-006, BR-011, BR-012, FR-057 |
| Depende de | US-005 |

## Historia

**Como** usuario final
**quiero** ver qué aplicaciones de terceros tienen acceso a mi cuenta y retirárselo
**para** dejar de compartir mis datos con una aplicación que ya no uso o en la que no confío, con efecto inmediato.

## Contexto

Las páginas de cuenta (cliente propio de Yimall, sección 6 del SPEC) dibujan la sección «Aplicaciones con acceso» llamando a la API del usuario final en nombre del usuario; su diseño es de `identity-and-accounts` (sección 9 del SPEC). La API exige un access token Bearer (RFC 6750) que la introspección de `authorization` declare activo (RFC 7662) y una cuenta activa en `identity-and-accounts`; no exige un scope concreto (BR-012). Solo opera sobre las concesiones del `sub` del token (FR-030).

Revocar una concesión la elimina y avisa a `authorization` con `sub`, `client_id` y causa para que revoque todos los access tokens y familias de refresh tokens del par (FR-035, BR-006). Si `authorization` no confirma, el aviso se reintenta a 1 segundo duplicando el intervalo hasta 5 minutos, sin límite de intentos (FR-036, BR-011). La siguiente decisión del par es `requerido` mientras el cliente siga siendo `tercero` (FR-037). Este mecanismo de revocación (FR-035, FR-036) lo reutilizan US-007 y US-009.

Cambios exigidos en `authorization` (sección 16 del SPEC): recibir el aviso de revocación de tokens por par (`sub`, `client_id`) con reintentos (hoy FR-110 y FR-111 de `authorization` solo revocan por cliente o por usuario) y añadir la causa «revocación de concesión» a FR-116 de `authorization`. `identity-and-accounts` responde si la cuenta está activa.

## Criterios de aceptación

```gherkin
# language: es
Característica: Gestión de concesiones por el usuario final

	Antecedentes:
		Dado el usuario final con "sub" "7f3c…" y una cuenta activa
		Y un access token "at-1" que la introspección de "authorization" declara activo para "7f3c…"
		Y la concesión de "7f3c…" para "app-fletes" («App Fletes») con scopes "openid profile email", primera concesión el 2026-11-01 10:00 UTC y última ampliación el 2026-12-06 10:00 UTC
		Y la concesión de "7f3c…" para "app-mapas" («App Mapas») con scopes "openid profile"
		Y la concesión del "sub" "a91d…" para "app-tiendas" con scopes "openid"

	@FR-026 @FR-030 @BR-012
	Escenario: El usuario lista sus concesiones
		Cuando el usuario pide listar sus concesiones con "at-1"
		Entonces recibe exactamente las concesiones de "app-fletes" y "app-mapas"
		Y la de "app-fletes" trae "client_name" «App Fletes», su "logo_uri", scopes "openid profile email", claims, primera concesión 2026-11-01 10:00 UTC y última ampliación 2026-12-06 10:00 UTC
		Y no recibe la concesión de "a91d…"

	@FR-026
	Escenario: El listado se pagina de 100 en 100, más reciente primero
		Dado que "7f3c…" tiene 150 concesiones con fechas de última ampliación distintas
		Cuando el usuario pide la primera página de sus concesiones con "at-1"
		Entonces recibe 100 concesiones ordenadas por fecha de la última ampliación de la más reciente a la más antigua
		Y la segunda página contiene las 50 restantes

	@FR-027 @BR-012
	Esquema del escenario: Acceso sin token válido o con cuenta no activa
		Dado que <situación>
		Cuando el usuario pide listar sus concesiones
		Entonces la respuesta tiene código 401 y el error "unauthenticated"
		Y no se ejecuta la operación

		Ejemplos:
			| situación                                                  |
			| la petición no lleva access token                          |
			| la introspección declara inactivo el access token          |
			| la cuenta de "7f3c…" está "desactivada" en identity-and-accounts |

	@FR-028 @FR-035 @BR-006
	Escenario: El usuario revoca una concesión y se revocan los tokens del par
		Cuando el usuario pide revocar su concesión para "app-fletes" con "at-1"
		Entonces la respuesta tiene código 204
		Y la concesión de "7f3c…" para "app-fletes" ya no existe
		Y "authorization" recibe un aviso para revocar los access tokens y familias de refresh tokens de ("7f3c…", "app-fletes") con la causa usuario
		Y la concesión de "7f3c…" para "app-mapas" no cambia

	@FR-037 @BR-006
	Escenario: Tras revocar, la siguiente autorización vuelve a pedir consentimiento
		Dado que el usuario revocó su concesión para "app-fletes"
		Cuando "authorization" consulta la decisión para "7f3c…" y "app-fletes" con scopes "openid profile"
		Entonces la respuesta es "requerido"

	@FR-036 @BR-011
	Escenario: El aviso de revocación se reintenta hasta que authorization lo confirma
		Dado que "authorization" no confirma el aviso de revocación de ("7f3c…", "app-fletes")
		Cuando el usuario revoca su concesión para "app-fletes"
		Entonces el aviso se reintenta a 1 s, 2 s, 4 s, 8 s… sin superar 5 minutos entre intentos
		Y se sigue reintentando sin límite de intentos hasta que "authorization" lo confirma

	@FR-029 @FR-030
	Esquema del escenario: Revocar una concesión que no es propia o no existe
		Cuando el usuario pide revocar su concesión para "<client_id>" con "at-1"
		Entonces la respuesta tiene código 404 y el error "not_found"
		Y la concesión del "sub" "a91d…" para "app-tiendas" no cambia

		Ejemplos:
			| client_id    |
			| app-tiendas  |
			| app-inexistente |

	@FR-035
	Escenario: Revocar mientras otra solicitud del mismo par está en la pantalla
		Dado que la pantalla de la solicitud pendiente "req-1" de "7f3c…" para "app-fletes" ya se mostró
		Cuando el usuario revoca su concesión para "app-fletes"
		Y después acepta en "req-1"
		Entonces existe una concesión nueva de "7f3c…" para "app-fletes" con todo lo pedido en "req-1"

	@FR-047 @BR-011
	Esquema del escenario: Una dependencia no responde en 2 segundos
		Dado que "<dependencia>" no responde en 2 segundos
		Cuando el usuario pide <operación> con "at-1"
		Entonces la respuesta tiene código 503 y el error "temporarily_unavailable"
		Y no se ejecuta la operación

		Ejemplos:
			| dependencia           | operación                                  |
			| authorization         | listar sus concesiones                     |
			| identity-and-accounts | listar sus concesiones                     |
			| authorization         | revocar su concesión para "app-fletes"     |
			| identity-and-accounts | revocar su concesión para "app-fletes"     |

	@FR-057 @BR-012
	Esquema del escenario: Una aplicación de terceros no gestiona los accesos
		Dado un access token activo del usuario emitido para el cliente tercero "app-fletes"
		Cuando "app-fletes" pide <operación>
		Entonces la respuesta tiene código 403 y el error "forbidden"
		Y ninguna concesión cambia

		Ejemplos:
			| operación                              |
			| listar las concesiones del usuario     |
			| revocar la concesión de "app-mapas"    |
```

## Reglas de negocio aplicadas

- BR-006: revocar una concesión revoca todos los tokens del par mediante un aviso a `authorization`.
- BR-011: 2 segundos de espera; los avisos se reintentan hasta confirmarse.
- BR-012: el usuario solo ve y revoca sus propias concesiones, con token activo y cuenta activa; sin scope concreto.

## Notas de UX/UI

La sección «Aplicaciones con acceso» la dibujan las páginas de cuenta (`identity-and-accounts`); este contexto solo expone la API.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Listar concesiones propias | Bearer (RFC 6750); respuesta: `client_id`, `client_name`, `logo_uri`, scopes, claims, fecha de la primera concesión, fecha de la última ampliación | FR-026 |
| Revocar concesión propia | `client_id`; 204 \| 404 `not_found` | FR-028, FR-029 |
| Errores comunes | 401 `unauthenticated`; 503 `temporarily_unavailable` | FR-027, FR-047; errores de API (BR-019 de `authorization`) |
| Aviso de revocación a `authorization` | `sub`, `client_id`, causa; reintentos 1 s ×2 hasta 5 min, sin límite | FR-035, FR-036 |

## Fuera del alcance de esta historia

- Revocación por el administrador → [US-007](US-007-admin-grant-query-and-revocation.md)
- Revocación por cliente revocado → [US-009](US-009-client-lifecycle-notices.md)
- Auditoría de la revocación → [US-010](US-010-audit-trail-and-admin-query.md)
- Diseño de «Aplicaciones con acceso» → `identity-and-accounts`

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — depende solo de US-005, listada; requiere los cambios en `authorization` listados en el contexto.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el usuario retira el acceso con efecto sobre los tokens.
- [x] **Estimable** — API, errores y reintentos definidos.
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
