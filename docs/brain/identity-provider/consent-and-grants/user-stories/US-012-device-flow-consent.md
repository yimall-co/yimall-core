# US-012 — Consentimiento en el flujo de dispositivo

| Campo | Valor |
|---|---|
| Estado | `draft` (bloqueada por OQ-001) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-009 |
| Depende de | US-001, US-005 |

## Historia

**Como** usuario final
**quiero** que, al autorizar un dispositivo sin navegador (por ejemplo, un televisor), se me pida el consentimiento igual que en el navegador
**para** controlar lo que comparto con esa aplicación con las mismas garantías que en cualquier otro flujo.

## Contexto

El usuario decidió (2026-12-06) que el flujo de dispositivo (RFC 8628) use el mismo contrato que el flujo de código: FR-001 a FR-008 para la decisión y la pantalla de la sección 10.2 del SPEC (FR-009). Falta saber cómo especifica `authorization` el flujo de dispositivo y su paso por la pantalla de consentimiento: cómo llega el id de la solicitud de dispositivo y qué se muestra en la página de verificación (OQ-001). La OQ-001 depende de la OQ-016 de `authorization` y de la OQ-005 de `authentication`. Hasta resolverla, esta historia no se puede implementar ni verificar.

## Criterios de aceptación

```gherkin
# language: es
Característica: Consentimiento en el flujo de dispositivo

	Antecedentes:
		Dado el cliente "app-tv" activo con nivel de confianza "tercero"
		Y el usuario final con "sub" "7f3c…" autenticado en la verificación del dispositivo

	@FR-009
	Escenario: La decisión del flujo de dispositivo usa el mismo contrato
		Dado que la concesión de "7f3c…" para "app-tv" contiene "openid profile"
		Cuando "authorization" consulta la decisión desde el flujo de dispositivo con scopes "openid profile" y sin "prompt=consent"
		Entonces la respuesta es "concedido" con los scopes "openid profile"

	@FR-009
	Escenario: Sin concesión, el usuario acepta en la misma pantalla de consentimiento
		Dado que "7f3c…" no tiene concesión para "app-tv"
		Cuando "authorization" consulta la decisión desde el flujo de dispositivo con scopes "openid profile"
		Entonces la respuesta es "requerido"
		Y el usuario ve la pantalla de consentimiento con "openid" y "profile"
		Y al aceptar se guarda la concesión de "7f3c…" para "app-tv" con "openid profile"

	# Pendiente de OQ-001: cómo llega el id de la solicitud de dispositivo a la pantalla
	# y qué se muestra en la página de verificación.
```

## Reglas de negocio aplicadas

- Las mismas que la decisión y la pantalla: ver [US-001](US-001-consent-decision-for-authorization.md), [US-004](US-004-consent-screen.md) y [US-005](US-005-accept-or-reject-consent.md).

## Notas de UX/UI

Pendiente de OQ-001 (página de verificación del dispositivo).

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Decisión desde el flujo de dispositivo | mismo contrato que FR-001 | FR-009 |
| Id de la solicitud de dispositivo | pendiente | OQ-001 |

## Fuera del alcance de esta historia

- Flujo de dispositivo en sí (códigos, verificación) → `authorization` y `authentication`

## Preguntas abiertas

- OQ-001: cómo especifica `authorization` el flujo de dispositivo y su paso por la pantalla de consentimiento; bloquea FR-009. Depende de la OQ-016 de `authorization` y de la OQ-005 de `authentication`.

## Verificación INVEST

- [x] **Independiente** — dependencias listadas (US-001, US-005).
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el usuario controla lo que comparte también desde dispositivos.
- [ ] **Estimable** — falta el contrato del flujo de dispositivo (OQ-001).
- [x] **Pequeña** — cabe en una iteración.
- [ ] **Comprobable** — no se puede verificar de extremo a extremo sin OQ-001.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [ ] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [ ] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [ ] Aprobada por el usuario o responsable de producto.

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
