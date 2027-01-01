# US-016 — Señales `account-disabled` y `account-purged`

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-054, FR-055, FR-080, FR-081, FR-087, BR-016, BR-023 |
| Depende de | US-014 |

## Historia

**Como** cliente receptor
**quiero** saber cuándo la cuenta de un usuario se deshabilita o se borra
**para** bloquear su acceso local y, si se borró, eliminar los datos que guardo de él.

## Contexto

Se disparan con el evento de revocación de `authorization` con causa «baja de la cuenta», que indica el estado alcanzado: `desactivada`, `en borrado` o `borrada` (FR-140 de `authorization`). Una revocación con esa causa sin estado, originada por un cierre de sesión de `authentication`, no genera ninguna señal `account-*` (responde OQ-018 de `authorization`, Usuario, 2026-12-08). `desactivada` → `account-disabled` a los `client_id` del evento, que se guardan (FR-054); `en borrado` → `account-disabled` a los `client_id` del evento, que se guardan (FR-080); `borrada` → `account-purged` a los `client_id` guardados y a los del evento (FR-055). Como al pasar a `en borrado` ya se revocaron los tokens, la eliminación de los datos la avisa `identity-and-accounts` con su propio evento: `account-purged` a los `client_id` guardados (FR-087; Usuario, 2027-01-01). La cancelación del borrado genera `account-enabled` para los destinatarios por consulta de pertenencia, salvo que la cuenta vuelva a `desactivada` (FR-081). Nunca se consulta a `consent-and-grants` para `account-purged`. Reglas de BR-023 (responde OQ-008).

## Criterios de aceptación

```gherkin
# language: es
Característica: account-disabled y account-purged

	Antecedentes:
		Dado que "app-fletes" tiene un stream en estado "enabled" que pide "account-disabled" y "account-purged"

	@FR-054 @BR-016
	Escenario: Cuenta desactivada
		Cuando el servicio de seguridad guarda una revocación de "authorization" con causa "baja de la cuenta", indicación "desactivada", "sub" "7f3c…" y "client_id" "app-fletes"
		Entonces se genera un SET "account-disabled" para "app-fletes" con sujeto "7f3c…"

	@FR-054 @FR-087 @BR-023
	Escenario: La cuenta se desactiva y después se borra
		Dado que al pasar "7f3c…" a "desactivada" se guardó "app-fletes"
		Y al pasar a "en borrado" ya no tenía tokens que revocar
		Cuando el servicio de seguridad guarda el evento de "identity-and-accounts" de eliminación de los datos de "7f3c…"
		Entonces se genera un SET "account-purged" para "app-fletes" con sujeto "7f3c…"

	@FR-055 @BR-016
	Escenario: Cuenta borrada
		Cuando el servicio de seguridad guarda una revocación de "authorization" con causa "baja de la cuenta", indicación "borrada", "sub" "7f3c…" y "client_id" "app-fletes"
		Entonces se genera un SET "account-purged" para "app-fletes" con sujeto "7f3c…"
		Y no se consulta a "consent-and-grants"

	@FR-055
	Escenario: Solo los clientes del evento
		Dado que "7f3c…" tiene además una concesión en "app-rutas" sin tokens activos
		Cuando el servicio de seguridad guarda la revocación por "baja de la cuenta" con indicación "borrada" que solo trae "app-fletes"
		Entonces no se genera ningún SET para "app-rutas"

	@FR-080 @BR-023
	Escenario: Cuenta en borrado
		Cuando el servicio de seguridad guarda una revocación de "authorization" con causa "baja de la cuenta", indicación "en borrado", "sub" "7f3c…" y "client_id" "app-fletes"
		Entonces se genera un SET "account-disabled" para "app-fletes" con sujeto "7f3c…"
		Y "app-fletes" queda guardado como destinatario de "7f3c…"

	@FR-087 @FR-080 @BR-023
	Escenario: El borrado definitivo llega a los clientes guardados
		Dado que al pasar "7f3c…" a "en borrado" se guardó "app-fletes"
		Cuando el servicio de seguridad guarda el evento de "identity-and-accounts" de eliminación de los datos de "7f3c…"
		Entonces se genera un SET "account-purged" para "app-fletes" con sujeto "7f3c…"
		Y "app-fletes" deja de estar guardado para "7f3c…"

	@FR-081 @BR-023
	Escenario: Se cancela el borrado
		Dado que "app-fletes" tiene un stream que pide "account-enabled"
		Y "7f3c…" tiene una concesión en "app-fletes"
		Cuando el servicio de seguridad guarda el evento de "identity-and-accounts" de cancelación del borrado de "7f3c…", que volvió a "activa"
		Entonces se genera un SET "account-enabled" para "app-fletes" con sujeto "7f3c…"

	@FR-081 @BR-023
	Escenario: Se cancela el borrado de una cuenta desactivada
		Dado que "app-fletes" tiene un stream que pide "account-enabled"
		Y "7f3c…" tiene una concesión en "app-fletes"
		Cuando el servicio de seguridad guarda el evento de "identity-and-accounts" de cancelación del borrado de "7f3c…", que volvió a "desactivada"
		Entonces no se genera ningún SET

	Escenario: Revocación por cierre de sesión sin estado de la cuenta
		Dado que "app-fletes" tiene un stream que pide "account-disabled" y "account-purged"
		Cuando el servicio de seguridad guarda una revocación de "authorization" con causa "baja de la cuenta", sin indicación de estado, "sub" "7f3c…" y "client_id" "app-fletes"
		Entonces no se genera ningún SET "account-disabled" ni "account-purged"
```

## Reglas de negocio aplicadas

- BR-016: mapeo de `account-disabled` y `account-purged`; destinatarios del evento.
- BR-023: ciclo de borrado (`en borrado`, cancelación, `borrada`).

## Notas de UX/UI

N/A — interfaz entre sistemas, sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Evento de revocación «baja de la cuenta» | estado alcanzado `desactivada` \| `en borrado` \| `borrada`; pares (`sub`, `client_id`) | FR-140 de `authorization` |
| Evento de cancelación del borrado | estado al que volvió: `activa` \| `desactivada` | FR-107 de `identity-and-accounts` |
| `client_id` guardados por cuenta desactivada o en borrado | `sub` → conjunto de `client_id` | FR-054, FR-080 |

## Fuera del alcance de esta historia

- Reactivación → [US-017](US-017-account-enabled-signal.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — usa el formato de US-014.
- [x] **Negociable** — sigue RISC 1.0.
- [x] **Valiosa** — los clientes bloquean o purgan cuentas a tiempo.
- [x] **Estimable** — OQ-008 respondida (BR-023).
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio es una prueba automatizable.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (2027-01-01).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
