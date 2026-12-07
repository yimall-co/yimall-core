# US-007 — Emitir el código de autorización

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-043, FR-044, FR-045, BR-003, BR-029 |
| Depende de | US-006 (resultado del inicio de sesión y del consentimiento) |

## Historia

**Como** cliente
**quiero** recibir en mi `redirect_uri` un código de autorización de un solo uso y vida corta, junto con mi `state`
**para** canjearlo por tokens con la seguridad de que, si alguien lo intercepta, le sirve durante muy poco tiempo.

## Contexto

Cuando el usuario queda autenticado y consiente (US-006), el servidor emite el código y redirige con `code` y `state` (FR-043). El código guarda todo lo necesario para el canje y para los tokens, incluidos el `amr` que da `authentication` y la sesión (`sid`) (FR-044, BR-029; sección 12 del SPEC). Vive 60 segundos y es de un solo uso (BR-003). El canje y el reuso están en US-009.

## Criterios de aceptación

```gherkin
# language: es
Característica: Emisión del código de autorización

	Antecedentes:
		Dado una solicitud pendiente de "app-web" con "redirect_uri" igual a "https://app.yimall.co/callback"
		Y el usuario "u-1" quedó autenticado y consintió "openid profile"

	@FR-043
	Escenario: Redirección con code y state
		Dado que la solicitud traía "state=xyz"
		Cuando el servidor de autorización emite el código
		Entonces el navegador se redirige a "https://app.yimall.co/callback" con "code" y "state=xyz"

	@FR-043
	Escenario: Redirección sin state cuando la solicitud no lo traía
		Dado que la solicitud no traía "state"
		Cuando el servidor de autorización emite el código
		Entonces el navegador se redirige a "https://app.yimall.co/callback" solo con "code"

	@FR-044 @BR-029
	Escenario: El código queda asociado a los datos del canje
		Dado que la solicitud traía "nonce=n-1", "resource=https://api.yimall.co" y "claims" con "email" para el ID token
		Y "authentication" devolvió "auth_time" igual a 1795000000, ACR "mfa", "amr" igual a ["pwd","otp","mfa"] y "sid" igual a "s-1"
		Cuando el servidor de autorización emite el código
		Entonces el código queda asociado a "app-web", "https://app.yimall.co/callback", el "code_challenge" de la solicitud, los scopes "openid profile", "https://api.yimall.co", "nonce=n-1", los claims pedidos, "sub" igual a "u-1", "auth_time" igual a 1795000000, ACR "mfa", "amr" igual a ["pwd","otp","mfa"] y la sesión "s-1"

	@FR-045 @BR-003
	Esquema del escenario: El código expira a los 60 segundos
		Dado un código emitido para "app-web"
		Cuando han pasado <segundos> segundos desde su emisión
		Entonces el servidor de autorización lo trata como "<estado>"

		Ejemplos:
			| segundos | estado    |
			| 59       | vigente   |
			| 60       | expirado  |
			| 120      | expirado  |
```

## Reglas de negocio aplicadas

- BR-003: un código es de un solo uso y vive 60 segundos.
- BR-029: los valores de `amr` los da `authentication`: `["pwd"]` o `["pwd","otp","mfa"]`.

## Notas de UX/UI

N/A — es una redirección del navegador.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Redirección | `redirect_uri` con `code` y, si venía, `state` en la query | RFC 6749, sección 4.1.2 |
| Código | aleatorio, ≥ 128 bits de entropía | NFR-007, verificado en US-023 |
| Asociaciones del código | cliente, `redirect_uri`, `code_challenge`, scopes, resource-servers, `nonce`, claims, `sub`, `auth_time`, ACR, `amr`, sesión (`sid`) | FR-044 (verificación por inspección) |

## Fuera del alcance de esta historia

- Canje y reuso del código → [US-009](US-009-authorization-code-exchange.md)
- Inicio de sesión y consentimiento → [US-006](US-006-login-and-consent-orchestration.md)

## Preguntas abiertas

- Ninguna bloquea esta historia. Las pruebas de extremo a extremo requieren el flujo de US-006; el contrato con `consent-and-grants` está acordado (OQ-014 y OQ-017 respondidas el 2026-12-06).

## Verificación INVEST

- [x] **Independiente** — su dependencia está listada.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el cliente obtiene un código seguro para canjear.
- [x] **Estimable** — las reglas y los valores están definidos en el SPEC.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio tiene valores concretos.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (aprobada el 2026-11-24; re-aprobada el 2026-11-26 tras v0.5.0).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
