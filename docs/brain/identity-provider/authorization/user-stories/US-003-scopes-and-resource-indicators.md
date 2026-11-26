# US-003 — Recortar scopes y resolver Resource Indicators

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-017, FR-018, FR-019, FR-020, FR-021, FR-022, FR-023, BR-009, BR-011 |
| Depende de | US-001; los escenarios del endpoint de token se verifican junto con US-009, US-010 y US-011 |

## Historia

**Como** cliente
**quiero** que el servidor de autorización recorte los scopes que no tengo registrados y dirija el access token al resource-server que indico
**para** obtener solo los permisos que me corresponden y un token que el resource-server correcto acepte.

## Contexto

Los scopes pedidos que el cliente no tiene registrados se recortan en lugar de rechazar la solicitud; sin `scope` se usan todos los registrados; si no queda ninguno se responde `invalid_scope` (BR-009). El catálogo de resource-servers está en la configuración, con exactamente uno predeterminado (BR-011). `resource` (RFC 8707) puede aparecer en la autorización y en el endpoint de token; en el token solo puede reducir los recursos de la autorización original, nunca ampliarlos.

## Criterios de aceptación

```gherkin
# language: es
Característica: Scopes y Resource Indicators

	Antecedentes:
		Dado el cliente "app-web" con los scopes registrados "openid profile"
		Y el catálogo de resource-servers:
			| URI                         | client_id  | predeterminado |
			| https://api.trucker.co      | rs-api     | sí             |
			| https://billing.trucker.co  | rs-billing | no             |

	@FR-017 @BR-009
	Escenario: Los scopes no registrados se recortan sin error
		Cuando "app-web" pide la autorización con "scope=openid profile email"
		Entonces la solicitud considera los scopes "openid profile"
		Y no se redirige con error

	@FR-018 @BR-009
	Escenario: Sin scope se usan todos los scopes registrados
		Cuando "app-web" pide la autorización sin "scope"
		Entonces la solicitud considera los scopes "openid profile"

	@FR-019 @BR-009
	Escenario: Si el recorte deja la lista vacía se responde invalid_scope
		Cuando "app-web" pide la autorización con "scope=email offline_access"
		Entonces el navegador se redirige con "error=invalid_scope"

	@FR-020 @BR-011
	Esquema del escenario: resource inválido en el endpoint de autorización
		Cuando "app-web" pide la autorización con "resource" igual a "<resource>"
		Entonces el navegador se redirige con "error=invalid_target"

		Ejemplos:
			| resource                          |
			| /api                              |
			| https://api.trucker.co#seccion    |
			| https://otro.example.com          |

	@FR-020 @BR-011
	Escenario: resource fuera del catálogo en el endpoint de token
		Dado el cliente confidencial "svc-sync" con el grant "client_credentials"
		Cuando "svc-sync" pide un token con "resource=https://otro.example.com"
		Entonces la respuesta tiene código 400 y el error "invalid_target"

	@FR-021 @BR-011
	Escenario: Sin resource se usa el resource-server predeterminado en la autorización
		Cuando "app-web" pide la autorización sin "resource"
		Entonces la solicitud pendiente queda dirigida a "https://api.trucker.co"

	@FR-021 @BR-011
	Escenario: Sin resource se usa el predeterminado en client_credentials
		Dado el cliente confidencial "svc-sync" con el grant "client_credentials"
		Cuando "svc-sync" pide un token sin "resource"
		Entonces el "aud" del access token contiene "https://api.trucker.co"

	@FR-022
	Esquema del escenario: El endpoint de token no amplía los recursos
		Dado una autorización de "app-web" con "resource=https://api.trucker.co"
		Cuando "app-web" pide un token por "<grant_type>" con "resource=https://billing.trucker.co"
		Entonces la respuesta tiene código 400 y el error "invalid_target"

		Ejemplos:
			| grant_type         |
			| authorization_code |
			| refresh_token      |

	@FR-023
	Esquema del escenario: El endpoint de token reduce los recursos
		Dado una autorización de "app-web" con "resource=https://api.trucker.co" y "resource=https://billing.trucker.co"
		Cuando "app-web" pide un token por "<grant_type>" con "resource=https://billing.trucker.co"
		Entonces el "aud" del access token contiene "https://billing.trucker.co"
		Y el "aud" del access token no contiene "https://api.trucker.co"

		Ejemplos:
			| grant_type         |
			| authorization_code |
			| refresh_token      |
```

## Reglas de negocio aplicadas

- BR-009: recorte de scopes, valor por defecto y `invalid_scope` si queda vacío.
- BR-011: catálogo de resource-servers en la configuración, con un predeterminado.

## Notas de UX/UI

N/A — no hay pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| `scope` | lista separada por espacios | Recorte contra los scopes registrados del cliente |
| `resource` | URI absoluta, sin fragmento, en el catálogo; puede repetirse | RFC 8707 |
| Error en autorización | redirigir con `invalid_scope` / `invalid_target` | FR-019, FR-020 |
| Error en token | código 400 con `invalid_target` | FR-020, FR-022 |

## Fuera del alcance de esta historia

- Scopes concedidos tras el consentimiento → [US-006](US-006-login-and-consent-orchestration.md)
- Scopes en el refresh → [US-010](US-010-refresh-token-rotation.md)
- `aud` del access token con el issuer → [US-012](US-012-token-contents-and-signing.md)

## Preguntas abiertas

- Ninguna.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el cliente recibe solo sus permisos y tokens dirigidos al servicio correcto.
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
