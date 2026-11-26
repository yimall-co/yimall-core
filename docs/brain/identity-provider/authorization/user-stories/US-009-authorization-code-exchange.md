# US-009 — Canjear el código de autorización

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-055, FR-056, FR-057, FR-058, FR-059, FR-060, FR-061, FR-062, BR-002, BR-003, BR-004, BR-006, BR-007, BR-010 |
| Depende de | US-007, US-008 |

## Historia

**Como** cliente
**quiero** canjear mi código de autorización, con mi `code_verifier`, por un access token, un ID token y, si corresponde, un refresh token
**para** llamar al resource-server en nombre del usuario.

## Contexto

El canje se hace con `grant_type=authorization_code` tras autenticar al cliente (US-008). El código debe existir, no haber expirado (60 s, BR-003), ser del mismo cliente y venir con la misma `redirect_uri`; el `code_verifier` debe corresponder al `code_challenge` con `S256` (BR-002). Un segundo canje del mismo código indica un posible robo: se rechaza y se revoca todo lo emitido con él (FR-059). La respuesta lleva un access token de 900 segundos (BR-004), un ID token si se concedió `openid` y un refresh token si se cumplen las condiciones de BR-007. El contenido de los tokens está en US-012.

## Criterios de aceptación

```gherkin
# language: es
Característica: Canje del código de autorización

	Antecedentes:
		Dado el cliente "app-web" con los grants "authorization_code" y "refresh_token", autenticado correctamente
		Y un código "c-1" emitido hace 10 segundos para "app-web" con "redirect_uri" igual a "https://app.trucker.co/callback"
		Y el "code_challenge" de "c-1" es "8hFoZPrjPio9SeMZdLs5uaD-HGjxR_1WL7rzdj6FILs" (S256 de "nE4ZrOtL3Tqk7Wb9xP2mVhJ8sYcA6uD1fG5iK0wQzRe")
		Y "c-1" tiene concedidos "openid profile offline_access"

	@FR-060 @FR-061 @FR-062 @BR-004
	Escenario: Canje válido
		Cuando "app-web" canjea "c-1" con la misma "redirect_uri" y "code_verifier=nE4ZrOtL3Tqk7Wb9xP2mVhJ8sYcA6uD1fG5iK0wQzRe"
		Entonces la respuesta tiene código 200
		Y incluye "access_token", "token_type" igual a "Bearer", "expires_in" igual a 900 y "scope" igual a "openid profile offline_access"
		Y incluye "id_token"
		Y incluye "refresh_token" de una familia nueva
		Y "c-1" queda marcado como canjeado

	@FR-055 @BR-003
	Esquema del escenario: Código no válido
		Cuando "<cliente>" canjea "<código>" con datos por lo demás correctos
		Entonces la respuesta tiene código 400 y el error "invalid_grant"

		Ejemplos:
			| cliente  | código                                    |
			| app-web  | "c-inexistente"                           |
			| app-web  | "c-1" a los 60 segundos de su emisión     |
			| app-otra | "c-1"                                     |

	@FR-056
	Escenario: redirect_uri distinta de la autorización
		Cuando "app-web" canjea "c-1" con "redirect_uri" igual a "https://app.trucker.co/otra"
		Entonces la respuesta tiene código 400 y el error "invalid_grant"

	@FR-057 @BR-002
	Esquema del escenario: code_verifier ausente o con formato inválido
		Cuando "app-web" canjea "c-1" con "<code_verifier>"
		Entonces la respuesta tiene código 400 y el error "invalid_request"

		Ejemplos:
			| code_verifier                                   |
			| sin code_verifier                               |
			| un code_verifier de 42 caracteres               |
			| un code_verifier de 129 caracteres              |
			| un code_verifier de 43 caracteres con "+"       |

	@FR-058 @BR-002
	Escenario: code_verifier que no corresponde al code_challenge
		Cuando "app-web" canjea "c-1" con un "code_verifier" válido de 43 caracteres distinto del original
		Entonces la respuesta tiene código 400 y el error "invalid_grant"

	@FR-059 @BR-003
	Escenario: Reuso de un código ya canjeado
		Dado que "app-web" ya canjeó "c-1" y recibió el access token "at-1", un ID token y la familia "f-1"
		Cuando se canjea "c-1" otra vez
		Entonces la respuesta tiene código 400 y el error "invalid_grant"
		Y "at-1", el ID token y la familia "f-1" quedan revocados

	@FR-059
	Escenario: Dos canjes simultáneos del mismo código
		Cuando llegan a la vez dos canjes válidos de "c-1"
		Entonces solo uno obtiene tokens
		Y el otro recibe "invalid_grant" y se trata como reuso

	@FR-061
	Escenario: Sin openid no hay ID token
		Dado un código "c-2" de "app-web" con los scopes concedidos "profile"
		Cuando "app-web" canjea "c-2" correctamente
		Entonces la respuesta no incluye "id_token"

	@FR-062 @BR-007 @BR-010
	Esquema del escenario: Solo se emite refresh token si se cumplen las condiciones
		Dado un código de "<cliente>" con los scopes concedidos "<scopes>"
		Cuando el cliente lo canjea correctamente
		Entonces la respuesta "<resultado>" "refresh_token"

		Ejemplos:
			| cliente                              | scopes                         | resultado  |
			| app-web (con grant refresh_token)    | openid profile offline_access  | incluye    |
			| app-web (con grant refresh_token)    | openid profile                 | no incluye |
			| app-lite (sin grant refresh_token)   | openid offline_access          | no incluye |
```

## Reglas de negocio aplicadas

- BR-002: PKCE con `S256` obligatorio.
- BR-003: el código es de un solo uso y vive 60 segundos; el reuso revoca lo emitido.
- BR-004: el access token vive 15 minutos (`expires_in` 900).
- BR-006: el refresh token es opaco y pertenece a una familia.
- BR-007: refresh token solo con el grant `refresh_token` registrado y `offline_access` consentido.
- BR-010: `offline_access` es un scope base.

## Notas de UX/UI

N/A — es una API.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| `grant_type` | `authorization_code` | |
| `code` | existente, vigente, del mismo cliente, no canjeado | FR-055, FR-059 |
| `redirect_uri` | idéntica a la de la autorización | FR-056 |
| `code_verifier` | 43–128 caracteres de `[A-Z] [a-z] [0-9] - . _ ~` | FR-057, FR-058 |
| Respuesta 200 | `access_token`, `token_type`, `expires_in`, `scope`, `id_token` (si `openid`), `refresh_token` (si BR-007) | FR-060 a FR-062 |

## Fuera del alcance de esta historia

- `resource` en el canje → [US-003](US-003-scopes-and-resource-indicators.md)
- Contenido y firma de los tokens → [US-012](US-012-token-contents-and-signing.md)
- Uso del refresh token → [US-010](US-010-refresh-token-rotation.md)
- Auditoría del reuso y del fallo de PKCE → [US-021](US-021-audit-trail.md)

## Preguntas abiertas

- Ninguna.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el cliente obtiene los tokens para operar.
- [x] **Estimable** — las reglas y los valores están definidos en el SPEC.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio tiene valores concretos.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (2026-11-24).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
