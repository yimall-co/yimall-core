# US-012 — Confirmar un dispositivo en la página de verificación

| Campo | Valor |
|---|---|
| Estado | `draft` (bloqueada por OQ-005) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-077, FR-078, FR-079, FR-080, FR-081, FR-082, FR-083, FR-084, BR-018 |
| Depende de | [US-002](US-002-account-resolution-sso-and-prompt.md), [US-003](US-003-password-login.md), [US-004](US-004-second-factor.md), [US-005](US-005-factor-enrollment-during-login.md), [US-006](US-006-session-lifecycle.md) |

## Historia

**Como** usuario final que usa un dispositivo sin navegador cómodo (TV, CLI)
**quiero** escribir en mi navegador el código que muestra el dispositivo, iniciar sesión y confirmar o rechazar el acceso viendo qué aplicación lo pide
**para** conectar ese dispositivo a mi cuenta sin teclear mi contraseña en él y sin caer en un engaño para autorizar un dispositivo ajeno.

## Contexto

En el flujo RFC 8628, `authorization` emite el `device_code` y el `user_code` y atiende el resto del flujo; este contexto solo atiende la página `verification_uri` (BR-018). El usuario introduce el `user_code` (prellenado si llega en `verification_uri_complete`), se autentica con las reglas de las secciones 10.2 a 10.6 y ve el nombre del cliente y los scopes pedidos con «rechazar» destacado (mitigación de RFC 10027). 5 `user_code` inválidos en 5 minutos desde una IP bloquean esa IP 300 segundos en esta página.

Toda la sección 10.12 del SPEC está **bloqueada por OQ-005**: `authorization` todavía no especifica su parte del flujo (formato y vida del `user_code`, cómo se lee y se registra la solicitud de dispositivo, si pasa por `consent-and-grants`). Por eso la historia sigue en borrador; los escenarios describen el comportamiento acordado y se revisarán al resolver OQ-005.

## Criterios de aceptación

```gherkin
# language: es
Característica: Verificación de dispositivo

	Antecedentes:
		Dado la cuenta activa "u-42" con correo "ana@trucker.co"
		Y "authorization" tiene una solicitud de dispositivo vigente con "user_code" "WDJB-MJHT" del cliente "TV Trucker" con scopes "openid profile"

	@FR-077
	Esquema del escenario: Campo para el user_code
		Cuando el usuario abre <dirección>
		Entonces se muestra un campo para el "user_code" <estado>

		Ejemplos:
			| dirección                                          | estado                    |
			| la "verification_uri"                              | vacío                     |
			| la "verification_uri_complete" con "WDJB-MJHT"     | prellenado con "WDJB-MJHT" |

	@FR-078 @BR-018
	Escenario: Se pide a authorization la solicitud del código
		Cuando el usuario envía el "user_code" "WDJB-MJHT"
		Entonces se pide a "authorization" la solicitud de dispositivo de "WDJB-MJHT"

	@FR-079
	Esquema del escenario: Código inexistente o expirado
		Dado <situación>
		Cuando el usuario envía el "user_code" "<código>"
		Entonces se muestra un mensaje de código inválido

		Ejemplos:
			| situación                                     | código    |
			| no existe ninguna solicitud con "ZZZZ-ZZZZ"   | ZZZZ-ZZZZ |
			| la solicitud de "WDJB-MJHT" expiró            | WDJB-MJHT |

	@FR-080 @BR-018
	Escenario: Cinco códigos inválidos en 5 minutos bloquean la IP
		Dado desde la IP "203.0.113.5" se enviaron 4 "user_code" inválidos entre las 10:00 y las 10:03 UTC
		Cuando a las 10:04 UTC se envía otro "user_code" inválido desde "203.0.113.5"
		Entonces la IP "203.0.113.5" queda bloqueada en la verificación de dispositivo hasta las 10:09 UTC

	@FR-081 @BR-018
	Escenario: Código válido lleva a la autenticación
		Dado el navegador no tiene sesión de "u-42"
		Cuando el usuario envía el "user_code" "WDJB-MJHT"
		Entonces se autentica al usuario con las reglas de inicio de sesión, segundo factor, inscripción y sesión

	@FR-082 @BR-018
	Escenario: Confirmación con el cliente y los scopes
		Cuando "u-42" queda autenticado para el dispositivo de "WDJB-MJHT"
		Entonces se muestran el nombre "TV Trucker" y los scopes "openid profile"
		Y la opción «rechazar» aparece destacada

	@FR-083
	Escenario: El usuario confirma el dispositivo
		Dado "u-42" quedó autenticado en la sesión "s-1" con "acr=pwd"
		Cuando el usuario confirma el dispositivo
		Entonces se registran en la solicitud de dispositivo "sub=u-42", "auth_time", "acr=pwd", "amr=[\"pwd\"]" y "sid=s-1"
		Y se indica al usuario que puede volver a su dispositivo

	@FR-084
	Escenario: El usuario rechaza el dispositivo
		Cuando el usuario rechaza el dispositivo
		Entonces se registra el rechazo en la solicitud de dispositivo
```

## Reglas de negocio aplicadas

- BR-018: este contexto solo atiende la página de verificación; confirmación con nombre del cliente y scopes, «rechazar» destacado; 5 `user_code` inválidos en 5 minutos por IP bloquean esa IP 300 segundos.

## Notas de UX/UI

Pantalla «Verificación de dispositivo» (sección 9 del SPEC): campo `user_code` → inicio de sesión → confirmación con nombre del cliente y scopes, con «rechazar» destacado → «puedes volver a tu dispositivo».

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| `user_code` | formato y vida: OQ-005 | Lo emite `authorization` |
| Solicitud de dispositivo | lectura y registro de la decisión | Contrato: OQ-005 |
| Intentos de `user_code` | IP, fallos, ventana, bloqueado hasta; 5 en 5 min → 300 s | Sección 12 del SPEC |
| Decisión registrada | `sub`, `auth_time`, `acr`, `amr`, `sid` \| rechazo | — |

## Fuera del alcance de esta historia

- `device_authorization_endpoint`, emisión del `user_code` y grant `device_code` → contexto `authorization`
- `authorization` no responde al leer la solicitud de dispositivo (FR-090) → [US-014](US-014-fail-closed-dependencies.md)
- Inicio de sesión entre dispositivos por QR y CIBA → [PROP-004](../proposals/PROP-004-ciba-and-qr-cross-device-login.md)

## Preguntas abiertas

- OQ-005: cómo especifica `authorization` el flujo de dispositivo RFC 8628 (`device_authorization_endpoint`, formato y vida del `user_code`, intervalo de sondeo, grant `device_code`, si pasa por `consent-and-grants`). Bloquea FR-077 a FR-084.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el usuario conecta dispositivos sin teclear su contraseña en ellos.
- [ ] **Estimable** — falta la parte de `authorization` del flujo (OQ-005).
- [x] **Pequeña** — cabe en una iteración.
- [ ] **Comprobable** — FR-077 a FR-084 no se pueden verificar sin OQ-005.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [ ] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (división MVP aprobada el 2026-11-26).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
