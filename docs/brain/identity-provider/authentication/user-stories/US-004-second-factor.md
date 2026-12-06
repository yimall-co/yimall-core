# US-004 — Verificar el segundo factor

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-029, FR-030, FR-031, FR-032, FR-033, FR-034, FR-035, FR-036, FR-037, FR-038, FR-039, BR-001, BR-005, BR-008, BR-009, BR-017, BR-029 |
| Depende de | [US-003](US-003-password-login.md) |

## Historia

**Como** usuario final con un factor inscrito
**quiero** confirmar mi identidad con un código de mi app autenticadora, un código por correo o un código de respaldo después de la contraseña
**para** que nadie pueda entrar en mi cuenta aunque conozca mi contraseña.

## Contexto

Tras la contraseña correcta, si el usuario tiene al menos un factor, se le pide el segundo factor (FR-027, BR-004). La pantalla ofrece solo los factores inscritos y, si los tiene, el código de respaldo. Código por correo: 6 dígitos, 10 minutos, un solo uso, invalidado tras 5 intentos fallidos o al generar otro, máximo 3 envíos cada 15 minutos por cuenta, sumando todos los propósitos: segundo factor, inscripción y recuperación (BR-008, BR-029). TOTP: RFC 6238, SHA-1, 6 dígitos, paso de 30 segundos, ±1 paso, sin reutilizar (BR-009). Los códigos de respaldo los guarda y marca como usados `identity-and-accounts` (BR-001). Si el correo falla, nunca se omite el segundo factor (BR-017).

## Criterios de aceptación

```gherkin
# language: es
Característica: Segundo factor

	Antecedentes:
		Dado una solicitud pendiente "req-1" vigente del cliente "app-web"
		Y la cuenta activa "u-42" con correo "ana@yimall.co"
		Y el usuario introdujo la contraseña correcta de "u-42"

	@FR-029 @BR-009
	Esquema del escenario: Solo se ofrecen los factores inscritos
		Dado "u-42" tiene inscritos <factores> y <respaldo>
		Cuando se muestra la pantalla de segundo factor
		Entonces se ofrecen <opciones>

		Ejemplos:
			| factores               | respaldo                     | opciones                                                          |
			| TOTP                   | 10 códigos de respaldo sin usar | código de la app y código de respaldo                          |
			| código por correo      | 10 códigos de respaldo sin usar | enviar código por correo y código de respaldo                  |
			| TOTP y código por correo | ningún código de respaldo sin usar | código de la app y enviar código por correo                |

	@FR-030 @BR-008
	Escenario: Envío de un código por correo
		Dado "u-42" tiene inscrito el código por correo
		Cuando el usuario pide un código por correo a las 10:00 UTC
		Entonces se envía a "ana@yimall.co" un código de 6 dígitos
		Y el código es válido hasta las 10:10 UTC

	@FR-031 @BR-008
	Escenario: Un código nuevo invalida el anterior
		Dado se envió a "ana@yimall.co" el código "118204" sin usar
		Cuando el usuario pide otro código por correo y recibe "530771"
		Entonces el código "118204" se rechaza
		Y el código "530771" se acepta

	@FR-032 @BR-008
	Escenario: Cuarto envío en 15 minutos
		Dado "u-42" recibió códigos por correo a las 10:00, 10:04 y 10:08 UTC
		Cuando el usuario pide otro código a las 10:10 UTC
		Entonces se rechaza el envío
		Y se indica que puede pedir otro a partir de las 10:15 UTC

	@FR-032 @BR-008 @BR-029
	Escenario: El límite de envíos se comparte entre todos los propósitos
		Dado "u-42" recibió un código de recuperación a las 10:00 UTC
		Y un código de inscripción a las 10:04 UTC
		Y un código de segundo factor a las 10:08 UTC
		Cuando el usuario pide un código de segundo factor a las 10:10 UTC
		Entonces se rechaza el envío
		Y se indica que puede pedir otro a partir de las 10:15 UTC

	@FR-033 @BR-008
	Esquema del escenario: Código por correo usado o expirado
		Dado el código "118204" enviado a las 10:00 UTC <estado>
		Cuando el usuario envía "118204" a las <hora>
		Entonces el código se rechaza

		Ejemplos:
			| estado                    | hora      |
			| ya se usó a las 10:01 UTC | 10:02 UTC |
			| no se usó                 | 10:11 UTC |

	@FR-034 @BR-008
	Escenario: Cinco intentos fallidos invalidan el código
		Dado el código vigente "118204"
		Y el usuario envió 5 códigos incorrectos para él
		Cuando el usuario envía "118204"
		Entonces el código se rechaza

	@FR-035 @BR-009
	Esquema del escenario: Tolerancia de un paso en TOTP
		Dado "u-42" tiene inscrito un factor TOTP
		Cuando el usuario envía el código TOTP del paso <paso>
		Entonces se pide a "identity-and-accounts" que lo compruebe
		Y el código <resultado>

		Ejemplos:
			| paso       | resultado   |
			| actual     | se acepta   |
			| anterior   | se acepta   |
			| siguiente  | se acepta   |
			| actual - 2 | se rechaza  |
			| actual + 2 | se rechaza  |

	@FR-036 @BR-009
	Escenario: Un TOTP no se reutiliza en el mismo paso
		Dado "u-42" tiene inscrito un factor TOTP
		Y el código "492039" fue aceptado para "u-42" en el paso actual
		Cuando se envía otra vez "492039" en el mismo paso e "identity-and-accounts" responde que no es válido
		Entonces el código se rechaza

	@FR-037 @BR-001 @BR-009
	Escenario: Código de respaldo válido y luego reutilizado
		Dado "u-42" tiene el código de respaldo sin usar "respaldo-1"
		Cuando el usuario envía "respaldo-1"
		Entonces se acepta
		Y se pide a "identity-and-accounts" que marque "respaldo-1" como usado
		Pero si vuelve a enviarlo en otro inicio de sesión se rechaza

	@FR-038 @BR-005
	Esquema del escenario: Segundo factor correcto autentica con mfa
		Cuando el usuario envía un <factor> correcto
		Entonces el usuario queda autenticado con "acr=mfa" y "amr=[\"pwd\",\"otp\",\"mfa\"]"

		Ejemplos:
			| factor             |
			| código TOTP        |
			| código por correo  |
			| código de respaldo |

	@FR-039 @BR-017
	Escenario: Falla el envío del código por correo
		Dado "u-42" tiene inscritos el código por correo y TOTP
		Y el proveedor de correo no acepta el envío
		Cuando el usuario pide un código por correo
		Entonces se informa al usuario que no se pudo enviar el código
		Y se le ofrece el código de la app
		Y el usuario no queda autenticado
```

## Reglas de negocio aplicadas

- BR-001: los códigos de respaldo los guarda y marca `identity-and-accounts`.
- BR-005: contraseña y segundo factor → `acr` `mfa`, `amr` `["pwd","otp","mfa"]`.
- BR-008: código por correo de 6 dígitos, 10 minutos, un solo uso, 5 intentos, 3 envíos cada 15 minutos por cuenta, sumando todos los propósitos.
- BR-009: TOTP SHA-1, 6 dígitos, 30 segundos, ±1 paso, sin reutilizar; lo comprueba `identity-and-accounts`.
- BR-029: el límite de 3 códigos por correo es uno solo por cuenta para todos los propósitos.
- BR-017: si falla el correo de un código se ofrecen los otros factores; nunca se omite el segundo factor.

## Notas de UX/UI

Pantalla «Segundo factor» (sección 9 del SPEC): factores inscritos (código de la app, enviar código por correo, usar un código de respaldo) y cancelar. El rechazo del 4.º envío indica la hora a partir de la cual se puede pedir otro.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Código por correo | 6 dígitos; 10 min; ≤ 5 intentos; ≤ 3 envíos en 15 min por cuenta, sumando todos los propósitos | Se guarda solo su hash (sección 12) |
| Código TOTP | 6 dígitos; paso 30 s; ±1 | RFC 6238; FR-088 y FR-089 de `identity-and-accounts` |
| Código de respaldo | un solo uso | Marcado en `identity-and-accounts` |
| Proveedor de correo | SMTP | Fallo → FR-039 |

## Fuera del alcance de esta historia

- Inscribir un factor → [US-005](US-005-factor-enrollment-during-login.md)
- Conteo de fallos y bloqueo del par (identificador, IP) → [US-010](US-010-failed-attempts-lockout.md)
- Segundo factor en la recuperación de contraseña → [US-009](US-009-password-recovery.md)
- Código por SMS → [PROP-001](../proposals/PROP-001-sms-otp.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — protege la cuenta aunque se filtre la contraseña.
- [x] **Estimable** — parámetros de cada factor definidos.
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
