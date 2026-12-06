# US-013 — Registrar la auditoría y consultarla como administrador

| Campo | Valor |
|---|---|
| Estado | `draft` (aprobada el 2026-11-26 y de nuevo el 2026-12-06; bloqueada por OQ-005 para el evento de decisión de dispositivo de FR-085) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-085, FR-086, FR-087, FR-088, BR-020, BR-022, BR-028, FR-102, BR-033 |
| Depende de | [US-003](US-003-password-login.md) |

## Historia

**Como** administrador
**quiero** consultar un registro de inicios de sesión, fallos, bloqueos y otros eventos de seguridad, filtrado por usuario, tipo y fechas
**para** investigar incidentes de cuentas y medir si el inicio de sesión funciona.

## Contexto

El servicio de autenticación registra un evento de auditoría por cada inicio de sesión exitoso, fallo de credenciales o de factor, bloqueo, inscripción de factor, generación de códigos de respaldo, cambio de contraseña, cierre de sesión (con su causa), decisión de dispositivo (**bloqueada por OQ-005**) y fallo de aviso de seguridad. Cada evento lleva tipo, `sub` si se conoce, `client_id` si hay solicitud, `sid` si hay sesión, causa, IP, navegador e instante, nunca secretos (NFR-007). Los eventos se conservan indefinidamente (BR-020, NFR-010). El administrador, autenticado por `identity-and-accounts`, solo consulta esta auditoría (BR-022): filtros por `sub`, tipo y rango de fechas, orden descendente por instante, páginas de 100 (BR-028). Los errores siguen el formato de la BR-019 de `authorization`: 401 `unauthenticated` si no trae credenciales de administrador válidas, 403 `forbidden` si las credenciales no tienen permiso y 400 `invalid_request` si los filtros están mal formados (FR-088).

El evento de «decisión de dispositivo» depende de la página de verificación ([US-012](US-012-device-verification-page.md)) y está bloqueado por OQ-005 en el SPEC (FR-085); ese tipo se verifica cuando OQ-005 se resuelva y US-012 esté lista. Por eso esta historia sigue en `draft`.

## Criterios de aceptación

```gherkin
# language: es
Característica: Auditoría

	Antecedentes:
		Dado la cuenta activa "u-42" con correo "ana@yimall.co"
		Y el cliente "app-web"

	@FR-085
	Esquema del escenario: Se registra un evento por cada hecho auditable
		Cuando ocurre <hecho>
		Entonces se registra un evento de auditoría de ese tipo

		Ejemplos:
			| hecho                                                  |
			| un inicio de sesión exitoso de "u-42"                  |
			| un fallo de contraseña para "ana@yimall.co"            |
			| un fallo de código TOTP de "u-42"                      |
			| el bloqueo del par ("ana@yimall.co", "203.0.113.5")    |
			| la inscripción de un factor TOTP de "u-42"             |
			| la generación de los códigos de respaldo de "u-42"     |
			| el cambio de contraseña de "u-42"                      |
			| el cierre de la sesión "s-1" con la causa "expiración" |
			| un fallo de envío de un aviso de seguridad a "u-42"    |

	@FR-086
	Escenario: Contenido del evento sin secretos
		Dado una solicitud pendiente de "app-web" desde la IP "203.0.113.5"
		Cuando "u-42" inicia sesión con la contraseña "Camion#2026" y el TOTP "492039" en la sesión "s-1"
		Entonces el evento registrado contiene tipo, "sub=u-42", "client_id=app-web", "sid=s-1", IP "203.0.113.5", navegador e instante
		Y no contiene "Camion#2026", "492039", el secreto TOTP ni el valor de la cookie

	@FR-087 @BR-022 @BR-028
	Escenario: Consulta filtrada, ordenada y paginada
		Dado hay 250 eventos de "u-42" de tipo "fallo de credenciales" entre el 2026-11-01 y el 2026-11-25
		Cuando el administrador consulta con "sub=u-42", tipo "fallo de credenciales" y rango del 2026-11-01 al 2026-11-30
		Entonces recibe una primera página de 100 eventos ordenados del más reciente al más antiguo
		Y puede pedir la segunda página de 100 y la tercera de 50

	@FR-088 @BR-022
	Esquema del escenario: Consulta rechazada por credenciales o filtros
		Cuando se consulta la auditoría <situación>
		Entonces se responde <código> con el error "<error>"

		Ejemplos:
			| situación                                                         | código | error            |
			| sin credenciales                                                  | 401    | unauthenticated  |
			| con credenciales de administrador expiradas                       | 401    | unauthenticated  |
			| con credenciales válidas sin permiso de consultar la auditoría    | 403    | forbidden        |
			| con credenciales de administrador y un rango de fechas mal formado | 400    | invalid_request  |
			| con credenciales de administrador y un tipo de evento inexistente | 400    | invalid_request  |

	@FR-102 @BR-033
	Escenario: Administrador autenticado sin mfa
		Dado un access token válido con "acr=pwd" de una cuenta administradora activa
		Cuando consulta la auditoría
		Entonces se responde 401 con el error "insufficient_user_authentication"
		Y la cabecera "WWW-Authenticate" contiene "insufficient_user_authentication" y 'acr_values="mfa"'
		Y no se devuelve ningún evento

	@FR-085
	Escenario: Rechazo de términos auditado
		Cuando "u-42" rechaza una versión nueva de los términos
		Entonces se registra un evento de auditoría de rechazo de términos
```

## Reglas de negocio aplicadas

- BR-020: los eventos de auditoría (con IP y navegador) se conservan indefinidamente.
- BR-022: el administrador solo consulta la auditoría; se autentica por `identity-and-accounts`.
- BR-028: filtros `sub`, tipo y rango de fechas; orden descendente; páginas de 100.
- BR-033: el administrador necesita `mfa`; si le falta, se responde según RFC 9470.

## Notas de UX/UI

N/A — consulta para el administrador sin pantalla definida en el SPEC.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Evento de auditoría | tipo e instante obligatorios; `sub`, `client_id`, `sid`, causa, IP, navegador | Inmutable, indefinido |
| Consulta | `sub`, tipo, rango de fechas; páginas de 100; orden descendente | — |
| Errores | 401 `unauthenticated` (sin credenciales de administrador válidas), 401 `insufficient_user_authentication` (administrador sin `mfa`), 403 `forbidden` (sin permiso), 400 `invalid_request` (filtros mal formados) | BR-019 de `authorization` |

## Fuera del alcance de esta historia

- Inmutabilidad y conservación indefinida (NFR-010) y ausencia de secretos en logs (NFR-007) → [US-015](US-015-quality-and-non-functional.md)
- Consultar o cerrar sesiones y desbloquear usuarios → propuestas de `identity-and-accounts` ([PROP-001](../../identity-and-accounts/proposals/PROP-001-admin-query-user-sessions.md), [PROP-002](../../identity-and-accounts/proposals/PROP-002-admin-close-user-sessions.md), [PROP-003](../../identity-and-accounts/proposals/PROP-003-admin-unlock-user.md))
- Autenticar al administrador → contexto `identity-and-accounts`

## Preguntas abiertas

- OQ-005: cómo especifica `authorization` el flujo de dispositivo. Bloquea solo el evento de decisión de dispositivo de FR-085; el resto de eventos y la consulta no dependen de ella.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el administrador investiga incidentes y mide objetivos.
- [x] **Estimable** — eventos, filtros y paginación definidos.
- [x] **Pequeña** — cabe en una iteración.
- [ ] **Comprobable** — el evento de decisión de dispositivo de FR-085 no se puede verificar hasta resolver OQ-005.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [ ] Ninguna pregunta abierta bloquea esta historia (OQ-005 bloquea el evento de decisión de dispositivo de FR-085).
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (división MVP aprobada el 2026-11-26; historia re-aprobada el 2026-12-06). Sigue en `draft` por OQ-005.

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
