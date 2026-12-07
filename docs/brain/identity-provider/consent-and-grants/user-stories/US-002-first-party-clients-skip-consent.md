# US-002 — Los clientes propios no piden consentimiento

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-002, FR-024, BR-002 |
| Depende de | US-001, US-005 |

## Historia

**Como** `authorization` (sistema)
**quiero** que la decisión de consentimiento conceda todo lo pedido a los clientes de nivel `propio`
**para** que las aplicaciones de Yimall no añadan una pantalla de consentimiento al usuario final.

## Contexto

El nivel de confianza (`propio` o `tercero`) lo define `client-registry` (BR-001 de ese contexto) y se obtiene en la consulta síncrona del cliente (FR-044, en US-001). Para un cliente `propio` la decisión es siempre `concedido` con todos los scopes recortados, incluido `offline_access`, y todos los claims pedidos, aunque venga `prompt=consent`; no se guarda concesión (FR-002, BR-002). Por eso las concesiones solo existen para clientes `tercero` y como máximo una por par (`sub`, `client_id`) (FR-024). Las páginas de cuenta son un ejemplo de cliente propio (sección 6 del SPEC).

## Criterios de aceptación

```gherkin
# language: es
Característica: Clientes propios sin consentimiento

	Antecedentes:
		Dado el cliente "app-cuenta" activo con nivel de confianza "propio"
		Y el usuario final con "sub" "7f3c…" tiene una cuenta activa

	@FR-002 @BR-002
	Esquema del escenario: Se concede todo lo pedido sin pantalla
		Cuando "authorization" consulta la decisión para "app-cuenta" con scopes "openid profile email offline_access", el parámetro "claims" igual a {"userinfo":{"phone_number":null}} y "<prompt>"
		Entonces la respuesta es "concedido" con los scopes "openid profile email offline_access" y el claim "phone_number"
		Y no se muestra la pantalla de consentimiento

		Ejemplos:
			| prompt              |
			| sin prompt=consent  |
			| con prompt=consent  |

	@FR-002 @FR-024 @BR-002
	Escenario: No se guarda concesión para un cliente propio
		Dado que "7f3c…" no tiene concesión para "app-cuenta"
		Cuando "authorization" consulta la decisión para "app-cuenta" con scopes "openid profile"
		Entonces la respuesta es "concedido" con los scopes "openid profile"
		Y "7f3c…" sigue sin concesión para "app-cuenta"

	@FR-024
	Escenario: Como máximo una concesión por par usuario–cliente tercero
		Dado el cliente "app-fletes" activo con nivel de confianza "tercero"
		Y que la concesión de "7f3c…" para "app-fletes" contiene "openid profile"
		Cuando el usuario "7f3c…" acepta "email" para "app-fletes" en otra solicitud
		Entonces existe una sola concesión de "7f3c…" para "app-fletes"
		Y contiene "openid profile email"
```

## Reglas de negocio aplicadas

- BR-002: los clientes `propio` no piden consentimiento ni guardan concesión; se concede todo lo pedido, incluido `offline_access`, aunque venga `prompt=consent`.

## Notas de UX/UI

N/A — el efecto es justamente que no se muestra pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Nivel de confianza | `propio` \| `tercero` | Consulta a `client-registry` (FR-044) |
| Concesión | clave única (`sub`, `client_id`); solo clientes `tercero` | Sección 12 del SPEC |

## Fuera del alcance de esta historia

- Decisión para clientes `tercero` → [US-001](US-001-consent-decision-for-authorization.md)
- Aceptar y unir concesiones → [US-005](US-005-accept-or-reject-consent.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — depende solo de US-001, listada.
- [x] **Negociable** — describe la regla, no la implementación.
- [x] **Valiosa** — elimina fricción en las aplicaciones de Yimall.
- [x] **Estimable** — regla acotada.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio es una prueba automatizable.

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
