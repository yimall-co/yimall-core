# US-005 — Aceptar o rechazar el consentimiento

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-017, FR-018, FR-019, FR-020, FR-021, FR-023, FR-025, FR-053, BR-001, BR-003, BR-015 |
| Depende de | US-004 |

## Historia

**Como** usuario final
**quiero** aceptar o rechazar en bloque lo que me pide una aplicación de terceros y que se recuerde lo que acepto
**para** controlar qué comparto sin tener que responder la misma pregunta dos veces.

## Contexto

La pantalla (US-004) ofrece solo dos decisiones: aceptar todo lo mostrado o rechazarlo (FR-017, BR-001). Al aceptar, la concesión del par (`sub`, `client_id`) pasa a ser la unión de la concesión vigente en ese momento y todo lo pedido, con la fecha de la primera concesión y la de la última ampliación (FR-018); el resultado `aceptado` lleva todo lo pedido (FR-019). Al rechazar se guarda `rechazado` sin tocar la concesión (FR-020). En ambos casos el navegador vuelve a `authorization` con el id de la solicitud pendiente (BR-014, paso 3), y `authorization` lee el resultado por ese id (FR-021; BR-014, paso 4): `aceptado` → emite el código (FR-042 de `authorization`); `rechazado` → `access_denied` (FR-040 de `authorization`).

El resultado está ligado al id, se puede leer varias veces mientras la solicitud no expire (10 minutos, BR-026 de `authorization`) y la primera decisión es definitiva (BR-015, FR-023). Si la solicitud expiró o no existe, la lectura devuelve `no_encontrado` (FR-053). Las concesiones no vencen (FR-025, BR-003).

Cambios exigidos en `authorization` (sección 16 del SPEC): leer el resultado por id y corregir el ejemplo de consentimiento parcial de su US-006, que contradice BR-001.

## Criterios de aceptación

```gherkin
# language: es
Característica: Aceptar o rechazar el consentimiento

	Antecedentes:
		Dado el cliente "app-fletes" activo con nivel de confianza "tercero"
		Y el navegador tiene una sesión válida del "sub" "7f3c…"
		Y una solicitud pendiente "req-1" del "sub" "7f3c…" para "app-fletes" con scopes "openid profile email" y sin "prompt=consent"

	@FR-017 @BR-001
	Escenario: Solo hay dos decisiones posibles
		Cuando el navegador llega a la pantalla de consentimiento con "req-1"
		Entonces la pantalla ofrece solo «Permitir» y «Cancelar»
		Y no permite seleccionar scopes ni claims individuales

	@FR-018 @FR-019 @BR-003
	Escenario: Primera aceptación crea la concesión
		Dado que "7f3c…" no tiene concesión para "app-fletes"
		Cuando el usuario acepta el 2026-12-06 a las 10:00 UTC
		Entonces la concesión de "7f3c…" para "app-fletes" contiene "openid profile email"
		Y su fecha de la primera concesión y de la última ampliación es 2026-12-06 10:00 UTC
		Y el resultado de "req-1" es "aceptado" con "openid profile email"
		Y el navegador se redirige a "authorization" con "req-1"

	@FR-018 @FR-019
	Escenario: Aceptar lo nuevo amplía la concesión por unión
		Dado que la concesión de "7f3c…" para "app-fletes" contiene "openid profile", con primera concesión el 2026-11-01 10:00 UTC
		Y la pantalla de "req-1" muestra solo "email"
		Cuando el usuario acepta el 2026-12-06 a las 10:00 UTC
		Entonces la concesión contiene "openid profile email"
		Y conserva la fecha de la primera concesión 2026-11-01 10:00 UTC
		Y su fecha de la última ampliación es 2026-12-06 10:00 UTC
		Y el resultado de "req-1" es "aceptado" con "openid profile email"

	@FR-020
	Escenario: Rechazar no borra lo aceptado antes
		Dado que la concesión de "7f3c…" para "app-fletes" contiene "openid profile"
		Cuando el usuario rechaza
		Entonces el resultado de "req-1" es "rechazado"
		Y la concesión sigue conteniendo "openid profile"
		Y el navegador se redirige a "authorization" con "req-1"

	@FR-021 @BR-015
	Esquema del escenario: authorization lee el resultado por id
		Dado que el usuario <decisión> para "req-1"
		Cuando "authorization" lee el resultado de "req-1" <veces>
		Entonces cada lectura devuelve "<resultado>"

		Ejemplos:
			| decisión            | veces          | resultado                          |
			| aceptó              | una vez        | aceptado con "openid profile email" |
			| aceptó              | tres veces     | aceptado con "openid profile email" |
			| rechazó             | dos veces      | rechazado                          |
			| todavía no decidió  | una vez        | sin_decisión                       |

	@FR-053 @BR-015
	Esquema del escenario: Leer el resultado de una solicitud expirada o inexistente
		Dado que <situación>
		Cuando "authorization" lee el resultado de "<id>"
		Entonces la respuesta es "no_encontrado"

		Ejemplos:
			| situación                                                  | id    |
			| el usuario aceptó en "req-1" hace 11 minutos y expiró       | req-1 |
			| no existe ninguna solicitud pendiente con id "req-9"        | req-9 |

	@FR-018
	Escenario: Si la concesión se revocó mientras la pantalla estaba abierta, aceptar crea una concesión con todo lo pedido
		Dado que la concesión de "7f3c…" para "app-fletes" contenía "openid profile"
		Y la pantalla de "req-1" pide "openid profile email" y muestra solo "email"
		Y el usuario revoca esa concesión antes de decidir en "req-1"
		Cuando el usuario acepta en "req-1"
		Entonces la concesión de "7f3c…" para "app-fletes" contiene "openid profile email"
		Y el resultado de "req-1" es "aceptado" con "openid profile email"

	@FR-023 @BR-015
	Escenario: La primera decisión es definitiva aunque llegue otra desde otra pestaña
		Dado que el usuario aceptó en "req-1" y la concesión contiene "openid profile email"
		Cuando llega un rechazo para "req-1" desde otra pestaña
		Entonces el resultado de "req-1" sigue siendo "aceptado" con "openid profile email"
		Y la concesión no cambia
		Y el navegador se redirige a "authorization" con "req-1"

	@FR-023 @BR-015
	Escenario: Una decisión repetida no vuelve a modificar la concesión
		Dado que el usuario rechazó en "req-1"
		Cuando llega una aceptación para "req-1"
		Entonces el resultado de "req-1" sigue siendo "rechazado"
		Y la concesión no cambia

	@FR-018
	Escenario: Dos solicitudes del mismo par aceptan a la vez cosas distintas
		Dado que la concesión de "7f3c…" para "app-fletes" contiene "openid"
		Y la pantalla de "req-1" muestra "profile" y la de "req-2" muestra "email"
		Cuando el usuario acepta en "req-1" y en "req-2" a la vez
		Entonces la concesión contiene "openid profile email"

	@FR-025 @BR-003
	Escenario: La concesión no vence
		Dado que la concesión de "7f3c…" para "app-fletes" contiene "openid profile" desde el 2025-01-01
		Cuando "authorization" consulta la decisión el 2026-12-06 con scopes "openid profile"
		Entonces la respuesta es "concedido" con "openid profile"
```

## Reglas de negocio aplicadas

- BR-001: el consentimiento es todo o nada.
- BR-003: una concesión por par (`sub`, `client_id`), sin vencimiento.
- BR-015: el resultado está ligado al id, se lee varias veces hasta que la solicitud expire, y la primera decisión es definitiva.

## Notas de UX/UI

- Acciones «Permitir» (aceptar) y «Cancelar» (rechazar). No hay casillas por scope o claim.
- Tras cualquiera de las dos, redirección a `authorization`; no hay pantalla de confirmación propia.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Concesión | scopes y claims (unión); fecha de la primera concesión; fecha de la última ampliación ≥ primera | Sección 12 del SPEC |
| Resultado de consentimiento | id de la solicitud pendiente; `aceptado` (scopes y claims = lo pedido) \| `rechazado` | Se descarta al expirar la solicitud |
| Lectura del resultado (`authorization`) | `aceptado` con scopes y claims \| `rechazado` \| `sin_decisión` \| `no_encontrado` | FR-021, FR-053 |
| Redirección a `authorization` | id de la solicitud pendiente | BR-014, paso 3 |

## Fuera del alcance de esta historia

- Mostrar la pantalla y sus errores → [US-004](US-004-consent-screen.md)
- Registrar otorgamientos, ampliaciones y rechazos en la auditoría → [US-010](US-010-audit-trail-and-admin-query.md)
- Consentimiento parcial → [PROP-001](../proposals/PROP-001-partial-consent.md)
- Vencimiento de concesiones → [PROP-005](../proposals/PROP-005-grant-expiration.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — depende solo de US-004, listada.
- [x] **Negociable** — describe la decisión, no la implementación.
- [x] **Valiosa** — el usuario decide y no se le vuelve a preguntar.
- [x] **Estimable** — contrato y datos definidos.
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
