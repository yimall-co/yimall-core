# US-012 — Actualizar el propio registro (RFC 7592)

| Campo | Valor |
|---|---|
| Estado | `draft` (era `ready`; BR-002 modificada el 2026-12-07 por el SPEC de `audit-and-security` v0.2.0, pendiente de re-aprobación) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-040, FR-056, FR-057, FR-058, FR-059, FR-060, FR-061, FR-062, FR-063, FR-092, BR-002, BR-008 |
| Depende de | US-001; reutiliza las validaciones de US-002, US-003, US-004, US-005, US-006 y US-007 (FR-058) |

## Historia

**Como** cliente registrado
**quiero** actualizar mis metadatos en mi endpoint de configuración del cliente con mi registration access token
**para** cambiar mis redirect URIs, mi método de autenticación o mis datos sin volver a registrarme ni perder mi `client_id`.

## Contexto

La actualización de la RFC 7592 (sección 2.2) es un **reemplazo completo**: el cliente envía todos sus metadatos y los enviados sustituyen a los registrados. Se aplican las mismas validaciones del registro (FR-012 a FR-052), de modo que un cliente no puede obtener por actualización lo que el registro le negaría. En particular, un cliente de origen abierto sigue sin poder pedir `client_credentials` (BR-002), y si la actualización trae un `jwks_uri`, el registro comprueba de nuevo que es accesible y contiene un conjunto de claves JWK válido (FR-092).

Cada actualización exitosa rota el registration access token (BR-008): la respuesta trae uno nuevo y el anterior deja de valer. La respuesta nunca incluye el `client_secret` vigente, salvo cuando el cambio de método obliga a generar uno nuevo (FR-062). Según el flujo de gestión por el cliente (SPEC, sección 11), una actualización exitosa responde con código 200.

**Cambio 2026-12-07:** BR-002 cambia con la excepción de `ssf.manage` (BR-020 de `audit-and-security`): un cliente confidencial puede registrar `ssf.manage` sea cual sea su nivel y, sin initial access token, `client_credentials` para usarlo solo con ese scope. Esa excepción se verifica en [US-025](US-025-ssf-manage-exception.md); los escenarios de esta historia siguen valiendo fuera de ella.

## Criterios de aceptación

```gherkin
# language: es
Característica: Actualización del propio registro

	Antecedentes:
		Dado un cliente activo con "client_id" "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d", origen del registro "abierto" y registration access token vigente "rat-a1"
		Y con los metadatos registrados:
			| metadato                   | valor                                 |
			| redirect_uris              | ["https://panel.ejemplo.co/callback"] |
			| token_endpoint_auth_method | client_secret_basic                   |
			| client_name                | Panel de flota                        |
			| contacts                   | ["flota@ejemplo.co"]                  |
		Y que "https://panel.ejemplo.co/jwks.json" es accesible y publica un conjunto de claves JWK válido, salvo que el escenario indique lo contrario

	@FR-057
	Escenario: La actualización reemplaza todos los metadatos por los enviados
		Cuando el cliente envía con "rat-a1" una actualización con "client_id" "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d", redirect URI "https://panel.ejemplo.co/nuevo-callback", método "client_secret_basic", client_name "Panel de flota v2" y sin "contacts"
		Entonces el registro responde con código 200
		Y el cliente queda registrado con redirect URI "https://panel.ejemplo.co/nuevo-callback" y client_name "Panel de flota v2"
		Y el cliente ya no tiene "contacts" registrados

	@FR-061 @BR-008
	Escenario: Cada actualización exitosa rota el registration access token
		Cuando el cliente envía con "rat-a1" una actualización con metadatos válidos
		Entonces la respuesta incluye un registration access token nuevo distinto de "rat-a1"
		Y una lectura posterior con "rat-a1" recibe código 401 y el error "invalid_token"
		Y una lectura posterior con el token nuevo recibe código 200

	@FR-056
	Escenario: La respuesta de la actualización no incluye el client_secret vigente
		Cuando el cliente envía con "rat-a1" una actualización con metadatos válidos y método "client_secret_basic"
		Entonces la respuesta no incluye "client_secret"

	@FR-058
	Esquema del escenario: Una actualización aplica las mismas validaciones del registro
		Cuando el cliente envía con "rat-a1" una actualización con <metadato inválido>
		Entonces el registro responde con código 400 y el error "<error>"

		Ejemplos:
			| metadato inválido                                       | error                   |
			| "grant_types" igual a ["implicit"]                      | invalid_client_metadata |
			| redirect URI "https://panel.ejemplo.co/callback#inicio" | invalid_redirect_uri    |
			| "subject_type" igual a "pairwise"                       | invalid_client_metadata |
			| método "private_key_jwt" sin "jwks" ni "jwks_uri"       | invalid_client_metadata |

	@FR-092
	Esquema del escenario: Una actualización con un jwks_uri inaccesible o sin un conjunto de claves JWK válido se rechaza
		Dado que "https://panel.ejemplo.co/jwks-nuevo.json" <situación>
		Cuando el cliente envía con "rat-a1" una actualización con método "private_key_jwt" y "jwks_uri" igual a "https://panel.ejemplo.co/jwks-nuevo.json"
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"
		Y el cliente conserva el método "client_secret_basic" y el resto de sus metadatos registrados

		Ejemplos:
			| situación                                                 |
			| no es accesible                                           |
			| devuelve un documento que no es un conjunto de claves JWK |

	@FR-040 @BR-002
	Escenario: Un cliente de origen abierto no puede obtener client_credentials por actualización
		Cuando el cliente envía con "rat-a1" una actualización con "grant_types" igual a ["authorization_code", "client_credentials"]
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"

	@FR-040
	Escenario: Un cliente de origen con token conserva client_credentials al actualizarse
		Dado un cliente activo "e51c90f3b7d2a8e6c4f0b9d1a5e3c7f2b8" con origen del registro "con token", "grant_types" igual a ["client_credentials"], "response_types" igual a [], método "client_secret_basic" y registration access token "rat-e1"
		Cuando el cliente envía con "rat-e1" una actualización que mantiene "grant_types" igual a ["client_credentials"] y cambia client_name a "Bot de WhatsApp"
		Entonces el registro responde con código 200

	@FR-059
	Escenario: Una actualización no puede cambiar el client_id
		Cuando el cliente envía con "rat-a1" una actualización con "client_id" "otro-id"
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"

	@FR-060
	Escenario: Un client_secret que no coincide con el vigente se rechaza
		Cuando el cliente envía con "rat-a1" una actualización que incluye un "client_secret" distinto del vigente
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"

	@FR-060
	Escenario: Un client_secret que coincide con el vigente se acepta
		Cuando el cliente envía con "rat-a1" una actualización con metadatos válidos que incluye su "client_secret" vigente
		Entonces el registro responde con código 200

	@FR-062
	Esquema del escenario: Pasar a un método con secreto genera un client_secret nuevo
		Dado un cliente activo "f7a3d2c9e1b5a7f3d0c8e6b2a4f9d1c5e7" con método "<método anterior>" y registration access token "rat-f1"
		Cuando el cliente envía con "rat-f1" una actualización con método "<método nuevo>"
		Entonces el registro responde con código 200
		Y la respuesta incluye un "client_secret" nuevo

		Ejemplos:
			| método anterior | método nuevo        |
			| none            | client_secret_basic |
			| private_key_jwt | client_secret_post  |

	@FR-063
	Esquema del escenario: Pasar a un método sin secreto invalida el client_secret vigente
		Cuando el cliente envía con "rat-a1" una actualización con método "<método nuevo>" <claves>
		Entonces el registro responde con código 200
		Y el "client_secret" que tenía el cliente deja de ser válido

		Ejemplos:
			| método nuevo    | claves                                                                           |
			| none            | y "application_type" igual a "native" con redirect URI "co.yimall.app:/callback" |
			| private_key_jwt | y "jwks_uri" igual a "https://panel.ejemplo.co/jwks.json"                        |

	@FR-061
	Escenario: Dos actualizaciones simultáneas con el mismo token aplican solo una
		Cuando el cliente envía dos actualizaciones simultáneas con "rat-a1"
		Entonces solo una se aplica y recibe código 200
		Y la otra recibe código 401 y el error "invalid_token" porque el token ya rotó
```

## Reglas de negocio aplicadas

- BR-002: un cliente de registro abierto no puede usar `client_credentials`, tampoco en actualizaciones posteriores.
- BR-008: el registration access token rota en cada actualización exitosa.

## Notas de UX/UI

N/A — API sin interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Endpoint de configuración del cliente | Actualización según RFC 7592, sección 2.2 | Reemplazo completo de metadatos |
| Cabecera `Authorization` | `Bearer <registration access token>` | Reglas de acceso en US-011 |
| `client_id` | Debe coincidir con el registrado | FR-059 |
| `client_secret` (opcional en la solicitud) | Si se envía, debe coincidir con el vigente | FR-060 |
| `jwks_uri` | Accesible y con un conjunto de claves JWK válido al actualizar | FR-092 |
| Respuesta | 200 con metadatos y registration access token nuevo; sin `client_secret` salvo FR-062 | FR-056, FR-061, FR-062 |

## Fuera del alcance de esta historia

- Reglas de acceso al endpoint de configuración (token ausente, inválido, de otro cliente, cliente revocado o suspendido) → [US-011](US-011-read-client-registration.md)
- Rotación del `client_secret` pedida por el cliente (OQ-007) → [US-013](US-013-client-secret-rotation-by-client.md)
- Revocación concurrente con una actualización → [US-017](US-017-admin-client-status.md)
- Cambio del nivel de confianza o del estado por el cliente: no existe; solo el administrador los cambia ([US-017](US-017-admin-client-status.md), [US-018](US-018-admin-trust-level.md)).
- Evento de auditoría de la actualización → [US-021](US-021-audit-trail.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [ ] **Independiente** — reutiliza las validaciones de US-002 a US-007; las bloqueadas por preguntas abiertas se aplicarán cuando se resuelvan.
- [x] **Negociable** — describe la necesidad, no una implementación.
- [x] **Valiosa** — el cliente evoluciona su configuración sin volver a registrarse.
- [x] **Estimable** — RFC 7592 y SPEC lo definen.
- [x] **Pequeña** — cabe en una iteración, apoyada en validaciones ya existentes.
- [x] **Comprobable** — escenarios con valores concretos.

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
