# US-003 — Iniciar sesión con identificador y contraseña

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-022, FR-023, FR-024, FR-025, FR-026, FR-027, FR-028, BR-001, BR-003, BR-004, BR-005, BR-012 |
| Depende de | [US-001](US-001-authorization-contract.md) |

## Historia

**Como** usuario final
**quiero** iniciar sesión con mi correo o teléfono y mi contraseña
**para** acceder a las aplicaciones de Trucker sin que nadie pueda averiguar qué cuentas existen.

## Contexto

La pantalla de inicio de sesión pide identificador (correo o teléfono, BR-003) y contraseña, y ofrece «recordarme», el enlace «¿olvidaste tu contraseña?» y cancelar. El servicio de autenticación no guarda credenciales: pide a `identity-and-accounts` que busque la cuenta y verifique la contraseña (BR-001). Cuenta inexistente y contraseña incorrecta producen el mismo mensaje (BR-012; el tiempo equivalente es NFR-006, en [US-015](US-015-quality-and-non-functional.md)). Con la contraseña correcta, el siguiente paso depende de si el usuario tiene factor y de si la solicitud pide `mfa` (BR-004).

## Criterios de aceptación

```gherkin
# language: es
Característica: Inicio de sesión con contraseña

	Antecedentes:
		Dado una solicitud pendiente "req-1" vigente del cliente "app-web"
		Y la cuenta activa "u-42" con correo "ana@trucker.co" y contraseña "Camion#2026"

	@FR-022
	Escenario: Contenido de la pantalla de inicio de sesión
		Cuando se muestra la pantalla de inicio de sesión para "req-1"
		Entonces la pantalla pide el identificador y la contraseña
		Y ofrece «recordarme», el enlace «¿olvidaste tu contraseña?» y cancelar

	@FR-023 @BR-001
	Escenario: Se delega la verificación en identity-and-accounts
		Cuando el usuario envía "ana@trucker.co" y "Camion#2026"
		Entonces se pide a "identity-and-accounts" que busque la cuenta por "ana@trucker.co" y verifique la contraseña

	@FR-024 @BR-012
	Esquema del escenario: Mismo mensaje para cuenta inexistente y contraseña incorrecta
		Cuando el usuario envía "<identificador>" y "<contraseña>"
		Entonces se muestra el mensaje «credenciales incorrectas»
		Y el usuario no queda autenticado

		Ejemplos:
			| identificador     | contraseña  |
			| nadie@trucker.co  | Camion#2026 |
			| ana@trucker.co    | Otra#2026   |
			|                   |             |

	@FR-024 @BR-012
	Escenario: Cuenta desactivada con contraseña incorrecta no revela el estado
		Dado la cuenta "u-7" con correo "luis@trucker.co" está desactivada
		Cuando el usuario envía "luis@trucker.co" y una contraseña incorrecta
		Entonces se muestra el mensaje «credenciales incorrectas»

	@FR-025 @BR-012
	Escenario: Cuenta desactivada con contraseña correcta
		Dado la cuenta "u-7" con correo "luis@trucker.co" y contraseña "Ruta#2026" está desactivada
		Cuando el usuario envía "luis@trucker.co" y "Ruta#2026"
		Entonces se muestra un mensaje de cuenta desactivada
		Y el usuario no queda autenticado

	@FR-026 @BR-004 @BR-005
	Escenario: Sin factor y sin mfa pedido se autentica con pwd
		Dado "u-42" no tiene factores inscritos
		Y "req-1" no pide "mfa"
		Cuando el usuario envía "ana@trucker.co" y "Camion#2026"
		Entonces el usuario queda autenticado con "acr=pwd" y "amr=[\"pwd\"]"

	@FR-027 @BR-004
	Escenario: Con un factor inscrito se pide el segundo factor
		Dado "u-42" tiene inscrito un factor TOTP
		Y "req-1" no pide "mfa"
		Cuando el usuario envía "ana@trucker.co" y "Camion#2026"
		Entonces se muestra la pantalla de segundo factor

	@FR-028 @BR-004
	Escenario: Sin factor y con mfa pedido se lleva a la inscripción
		Dado "u-42" no tiene factores inscritos
		Y "req-1" trae "acr_values=mfa"
		Cuando el usuario envía "ana@trucker.co" y "Camion#2026"
		Entonces se muestra la pantalla de inscripción de factor
```

## Reglas de negocio aplicadas

- BR-001: `identity-and-accounts` guarda y verifica la contraseña.
- BR-003: identificador = correo o teléfono; toda cuenta tiene correo.
- BR-004: el segundo factor se pide siempre que haya uno inscrito; con `mfa` y sin factor, se inscribe.
- BR-005: solo contraseña → `acr` `pwd`, `amr` `["pwd"]`.
- BR-012: mismo mensaje para cuenta inexistente y contraseña incorrecta; mensaje específico para cuenta desactivada con contraseña correcta.

## Notas de UX/UI

Pantalla «Inicio de sesión» de la sección 9 del SPEC: identificador (prellenado si hay hint), contraseña, «recordarme», «¿olvidaste tu contraseña?» y cancelar. Identificador o contraseña vacíos muestran «credenciales incorrectas» sin consultar a `identity-and-accounts` y cuentan como fallo (sección 13 del SPEC; el conteo es [US-010](US-010-failed-attempts-lockout.md)).

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Identificador | correo o teléfono | Formato del teléfono: OQ-004 |
| Contraseña | no vacía | Se envía a `identity-and-accounts` para verificar |
| Respuesta de `identity-and-accounts` | `sub`, estado de la cuenta, factores | Forma exacta: OQ-001 (no bloquea comportamiento) |
| Mensajes | «credenciales incorrectas»; cuenta desactivada | BR-012 |

## Fuera del alcance de esta historia

- Segundo factor → [US-004](US-004-second-factor.md)
- Inscripción de factor → [US-005](US-005-factor-enrollment-during-login.md)
- Crear la sesión y «recordarme» → [US-006](US-006-session-lifecycle.md)
- Bloqueo por intentos fallidos → [US-010](US-010-failed-attempts-lockout.md)
- Tiempo de respuesta equivalente (NFR-006) → [US-015](US-015-quality-and-non-functional.md)

## Preguntas abiertas

- ninguna (OQ-001 solo afecta a la forma del contrato con `identity-and-accounts`, no al comportamiento)

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el usuario puede iniciar sesión.
- [x] **Estimable** — reglas y mensajes definidos.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio se verifica con pruebas o inspección.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (división MVP aprobada el 2026-11-26).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
