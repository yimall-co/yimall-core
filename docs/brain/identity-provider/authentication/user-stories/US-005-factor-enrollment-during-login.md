# US-005 — Inscribir un factor durante el inicio de sesión

| Campo | Valor |
|---|---|
| Estado | `ready` (re-aprobada el 2026-12-16) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-017, FR-040, FR-041, FR-042, FR-043, FR-044, FR-045, BR-001, BR-004, BR-005, BR-009, BR-024 |
| Depende de | [US-003](US-003-password-login.md), [US-004](US-004-second-factor.md) |

## Historia

**Como** usuario final sin segundo factor
**quiero** inscribir un factor en el momento cuando una aplicación exige doble factor
**para** poder entrar en esa aplicación sin salir del flujo y dejar mi cuenta protegida desde entonces.

## Contexto

Si la solicitud pide `mfa` y el usuario no tiene factor, se le inscribe durante el inicio de sesión (BR-004): tras la contraseña (FR-028) o, si ya tenía una sesión `pwd`, tras volver a introducir la contraseña (FR-017, BR-024). Puede elegir TOTP (QR y clave en texto) o código por correo. La inscripción se confirma con un código válido; los factores y los 10 códigos de respaldo los guarda `identity-and-accounts` (BR-001, BR-009). El aviso de seguridad de inscripción está en [US-011](US-011-security-notifications.md).

## Criterios de aceptación

```gherkin
# language: es
Característica: Inscripción de factor durante el inicio de sesión

	Antecedentes:
		Dado la cuenta activa "u-42" con correo "ana@yimall.co" sin factores inscritos
		Y una solicitud pendiente "req-1" vigente del cliente "app-web" con "acr_values=mfa"

	@FR-017 @BR-024
	Escenario: Sesión pwd sin factor y mfa pedido exige de nuevo la contraseña
		Dado la sesión válida "s-1" de "u-42" con "acr=pwd"
		Cuando se procesa "req-1"
		Entonces se muestra la pantalla de inicio de sesión con "ana@yimall.co" prellenado
		Y tras la contraseña correcta se muestra la pantalla de inscripción de factor

	@FR-040
	Escenario: La inscripción ofrece TOTP y código por correo
		Dado el usuario introdujo la contraseña correcta de "u-42"
		Cuando se muestra la pantalla de inscripción de factor
		Entonces se ofrecen TOTP y código por correo

	@FR-041
	Escenario: TOTP muestra el secreto como QR y como texto
		Cuando el usuario elige TOTP
		Entonces "identity-and-accounts" genera un secreto nuevo y lo guarda como pendiente
		Y se muestra como código QR y como clave en texto

	@FR-042 @BR-001
	Esquema del escenario: Confirmación del TOTP
		Dado el usuario eligió TOTP y configuró su app autenticadora
		Cuando envía <código>
		Entonces <resultado>

		Ejemplos:
			| código                                | resultado                                                     |
			| el código del paso actual             | se pide a "identity-and-accounts" que confirme el factor pendiente y registre ese código como usado |
			| un código de un paso 2 veces anterior | se rechaza y no se guarda ningún factor                       |

	@FR-043 @BR-001
	Escenario: Inscripción del código por correo
		Cuando el usuario elige código por correo
		Entonces se envía a "ana@yimall.co" un código de 6 dígitos válido 10 minutos
		Y al enviar ese código se pide a "identity-and-accounts" que guarde el factor de correo

	@FR-044 @BR-009
	Escenario: El primer factor genera 10 códigos de respaldo
		Cuando se guarda el primer factor de "u-42"
		Entonces se generan 10 códigos de respaldo
		Y se muestran una sola vez
		Y se pide a "identity-and-accounts" que los guarde

	@FR-045 @BR-005
	Escenario: La inscripción confirmada autentica con mfa
		Cuando la inscripción del factor se confirma
		Entonces el usuario queda autenticado con "acr=mfa" y "amr=[\"pwd\",\"otp\",\"mfa\"]"
```

## Reglas de negocio aplicadas

- BR-001: `identity-and-accounts` guarda factores y códigos de respaldo.
- BR-004: con `mfa` pedido y sin factor, se inscribe en el momento.
- BR-005: inscripción confirmada → `acr` `mfa`, `amr` `["pwd","otp","mfa"]`.
- BR-009: 10 códigos de respaldo al inscribir el primer factor; TOTP según RFC 6238.
- BR-024: inscribir sobre una sesión `pwd` exige volver a introducir la contraseña.

## Notas de UX/UI

Pantalla «Inscripción de factor» (sección 9 del SPEC): elegir TOTP (QR y clave en texto, alternativa accesible al QR) o correo; confirmar con un código; mostrar los 10 códigos de respaldo una sola vez; cancelar.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Secreto TOTP | lo genera `identity-and-accounts` con generador criptográfico (NFR-005) | Nunca en logs ni auditoría (NFR-007) |
| Código de confirmación | TOTP (BR-009, con el secreto recién generado) o código por correo (FR-030) | — |
| Códigos de respaldo | 10, un solo uso | Se muestran una sola vez |
| `identity-and-accounts` | iniciar y confirmar la inscripción TOTP; guardar factor de correo; guardar códigos de respaldo | FR-041 y FR-042 de `identity-and-accounts` |

## Fuera del alcance de esta historia

- Inscripción voluntaria, quitar factores o regenerar códigos fuera del inicio de sesión → [PROP-006](../proposals/PROP-006-factor-self-management.md)
- Aviso de seguridad por inscripción → [US-011](US-011-security-notifications.md)
- `prompt=none` cuando hace falta la inscripción → [US-002](US-002-account-resolution-sso-and-prompt.md) (FR-021)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el usuario accede a aplicaciones que exigen `mfa`.
- [x] **Estimable** — factores y pasos definidos.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio se verifica con pruebas o inspección.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (2026-12-16).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
