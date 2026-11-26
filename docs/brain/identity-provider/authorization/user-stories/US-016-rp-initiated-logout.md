# US-016 — Cierre de sesión iniciado por el cliente

| Campo | Valor |
|---|---|
| Estado | `draft` (aprobada el 2026-11-24; pendiente de OQ-001) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-098, FR-099, FR-100, FR-101, FR-102, FR-103, FR-104, BR-015, BR-022 |
| Depende de | US-009, US-010 |

## Historia

**Como** usuario final
**quiero** cerrar sesión desde un cliente y que se corte el acceso de todos los tokens emitidos en esa sesión
**para** asegurarme de que nadie siga usando mi cuenta desde ese navegador o con tokens de larga duración.

## Contexto

El endpoint de cierre de sesión sigue OpenID Connect RP-Initiated Logout 1.0. Si llega `id_token_hint`, debe ser un ID token del Identity Provider cuyo `aud` coincida con el `client_id` recibido (FR-099). Sin `id_token_hint`, el usuario debe confirmar el cierre (FR-100). El servidor pide a `authentication` que cierre la sesión (FR-101, BR-022) y revoca todos los tokens de esa sesión, incluidos los de `offline_access` (BR-015). Solo redirige a una `post_logout_redirect_uri` registrada del cliente identificado; si no, muestra una página de sesión cerrada. El contrato con `authentication` para confirmar y cerrar la sesión es la pregunta OQ-001, que bloquea FR-100 y FR-101. El aviso a los demás clientes queda fuera del MVP ([PROP-001](../proposals/PROP-001-front-and-back-channel-logout.md)).

## Criterios de aceptación

```gherkin
# language: es
Característica: Cierre de sesión iniciado por el cliente

	Antecedentes:
		Dado el cliente "app-web" con "post_logout_redirect_uri" registrada "https://app.trucker.co/adios"
		Y el usuario "u-1" con la sesión "s-1"
		Y en "s-1" se emitieron a "app-web" el access token "at-1" y la familia "f-1" con "offline_access", y a "app-otra" la familia "f-2"
		Y un ID token "idt-1" del Identity Provider para "u-1" con "aud" igual a "app-web"

	@FR-098
	Esquema del escenario: Parámetros aceptados por GET y POST
		Cuando el navegador envía por "<método>" una solicitud de cierre de sesión con "id_token_hint=idt-1", "client_id=app-web", "post_logout_redirect_uri=https://app.trucker.co/adios", "state=st-1" y "logout_hint=ana@trucker.co"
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
	Escenario: Sin id_token_hint se pide confirmación (pendiente de OQ-001)
		Cuando llega una solicitud de cierre de sesión con "client_id=app-web" y sin "id_token_hint"
		Entonces se pide al usuario que confirme el cierre
		Y la sesión "s-1" no se cierra hasta que lo confirme

	@FR-101 @BR-022
	Escenario: Se delega el cierre de la sesión (pendiente de OQ-001)
		Cuando el cierre de sesión de "s-1" procede
		Entonces se pide a "authentication" que cierre la sesión "s-1"

	@FR-102 @BR-015
	Escenario: Se revocan todos los tokens de la sesión
		Cuando el cierre de sesión de "s-1" procede
		Entonces "at-1", la familia "f-1" y la familia "f-2" quedan revocados

	@FR-103
	Esquema del escenario: Redirección a la post_logout_redirect_uri registrada
		Cuando el cierre de sesión procede con "<identificación>", "post_logout_redirect_uri=https://app.trucker.co/adios" y "state=st-1"
		Entonces el navegador se redirige a "https://app.trucker.co/adios" con "state=st-1"

		Ejemplos:
			| identificación      |
			| id_token_hint=idt-1 |
			| client_id=app-web   |

	@FR-103
	Escenario: Redirección sin state cuando no venía
		Cuando el cierre de sesión procede con "id_token_hint=idt-1" y "post_logout_redirect_uri=https://app.trucker.co/adios"
		Entonces el navegador se redirige a "https://app.trucker.co/adios" sin "state"

	@FR-104
	Esquema del escenario: Sin redirección se muestra la página de sesión cerrada
		Cuando el cierre de sesión procede con "<parámetros>"
		Entonces el navegador no se redirige
		Y se muestra una página de sesión cerrada

		Ejemplos:
			| parámetros                                                                 |
			| "id_token_hint=idt-1" y "post_logout_redirect_uri=https://evil.example.com" |
			| solo "post_logout_redirect_uri=https://app.trucker.co/adios", confirmado por el usuario |
```

## Reglas de negocio aplicadas

- BR-015: cerrar sesión revoca todos los tokens emitidos en esa sesión, incluidos los de `offline_access`.
- BR-022: la sesión la cierra `authentication`; el servidor de autorización solo orquesta.

## Notas de UX/UI

Este contexto muestra la confirmación de cierre (FR-100), la página de sesión cerrada (FR-104) y la página de error (BR-020). Su forma concreta depende del contrato de OQ-001.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Endpoint de cierre de sesión (GET/POST) | `id_token_hint`, `client_id`, `post_logout_redirect_uri`, `state`, `logout_hint` | RP-Initiated Logout 1.0, sección 2 |
| `id_token_hint` | ID token del Identity Provider; `aud` = `client_id` recibido | FR-099 |
| `post_logout_redirect_uri` | coincidencia exacta con una registrada del cliente | FR-103, FR-104 |

## Fuera del alcance de esta historia

- Avisar del cierre a los demás clientes (Front-Channel y Back-Channel Logout) → [PROP-001](../proposals/PROP-001-front-and-back-channel-logout.md)
- Auditoría de la revocación por cierre de sesión → [US-021](US-021-audit-trail.md)

## Preguntas abiertas

- OQ-001: contrato con `authentication` para confirmar y cerrar la sesión; bloquea FR-100 y FR-101.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el usuario corta el acceso al cerrar sesión.
- [ ] **Estimable** — falta el contrato con `authentication` (OQ-001).
- [x] **Pequeña** — cabe en una iteración.
- [ ] **Comprobable** — FR-100 y FR-101 no se pueden verificar sin OQ-001.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [ ] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (2026-11-24).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
