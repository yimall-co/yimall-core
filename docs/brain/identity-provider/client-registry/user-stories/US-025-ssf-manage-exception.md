# US-025 — Permitir `ssf.manage` y `client_credentials` a clientes confidenciales para gestionar señales de seguridad

| Campo | Valor |
|---|---|
| Estado | `ready` (OQ-035 respondida el 2026-12-08; pendiente de aprobación del usuario) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-100, FR-101, FR-107, FR-021, FR-037, BR-002, BR-003, BR-021 |
| Depende de | [US-001](US-001-open-registration.md), [US-002](US-002-grant-and-response-types.md), [US-005](US-005-scope-trimming.md), [US-012](US-012-update-client-registration.md) |

## Historia

**Como** integrador de un cliente confidencial
**quiero** registrar el scope `ssf.manage` y el grant type `client_credentials` para usarlo solo con ese scope, aunque mi cliente sea `tercero` o se haya registrado sin initial access token
**para** gestionar el stream con el que `audit-and-security` me avisa de sesiones revocadas, cambios de credencial y cambios de cuenta de mis usuarios.

## Contexto

`audit-and-security` emite señales de seguridad a los clientes confidenciales activos, `propio` o `tercero`, que gestionan su stream con un access token obtenido con `client_credentials` y el scope `ssf.manage` ([SPEC de audit-and-security](../../audit-and-security/SPEC.md) v0.2.0, BR-012, BR-013 y BR-020). Sin una excepción, el registro lo impide: el nivel tercero solo permite scopes base (BR-021), un cliente de registro abierto no puede usar `client_credentials` (BR-002) y `client_credentials` solo se admite con initial access token (BR-003).

La excepción (Usuario, 2026-12-07): `ssf.manage` forma parte del catálogo y ambos niveles lo permiten a un cliente confidencial (FR-100); un cliente confidencial registrado sin initial access token puede registrar `client_credentials` solo si su scope registrado es exactamente `ssf.manage` (FR-101), y el registro abierto deja de rechazar `client_credentials` en ese caso (FR-021). Un cliente público (`none`) sigue sin poder usar `client_credentials` (FR-022). La restricción la garantizan los dos contextos (respuesta a OQ-035, Usuario, 2026-12-08): el registro la aplica al aceptar los metadatos y `authorization` la comprueba de nuevo en el endpoint de token con 400 `invalid_scope` (FR-145 de ese contexto); para ello el registro informa el origen del registro en la consulta interna (FR-107).

## Criterios de aceptación

```gherkin
# language: es
Característica: Excepción de ssf.manage

	@FR-100 @FR-037 @BR-021
	Esquema del escenario: Un cliente confidencial registra ssf.manage sea cual sea su nivel
		Dado un cliente confidencial con método "client_secret_basic" y nivel de confianza "<nivel>"
		Cuando <operación> pide los scopes "openid ssf.manage"
		Entonces el campo "scope" de la respuesta contiene "openid ssf.manage"

		Ejemplos:
			| nivel   | operación                          |
			| tercero | un registro abierto                |
			| tercero | una actualización de su registro   |
			| propio  | una actualización de su registro   |

	@FR-101 @FR-021 @BR-002 @BR-003
	Escenario: Un registro abierto confidencial obtiene client_credentials con el scope exacto ssf.manage
		Cuando un registro abierto de un cliente con método "client_secret_basic" pide el grant type "client_credentials" y el scope "ssf.manage"
		Entonces el registro responde con código 201
		Y el cliente queda registrado con el grant type "client_credentials" y el scope "ssf.manage"

	@FR-101 @FR-021 @BR-002
	Escenario: client_credentials sin initial access token con más scopes que ssf.manage se rechaza
		Cuando un registro abierto de un cliente con método "client_secret_basic" pide el grant type "client_credentials" y los scopes "openid ssf.manage"
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"

	@FR-101 @BR-002
	Escenario: Una actualización añade client_credentials con el scope exacto ssf.manage
		Dado un cliente confidencial registrado sin initial access token con el grant type "authorization_code"
		Cuando actualiza su registro pidiendo el grant type "client_credentials" y el scope "ssf.manage"
		Entonces el registro acepta la actualización con el grant type "client_credentials"

	@FR-107 @BR-003
	Esquema del escenario: La consulta interna informa el origen del registro
		Dado un cliente registrado <origen>
		Cuando "authorization" consulta el cliente por su "client_id"
		Entonces la respuesta incluye el origen del registro "<valor>"

		Ejemplos:
			| origen                          | valor     |
			| sin initial access token        | abierto   |
			| con un initial access token     | con token |

	@FR-021 @BR-002
	Escenario: Sin ssf.manage, el registro abierto sigue rechazando client_credentials
		Cuando un registro abierto de un cliente con método "client_secret_basic" pide el grant type "client_credentials" y los scopes "openid profile"
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"
```

## Reglas de negocio aplicadas

- BR-002 y BR-003: excepción de `client_credentials` solo con `ssf.manage` para clientes confidenciales sin initial access token.
- BR-021: `ssf.manage` en el catálogo, permitido a clientes confidenciales de ambos niveles.

## Notas de UX/UI

N/A — API de registro, sin interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| `scope` | Puede incluir `ssf.manage` si el cliente es confidencial | FR-100 |
| `grant_types` | `client_credentials` admitido sin initial access token solo si el scope registrado es exactamente `ssf.manage` | FR-101 |
| Consulta interna | Incluye el origen del registro (`abierto` o `con token`) | FR-107; FR-145 de `authorization` |

## Fuera del alcance de esta historia

- Emitir el access token con `client_credentials` y rechazar otros scopes con `invalid_scope` → `authorization` (FR-071 y FR-145 de ese contexto)
- Gestionar el stream → `audit-and-security` (US-012 de ese contexto)

## Preguntas abiertas

- ninguna (OQ-035 respondida el 2026-12-08)

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — la forma de pedir la excepción se refina con el equipo.
- [x] **Valiosa** — los clientes confidenciales pueden recibir señales de seguridad.
- [x] **Estimable** — OQ-035 respondida.
- [x] **Pequeña** — una excepción acotada a un scope.
- [x] **Comprobable** — cada criterio tiene valores concretos.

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
