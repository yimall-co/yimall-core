# US-005 — Recortar los scopes según el nivel de confianza

| Campo | Valor |
|---|---|
| Estado | `draft` (era `ready`; FR-037 y BR-021 modificados el 2026-12-07 por el SPEC de `audit-and-security` v0.2.0, pendiente de re-aprobación) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-037, FR-038, FR-039, BR-006, BR-017, BR-021 |
| Depende de | US-001 |

## Historia

**Como** integrador
**quiero** que el registro acepte mi solicitud aunque pida scopes no permitidos, me asigne scopes básicos si no pido ninguno y me devuelva los scopes que realmente quedaron registrados
**para** completar el registro sin prueba y error y saber con exactitud a qué permisos puede aspirar mi cliente.

## Contexto

El catálogo de scopes define, para cada nivel de confianza, la lista de scopes permitidos. Se define en la configuración del Identity Provider y cambiarlo requiere un despliegue (BR-017). Al registrarse, todo cliente es tercero (BR-001), así que el registro conserva solo los scopes pedidos que la lista del nivel tercero permite; el resto se **recorta**, no se rechaza (BR-006). La respuesta devuelve en `scope` los scopes efectivamente registrados (RFC 7591, sección 3.2.1).

Los scopes base son `openid`, `profile`, `email` y `offline_access`, y el nivel tercero solo permite los scopes base (BR-021). Por eso el registro recorta tanto un scope que no está en el catálogo (no está permitido para ningún nivel) como un scope del catálogo que no es base (solo lo permite el nivel propio).

Si la solicitud no pide scopes, el registro asigna `openid`, `email` y `profile` (scopes básicos, correo y nombre público, como los IdP comunes), recortados igual que los pedidos según la lista del nivel tercero (FR-039). Como los tres son scopes base, el recorte no elimina ninguno.

Los scopes del catálogo distintos de los base se definirán cuando existan los demás bounded contexts del Identity Provider (BR-021). Por eso el escenario que necesita uno de ellos usa el marcador `X` en lugar de un nombre real. Qué devuelve la respuesta si se recortan todos los scopes (omitir `scope` o devolverlo vacío) es la pregunta OQ-021; ningún escenario asume una de las dos opciones.

**Cambio 2026-12-07:** FR-037 y BR-021 cambian con la excepción de `ssf.manage` (BR-020 de `audit-and-security`): un cliente confidencial puede registrar `ssf.manage` sea cual sea su nivel y, sin initial access token, `client_credentials` para usarlo solo con ese scope. Esa excepción se verifica en [US-025](US-025-ssf-manage-exception.md); los escenarios de esta historia siguen valiendo fuera de ella.

## Criterios de aceptación

```gherkin
# language: es
Característica: Recorte de scopes en el registro

	Antecedentes:
		Dado que el catálogo de scopes desplegado permite al nivel tercero solo los scopes base "openid", "profile", "email" y "offline_access"
		Y un integrador con metadatos válidos

	@FR-037 @FR-038 @BR-021
	Escenario: Los scopes base pedidos se registran sin cambios
		Dado que la solicitud pide los scopes "openid", "profile" y "email"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
		Y el cliente queda registrado con los scopes "openid", "profile" y "email"
		Y el campo "scope" de la respuesta contiene exactamente los scopes "openid", "profile" y "email"

	@FR-037 @BR-006 @BR-021
	Escenario: Un scope que no está en el catálogo se recorta sin rechazar la solicitud
		Dado que el catálogo de scopes desplegado no contiene el scope "scope-inexistente"
		Y que la solicitud pide los scopes "openid", "profile" y "scope-inexistente"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
		Y el cliente queda registrado solo con los scopes "openid" y "profile"

	@FR-038 @BR-021
	Escenario: La respuesta devuelve los scopes efectivamente registrados
		Dado que el catálogo de scopes desplegado no contiene el scope "scope-inexistente"
		Y que la solicitud pide los scopes "openid", "profile" y "scope-inexistente"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el campo "scope" de la respuesta contiene exactamente los scopes "openid" y "profile"
		Y el campo "scope" de la respuesta no contiene "scope-inexistente"

	# "X" es un marcador: los scopes del catálogo distintos de los base se definirán
	# cuando existan los demás bounded contexts del Identity Provider (BR-021).
	@FR-037 @FR-038 @BR-006 @BR-021
	Escenario: Un scope del catálogo que no es base se recorta para un cliente tercero
		Dado que el catálogo de scopes desplegado contiene un scope "X" que no es base
		Y que la solicitud pide los scopes "openid" y "X"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
		Y el cliente queda registrado solo con el scope "openid"
		Y el campo "scope" de la respuesta no contiene "X"

	@BR-017
	Escenario: El recorte usa el catálogo de la configuración desplegada
		Dado que el Identity Provider se desplegó con un catálogo de scopes cuya lista del nivel tercero contiene "openid", "profile" y "email"
		Cuando un integrador pide los scopes "openid" y "profile" en una solicitud de registro
		Entonces el registro decide el recorte con el catálogo de esa configuración desplegada

	@FR-039 @FR-037 @FR-038 @BR-021
	Escenario: Sin scopes pedidos se asignan openid, email y profile sin recortar ninguno
		Dado que la solicitud no pide scopes
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
		Y el cliente queda registrado con los scopes "openid", "email" y "profile"
		Y el campo "scope" de la respuesta contiene exactamente los scopes "openid", "email" y "profile"
```

> **Nota (BR-021):** los scopes del catálogo distintos de los base todavía no tienen nombre; se definirán cuando existan los demás bounded contexts del Identity Provider. El marcador `X` representa cualquiera de ellos. No bloquea la historia: el nivel tercero solo permite los scopes base, sean cuales sean los demás.
>
> **Nota (OQ-021):** si el recorte elimina todos los scopes, la respuesta omite `scope` o lo devuelve vacío según resuelva OQ-021. No bloquea la historia; no hay escenario que asuma una opción.

## Reglas de negocio aplicadas

- BR-006: los scopes pedidos fuera de la lista del nivel de confianza se recortan, no se rechazan.
- BR-017: el catálogo de scopes vive en la configuración; cambiarlo requiere un despliegue.
- BR-021: los scopes base son `openid`, `profile`, `email` y `offline_access`; el nivel tercero solo permite los scopes base y un scope que no está en el catálogo no está permitido para ningún nivel.

## Notas de UX/UI

N/A — API sin interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| `scope` (solicitud) | Scopes pedidos por el cliente | Se recortan según la lista del nivel tercero |
| `scope` (respuesta) | Scopes efectivamente registrados | FR-038 |
| `scope` por defecto | `openid`, `email` y `profile`, recortados según la lista del nivel tercero | FR-039; los tres son scopes base, así que ninguno se recorta |
| Catálogo de scopes | Configuración del Identity Provider | Nivel tercero: solo los scopes base `openid`, `profile`, `email` y `offline_access` (BR-021) |

## Fuera del alcance de esta historia

- Recorte de los scopes al promover o degradar un cliente (FR-082) → [US-018](US-018-admin-trust-level.md)
- Recorte de scopes en una actualización → [US-012](US-012-update-client-registration.md) (FR-058)
- Catálogo de scopes administrable por API → [PROP-004](../proposals/PROP-004-scope-catalog-admin-api.md)
- Definición de los scopes del catálogo distintos de los base: se hará cuando existan los demás bounded contexts del Identity Provider (BR-021).

## Preguntas abiertas

- OQ-021: si se recortan todos los scopes pedidos, si la respuesta omite `scope` o lo devuelve vacío (solo afecta a ese caso límite; no bloquea).

## Verificación INVEST

- [x] **Independiente** — solo necesita el endpoint de registro de US-001.
- [x] **Negociable** — describe la regla de recorte, no su implementación.
- [x] **Valiosa** — el integrador conoce sus permisos efectivos sin prueba y error.
- [x] **Estimable** — el nivel tercero solo permite los scopes base, conocidos (BR-021).
- [x] **Pequeña** — una regla acotada.
- [x] **Comprobable** — cada criterio de aceptación usa valores concretos o un catálogo de prueba con un scope no base.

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
