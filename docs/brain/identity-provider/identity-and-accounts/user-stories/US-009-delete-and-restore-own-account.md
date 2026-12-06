# US-009 — Borrar mi cuenta y poder arrepentirme

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-023, FR-030, FR-031, FR-032, FR-033, BR-011, BR-014 |
| Depende de | [US-006](US-006-view-and-edit-profile.md), [US-014](US-014-account-deactivation-notices.md) |

## Historia

**Como** usuario final
**quiero** borrar mi cuenta y tener 30 días para cancelarlo
**para** ejercer mi derecho de supresión sin perder la cuenta por error.

## Contexto

La cuenta deja de funcionar al instante. Como no se puede iniciar sesión durante la gracia, la cancelación usa un enlace enviado por correo.

## Criterios de aceptación

```gherkin
# language: es
Característica: Borrado de la cuenta propia

	Antecedentes:
		Dado la cuenta activa "u-42" con correo "ana@yimall.co"

	@FR-023 @BR-011
	Escenario: Autenticación antigua
		Dado el "auth_time" del usuario fue hace 20 minutos
		Cuando inicia el borrado
		Entonces se pide a "authorization" una autenticación nueva con "max_age=300"

	@FR-030 @BR-014
	Escenario: Confirmar el borrado
		Cuando el usuario confirma el borrado el 2026-12-02 a las 10:00 UTC
		Entonces "u-42" queda "en borrado"
		Y su eliminación es el 2027-01-01 a las 10:00 UTC

	@FR-031 @BR-014
	Escenario: Correo con el enlace de cancelación
		Cuando el usuario confirma el borrado
		Entonces "ana@yimall.co" recibe la fecha de eliminación y un enlace de cancelación de un solo uso

	@FR-032 @BR-014
	Escenario: Cancelar el borrado
		Dado "u-42" está en borrado a petición del usuario desde hace 10 días
		Cuando el usuario confirma la cancelación desde el enlace
		Entonces "u-42" queda "activa"

	@FR-033 @BR-014
	Esquema del escenario: Enlace no válido
		Cuando se abre un enlace de cancelación que <situación>
		Entonces se muestra la página de error
		Y la cuenta no cambia

		Ejemplos:
			| situación                |
			| caducó                   |
			| ya se usó                |
			| no existe                |
```

## Reglas de negocio aplicadas

- BR-011: una operación sensible exige una autenticación de 5 minutos o menos, con el segundo factor si lo hay.
- BR-014: el borrado desactiva al instante y tiene 30 días de gracia; quién lo cancela depende de quién lo pidió; una cuenta pendiente borrada por el administrador pasa al instante a `borrada`.

## Notas de UX/UI

Pantallas «Borrar la cuenta» y «Cancelar el borrado». Abrir el enlace no cancela: hay que confirmarlo, para que un escáner de correo no lo active.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Enlace de cancelación | un solo uso; hasta la fecha de eliminación | Se guarda solo su hash |

## Fuera del alcance de esta historia

- Eliminar los datos → [US-010](US-010-personal-data-erasure.md)
- Borrado por el administrador → [US-021](US-021-admin-account-lifecycle.md)
- Administrador que intenta borrarse → [US-018](US-018-administrator-role-management.md)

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
