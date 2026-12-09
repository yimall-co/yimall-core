# US-017 — Señal `account-enabled`

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-056, BR-015, BR-016 |
| Depende de | US-014 |

## Historia

**Como** cliente receptor
**quiero** saber cuándo se reactiva la cuenta de un usuario relacionado conmigo
**para** volver a permitirle el acceso que bloqueé al recibir `account-disabled`.

## Contexto

Se dispara con el evento de reactivación de cuenta de `identity-and-accounts` (FR-076 de ese contexto). Destinatarios: los `client_id` que devuelve la consulta de pertenencia en ese momento (FR-056). Como `consent-and-grants` conserva las concesiones de una cuenta desactivada (BR-007 de ese contexto), los clientes con concesión la reciben. La cancelación del borrado se cubre en US-016 (FR-081); el fallo de la consulta de pertenencia, en US-014 (FR-084).

## Criterios de aceptación

```gherkin
# language: es
Característica: account-enabled

	Antecedentes:
		Dado que "app-fletes" tiene un stream en estado "enabled" que pide "account-enabled"

	@FR-056 @BR-016
	Escenario: Reactivación con concesión vigente
		Dado que "7f3c…" tiene una concesión en "app-fletes"
		Cuando el servicio de seguridad guarda la reactivación de la cuenta "7f3c…"
		Entonces se genera un SET "account-enabled" para "app-fletes" con sujeto "7f3c…"

	@FR-056 @BR-015
	Escenario: Sin relación no hay SET
		Dado que "7f3c…" no tiene concesiones ni tokens activos con "app-fletes"
		Cuando el servicio de seguridad guarda la reactivación de la cuenta "7f3c…"
		Entonces no se genera ningún SET para "app-fletes"
```

## Reglas de negocio aplicadas

- BR-015: destinatarios según la relación del usuario con el cliente.
- BR-016: mapeo de `account-enabled`.

## Notas de UX/UI

N/A — interfaz entre sistemas, sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Consulta de pertenencia | `sub` → `client_id` | Cambio pendiente en `consent-and-grants` y `authorization` |

## Fuera del alcance de esta historia

- Cancelación del borrado → [US-016](US-016-account-disabled-and-purged-signals.md)
- Fallo de la consulta de pertenencia → [US-014](US-014-set-format-and-session-revoked.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — usa el formato de US-014.
- [x] **Negociable** — sigue RISC 1.0.
- [x] **Valiosa** — los clientes restablecen el acceso.
- [x] **Estimable** — disparador y destinatarios definidos.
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
