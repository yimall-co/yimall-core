# US-002 — Iniciar sesión con correo y contraseña

| Campo | Valor |
| --- | --- |
| Estado | `ready` (re-aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-011, FR-012, FR-013, FR-014, FR-017, FR-018, FR-066, FR-067, BR-007 |
| Depende de | US-001 |

## Historia

**Como** visitante
**quiero** iniciar sesión con mi correo y mi contraseña
**para** entrar en la aplicación que estaba usando.

## Contexto

Equivale a US-003 de `authentication`, que define las reglas. Esta historia cubre lo que ve la persona.

## Criterios de aceptación

```gherkin
# language: es
Característica: Inicio de sesión

	@FR-011
	Escenario: Un tema por paso
		Cuando se muestra el inicio de sesión
		Entonces se pide solo el correo y se ofrecen crear cuenta y cancelar
		Y al continuar se pide la contraseña, con «recordarme», recuperarla y cambiar el correo

	@FR-011
	Escenario: Credenciales correctas
		Cuando la persona envía "ana@example.com" y su contraseña correcta
		Entonces se muestra el siguiente paso o se vuelve a la aplicación

	@FR-012
	Escenario: Correo sugerido
		Dado que el paso trae el correo "ana@example.com"
		Cuando se muestra la pantalla
		Entonces el campo del correo contiene "ana@example.com"

	@FR-013 @BR-007
	Escenario: Credenciales incorrectas
		Cuando el motor rechaza las credenciales
		Entonces se muestra «credenciales incorrectas»
		Y el correo se conserva y la contraseña queda vacía

	@FR-014
	Escenario: Cuenta desactivada
		Cuando el motor responde que la cuenta está desactivada
		Entonces se muestra ese mensaje

	@FR-017
	Escenario: Cancelar
		Cuando la persona pulsa "Cancelar"
		Entonces el motor recibe la cancelación de la solicitud
		Y el navegador sigue la dirección de retorno

	@FR-018
	Escenario: Gestor de contraseñas
		Cuando la persona pega o autocompleta la contraseña
		Entonces el campo la acepta
		Y puede mostrarla u ocultarla

	@FR-066
	Escenario: Gestor que completa los dos datos
		Cuando el navegador completa el correo y la contraseña en el primer paso
		Y la persona continúa
		Entonces se envían sin mostrar el segundo paso

	@FR-067 @BR-007
	Escenario: Correo sin cuenta en el primer paso
		Cuando la persona continúa con un correo sin cuenta
		Entonces se pide la contraseña igual que con una cuenta existente
		Y el motor no recibe ninguna consulta sobre ese correo
```

## Reglas de negocio aplicadas

- BR-007: ningún mensaje revela si un correo tiene cuenta.

## Notas de UX/UI

Pantalla «Entrar» del [prototipo](../../../assets/identity-web/mockups/README.md).

## Datos e interfaces

| Dato / operación | Validación | Notas |
| --- | --- | --- |
| Correo | formato de correo | — |
| Contraseña | no vacía | nunca se guarda |
| Recordarme | sí / no | apagado por defecto |

## Fuera del alcance de esta historia

- Segundo factor → US-004
- Passkeys → PROP-002

## Preguntas abiertas

Ninguna.
