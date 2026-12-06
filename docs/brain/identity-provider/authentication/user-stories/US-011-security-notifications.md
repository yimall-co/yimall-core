# US-011 — Recibir avisos de seguridad por correo

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-073, FR-074, FR-075, FR-076, BR-016, BR-017, BR-029, BR-030 |
| Depende de | [US-003](US-003-password-login.md), [US-005](US-005-factor-enrollment-during-login.md), [US-009](US-009-password-recovery.md) |

## Historia

**Como** usuario final
**quiero** recibir un correo cuando alguien entra en mi cuenta desde un navegador nuevo, cuando cambia mi contraseña o cuando se inscribe un factor
**para** darme cuenta a tiempo si alguien más está usando mi cuenta.

## Contexto

Avisos de seguridad (BR-016): navegador nuevo, bloqueo por intentos (FR-072, en [US-010](US-010-failed-attempts-lockout.md)), cambio de contraseña e inscripción de factor. Un navegador es conocido para una cuenta durante 90 días contados desde la última autenticación con credenciales de esa cuenta en él; el SSO no renueva el plazo (FR-074, BR-029); se identifica con una cookie persistente propia (sección 12 del SPEC). Si el envío de un aviso falla, el flujo continúa sin reintento y el fallo se registra en la auditoría (BR-017).

## Criterios de aceptación

```gherkin
# language: es
Característica: Avisos de seguridad

	Antecedentes:
		Dado la cuenta activa "u-42" con correo "ana@yimall.co"

	@FR-073 @BR-016
	Esquema del escenario: Aviso de navegador nuevo
		Dado el navegador "nav-1" <historial>
		Cuando "u-42" se autentica con credenciales desde "nav-1" el 2026-11-26
		Entonces <aviso>

		Ejemplos:
			| historial                                                   | aviso                                                  |
			| nunca se usó con "u-42"                                     | se envía a "ana@yimall.co" un aviso de navegador nuevo |
			| se usó con "u-42" por última vez el 2026-10-01              | no se envía ningún aviso                               |
			| se usó con "u-42" por última vez el 2026-08-27              | se envía a "ana@yimall.co" un aviso de navegador nuevo |

	@FR-074 @BR-016
	Escenario: Autenticarse marca el navegador como conocido 90 días
		Cuando "u-42" se autentica con credenciales desde "nav-1" el 2026-11-26
		Entonces "nav-1" queda como conocido para "u-42" hasta el 2027-02-24

	@FR-074 @BR-016 @BR-029
	Escenario: El SSO no renueva el plazo de navegador conocido
		Dado "u-42" se autenticó con credenciales desde "nav-1" por última vez el 2026-09-01
		Y "u-42" usó "nav-1" por SSO, sin credenciales, el 2026-11-25
		Cuando "u-42" se autentica con credenciales desde "nav-1" el 2026-12-01
		Entonces se envía a "ana@yimall.co" un aviso de navegador nuevo
		Y "nav-1" queda como conocido para "u-42" hasta el 2027-03-01

	@FR-075 @BR-016
	Esquema del escenario: Aviso por cambio de contraseña o inscripción de factor
		Cuando <evento>
		Entonces se envía a "ana@yimall.co" un aviso de seguridad de <tipo>

		Ejemplos:
			| evento                                                     | tipo                   |
			| "identity-and-accounts" guarda la nueva contraseña de "u-42" | cambio de contraseña |
			| "identity-and-accounts" guarda un factor TOTP de "u-42"      | inscripción de factor |
			| "identity-and-accounts" guarda un factor de correo de "u-42" | inscripción de factor |

	@FR-076 @BR-017
	Escenario: Falla el envío de un aviso
		Dado el proveedor de correo no acepta el envío
		Cuando "u-42" se autentica desde un navegador nuevo
		Entonces el flujo continúa y el resultado se devuelve a "authorization"
		Y no se reintenta el envío
		Y se registra en la auditoría un evento de fallo de aviso de seguridad

	@FR-075 @BR-016 @BR-030
	Escenario: Aviso por un cambio desde las páginas de cuenta
		Cuando "identity-and-accounts" pide cerrar las sesiones de "u-42" por un cambio de contraseña
		Entonces se envía a "ana@yimall.co" un aviso de seguridad de cambio de contraseña
```

## Reglas de negocio aplicadas

- BR-016: avisos de navegador nuevo, bloqueo, cambio de contraseña e inscripción de factor; navegador conocido durante 90 días desde la última autenticación con credenciales en él.
- BR-029: el plazo de navegador conocido solo lo renueva la autenticación con credenciales, no el SSO.
- BR-017: si falla un aviso de seguridad, el flujo continúa sin reintento y se audita.
- BR-030: el cambio de contraseña desde las páginas de cuenta también se avisa.

## Notas de UX/UI

Correos informativos en español (BR-021). El contenido exacto de cada correo no lo define el SPEC.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Navegador conocido | identificador ≥ 128 bits en cookie persistente propia; `sub`; última autenticación con credenciales | Expira a los 90 días de la última autenticación con credenciales; el SSO no lo renueva |
| Aviso de seguridad | correo por SMTP | Navegador nuevo, bloqueo, cambio de contraseña, inscripción de factor |

## Fuera del alcance de esta historia

- Aviso por bloqueo → [US-010](US-010-failed-attempts-lockout.md) (FR-072)
- Evento de auditoría y su formato → [US-013](US-013-audit-trail-and-admin-query.md)
- Autenticación adaptativa por riesgo → [PROP-005](../proposals/PROP-005-risk-based-authentication.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no el contenido del correo.
- [x] **Valiosa** — el usuario detecta usos no autorizados.
- [x] **Estimable** — eventos y retención definidos.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio se verifica con pruebas.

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
