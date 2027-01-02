# US-016 — Cierre de sesión iniciado por el cliente

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-098, FR-099, FR-100, FR-101, FR-102, FR-103, FR-104, FR-126, BR-015, BR-022 |
| Depende de | US-009, US-010 |

## Historia

**Como** usuario final
**quiero** cerrar sesión desde un cliente y que se corte el acceso de todos los tokens emitidos en esa sesión
**para** asegurarme de que nadie siga usando mi cuenta desde ese navegador o con tokens de larga duración.

## Contexto

El endpoint de cierre de sesión sigue OpenID Connect RP-Initiated Logout 1.0. Si llega `id_token_hint`, debe ser un ID token del Identity Provider cuyo `aud` coincida con el `client_id` recibido (FR-099). Sin `id_token_hint`, el usuario debe confirmar el cierre (FR-100). El servidor pide a `authentication` que cierre la sesión indicada, pasándole el `sub` de `id_token_hint` y `logout_hint` si vienen (FR-101, BR-022; FR-054 a FR-056 de `authentication`), y revoca todos los tokens de esa sesión, incluidos los de `offline_access` (BR-015). Además, cuando `authentication` avisa el cierre de una sesión con su `sid` y causa (cierre de sesión, baja de cuenta, recuperación de contraseña, cambio de contraseña o expiración), el servidor revoca todos los tokens emitidos en esa sesión (FR-126; FR-052, FR-053 y BR-026 de `authentication`). Solo redirige a una `post_logout_redirect_uri` registrada del cliente identificado; si no, muestra una página de sesión cerrada. El contrato con `authentication` para confirmar y cerrar la sesión está acordado ([SPEC de authentication](../../authentication/SPEC.md) v0.8.0, FR-054 a FR-057). Qué muestra el servidor si el usuario rechaza la confirmación (`cierre_rechazado`) es la pregunta OQ-015, que no bloquea ningún requisito de esta historia. El aviso a los demás clientes queda fuera del MVP ([PROP-001](../proposals/PROP-001-front-and-back-channel-logout.md)).

## Criterios de aceptación

```gherkin
# language: es
Característica: Cierre de sesión iniciado por el cliente

	Antecedentes:
		Dado el cliente "app-web" con "post_logout_redirect_uri" registrada "https://app.yimall.co/adios"
		Y el usuario "u-1" con la sesión "s-1"
		Y en "s-1" se emitieron a "app-web" el access token "at-1" y la familia "f-1" con "offline_access", y a "app-otra" la familia "f-2"
		Y un ID token "idt-1" del Identity Provider para "u-1" con "aud" igual a "app-web"

	@FR-098
	Esquema del escenario: Parámetros aceptados por GET y POST
		Cuando el navegador envía por "<método>" una solicitud de cierre de sesión con "id_token_hint=idt-1", "client_id=app-web", "post_logout_redirect_uri=https://app.yimall.co/adios", "state=st-1" y "logout_hint=ana@yimall.co"
		Entonces la solicitud se acepta y el cierre de sesión procede

		Ejemplos:
			| método |
			| GET    |
			| POST   |

	@FR-099
	Esquema del escenario: id_token_hint no válido
		Cuando llega una solicitud de cierre de sesión con "<defecto>"
		Entonces se muestra la página de error
		Y la sesión "s-1" no se cierra

		Ejemplos:
			| defecto                                                          |
			| un "id_token_hint" firmado por una clave ajena al Identity Provider |
			| "id_token_hint=idt-1" y "client_id=app-otra"                     |

	@FR-100
	Escenario: Sin id_token_hint se pide confirmación
		Cuando llega una solicitud de cierre de sesión con "client_id=app-web" y sin "id_token_hint"
		Entonces se pide al usuario que confirme el cierre
		Y la sesión "s-1" no se cierra hasta que lo confirme

	@FR-101 @BR-022
	Esquema del escenario: Se delega el cierre de la sesión indicada
		Cuando el cierre de sesión procede con <parámetros>
		Entonces se pide a "authentication" que cierre la sesión indicada, pasándole <datos>

		Ejemplos:
			| parámetros                                             | datos                                                  |
			| "id_token_hint=idt-1" y "logout_hint=ana@yimall.co"   | el "sub" "u-1" de "id_token_hint" y "logout_hint=ana@yimall.co" |
			| "id_token_hint=idt-1"                                  | el "sub" "u-1" de "id_token_hint"                      |
			| "client_id=app-web", confirmado por el usuario         | ningún "sub" ni "logout_hint"                          |

	@FR-102 @BR-015
	Escenario: Se revocan todos los tokens de la sesión
		Cuando el cierre de sesión de "s-1" procede
		Entonces "at-1", la familia "f-1" y la familia "f-2" quedan revocados

	@FR-126 @BR-015
	Esquema del escenario: Aviso de authentication de una sesión cerrada revoca sus tokens
		Cuando "authentication" avisa que la sesión "s-1" se cerró con la causa "<causa>"
		Entonces "at-1", la familia "f-1" (con "offline_access") y la familia "f-2" quedan revocados

		Ejemplos:
			| causa                      |
			| cierre de sesión           |
			| baja de cuenta             |
			| recuperación de contraseña |
			| cambio de contraseña       |
			| expiración                 |

	@FR-103
	Esquema del escenario: Redirección a la post_logout_redirect_uri registrada
		Cuando el cierre de sesión procede con "<identificación>", "post_logout_redirect_uri=https://app.yimall.co/adios" y "state=st-1"
		Entonces el navegador se redirige a "https://app.yimall.co/adios" con "state=st-1"

		Ejemplos:
			| identificación      |
			| id_token_hint=idt-1 |
			| client_id=app-web   |

	@FR-103
	Escenario: Redirección sin state cuando no venía
		Cuando el cierre de sesión procede con "id_token_hint=idt-1" y "post_logout_redirect_uri=https://app.yimall.co/adios"
		Entonces el navegador se redirige a "https://app.yimall.co/adios" sin "state"

	@FR-104
	Esquema del escenario: Sin redirección se muestra la página de sesión cerrada
		Cuando el cierre de sesión procede con "<parámetros>"
		Entonces el navegador no se redirige
		Y se muestra una página de sesión cerrada

		Ejemplos:
			| parámetros                                                                 |
			| "id_token_hint=idt-1" y "post_logout_redirect_uri=https://evil.example.com" |
			| solo "post_logout_redirect_uri=https://app.yimall.co/adios", confirmado por el usuario |
```

## Reglas de negocio aplicadas

- BR-015: cerrar una sesión, por cualquiera de las causas que avisa `authentication` (cierre de sesión, baja de cuenta, recuperación de contraseña, cambio de contraseña o expiración), revoca todos los tokens emitidos en esa sesión, incluidos los de `offline_access`.
- BR-022: la sesión la cierra `authentication`; el servidor de autorización solo orquesta.

## Notas de UX/UI

Este contexto muestra la página de error (BR-020). La página de sesión cerrada (FR-104) la muestra `identity-web`, adonde redirige el servidor. La pantalla de confirmación la muestra `authentication` cuando el servidor se lo pide (FR-054 y FR-055 de `authentication`).

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Endpoint de cierre de sesión (GET/POST) | `id_token_hint`, `client_id`, `post_logout_redirect_uri`, `state`, `logout_hint` | RP-Initiated Logout 1.0, sección 2 |
| `id_token_hint` | ID token del Identity Provider; `aud` = `client_id` recibido | FR-099 |
| `post_logout_redirect_uri` | coincidencia exacta con una registrada del cliente | FR-103, FR-104 |
| Aviso de sesión cerrada de `authentication` | `sid` y causa (cierre de sesión, baja de cuenta, recuperación de contraseña, cambio de contraseña, expiración) | FR-126; FR-052 y FR-053 de `authentication` |

## Fuera del alcance de esta historia

- Avisar del cierre a los demás clientes (Front-Channel y Back-Channel Logout) → [PROP-001](../proposals/PROP-001-front-and-back-channel-logout.md)
- Auditoría de la revocación por cierre de sesión → [US-021](US-021-audit-trail.md)

## Preguntas abiertas

- OQ-015: qué muestra el servidor si el usuario rechaza la confirmación de cierre (`cierre_rechazado`). No bloquea ningún requisito de esta historia; el comportamiento queda sin definir hasta resolverla.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el usuario corta el acceso al cerrar sesión.
- [x] **Estimable** — el contrato con `authentication` está acordado.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio tiene valores concretos.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia (OQ-015 no bloquea ningún requisito trazado).
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (2026-12-06).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
