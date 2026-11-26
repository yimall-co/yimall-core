# US-011 — Obtener tokens con `client_credentials`

| Campo | Valor |
|---|---|
| Estado | `draft` (aprobada el 2026-11-24; pendiente de OQ-002) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-070, FR-071, FR-072, BR-007 |
| Depende de | US-008 |

## Historia

**Como** cliente confidencial que actúa como servicio máquina a máquina
**quiero** obtener un access token a mi nombre con `grant_type=client_credentials`
**para** llamar al resource-server sin que intervenga ningún usuario.

## Contexto

Solo los clientes confidenciales pueden usar `client_credentials` (FR-070). El access token resultante tiene como `sub` el `client_id` del cliente y nunca va acompañado de refresh token ni de ID token (FR-071, BR-007). Sin `resource` se usa el resource-server predeterminado (FR-021, US-003). Qué scopes puede pedir un cliente con este grant está sin definir (OQ-002), por eso FR-072 está bloqueado y la historia sigue en borrador.

## Criterios de aceptación

```gherkin
# language: es
Característica: Grant client_credentials

	Antecedentes:
		Dado el cliente confidencial "svc-sync" con "client_secret_basic" y el grant "client_credentials", autenticado correctamente
		Y el cliente público "app-movil" con "none" y el grant "client_credentials" registrado

	@FR-070
	Escenario: Un cliente público no puede usar client_credentials
		Cuando "app-movil" pide un token con "grant_type=client_credentials"
		Entonces la respuesta tiene código 400 y el error "unauthorized_client"

	@FR-071 @BR-007
	Escenario: Token máquina a máquina
		Cuando "svc-sync" pide un token con "grant_type=client_credentials"
		Entonces la respuesta tiene código 200 con un "access_token" cuyo "sub" es "svc-sync"
		Y la respuesta no incluye "refresh_token"
		Y la respuesta no incluye "id_token"

	@FR-072
	Escenario: Scopes concedidos en client_credentials (pendiente de OQ-002)
		Cuando "svc-sync" pide un token con "grant_type=client_credentials" y un "scope"
		Entonces se conceden los scopes que defina OQ-002
```

## Reglas de negocio aplicadas

- BR-007: nunca se emite refresh token con `client_credentials`.

## Notas de UX/UI

N/A — es una API.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| `grant_type` | `client_credentials` | Solo clientes confidenciales |
| `scope` | por definir | OQ-002 |
| `resource` | opcional; catálogo de resource-servers | US-003 |
| Respuesta 200 | `access_token` con `sub` = `client_id`; sin `refresh_token` ni `id_token` | FR-071 |

## Fuera del alcance de esta historia

- Autenticación del cliente → [US-008](US-008-token-endpoint-client-authentication.md)
- `resource` y resource-server predeterminado → [US-003](US-003-scopes-and-resource-indicators.md)
- Contenido del access token → [US-012](US-012-token-contents-and-signing.md)

## Preguntas abiertas

- OQ-002: qué scopes puede pedir un cliente con `client_credentials` y si se rechazan `openid`, `profile`, `email` y `offline_access`; bloquea FR-072.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — los servicios obtienen tokens sin usuario.
- [ ] **Estimable** — faltan los scopes admitidos (OQ-002).
- [x] **Pequeña** — cabe en una iteración.
- [ ] **Comprobable** — FR-072 no se puede verificar sin OQ-002.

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
