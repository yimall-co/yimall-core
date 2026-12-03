# US-003 — Validar redirect URIs según el tipo de aplicación

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-029, FR-030, FR-031, FR-032, FR-033, FR-034, FR-035, FR-036, BR-016 |
| Depende de | US-001 |

## Historia

**Como** integrador
**quiero** que el registro valide mis redirect URIs según el tipo de aplicación (`web` o `native`)
**para** registrar solo direcciones de retorno seguras y saber de inmediato cuál corregir, sin exponer a mis usuarios a redirecciones abiertas.

## Contexto

Las redirect URIs se comparan por coincidencia exacta y sin comodines (BR-016). Las reglas dependen de `application_type` (SPEC, sección 10.3):

- `web` (valor por defecto): `https`, o `http://localhost` con o sin puerto.
- `native`: `https`, loopback `http` con `127.0.0.1` o `[::1]` (RFC 8252, sección 7.3) o un esquema privado basado en un dominio invertido (RFC 8252, sección 7.1).

Si el cliente usa `authorization_code`, las redirect URIs son obligatorias. Una sola redirect URI inválida en la lista hace que se rechace la solicitud. El error es `invalid_redirect_uri`, salvo para un `application_type` desconocido, que es un metadato inválido (`invalid_client_metadata`).

## Criterios de aceptación

```gherkin
# language: es
Característica: Validación de redirect URIs

	Antecedentes:
		Dado un integrador con "grant_types" igual a ["authorization_code"] y el resto de metadatos válidos

	@FR-029
	Esquema del escenario: authorization_code sin redirect URIs se rechaza
		Dado que la solicitud <redirect_uris>
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_redirect_uri"
		Y no se crea ningún cliente

		Ejemplos:
			| redirect_uris                      |
			| no incluye "redirect_uris"         |
			| incluye "redirect_uris" igual a [] |

	@FR-030 @BR-016
	Esquema del escenario: Una redirect URI que no es absoluta se rechaza
		Dado que la solicitud incluye "redirect_uris" igual a ["<uri>"]
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_redirect_uri"

		Ejemplos:
			| uri                       |
			| /callback                 |
			| panel.ejemplo.co/callback |

	@FR-031
	Escenario: Una redirect URI con fragmento se rechaza
		Dado que la solicitud incluye "redirect_uris" igual a ["https://panel.ejemplo.co/callback#inicio"]
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_redirect_uri"

	@FR-032 @BR-016
	Esquema del escenario: Una redirect URI con comodín se rechaza
		Dado que la solicitud incluye "redirect_uris" igual a ["<uri>"]
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_redirect_uri"

		Ejemplos:
			| uri                           |
			| https://*.ejemplo.co/callback |
			| https://panel.ejemplo.co/*    |

	@FR-033 @BR-016
	Esquema del escenario: Un cliente web registra redirect URIs https o http://localhost
		Dado que la solicitud incluye "application_type" igual a "web"
		Y que incluye "redirect_uris" igual a ["<uri>"]
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
		Y la respuesta incluye "redirect_uris" igual a ["<uri>"]

		Ejemplos:
			| uri                               |
			| https://panel.ejemplo.co/callback |
			| http://localhost/callback         |
			| http://localhost:3000/callback    |

	@FR-033 @BR-016
	Esquema del escenario: Un cliente web no puede registrar otras redirect URIs
		Dado que la solicitud incluye "application_type" igual a "web"
		Y que incluye "redirect_uris" igual a ["<uri>"]
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_redirect_uri"

		Ejemplos:
			| uri                              |
			| http://panel.ejemplo.co/callback |
			| http://127.0.0.1:3000/callback   |
			| co.yimall.app:/callback          |

	@FR-034 @BR-016
	Esquema del escenario: Un cliente nativo registra https, loopback o esquema privado
		Dado que la solicitud incluye "application_type" igual a "native" y "token_endpoint_auth_method" igual a "none"
		Y que incluye "redirect_uris" igual a ["<uri>"]
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201

		Ejemplos:
			| uri                       |
			| https://app.ejemplo.co/cb |
			| http://127.0.0.1:51004/cb |
			| http://[::1]:51004/cb     |
			| co.yimall.app:/callback   |

	@FR-034 @BR-016
	Esquema del escenario: Un cliente nativo no puede registrar otras redirect URIs
		Dado que la solicitud incluye "application_type" igual a "native" y "token_endpoint_auth_method" igual a "none"
		Y que incluye "redirect_uris" igual a ["<uri>"]
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_redirect_uri"

		Ejemplos:
			| uri                       |
			| http://app.ejemplo.co/cb  |
			| http://localhost:51004/cb |

	@FR-033 @BR-016
	Escenario: Una sola redirect URI inválida en la lista rechaza la solicitud
		Dado que la solicitud incluye "application_type" igual a "web"
		Y que incluye "redirect_uris" igual a ["https://panel.ejemplo.co/callback", "http://panel.ejemplo.co/otro"]
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_redirect_uri"
		Y no se crea ningún cliente

	@FR-035
	Escenario: Sin application_type se asigna web y se aplican sus reglas
		Dado que la solicitud no incluye "application_type"
		Y que incluye "redirect_uris" igual a ["https://panel.ejemplo.co/callback"]
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
		Y la respuesta incluye "application_type" igual a "web"

	@FR-035 @FR-033
	Escenario: Sin application_type un loopback 127.0.0.1 se rechaza por las reglas web
		Dado que la solicitud no incluye "application_type"
		Y que incluye "redirect_uris" igual a ["http://127.0.0.1:51004/cb"]
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_redirect_uri"

	@FR-036
	Escenario: Un application_type desconocido se rechaza
		Dado que la solicitud incluye "application_type" igual a "desktop"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"
```

## Reglas de negocio aplicadas

- BR-016: redirect URIs con coincidencia exacta y sin comodines; `web`: `https` o `http://localhost`; `native`: `https`, loopback `http` (`127.0.0.1` o `[::1]`) o esquema privado.

## Notas de UX/UI

N/A — API sin interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| `redirect_uris` | Lista de URIs absolutas, sin fragmento ni comodines | Obligatoria con `authorization_code` (FR-029) |
| `application_type` | `web` (por defecto) o `native` | FR-035, FR-036 |
| Error de redirect URI | 400 `invalid_redirect_uri` | FR-029 a FR-034 |
| Error de `application_type` | 400 `invalid_client_metadata` | FR-036 |

## Fuera del alcance de esta historia

- Límite del número de redirect URIs y de su longitud (OQ-011, sin requisito en el MVP).
- Reglas de `post_logout_redirect_uris` y `request_uris` → [US-007](US-007-oidc-encryption-and-request-objects.md)
- Validación de redirect URIs en actualizaciones → [US-012](US-012-update-client-registration.md) (FR-058)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — solo necesita el endpoint de registro de US-001.
- [x] **Negociable** — describe reglas, no implementación.
- [x] **Valiosa** — protege al integrador y a sus usuarios de redirecciones inseguras.
- [x] **Estimable** — reglas explícitas en el SPEC y en la RFC 8252.
- [x] **Pequeña** — un conjunto acotado de validaciones.
- [x] **Comprobable** — ejemplos concretos aceptados y rechazados por tipo de aplicación.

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
