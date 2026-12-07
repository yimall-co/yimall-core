# US-003 — `prompt=consent` y `offline_access` para clientes de terceros

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-005, FR-006, FR-016, BR-005 |
| Depende de | US-001, US-004 |

## Historia

**Como** usuario final
**quiero** que un cliente de terceros solo obtenga acceso cuando no estoy presente si me lo pide expresamente con `prompt=consent`, y que entonces vea todo lo que pide
**para** decidir de forma informada antes de dar a una aplicación externa acceso permanente a mi cuenta.

## Contexto

OpenID Connect Core (sección 11) exige que `offline_access` solo se conceda tras pedir consentimiento expresamente. Para un cliente `tercero`, si los scopes recortados incluyen `offline_access` y `prompt` no incluye `consent`, se excluye `offline_access` de lo pedido (FR-006, BR-005); `authorization` no emite entonces refresh token (BR-007 de `authorization`). Con `prompt=consent` la decisión es `requerido` aunque la concesión cubra todo (FR-005) y la pantalla muestra todo lo pedido, incluido `offline_access` (FR-016). La decisión se implementa sobre US-001 y la pantalla sobre US-004. Los clientes `propio` reciben `offline_access` sin pantalla (US-002).

## Criterios de aceptación

```gherkin
# language: es
Característica: prompt=consent y offline_access para terceros

	Antecedentes:
		Dado el cliente "app-fletes" activo con nivel de confianza "tercero"
		Y "app-fletes" tiene los scopes registrados "openid profile email offline_access"
		Y el usuario final con "sub" "7f3c…" tiene una sesión válida

	@FR-005
	Escenario: prompt=consent fuerza la pantalla aunque la concesión cubra lo pedido
		Dado que la concesión de "7f3c…" para "app-fletes" contiene "openid profile email"
		Cuando "authorization" consulta la decisión con scopes "openid profile" y "prompt=consent"
		Entonces la respuesta es "requerido"

	@FR-006 @BR-005
	Escenario: offline_access sin prompt=consent se excluye de lo pedido
		Dado que la concesión de "7f3c…" para "app-fletes" contiene "openid profile"
		Cuando "authorization" consulta la decisión con scopes "openid profile offline_access" y sin "prompt=consent"
		Entonces la respuesta es "concedido" con los scopes "openid profile"
		Y "offline_access" no aparece en los scopes concedidos

	@FR-006 @BR-005
	Escenario: Tras excluir offline_access todavía falta algo por aceptar
		Dado que la concesión de "7f3c…" para "app-fletes" contiene "openid"
		Cuando "authorization" consulta la decisión con scopes "openid profile offline_access" y sin "prompt=consent"
		Entonces la respuesta es "requerido"

	@FR-016 @BR-005
	Escenario: Con prompt=consent la pantalla muestra todo lo pedido, incluido offline_access
		Dado que la concesión de "7f3c…" para "app-fletes" contiene "openid profile"
		Y una solicitud pendiente "req-1" con scopes "openid profile offline_access" y "prompt=consent"
		Cuando el navegador llega a la pantalla de consentimiento con "req-1"
		Entonces la pantalla muestra "openid", "profile" y "offline_access"
		Y "offline_access" se describe como «acceso cuando no estás presente»

	@FR-016 @FR-005
	Escenario: Aceptar con prompt=consent concede offline_access
		Dado una solicitud pendiente "req-1" con scopes "openid offline_access" y "prompt=consent"
		Cuando el usuario "7f3c…" acepta en la pantalla
		Entonces el resultado de "req-1" es "aceptado" con los scopes "openid offline_access"
```

## Reglas de negocio aplicadas

- BR-005: para clientes `tercero`, `offline_access` solo se concede con `prompt=consent`; sin él se excluye de lo pedido.

## Notas de UX/UI

`offline_access` se muestra como «acceso cuando no estás presente» (sección 9 del SPEC, UX/UI).

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Indicación de `prompt=consent` | sí \| no | Entrada de la decisión (FR-001) y dato leído de la solicitud pendiente (FR-010) |

## Fuera del alcance de esta historia

- `offline_access` para clientes propios → [US-002](US-002-first-party-clients-skip-consent.md)
- Guardar la concesión y el resultado al aceptar → [US-005](US-005-accept-or-reject-consent.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — dependencias listadas (US-001, US-004).
- [x] **Negociable** — describe la regla, no la implementación.
- [x] **Valiosa** — protege al usuario frente al acceso permanente no pedido.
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
