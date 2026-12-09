# US-015 — Señal `credential-change`

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-053, FR-077, FR-078, BR-016, BR-022 |
| Depende de | US-014 |

## Historia

**Como** cliente receptor
**quiero** recibir `credential-change` cuando un usuario relacionado conmigo cambia su contraseña o un factor
**para** pedirle que vuelva a autenticarse o revisar su actividad reciente.

## Contexto

Se dispara solo con los eventos de `identity-and-accounts` de cambio de contraseña (incluida la recuperación) y de alta o baja de un factor; los eventos equivalentes de `authentication` no generan SET (FR-053, FR-077). Destinatarios: los `client_id` que devuelve la consulta de pertenencia (concesiones en `consent-and-grants` y tokens activos en `authorization`) en ese momento, más los `client_id` del evento de revocación de `authorization` con causa «cambio de contraseña» del mismo cambio, si lo hay (FR-053). El SET lleva `credential_type` `password` o `totp` y `change_type` `update`, `create` o `delete` (FR-078; BR-022, responde OQ-007).

## Criterios de aceptación

```gherkin
# language: es
Característica: credential-change

	Antecedentes:
		Dado que "app-fletes" y "app-rutas" tienen un stream en estado "enabled" que pide "credential-change"

	@FR-053 @BR-016
	Escenario: Destinatarios por consulta de pertenencia
		Dado que "7f3c…" tiene una concesión en "app-fletes"
		Cuando el servicio de seguridad guarda un evento de "identity-and-accounts" de alta de un factor de "7f3c…"
		Entonces se genera un SET "credential-change" para "app-fletes" con sujeto "7f3c…"

	@FR-053 @BR-016
	Escenario: Se suman los clientes de la revocación por cambio de contraseña
		Dado que "7f3c…" tenía tokens activos en "app-rutas"
		Y "authorization" revocó esos tokens con causa "cambio de contraseña"
		Y la consulta de pertenencia ya no devuelve "app-rutas"
		Cuando el servicio de seguridad guarda el cambio de contraseña de "7f3c…"
		Entonces se genera un SET "credential-change" para "app-rutas"

	@FR-053
	Escenario: Sin relación no hay SET
		Dado que "7f3c…" no tiene concesiones ni tokens activos con ningún cliente
		Cuando el servicio de seguridad guarda un cambio de contraseña de "7f3c…" sin revocación asociada
		Entonces no se genera ningún SET "credential-change"

	@FR-078 @BR-022
	Esquema del escenario: Valores de credential_type y change_type
		Dado que "7f3c…" tiene una concesión en "app-fletes"
		Cuando el servicio de seguridad guarda un evento de "identity-and-accounts" de "<cambio>" de "7f3c…"
		Entonces el SET "credential-change" para "app-fletes" tiene "credential_type" "<credential_type>" y "change_type" "<change_type>"

		Ejemplos:
			| cambio                     | credential_type | change_type |
			| cambio de contraseña       | password        | update      |
			| recuperación de contraseña | password        | update      |
			| alta de un factor          | totp            | create      |
			| baja de un factor          | totp            | delete      |

	@FR-077 @BR-022
	Esquema del escenario: Los eventos de authentication no generan SET
		Dado que "7f3c…" tiene una concesión en "app-fletes"
		Cuando el servicio de seguridad guarda un evento de "authentication" de "<evento>" de "7f3c…"
		Entonces no se genera ningún SET "credential-change"

		Ejemplos:
			| evento                            |
			| cambio de contraseña              |
			| inscripción de factor             |
			| generación de códigos de respaldo |
```

## Reglas de negocio aplicadas

- BR-016: mapeo de `credential-change` y sus destinatarios.
- BR-022: origen solo en `identity-and-accounts`; valores de `credential_type` y `change_type`.

## Notas de UX/UI

N/A — interfaz entre sistemas, sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Consulta de pertenencia | `sub` → `client_id` con concesión y con tokens activos | Cambio pendiente en `consent-and-grants` y `authorization` |
| SET `credential-change` | `credential_type` `password` \| `totp`; `change_type` `create` \| `update` \| `delete` | FR-078 |

## Fuera del alcance de esta historia

- Fallo de la consulta de pertenencia → [US-014](US-014-set-format-and-session-revoked.md)
- Más eventos CAEP → [PROP-007](../proposals/PROP-007-additional-caep-risc-events.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — usa el formato de US-014.
- [x] **Negociable** — sigue CAEP 1.0.
- [x] **Valiosa** — los clientes reaccionan a cambios de credencial.
- [x] **Estimable** — OQ-007 respondida (BR-022).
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
