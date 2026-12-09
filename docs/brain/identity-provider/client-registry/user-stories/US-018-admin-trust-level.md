# US-018 — Promover y degradar el nivel de confianza

| Campo | Valor |
|---|---|
| Estado | `draft` (era `ready`; BR-021 modificada el 2026-12-07 por el SPEC de `audit-and-security` v0.2.0, pendiente de re-aprobación) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-070, FR-078, FR-080, FR-081, FR-082, BR-001, BR-021, BR-022, FR-096 |
| Depende de | US-001, US-005 (scopes registrados, para FR-082) |

## Historia

**Como** administrador
**quiero** promover un cliente tercero a propio y degradar un cliente propio a tercero
**para** que las aplicaciones de Yimall se distingan de las de integradores externos después de revisarlas, y retirar esa confianza cuando deje de estar justificada.

## Contexto

Todo cliente nace tercero y solo el administrador cambia su nivel de confianza (BR-001); el propio cliente no puede hacerlo. El nivel de confianza lo usarán otros contextos (por ejemplo, `consent-and-grants`) para decidir sobre el consentimiento. Un cliente revocado no admite cambios de nivel de confianza (FR-078).

Al cambiar el nivel de confianza, el registro recorta los scopes registrados del cliente a la lista permitida del nuevo nivel (FR-082): un cambio de nivel nunca añade scopes, solo conserva los registrados que el nuevo nivel permite. Según BR-021, el nivel tercero solo permite los scopes base (`openid`, `profile`, `email` y `offline_access`) y el nivel propio permite todos los scopes del catálogo. Por eso degradar un cliente recorta los scopes del catálogo que no son base, y promoverlo nunca recorta ninguno: todos sus scopes registrados están en el catálogo. Los scopes del catálogo distintos de los base se definirán cuando existan los demás bounded contexts del Identity Provider (BR-021), así que los escenarios usan el marcador `X` para uno de ellos, igual que [US-005](US-005-scope-trimming.md). Si se recortan todos los scopes, cómo se representa el resultado es la pregunta OQ-021; ningún escenario usa ese caso.

El administrador se autentica mediante el contexto `identity-and-accounts`; una solicitud sin autenticar recibe 401 `unauthenticated` y una de alguien que no es administrador, 403 `forbidden`, sin ejecutar la operación (FR-070, BR-022). Qué ocurre al promover un cliente que ya es propio o degradar uno que ya es tercero es la pregunta OQ-027.

**Cambio 2026-12-07:** BR-021 cambia con la excepción de `ssf.manage` (BR-020 de `audit-and-security`): un cliente confidencial puede registrar `ssf.manage` sea cual sea su nivel y, sin initial access token, `client_credentials` para usarlo solo con ese scope. Esa excepción se verifica en [US-025](US-025-ssf-manage-exception.md); los escenarios de esta historia siguen valiendo fuera de ella.

## Criterios de aceptación

```gherkin
# language: es
Característica: Nivel de confianza de un cliente

	Antecedentes:
		Dado un administrador autenticado por el contexto "identity-and-accounts"

	@FR-080 @BR-001
	Escenario: Promover un cliente tercero lo deja como propio
		Dado un cliente activo "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" con nivel de confianza tercero, que es la app móvil de Yimall
		Cuando el administrador promueve el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Entonces el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" queda con nivel de confianza propio

	@FR-081 @BR-001
	Escenario: Degradar un cliente propio lo deja como tercero
		Dado un cliente activo "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" con nivel de confianza propio
		Cuando el administrador degrada el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Entonces el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" queda con nivel de confianza tercero

	# "X" es un marcador: los scopes del catálogo distintos de los base se definirán
	# cuando existan los demás bounded contexts del Identity Provider (BR-021).
	@FR-082 @BR-021
	Escenario: Degradar un cliente recorta sus scopes a los scopes base del nivel tercero
		Dado que el catálogo de scopes desplegado contiene, además de los scopes base, un scope "X" que no es base
		Y un cliente activo "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" con nivel de confianza propio y los scopes registrados "openid", "profile" y "X"
		Cuando el administrador degrada el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Entonces el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" queda registrado solo con los scopes "openid" y "profile"

	@FR-082 @BR-021
	Escenario: Promover un cliente conserva sus scopes y no le añade otros
		Dado que el catálogo de scopes desplegado contiene, además de los scopes base, un scope "X" que no es base
		Y un cliente activo "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" con nivel de confianza tercero y los scopes registrados "openid", "profile" y "email"
		Cuando el administrador promueve el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Entonces el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" queda registrado con los scopes "openid", "profile" y "email"
		Y no obtiene el scope "X"

	@FR-078
	Esquema del escenario: Un cliente revocado no admite cambios de nivel de confianza
		Dado un cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" en estado revocado con nivel de confianza <nivel>
		Cuando el administrador intenta <operación> el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Entonces el registro responde con código 409 y el error "invalid_state_transition"
		Y el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" sigue con nivel de confianza <nivel>

		Ejemplos:
			| nivel   | operación |
			| tercero | promover  |
			| propio  | degradar  |

	@FR-070
	Escenario: Una promoción sin credenciales de administrador se rechaza
		Dado un cliente activo "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" con nivel de confianza tercero
		Y una solicitud a la API de administración sin ninguna credencial que pide promover "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Cuando el registro procesa la solicitud
		Entonces el registro responde con código 401 y el error "unauthenticated" sin ejecutar la operación
		Y el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" sigue con nivel de confianza tercero

	@FR-096 @BR-022
	Escenario: Administrador autenticado sin mfa
		Dado un access token válido con "acr=pwd" de una cuenta administradora activa
		Cuando pide promover el cliente "app-web" a propio
		Entonces se responde 401 con el error "insufficient_user_authentication"
		Y la cabecera "WWW-Authenticate" contiene "insufficient_user_authentication" y 'acr_values="mfa"'
		Y el nivel de confianza no cambia
```

> **Nota (OQ-027):** qué ocurre al promover un cliente que ya es propio o degradar uno que ya es tercero es la pregunta OQ-027. No bloquea la historia; ningún escenario cubre ese caso.
>
> **Nota (BR-021):** los scopes del catálogo distintos de los base se definirán cuando existan los demás bounded contexts del Identity Provider; el marcador `X` representa cualquiera de ellos. No bloquea la regla de recorte de FR-082.
>
> **Nota (OQ-021):** el resultado cuando el recorte elimina todos los scopes es la pregunta OQ-021. No bloquea la historia; ningún escenario usa ese caso.

## Reglas de negocio aplicadas

- BR-001: todo cliente nace tercero; solo el administrador lo promueve a propio o lo degrada a tercero.
- BR-021: el nivel tercero solo permite los scopes base (`openid`, `profile`, `email` y `offline_access`); el nivel propio permite todos los scopes del catálogo.
- BR-022 y FR-096: un administrador autenticado sin `mfa` recibe 401 `insufficient_user_authentication` (RFC 9470).

## Notas de UX/UI

N/A — el MVP solo ofrece la API de administración; la consola web es [PROP-002](../proposals/PROP-002-admin-web-console.md).

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| API de administración: promover | tercero → propio | FR-080 |
| API de administración: degradar | propio → tercero | FR-081 |
| Scopes registrados | Se recortan a la lista permitida del nuevo nivel | FR-082; tercero: solo scopes base; propio: todos los del catálogo (BR-021) |
| Autenticación | Administrador autenticado por `identity-and-accounts` | FR-070; 401 `unauthenticated` o 403 `forbidden` (BR-022) |

## Fuera del alcance de esta historia

- Cambios de estado → [US-017](US-017-admin-client-status.md)
- Uso del nivel de confianza para el consentimiento (contexto `consent-and-grants`).
- Eventos de auditoría de promoción y degradación → [US-021](US-021-audit-trail.md)

## Preguntas abiertas

- ninguna (OQ-021 y OQ-027 afectan solo a códigos de respuesta o casos límite, y no bloquean esta historia)

## Verificación INVEST

- [x] **Independiente** — solo necesita clientes de US-001 y el catálogo de scopes de US-005.
- [x] **Negociable** — describe la necesidad, no el contrato de la API.
- [x] **Valiosa** — distingue aplicaciones propias de las de terceros.
- [x] **Estimable** — el comportamiento está definido en el SPEC; la autenticación la resuelve `identity-and-accounts`.
- [x] **Pequeña** — dos transiciones, su recorte de scopes y sus rechazos.
- [x] **Comprobable** — cada criterio de aceptación es verificable con un catálogo de prueba que contenga un scope no base.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [ ] Aprobada por el usuario o responsable de producto (2026-12-06).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
