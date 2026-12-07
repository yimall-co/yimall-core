# US-022 — Fallar cerrado ante dependencias que no responden

| Campo | Valor |
|---|---|
| Estado | `draft` (era `ready`; actualizada el 2026-12-06 con el caso de `consent-and-grants`, pendiente de re-aprobación) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-120, FR-121, BR-027 |
| Depende de | US-001, US-008 |

## Historia

**Como** resource-server
**quiero** que el servidor de autorización nunca emita, revoque ni valide tokens cuando no puede consultar a sus dependencias internas
**para** no aceptar nunca un token cuyo estado real no se pudo comprobar.

## Contexto

Si `client-registry`, `key-management` o `identity-and-accounts` no responden, el servidor falla cerrado (BR-027, respuesta a OQ-012). En el endpoint de token, la revocación, la introspección y userinfo responde 503 `temporarily_unavailable` sin emitir, revocar ni validar nada (FR-120); esto incluye que `key-management` rechace la firma, por ejemplo por no tener clave maestra (sección 13 del SPEC). En el endpoint de autorización redirige con `temporarily_unavailable` si ya validó el cliente y la `redirect_uri`, y muestra la página de error en otro caso (FR-121). Si `consent-and-grants` no responde a la decisión de consentimiento o responde `temporarily_unavailable` (FR-046 de `consent-and-grants`), también se aplica FR-121 (respuesta a OQ-014; sección 13 del SPEC). Si `authentication` o la pantalla de `consent-and-grants` fallan, el usuario no vuelve y la solicitud pendiente expira (FR-119, US-006).

## Criterios de aceptación

```gherkin
# language: es
Característica: Fallo cerrado ante dependencias

	@FR-120 @BR-027
	Esquema del escenario: Endpoints de API con una dependencia caída
		Dado que "<dependencia>" no responde
		Cuando llega una solicitud válida a "<endpoint>"
		Entonces la respuesta tiene código 503 y el error "temporarily_unavailable"
		Y no se emite, revoca ni valida ningún token

		Ejemplos:
			| dependencia           | endpoint                    |
			| client-registry       | el endpoint de token        |
			| key-management        | el endpoint de token        |
			| identity-and-accounts | el endpoint de token        |
			| client-registry       | el endpoint de revocación   |
			| client-registry       | el endpoint de introspección |
			| client-registry       | userinfo                    |
			| identity-and-accounts | userinfo                    |

	@FR-120 @BR-027
	Escenario: key-management rechaza la firma
		Dado que "key-management" rechaza las firmas porque no tiene clave maestra
		Cuando "app-web" canjea un código válido
		Entonces la respuesta tiene código 503 y el error "temporarily_unavailable"
		Y el código no se marca como canjeado ni se emite ningún token

	@FR-121 @BR-027
	Escenario: Dependencia caída después de validar el cliente y la redirect_uri
		Dado que "client-registry" ya confirmó "app-web" y su "redirect_uri" "https://app.yimall.co/callback"
		Y "key-management" no responde al descifrar el request object de la solicitud
		Cuando el servidor procesa la solicitud de autorización con "state=xyz"
		Entonces el navegador se redirige a "https://app.yimall.co/callback" con "error=temporarily_unavailable" y "state=xyz"

	@FR-121 @BR-027
	Esquema del escenario: consent-and-grants no puede responder la decisión de consentimiento
		Dado que "client-registry" ya confirmó "app-web" y su "redirect_uri" "https://app.yimall.co/callback"
		Y el usuario "u-1" quedó autenticado para la solicitud con "state=xyz"
		Cuando "consent-and-grants" <situación> a la decisión de consentimiento
		Entonces el navegador se redirige a "https://app.yimall.co/callback" con "error=temporarily_unavailable" y "state=xyz"
		Y no se emite ningún código

		Ejemplos:
			| situación                               |
			| no responde                             |
			| responde "temporarily_unavailable"      |

	@FR-121 @BR-027
	Escenario: Dependencia caída antes de validar el cliente
		Dado que "client-registry" no responde
		Cuando llega una solicitud de autorización de "app-web"
		Entonces se muestra la página de error
		Y el navegador no se redirige
```

## Reglas de negocio aplicadas

- BR-027: sin una dependencia interna, nunca se emiten, revocan ni validan tokens.

## Notas de UX/UI

En el endpoint de autorización, la página de error de BR-020 cuando no se puede redirigir.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Endpoints de API | 503 `temporarily_unavailable` | FR-120 |
| Endpoint de autorización | redirigir con `temporarily_unavailable` o página de error | FR-121 |
| Decisión de `consent-and-grants` | sin respuesta o error `temporarily_unavailable` | FR-121; FR-046 de `consent-and-grants` |

## Fuera del alcance de esta historia

- `authentication` o la pantalla de `consent-and-grants` que no responden: el usuario no vuelve y la solicitud pendiente expira (FR-119) → [US-006](US-006-login-and-consent-orchestration.md)
- `jwks_uri` del cliente que no responde → OQ-013 ([US-004](US-004-request-objects.md), [US-008](US-008-token-endpoint-client-authentication.md))

## Preguntas abiertas

- Ninguna bloquea esta historia.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — evita aceptar o emitir tokens sin comprobar su estado.
- [x] **Estimable** — las reglas y los valores están definidos en el SPEC.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio tiene valores concretos.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [ ] Aprobada por el usuario o responsable de producto (2026-11-24). Pendiente de re-aprobación por el escenario de `consent-and-grants` (2026-12-06).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
