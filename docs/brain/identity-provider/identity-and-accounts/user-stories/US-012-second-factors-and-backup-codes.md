# US-012 — Custodiar y comprobar los factores

| Campo | Valor |
|---|---|
| Estado | `ready` (re-aprobada el 2026-12-16) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-040, FR-041, FR-042, FR-043, FR-044, FR-088, FR-089, FR-127, FR-128, FR-129, FR-130, BR-029 |
| Depende de | [US-011](US-011-password-verification-for-authentication.md) |

## Historia

**Como** `authentication`
**quiero** que el dueño de las cuentas guarde y compruebe los factores y los códigos de respaldo
**para** pedir el segundo factor sin recibir el secreto TOTP.

## Contexto

Este contexto genera el secreto TOTP, lo guarda como pendiente y lo entrega una sola vez a `authentication`, que lo muestra y envía el primer código para confirmar. Desde entonces el secreto no sale de este contexto.

## Criterios de aceptación

```gherkin
# language: es
Característica: Factores y códigos de respaldo

	Antecedentes:
		Dado la cuenta activa "u-42"

	@FR-041 @FR-040
	Escenario: Guardar y listar el factor de correo
		Cuando "authentication" pide guardar un factor "correo" para "u-42"
		Entonces al pedir sus factores recibe el tipo "correo"

	@FR-127
	Escenario: Iniciar la inscripción TOTP
		Cuando "authentication" pide iniciar la inscripción TOTP de "u-42"
		Entonces recibe un secreto nuevo y su URI "otpauth"
		Y el factor queda pendiente

	@FR-127
	Escenario: Una inscripción nueva sustituye a la pendiente
		Dado "u-42" tiene una inscripción TOTP pendiente
		Cuando "authentication" pide iniciarla de nuevo
		Entonces solo el secreto nuevo permite confirmar

	@FR-128 @FR-040
	Escenario: Confirmar la inscripción TOTP
		Dado "u-42" tiene una inscripción TOTP pendiente
		Cuando "authentication" envía un código válido de su secreto
		Entonces al pedir sus factores recibe el tipo "totp"

	@FR-129
	Escenario: Cuenta con TOTP ya activo
		Dado "u-42" tiene un factor TOTP
		Cuando "authentication" pide iniciar la inscripción TOTP
		Entonces la petición se rechaza
		Y el factor no cambia

	@FR-130
	Esquema del escenario: Confirmación rechazada
		Dado <situación>
		Cuando "authentication" envía <código>
		Entonces la confirmación se rechaza
		Y no se activa ningún factor

		Ejemplos:
			| situación                                  | código               |
			| "u-42" tiene una inscripción TOTP pendiente | un código no válido  |
			| "u-42" no tiene inscripción pendiente       | un código cualquiera |

	@FR-040
	Escenario: Cuenta sin factores
		Cuando "authentication" pide los factores de "u-42"
		Entonces recibe una lista vacía

	@FR-088 @BR-029
	Escenario: Código TOTP válido
		Dado "u-42" tiene un factor TOTP
		Cuando "authentication" envía el código del paso actual
		Entonces recibe que es válido
		Y la respuesta no contiene el secreto

	@FR-088
	Escenario: Código TOTP fuera de tolerancia
		Dado "u-42" tiene un factor TOTP
		Cuando "authentication" envía el código de hace 2 pasos
		Entonces recibe que no es válido

	@FR-089 @BR-029
	Esquema del escenario: Código TOTP reutilizado
		Dado el código "123456" de "u-42" ya se aceptó en <momento>
		Cuando "authentication" lo envía de nuevo dentro de su ventana
		Entonces recibe que no es válido

		Ejemplos:
			| momento                       |
			| un inicio de sesión           |
			| la inscripción del factor     |

	@FR-042
	Escenario: Guardar códigos de respaldo
		Dado "u-42" tiene 10 códigos de respaldo
		Cuando "authentication" pide guardar 10 nuevos
		Entonces solo los nuevos son válidos

	@FR-043
	Escenario: Usar un código de respaldo
		Cuando "authentication" presenta un código sin usar de "u-42"
		Entonces queda marcado como usado y recibe la confirmación

	@FR-044
	Escenario: El mismo código dos veces a la vez
		Cuando llegan a la vez dos solicitudes con el mismo código de respaldo
		Entonces solo una recibe la confirmación
	@FR-043 @FR-044
	Esquema del escenario: Código de respaldo inexistente o ya usado
		Cuando "authentication" presenta para "u-42" <código>
		Entonces no recibe la confirmación
		Y ningún código de "u-42" cambia

		Ejemplos:
			| código                                  |
			| un código que no es de "u-42"           |
			| un código de "u-42" ya marcado como usado |
```

## Reglas de negocio aplicadas

- BR-029: este contexto comprueba el TOTP y evita su reutilización; el secreto no sale de aquí.

## Notas de UX/UI

N/A — interfaz interna sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Iniciar inscripción TOTP | `sub` → secreto y URI `otpauth` | FR-127, FR-129 |
| Confirmar inscripción TOTP | `sub`, código → activado o rechazado | FR-128, FR-130, FR-089 |
| Guardar factor de correo | `sub` | FR-041 |
| Comprobar TOTP | `sub`, código → válido o no | SHA-1, 6 dígitos, 30 segundos, ±1 paso (BR-009 de `authentication`) |

## Fuera del alcance de esta historia

- Código por correo como factor: lo genera y comprueba `authentication`
- Cifrado del secreto → [US-024](US-024-quality-and-non-functional.md)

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
- [x] Aprobada por el usuario o responsable de producto (2026-12-16).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
