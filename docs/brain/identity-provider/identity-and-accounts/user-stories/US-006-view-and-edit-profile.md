# US-006 — Ver y editar mi perfil

| Campo | Valor |
|---|---|
| Estado | `ready` (re-aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-020, FR-021, FR-022, FR-131, FR-132, FR-133, FR-134, FR-135, BR-002, BR-016, BR-018, BR-035 |
| Depende de | [US-004](US-004-profile-and-password-validation.md) |

## Historia

**Como** usuario final
**quiero** ver y corregir mis datos
**para** que las aplicaciones usen datos correctos sin pedir ayuda a soporte.

## Contexto

Las páginas de cuenta son un cliente OpenID Connect propio: usan el flujo normal y el SSO, sin leer la sesión de `authentication` (BR-018). Su sesión vale lo que su access token y se renueva con ese mismo flujo (BR-035; Usuario, 2027-01-01).

## Criterios de aceptación

```gherkin
# language: es
Característica: Mi cuenta

	@FR-020 @BR-018
	Escenario: Entrar sin sesión en las páginas de cuenta
		Dado el usuario no tiene sesión en las páginas de cuenta
		Cuando abre «Mi cuenta»
		Entonces se inicia el flujo de código de autorización con PKCE ante "authorization"

	@FR-131 @FR-132 @BR-035
	Esquema del escenario: La sesión sigue a la de Yimall
		Dado el usuario entró en las páginas de cuenta
		Cuando <suceso>
		Y abre «Mi cuenta»
		Entonces <resultado>

		Ejemplos:
			| suceso                                    | resultado                                   |
			| pasan 15 minutos con la sesión abierta    | vuelve a «Mi cuenta» sin dar credenciales   |
			| se cierra su sesión de "authentication"   | se le pide iniciar sesión                   |
			| un administrador desactiva su cuenta      | no ve los datos de la cuenta                |

	@FR-131
	Escenario: Un access token de otra aplicación no abre «Mi cuenta»
		Dado un access token activo de "u-42" emitido para "app-web"
		Cuando se presenta como sesión de las páginas de cuenta
		Entonces se inicia el flujo de código de autorización

	@FR-133 @FR-134
	Escenario: Aplicaciones con acceso
		Dado el usuario dio acceso a "app-fletes"
		Cuando abre «Mi cuenta»
		Entonces ve "app-fletes" con sus permisos
		Cuando retira su acceso
		Entonces "consent-and-grants" revoca la concesión y «Mi cuenta» ya no la muestra

	@FR-135
	Escenario: Las aplicaciones no se pueden consultar
		Dado "consent-and-grants" no responde
		Cuando el usuario abre «Mi cuenta»
		Entonces ve sus datos y un aviso de que las aplicaciones no se pueden consultar ahora

	@FR-021
	Escenario: Solo veo mi cuenta
		Dado el usuario de "u-42" entró en las páginas de cuenta
		Cuando abre «Mi cuenta»
		Entonces ve los datos de "u-42"
		Y no puede ver ni cambiar los datos de "u-7"

	@FR-022 @BR-002
	Esquema del escenario: Editar un dato
		Cuando el usuario guarda "<campo>" con "<valor>"
		Entonces «Mi cuenta» muestra "<valor>"

		Ejemplos:
			| campo               | valor         |
			| nombre              | Ana María     |
			| alias               | ana.gomez     |
			| fecha de nacimiento | 1990-04-15    |
			| teléfono            | +573001234567 |

	@FR-022 @BR-016
	Escenario: Quitar el teléfono
		Dado la cuenta tiene el teléfono "+573001234567"
		Cuando el usuario lo borra y guarda
		Entonces la cuenta no tiene teléfono
```

## Reglas de negocio aplicadas

- BR-002: correo, nombre, apellidos y fecha de nacimiento son obligatorios en una cuenta activa; el correo es único.
- BR-016: el teléfono es solo contacto en E.164: sin verificar, repetible, sin uso para iniciar sesión y sin entrega a clientes.
- BR-018: las páginas de cuenta son un cliente OpenID Connect propio.

## Notas de UX/UI

Pantalla «Mi cuenta» de la sección 9 del SPEC.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Perfil | sección 12 del SPEC | Datos inválidos: [US-004](US-004-profile-and-password-validation.md) |

## Fuera del alcance de esta historia

- Foto → [US-005](US-005-profile-picture.md)
- Correo → [US-007](US-007-change-email.md)
- Contraseña → [US-008](US-008-change-password.md)
- Borrar la cuenta → [US-009](US-009-delete-and-restore-own-account.md)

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
