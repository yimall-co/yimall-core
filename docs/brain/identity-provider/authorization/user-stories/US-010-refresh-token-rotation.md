# US-010 — Refrescar tokens con rotación y detección de reuso

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-063, FR-064, FR-065, FR-066, FR-067, FR-068, FR-069, BR-006, BR-029 |
| Depende de | US-008, US-009 |

## Historia

**Como** cliente
**quiero** obtener un access token nuevo con mi refresh token, recibiendo cada vez un refresh token nuevo
**para** seguir operando sin devolver al usuario al navegador, y que un refresh token robado quede inútil en cuanto se detecte.

## Contexto

Cada uso de un refresh token vigente entrega uno nuevo de la misma familia e invalida el presentado (rotación, BR-006). Presentar un refresh token ya rotado se considera reuso: se revoca la familia entera y sus access tokens (FR-064). La familia vive como máximo 30 días desde su creación y rotar no extiende esa fecha (FR-065, FR-068). El refresh puede reducir los scopes, nunca ampliarlos (FR-066). Si se concedió `openid`, la respuesta incluye un ID token nuevo con el mismo `sub`, `auth_time`, `acr` y `amr` que el original y sin `nonce` (FR-069, BR-029).

## Criterios de aceptación

```gherkin
# language: es
Característica: Rotación de refresh tokens

	Antecedentes:
		Dado el cliente "app-web" autenticado correctamente en el endpoint de token
		Y la familia "f-1" de "app-web" creada el 2026-11-01 a las 10:00, que expira el 2026-12-01 a las 10:00
		Y "f-1" tiene concedidos "openid profile offline_access", "sub" igual a "u-1", "auth_time" igual a 1793527200 y ACR "mfa"
		Y "rt-1" es un refresh token rotado de "f-1" y "rt-2" es su refresh token vigente

	@FR-063 @BR-006
	Escenario: Refresh válido rota el token
		Cuando "app-web" usa "rt-2" el 2026-11-10
		Entonces la respuesta tiene código 200 con un access token nuevo y el refresh token "rt-3" de "f-1"
		Y "rt-2" queda rotado y ya no es vigente

	@FR-064 @BR-006
	Escenario: Reuso de un refresh token rotado revoca la familia
		Dado que el access token "at-2" se emitió con "f-1"
		Cuando se presenta "rt-1"
		Entonces la respuesta tiene código 400 y el error "invalid_grant"
		Y la familia "f-1" queda revocada, incluido "rt-2"
		Y "at-2" queda revocado

	@FR-063 @FR-064
	Escenario: Dos refresh simultáneos con el mismo token
		Cuando llegan a la vez dos solicitudes de refresh con "rt-2"
		Entonces solo una rota el token
		Y la otra recibe "invalid_grant", se trata como reuso y revoca "f-1"

	@FR-065 @BR-006
	Esquema del escenario: Refresh token no utilizable
		Dado que "<situación>"
		Cuando "app-web" presenta el refresh token
		Entonces la respuesta tiene código 400 y el error "invalid_grant"

		Ejemplos:
			| situación                                                   |
			| el refresh token "rt-inexistente" no existe                 |
			| la familia "f-1" fue revocada y se presenta "rt-2"          |
			| "rt-2" se emitió para "app-otra"                            |
			| es el 2026-12-01 a las 10:00 y se presenta "rt-2"           |

	@FR-066
	Escenario: Refresh que reduce los scopes
		Cuando "app-web" usa "rt-2" con "scope=openid"
		Entonces el access token nuevo tiene el scope "openid"

	@FR-066
	Escenario: Refresh que amplía los scopes
		Cuando "app-web" usa "rt-2" con "scope=openid email"
		Entonces la respuesta tiene código 400 y el error "invalid_scope"

	@FR-067
	Escenario: Refresh sin scope conserva los de la familia
		Cuando "app-web" usa "rt-2" sin "scope"
		Entonces el access token nuevo tiene los scopes "openid profile offline_access"

	@FR-068 @BR-006
	Escenario: Rotar no extiende la familia
		Cuando "app-web" usa "rt-2" el 2026-11-29 y recibe "rt-3"
		Entonces la familia "f-1" sigue expirando el 2026-12-01 a las 10:00

	@FR-069 @BR-029
	Escenario: ID token nuevo en el refresh con openid
		Dado que el ID token original de "f-1" tenía "nonce" igual a "n-1" y "amr" igual a ["pwd","otp","mfa"]
		Cuando "app-web" usa "rt-2"
		Entonces la respuesta incluye un "id_token" con "sub" igual a "u-1", "auth_time" igual a 1793527200, "acr" igual a "mfa" y "amr" igual a ["pwd","otp","mfa"]
		Y el ID token no incluye "nonce"
```

## Reglas de negocio aplicadas

- BR-006: refresh token opaco guardado como hash, rotación en cada uso, revocación de la familia ante un reuso y vida máxima de 30 días sin extenderse.
- BR-029: el `amr` lo da `authentication` y el refresh lo conserva en el ID token nuevo.

## Notas de UX/UI

N/A — es una API.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| `grant_type` | `refresh_token` | |
| `refresh_token` | vigente, del mismo cliente, familia activa y no expirada | FR-063 a FR-065 |
| `scope` | opcional; subconjunto de los de la familia | FR-066, FR-067 |
| Familia | `expira` = `creada` + 30 días | Sección 12 del SPEC |

## Fuera del alcance de esta historia

- `resource` en el refresh → [US-003](US-003-scopes-and-resource-indicators.md)
- Revocación de la familia por el cliente → [US-014](US-014-token-revocation.md)
- Auditoría del reuso → [US-021](US-021-audit-trail.md)

## Preguntas abiertas

- Ninguna.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el cliente mantiene el acceso y el robo de un refresh token se contiene.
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
