# US-001 — Validar el cliente y la `redirect_uri`

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-001, FR-002, FR-003, FR-004, FR-005, FR-006, BR-012, BR-013, BR-020 |
| Depende de | Ninguna |

## Historia

**Como** usuario final
**quiero** que el servidor de autorización solo me devuelva a una dirección registrada por un cliente activo
**para** no terminar nunca, con datos de mi solicitud, en un sitio que no es de confianza.

## Contexto

Es el primer filtro del endpoint de autorización (sección 9, paso 2 del SPEC). Mientras el cliente o la `redirect_uri` no sean de confianza, el servidor no redirige: muestra la página de error de BR-020, con un mensaje genérico y un identificador de correlación (FR-006). La solicitud se acepta por GET o por POST con los mismos parámetros (FR-001). El estado del cliente se consulta a `client-registry` en cada solicitud (FR-105, cubierto en US-017). Los errores de los demás parámetros sí redirigen y están en US-002.

## Criterios de aceptación

```gherkin
# language: es
Característica: Validación del cliente y de la redirect_uri

	Antecedentes:
		Dado el cliente "app-web" activo en "client-registry"
		Y su única "redirect_uri" registrada es "https://app.trucker.co/callback"

	@FR-001
	Esquema del escenario: GET y POST se procesan igual
		Cuando el navegador envía una solicitud de autorización válida de "app-web" por "<método>"
		Entonces la solicitud pasa la validación del cliente y de la "redirect_uri"

		Ejemplos:
			| método                                         |
			| GET con parámetros en la query                 |
			| POST con cuerpo application/x-www-form-urlencoded |

	@FR-001
	Escenario: GET y POST con el mismo error dan el mismo resultado
		Dado una solicitud de "app-web" con "redirect_uri" igual a "https://evil.example.com/cb"
		Cuando se envía una vez por GET y otra por POST
		Entonces ambas muestran la página de error con código 400

	@FR-002 @BR-020
	Escenario: Sin client_id se muestra la página de error
		Cuando llega una solicitud de autorización sin "client_id"
		Entonces se muestra la página de error con código 400
		Y el navegador no se redirige

	@FR-002 @BR-020
	Escenario: Cliente desconocido se muestra la página de error
		Dado que "client-registry" responde que el cliente "app-fantasma" no existe
		Cuando llega una solicitud de autorización con "client_id" igual a "app-fantasma"
		Entonces se muestra la página de error con código 400
		Y el navegador no se redirige

	@FR-003 @BR-020
	Escenario: Sin redirect_uri se muestra la página de error
		Cuando llega una solicitud de autorización de "app-web" sin "redirect_uri"
		Entonces se muestra la página de error con código 400
		Y el navegador no se redirige

	@FR-004 @BR-020
	Esquema del escenario: La redirect_uri debe coincidir carácter por carácter
		Cuando llega una solicitud de autorización de "app-web" con "redirect_uri" igual a "<redirect_uri>"
		Entonces se muestra la página de error con código 400
		Y el navegador no se redirige

		Ejemplos:
			| redirect_uri                              |
			| https://app.trucker.co/callback/          |
			| https://APP.trucker.co/callback           |
			| https://app.trucker.co/callback?x=1       |
			| http://app.trucker.co/callback            |
			| https://evil.example.com/callback         |

	@FR-004
	Escenario: La redirect_uri registrada se acepta
		Cuando llega una solicitud de autorización de "app-web" con "redirect_uri" igual a "https://app.trucker.co/callback"
		Entonces la solicitud pasa la validación del cliente y de la "redirect_uri"

	@FR-005 @BR-012 @BR-013
	Esquema del escenario: Cliente suspendido o revocado no recibe redirecciones
		Dado que "client-registry" informa que "app-web" está "<estado>"
		Cuando llega una solicitud de autorización de "app-web" con "redirect_uri" igual a "https://app.trucker.co/callback"
		Entonces se muestra la página de error con código 400
		Y el navegador no se redirige

		Ejemplos:
			| estado     |
			| suspendido |
			| revocado   |

	@FR-006 @BR-020
	Escenario: La página de error no revela detalles internos
		Cuando se muestra la página de error por una "redirect_uri" no registrada
		Entonces la página contiene un mensaje genérico y un identificador de correlación
		Y el mismo identificador de correlación aparece en el registro de operación
		Y la página no contiene el motivo interno, nombres de componentes ni trazas
```

## Reglas de negocio aplicadas

- BR-012: un cliente suspendido no obtiene tokens.
- BR-013: un cliente revocado pierde el acceso desde ese momento.
- BR-020: sin una `redirect_uri` de confianza se muestra una página HTML mínima y no se redirige.

## Notas de UX/UI

Página de error HTML mínima (BR-020): mensaje genérico e identificador de correlación. Sin diseño propio más allá de eso.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Endpoint de autorización | GET (query) o POST (`application/x-www-form-urlencoded`) | FR-001 |
| `client_id` | obligatorio; cliente existente en `client-registry` | FR-002 |
| `redirect_uri` | obligatoria; coincidencia exacta con una registrada | FR-003, FR-004 |
| Página de error | HTML, código 400, mensaje genérico + identificador de correlación | FR-006 |

## Fuera del alcance de esta historia

- Errores de los demás parámetros (redirigir con error) → [US-002](US-002-authorization-parameters-and-pkce.md)
- Dependencias que no responden durante la autorización → [US-022](US-022-fail-closed-dependencies.md)
- Consulta del estado del cliente en cada operación → [US-017](US-017-client-suspension-and-account-deactivation.md)

## Preguntas abiertas

- Ninguna.

## Verificación INVEST

- [x] **Independiente** — no depende de otras historias.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — protege al usuario de redirecciones a sitios no confiables.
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
