# US-024 — Cumplir los requisitos de calidad del servicio de cuentas

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | NFR-001, NFR-002, NFR-003, NFR-004, NFR-005, NFR-006, NFR-007, NFR-008, NFR-009, NFR-010, NFR-011, NFR-012, NFR-013, NFR-014, BR-025, BR-026 |
| Depende de | [US-001](US-001-self-registration.md), [US-002](US-002-email-verification.md), [US-003](US-003-repeated-registration-and-rate-limit.md), [US-004](US-004-profile-and-password-validation.md), [US-005](US-005-profile-picture.md), [US-006](US-006-view-and-edit-profile.md), [US-007](US-007-change-email.md), [US-008](US-008-change-password.md), [US-009](US-009-delete-and-restore-own-account.md), [US-010](US-010-personal-data-erasure.md), [US-011](US-011-password-verification-for-authentication.md), [US-012](US-012-second-factors-and-backup-codes.md), [US-013](US-013-account-data-for-authorization.md), [US-014](US-014-account-deactivation-notices.md), [US-015](US-015-admin-creation-and-invitation.md), [US-016](US-016-terms-re-acceptance.md), [US-017](US-017-administrator-check.md), [US-018](US-018-administrator-role-management.md), [US-019](US-019-admin-account-queries.md), [US-020](US-020-admin-edit-account-and-factors.md), [US-021](US-021-admin-account-lifecycle.md), [US-022](US-022-audit-trail-and-admin-query.md), [US-023](US-023-email-delivery-failures.md) |

## Historia

**Como** usuario final
**quiero** que mis datos y credenciales estén protegidos y las páginas sean rápidas, accesibles y en español
**para** gestionar mi cuenta con confianza desde cualquier navegador.

## Contexto

Historia transversal que se verifica sobre las demás. NFR-015 (copias de seguridad) está en [US-010](US-010-personal-data-erasure.md). Se mantiene como historia transversal, igual que en los demás contextos (decisión del usuario, 2026-12-06). NFR-003 (99,9 % mensual) se verifica por análisis tras un mes en producción: queda fuera de la definición de terminado de la iteración.

## Criterios de aceptación

```gherkin
# language: es
Característica: Calidad del servicio de cuentas

	@NFR-001 @NFR-002
	Esquema del escenario: Rendimiento
		Dado una carga sostenida de <carga> solicitudes por segundo de <operación>
		Cuando se mide la respuesta
		Entonces el p95 es menor o igual a <umbral> ms

		Ejemplos:
			| carga | operación                     | umbral |
			| 50    | verificación de contraseñas   | 300    |
			| 200   | consultas internas            | 100    |

	@NFR-003
	Escenario: Disponibilidad
		Dado el servicio de cuentas lleva un mes completo en producción
		Cuando se analiza la disponibilidad de ese mes
		Entonces es al menos del 99,9 %

	@NFR-004 @NFR-005 @NFR-006 @BR-026
	Escenario: Credenciales guardadas
		Cuando se inspecciona la base de datos
		Entonces todas las contraseñas usan Argon2id con al menos 19 MiB, 2 iteraciones y paralelismo 1
		Y los códigos de respaldo solo están como hash
		Y los secretos TOTP están cifrados con una clave que no está en la base de datos

	@NFR-007
	Escenario: Tiempo equivalente
		Dado 1.000 intentos con un correo inexistente y 1.000 con una contraseña incorrecta
		Cuando se comparan sus p95
		Entonces la diferencia es menor o igual a 50 ms

	@NFR-008
	Escenario: Sin secretos en los registros
		Cuando se buscan contraseñas, códigos, secretos y enlaces en los logs y la auditoría de las pruebas
		Entonces hay 0 apariciones

	@NFR-009 @NFR-010
	Escenario: Accesibilidad e idioma
		Cuando se revisan las pantallas y los correos
		Entonces las pantallas tienen 0 incumplimientos de WCAG 2.2 AA
		Y el 100 % de los textos está en español

	@NFR-011 @NFR-012
	Escenario: Formularios
		Cuando se prueban todos los flujos con JavaScript desactivado
		Entonces se completan
		Y todo formulario sin un token CSRF válido se rechaza

	@NFR-013 @BR-025
	Escenario: Auditoría inmutable
		Cuando se inspecciona la auditoría
		Entonces no hay eventos borrados ni modificados ni una política de expiración

	@NFR-014
	Escenario: Solo TLS
		Cuando se hace una petición sin TLS
		Entonces no se sirve ninguna respuesta
```

## Reglas de negocio aplicadas

- BR-025: auditoría indefinida con `sub`, IP y navegador, sin datos del perfil.
- BR-026: Argon2id para contraseñas, hash para códigos de respaldo y cifrado para el secreto TOTP.

## Notas de UX/UI

Aplica a todas las pantallas de la sección 9 del SPEC.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Argon2id | ≥ 19 MiB, 2 iteraciones, paralelismo 1 | NFR-004 |

## Fuera del alcance de esta historia

- Comportamiento funcional → [US-001](US-001-self-registration.md) a [US-023](US-023-email-delivery-failures.md)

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

- [ ] Todos los criterios de aceptación verificados, salvo NFR-003, que se verifica por análisis tras un mes en producción.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
