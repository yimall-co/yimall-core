# US-004 — Pantalla de consentimiento

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-010, FR-011, FR-012, FR-013, FR-014, FR-015, FR-022, FR-045, BR-004, BR-011 |
| Depende de | US-001 |

## Historia

**Como** usuario final
**quiero** ver qué aplicación me pide acceso y qué datos nuevos quiere de mi cuenta, explicados en español
**para** decidir con conocimiento si se los doy, sin que me vuelvan a preguntar lo que ya acepté.

## Contexto

Cuando la decisión es `requerido` y no hay `prompt=none`, `authorization` redirige el navegador a la pantalla con el id opaco de la solicitud pendiente (BR-014, paso 2). La pantalla lee de `authorization` el `sub`, el `client_id`, los scopes recortados, los claims pedidos y `prompt` de esa solicitud (FR-010), comprueba con `authentication` que el navegador tiene una sesión válida del mismo `sub` (FR-012) y consulta el cliente a `client-registry` (FR-044, en US-001). Sin `prompt=consent` muestra solo lo que falta en la concesión (consentimiento incremental, FR-015, BR-004); con `prompt=consent` lo muestra todo (US-003).

Ante cualquier fallo (solicitud inexistente o caducada, sesión no válida, cliente no activo, dependencia que no responde en 2 segundos) se muestra la página de error sin guardar nada (falla cerrado, BR-011).

Cambios exigidos en otros contextos (sección 16 del SPEC):

- `authentication`: exponer la consulta «¿sesión válida del navegador y su `sub`?» (FR-012).
- `authorization`: exponer la solicitud pendiente para lectura (matriz CRUD de `authorization`).

La descripción en español de cada scope del catálogo y de cada claim estándar debe estar en la configuración de despliegue (sección 16 del SPEC).

## Criterios de aceptación

```gherkin
# language: es
Característica: Pantalla de consentimiento

	Antecedentes:
		Dado el cliente "app-fletes" activo con nivel de confianza "tercero", "client_name" «App Fletes» y "logo_uri" "https://fletes.co/logo.png"
		Y "app-fletes" tiene registrados "client_uri" "https://fletes.co", "policy_uri" "https://fletes.co/privacidad" y "tos_uri" "https://fletes.co/terminos"
		Y una solicitud pendiente "req-1" del "sub" "7f3c…" para "app-fletes" con scopes "openid profile email" y sin "prompt=consent"
		Y el navegador tiene una sesión válida de "7f3c…"

	@FR-010 @FR-013
	Escenario: La pantalla muestra a quién se concede el acceso
		Cuando el navegador llega a la pantalla de consentimiento con "req-1"
		Entonces la pantalla muestra «App Fletes» y el logo "https://fletes.co/logo.png"
		Y muestra enlaces a "https://fletes.co", "https://fletes.co/privacidad" y "https://fletes.co/terminos"

	@FR-013
	Escenario: Se omiten los metadatos que el cliente no tiene registrados
		Dado que "app-fletes" no tiene registrados "logo_uri", "policy_uri" ni "tos_uri"
		Cuando el navegador llega a la pantalla de consentimiento con "req-1"
		Entonces la pantalla muestra «App Fletes» sin logo
		Y muestra solo el enlace a "https://fletes.co"

	@FR-014
	Escenario: Cada scope y claim a aceptar tiene su descripción en español
		Dado que "req-1" pide además el parámetro "claims" igual a {"userinfo":{"phone_number":null}}
		Cuando el navegador llega a la pantalla de consentimiento con "req-1"
		Entonces cada uno de "openid", "profile", "email" y el claim "phone_number" se muestra con una descripción en español

	@FR-015 @BR-004
	Escenario: Solo se muestra lo que falta en la concesión
		Dado que la concesión de "7f3c…" para "app-fletes" contiene "openid profile"
		Cuando el navegador llega a la pantalla de consentimiento con "req-1"
		Entonces la pantalla muestra solo "email"

	@FR-015 @BR-004
	Escenario: Un claim que no está en la concesión se muestra como nuevo
		Dado que la concesión de "7f3c…" para "app-fletes" contiene "openid profile email" y ningún claim
		Y que "req-1" pide además el parámetro "claims" igual a {"userinfo":{"phone_number":null}}
		Cuando el navegador llega a la pantalla de consentimiento con "req-1"
		Entonces la pantalla muestra solo el claim "phone_number"

	@FR-011
	Esquema del escenario: Solicitud pendiente no utilizable
		Cuando el navegador llega a la pantalla de consentimiento con "<situación>"
		Entonces se muestra la página de error
		Y no se guarda concesión ni resultado

		Ejemplos:
			| situación                                    |
			| ningún id                                    |
			| el id desconocido "req-999"                  |
			| una solicitud creada hace 11 minutos         |
			| una solicitud que todavía no tiene "sub"     |

	@FR-012
	Esquema del escenario: La sesión del navegador no corresponde a la solicitud
		Dado que "authentication" responde que <sesión>
		Cuando el navegador llega a la pantalla de consentimiento con "req-1"
		Entonces se muestra la página de error
		Y no se guarda concesión ni resultado

		Ejemplos:
			| sesión                                            |
			| el navegador no tiene una sesión válida           |
			| la sesión es del "sub" "a91d…"                    |

	@FR-022
	Esquema del escenario: El cliente deja de estar activo antes de la pantalla
		Dado que "client-registry" responde que "app-fletes" está "<estado>"
		Cuando el navegador llega a la pantalla de consentimiento con "req-1"
		Entonces se muestra la página de error
		Y no se guarda concesión ni resultado

		Ejemplos:
			| estado     |
			| suspendido |
			| revocado   |

	@FR-022
	Escenario: El cliente se suspende mientras el usuario decide
		Dado que la pantalla de "req-1" ya se mostró
		Y "client-registry" responde ahora que "app-fletes" está "suspendido"
		Cuando el usuario envía «Permitir»
		Entonces se muestra la página de error
		Y no se guarda concesión ni resultado

	@FR-045 @BR-011
	Esquema del escenario: Una dependencia no responde en 2 segundos
		Dado que "<dependencia>" no responde en 2 segundos
		Cuando <momento>
		Entonces se muestra la página de error
		Y no se guarda concesión ni resultado

		Ejemplos:
			| dependencia     | momento                                                   |
			| authorization   | el navegador llega a la pantalla de consentimiento con "req-1" |
			| authentication  | el navegador llega a la pantalla de consentimiento con "req-1" |
			| client-registry | el navegador llega a la pantalla de consentimiento con "req-1" |
			| client-registry | el usuario envía «Permitir» para "req-1"                  |
			| authentication  | el usuario envía «Cancelar» para "req-1"                  |
```

## Reglas de negocio aplicadas

- BR-004: consentimiento incremental; sin `prompt=consent` solo se muestra lo que falta en la concesión.
- BR-011: se espera 2 segundos a cada dependencia; si no responde, no se guarda nada.

## Notas de UX/UI

- Pantalla de `identity-web` ([US-009](../../../identity-web/user-stories/US-009-consent-to-application.md)), con los datos de la API de [US-014](US-014-consent-api-for-identity-web.md).
- Encabezado con `client_name` y `logo_uri`; enlaces a `client_uri`, `policy_uri` y `tos_uri` si existen.
- Lista de scopes y claims a aceptar, cada uno con su descripción en español; `offline_access` como «acceso cuando no estás presente».
- Dos acciones: «Permitir» y «Cancelar» (su efecto, en US-005).
- Página de error: mensaje genérico e identificador de correlación, sin redirigir (convención del SPEC).

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Entrada a la pantalla | id opaco de la solicitud pendiente | BR-014, paso 2 |
| Lectura de la solicitud pendiente (`authorization`) | `sub`, `client_id`, scopes recortados, claims pedidos, `prompt` | FR-010 |
| Consulta de sesión (`authentication`) | sesión válida sí/no y su `sub` | FR-012; cambio exigido en `authentication` |
| Metadatos del cliente (`client-registry`) | `client_name`, `logo_uri`, `client_uri`, `policy_uri`, `tos_uri` | FR-013; RFC 7591, sección 2 |

## Fuera del alcance de esta historia

- Aceptar o rechazar y volver a `authorization` → [US-005](US-005-accept-or-reject-consent.md)
- Mostrar todo con `prompt=consent` → [US-003](US-003-prompt-consent-and-offline-access.md)
- Accesibilidad, CSRF, CSP y marcos → [US-011](US-011-quality-and-non-functional.md)
- Elegir scopes o claims individuales → [PROP-001](../proposals/PROP-001-partial-consent.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — depende solo de US-001, listada; requiere cambios en `authentication` y `authorization` listados en el contexto.
- [x] **Negociable** — describe lo que ve el usuario, no la implementación.
- [x] **Valiosa** — el usuario sabe a quién concede y qué.
- [x] **Estimable** — interfaces y casos de error definidos.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio es una prueba o inspección.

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
