# US-001 — Registrar un cliente en registro abierto

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-001, FR-002, FR-003, FR-004, FR-005, FR-006, FR-007, FR-012, FR-013, BR-001, BR-010, BR-020, NFR-002, NFR-004, NFR-007, NFR-009 |
| Depende de | ninguna |

## Historia

**Como** integrador
**quiero** registrar mi cliente en el endpoint de registro sin presentar ninguna credencial previa
**para** obtener mi `client_id` y mis credenciales al instante, con un estándar conocido y sin esperar a nadie.

## Contexto

Es el flujo principal del registro dinámico (RFC 7591, sección 3) y la base sobre la que se apoyan las demás historias de registro. Una solicitud sin initial access token es un **registro abierto** (SPEC, secciones 9 y 10.1). El cliente creado nace activo, con nivel de confianza tercero y con origen del registro "abierto"; el origen se guarda porque las actualizaciones posteriores dependen de él (FR-040, [US-012](US-012-update-client-registration.md)).

Si el método de autenticación usa secreto (`client_secret_basic` o `client_secret_post`), el registro genera un `client_secret` que no expira y que solo se entrega en esta respuesta; se guarda únicamente como hash (NFR-002). El registration access token también se guarda solo como hash (NFR-009). El `client_id` es una cadena alfanumérica de 30 a 36 caracteres, generada de forma criptográfica y única (NFR-007). Los metadatos con etiqueta de idioma, como `client_name#es`, no se admiten y se tratan como metadatos no reconocidos (BR-020). Todos los endpoints exigen TLS (NFR-004).

Las validaciones de detalle de los metadatos (grant types, redirect URIs, métodos de autenticación, scopes y metadatos de OpenID Connect) son historias propias; esta historia usa siempre metadatos válidos salvo en los casos de cuerpo inválido y de metadatos desconocidos.

## Criterios de aceptación

```gherkin
# language: es
Característica: Registro abierto de un cliente

	Antecedentes:
		Dado que el endpoint de registro está expuesto sobre TLS
		Y que la solicitud de registro no incluye un initial access token

	@FR-001 @FR-002 @FR-007
	Escenario: Un registro abierto válido crea un cliente activo y responde 201 con sus credenciales
		Dado un integrador con los metadatos:
			| metadato                   | valor                                 |
			| redirect_uris              | ["https://panel.ejemplo.co/callback"] |
			| grant_types                | ["authorization_code"]                |
			| response_types             | ["code"]                              |
			| token_endpoint_auth_method | client_secret_basic                   |
			| client_name                | Panel de flota                        |
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro la procesa como registro abierto
		Y crea un cliente en estado activo
		Y responde con código 201
		Y el cuerpo incluye "client_id", "client_id_issued_at", "registration_access_token" y "registration_client_uri"
		Y el cuerpo incluye todos los metadatos registrados

	@FR-003 @NFR-002
	Esquema del escenario: Un cliente con método de secreto recibe un client_secret que no expira
		Dado un integrador con metadatos válidos y "token_endpoint_auth_method" igual a "<método>"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces la respuesta 201 incluye un "client_secret"
		Y la respuesta incluye "client_secret_expires_at" igual a 0
		Y el almacenamiento guarda solo el hash de ese "client_secret"

		Ejemplos:
			| método              |
			| client_secret_basic |
			| client_secret_post  |

	@FR-004
	Esquema del escenario: Un cliente con método sin secreto no recibe client_secret
		Dado un integrador con los metadatos válidos de "<tipo de cliente>"
		Y "token_endpoint_auth_method" igual a "<método>"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces la respuesta 201 no incluye "client_secret"

		Ejemplos:
			| tipo de cliente                                                                                                 | método          |
			| una app móvil con application_type "native" y redirect URI "co.trucker.app:/callback"                           | none            |
			| un backend con redirect URI "https://panel.ejemplo.co/callback" y jwks_uri "https://panel.ejemplo.co/jwks.json" | private_key_jwt |

	@FR-005 @BR-001
	Escenario: Todo cliente nace con nivel de confianza tercero, aunque sea una aplicación de Trucker
		Dado el equipo de la app móvil de Trucker como integrador con metadatos válidos
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el cliente se crea con nivel de confianza tercero

	@FR-006
	Escenario: El registro guarda el origen abierto del cliente
		Dado un integrador con metadatos válidos
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el cliente queda guardado con origen del registro "abierto"

	@FR-012
	Esquema del escenario: Un cuerpo que no es un objeto JSON válido se rechaza
		Dado un integrador que envía como cuerpo <cuerpo>
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"
		Y no se crea ningún cliente

		Ejemplos:
			| cuerpo                                             |
			| un cuerpo vacío                                    |
			| el texto `{"redirect_uris": [`                     |
			| el arreglo `["https://panel.ejemplo.co/callback"]` |

	@FR-013
	Escenario: Los metadatos desconocidos se ignoran y no aparecen en la respuesta
		Dado un integrador con metadatos válidos y el metadato adicional "color_favorito" con valor "azul"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
		Y la respuesta no incluye "color_favorito"

	@FR-013 @BR-020
	Escenario: Un metadato con etiqueta de idioma se trata como no reconocido
		Dado un integrador con metadatos válidos, "client_name" igual a "Panel de flota" y el metadato adicional "client_name#es" con valor "Panel de flota en español"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
		Y la respuesta incluye "client_name" igual a "Panel de flota"
		Y la respuesta no incluye "client_name#es"

	@NFR-007
	Escenario: El client_id es una cadena alfanumérica de origen criptográfico de 30 a 36 caracteres
		Dado un integrador con metadatos válidos
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el "client_id" de la respuesta contiene solo caracteres alfanuméricos
		Y su longitud está entre 30 y 36 caracteres
		Y no coincide con el "client_id" de ningún cliente existente o revocado

	@NFR-009
	Escenario: El registration access token se guarda solo como hash
		Dado un integrador con metadatos válidos
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces la respuesta 201 incluye un "registration_access_token"
		Y el almacenamiento guarda solo el hash de ese "registration_access_token"
		Y el valor en claro no aparece en el almacenamiento

	@FR-001 @BR-010
	Escenario: Dos registros con los mismos metadatos crean dos clientes distintos
		Dado un integrador que ya registró un cliente con client_name "Panel de flota" y redirect URI "https://panel.ejemplo.co/callback"
		Cuando el integrador envía otra solicitud de registro con exactamente los mismos metadatos
		Entonces el registro responde con código 201
		Y el nuevo "client_id" es distinto del primero

	@BR-010
	Escenario: Un client_id de un cliente revocado nunca se reutiliza
		Dado un cliente revocado con "client_id" "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Cuando un integrador registra un cliente nuevo con metadatos válidos
		Entonces el nuevo "client_id" es distinto de "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Y el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" se sigue conservando en estado revocado

	@NFR-004
	Escenario: Una conexión sin TLS al endpoint de registro se rechaza
		Dado un integrador con metadatos válidos
		Cuando el integrador intenta enviar la solicitud de registro sin TLS
		Entonces la conexión se rechaza
		Y no se crea ningún cliente

	@FR-001
	Escenario: Si falla el almacenamiento, el cliente no se da por creado
		Dado un integrador con metadatos válidos
		Y que el almacenamiento falla al guardar el cliente
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro no responde con código 201
		Y no se crea ningún cliente
```

## Reglas de negocio aplicadas

- BR-001: todo cliente nace con nivel de confianza tercero; solo el administrador lo cambia.
- BR-010: un `client_id` nunca se reutiliza; los clientes revocados se conservan indefinidamente.
- BR-020: no se admiten metadatos con etiqueta de idioma (por ejemplo, `client_name#es`); se tratan como metadatos no reconocidos (FR-013).

## Notas de UX/UI

N/A — el endpoint de registro es una API; el MVP no tiene interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Endpoint de registro | Solicitud con cuerpo JSON (RFC 7591, sección 3), solo sobre TLS | Sin initial access token es registro abierto |
| Cuerpo de la solicitud | Objeto JSON válido; si no, 400 `invalid_client_metadata` | FR-012 |
| Metadatos desconocidos | Se ignoran | No se devuelven (FR-013); incluye los que llevan etiqueta de idioma (BR-020) |
| `client_id` | Alfanumérico, de 30 a 36 caracteres, generado criptográficamente, único y nunca reutilizado | NFR-007, BR-010 |
| `registration_access_token` | Se guarda solo como hash | NFR-009 |
| Respuesta 201 | `client_id`, `client_id_issued_at`, `registration_access_token`, `registration_client_uri` y metadatos registrados | FR-002 |
| `client_secret` | Solo con `client_secret_basic` o `client_secret_post`; se guarda como hash | Se entrega una sola vez (NFR-002) |
| `client_secret_expires_at` | Siempre 0 | BR-007 |
| Estado, nivel de confianza, origen del registro | activo, tercero, abierto | FR-001, FR-005, FR-006 |

## Fuera del alcance de esta historia

- Valores por defecto y validación de `grant_types` y `response_types`, incluido el rechazo de `client_credentials` en registro abierto → [US-002](US-002-grant-and-response-types.md)
- Validación de redirect URIs → [US-003](US-003-redirect-uri-validation.md)
- Validación del método de autenticación y de las claves → [US-004](US-004-client-authentication-methods.md)
- Recorte de scopes y scopes por defecto → [US-005](US-005-scope-trimming.md)
- Metadatos de OpenID Connect → [US-006](US-006-oidc-signing-and-subject.md), [US-007](US-007-oidc-encryption-and-request-objects.md)
- Registro con initial access token → [US-008](US-008-token-registration.md)
- Límite de registros por IP (abiertos y con token) → [US-009](US-009-open-registration-rate-limit.md)
- Eventos de auditoría del registro → [US-021](US-021-audit-trail.md)
- Software statements → [US-010](US-010-software-statement-handling.md), [PROP-001](../proposals/PROP-001-software-statements.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — se entrega sin esperar a otras historias.
- [x] **Negociable** — describe la necesidad, no una implementación fija.
- [x] **Valiosa** — el integrador obtiene un cliente operativo por sí solo.
- [x] **Estimable** — el comportamiento está definido en el SPEC y en la RFC 7591.
- [x] **Pequeña** — cabe en una iteración; las validaciones de detalle están en otras historias.
- [x] **Comprobable** — cada criterio de aceptación es verificable.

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
