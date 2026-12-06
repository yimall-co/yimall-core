# US-023 — Continuar aunque falle el correo

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-081, BR-032 |
| Depende de | [US-001](US-001-self-registration.md), [US-009](US-009-delete-and-restore-own-account.md), [US-015](US-015-admin-creation-and-invitation.md), [US-022](US-022-audit-trail-and-admin-query.md) |

## Historia

**Como** usuario final
**quiero** que un fallo del correo no pierda ni bloquee lo que ya hice
**para** poder continuar o pedir un reenvío.

## Contexto

El fallo queda en la auditoría (FR-073). Si falla el correo del borrado, el usuario no tiene enlace y solo un administrador puede cancelar.

## Criterios de aceptación

```gherkin
# language: es
Característica: Fallos de correo

	Antecedentes:
		Dado el servidor de correo no acepta envíos

	@FR-081 @BR-032
	Esquema del escenario: La operación se mantiene
		Cuando <operación>
		Entonces <resultado>
		Y el envío no se reintenta
		Y el fallo queda en la auditoría

		Ejemplos:
			| operación                                  | resultado                          |
			| un visitante envía un alta válida          | la cuenta queda "pendiente"        |
			| un administrador invita a una persona      | la cuenta queda "pendiente"        |
			| un usuario confirma el borrado             | la cuenta queda "en borrado"       |
			| un administrador desactiva una cuenta      | la cuenta queda "desactivada"      |

	@FR-081 @BR-032
	Escenario: Reenvío posterior
		Dado falló el envío del código de un alta
		Y el servidor de correo vuelve a aceptar envíos
		Cuando el visitante pide reenviar el código
		Entonces recibe un código nuevo

	@BR-032
	Escenario: Borrado sin enlace
		Dado falló el correo del borrado de "u-42"
		Cuando un administrador cancela el borrado
		Entonces "u-42" queda "activa"
```

## Reglas de negocio aplicadas

- BR-032: si falla un correo, la operación sigue sin reintento y se audita.

## Notas de UX/UI

Las pantallas de código ofrecen siempre el reenvío.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Servidor SMTP | configuración del despliegue | Sección 15 del SPEC |

## Fuera del alcance de esta historia

- Reenvío del código → [US-002](US-002-email-verification.md)
- Reenvío del enlace → [US-015](US-015-admin-creation-and-invitation.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — aporta el beneficio descrito al actor.
- [x] **Estimable** — reglas y límites definidos.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio se verifica con pruebas, inspección, análisis o demostración.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (2026-12-06).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
