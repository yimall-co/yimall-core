# US-010 — Eliminar los datos personales al terminar la gracia

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-034, FR-035, FR-087, NFR-015, BR-014, BR-017, BR-023, BR-028 |
| Depende de | [US-009](US-009-delete-and-restore-own-account.md) |

## Historia

**Como** usuario final
**quiero** que mis datos personales se eliminen de verdad
**para** que Yimall no los conserve cuando ya no tengo cuenta.

## Contexto

Se eliminan el perfil (nombre, apellidos, alias, fecha de nacimiento y teléfono), la foto, el correo, la contraseña, los segundos factores, los códigos de respaldo, los códigos de verificación y los enlaces pendientes y el rol `admin` (FR-034). Quedan el `sub`, para no reutilizarlo, el estado `borrada`, la prueba de aceptación de términos y la auditoría sin datos del perfil (BR-025).

## Criterios de aceptación

```gherkin
# language: es
Característica: Eliminación de datos personales

	Antecedentes:
		Dado la cuenta "u-42" con correo "ana@yimall.co" y alias "ana.gomez" cuya gracia termina el 2027-01-01 a las 10:00 UTC
		Y "u-42" tiene foto, teléfono, contraseña, un factor TOTP, códigos de respaldo, un código de verificación y un enlace pendientes y el rol "admin"

	@FR-034 @BR-014 @BR-023 @BR-028
	Escenario: Eliminación en 24 horas
		Cuando son las 10:00 UTC del 2027-01-02
		Entonces "u-42" está "borrada"
		Y no conserva nombre, apellidos, alias, fecha de nacimiento, teléfono, foto, correo ni contraseña
		Y no conserva segundos factores, códigos de respaldo, códigos de verificación ni enlaces pendientes
		Y no tiene el rol "admin"
		Y conserva su "sub" y sus aceptaciones de términos y de la política de datos con versión e instante

	@FR-034 @BR-028
	Escenario: Durante la gracia
		Cuando un visitante pide el alias "ana.gomez" el 2026-12-20
		Entonces se rechaza porque sigue ocupado

	@FR-087 @BR-028
	Escenario: Correo y alias libres
		Dado los datos de "u-42" se eliminaron
		Cuando un visitante se registra con "ana@yimall.co" y "ana.gomez"
		Entonces se crea una cuenta pendiente con ambos

	@FR-035 @BR-017
	Escenario: El sub no se reutiliza
		Dado los datos de "u-42" se eliminaron
		Cuando se crea una cuenta con "ana@yimall.co"
		Entonces su "sub" es distinto del de "u-42"

	@NFR-015 @BR-028
	Escenario: Copias de seguridad
		Cuando se inspeccionan las copias de seguridad
		Entonces ninguna con datos personales tiene más de 90 días
```

## Reglas de negocio aplicadas

- BR-014: el borrado desactiva al instante y tiene 30 días de gracia; quién lo cancela depende de quién lo pidió; una cuenta pendiente borrada por el administrador pasa al instante a `borrada`.
- BR-023: una cuenta administradora pierde el rol `admin` al eliminarse sus datos.
- BR-017: `sub` UUID versión 4 opaco, inmutable y nunca reutilizado.
- BR-028: correo y alias quedan libres al eliminar los datos; la aceptación se conserva; las copias caducan a los 90 días.

## Notas de UX/UI

N/A — proceso interno sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Cuenta `borrada` | `sub` y aceptaciones | Sección 12 del SPEC |

## Fuera del alcance de esta historia

- Retención de la auditoría → [US-022](US-022-audit-trail-and-admin-query.md)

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
