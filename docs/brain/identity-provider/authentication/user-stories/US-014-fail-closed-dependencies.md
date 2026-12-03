# US-014 — Fallar cerrado cuando una dependencia interna no responde

| Campo | Valor |
|---|---|
| Estado | `draft` (aprobada el 2026-11-26; pendiente de OQ-005 para la parte de la solicitud de dispositivo de FR-090) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-089, FR-090, BR-017, BR-029 |
| Depende de | [US-001](US-001-authorization-contract.md), [US-003](US-003-password-login.md) |

## Historia

**Como** usuario final
**quiero** ver una página de error clara cuando el sistema no puede comprobar quién soy
**para** que nunca se me dé acceso, ni a mí ni a otro, sin haber verificado la cuenta y la solicitud.

## Contexto

Si `identity-and-accounts` o `authorization` no responden en 2 segundos (una dependencia interna que no responde en 2 segundos se considera caída, BR-029), el servicio de autenticación falla cerrado: muestra la página de error (mensaje genérico e identificador de correlación, BR-020 de `authorization`) y no autentica (BR-017). Los fallos del correo y de la API de contraseñas filtradas tienen tratamientos propios en [US-004](US-004-second-factor.md), [US-009](US-009-password-recovery.md) y [US-011](US-011-security-notifications.md). El caso de la solicitud de dispositivo de FR-090 está bloqueado por OQ-005 y se verifica con [US-012](US-012-device-verification-page.md); por eso esta historia sigue en `draft`.

## Criterios de aceptación

```gherkin
# language: es
Característica: Fallos de dependencias internas

	Antecedentes:
		Dado una solicitud pendiente "req-1" vigente del cliente "app-web"

	@FR-089 @BR-017 @BR-029
	Esquema del escenario: identity-and-accounts no responde en 2 segundos
		Dado "identity-and-accounts" no responde durante 2 segundos
		Cuando <acción>
		Entonces se muestra la página de error
		Y el usuario no queda autenticado

		Ejemplos:
			| acción                                                           |
			| el usuario envía "ana@trucker.co" y su contraseña                 |
			| el usuario envía un código de respaldo en el segundo factor       |
			| el usuario confirma la inscripción de un factor TOTP              |

	@FR-089 @BR-029
	Escenario: identity-and-accounts responde dentro de los 2 segundos
		Dado "identity-and-accounts" responde en 1,5 segundos que la contraseña de "ana@trucker.co" es correcta
		Cuando el usuario envía "ana@trucker.co" y su contraseña
		Entonces no se muestra la página de error
		Y el inicio de sesión continúa

	@FR-090 @BR-017 @BR-029
	Escenario: authorization no responde en 2 segundos al leer la solicitud pendiente
		Dado "authorization" no responde durante 2 segundos
		Cuando el navegador llega a la pantalla de inicio de sesión con el identificador "req-1"
		Entonces se muestra la página de error
		Y el usuario no queda autenticado
```

## Reglas de negocio aplicadas

- BR-017: si `identity-and-accounts` o `authorization` no responden, se falla cerrado con la página de error.
- BR-029: una dependencia interna que no responde en 2 segundos se considera caída.

## Notas de UX/UI

Página de error de la BR-020 de `authorization`: mensaje genérico e identificador de correlación.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Página de error | mensaje genérico, identificador de correlación | BR-020 de `authorization` |
| Tiempo para considerar que no responde | 2 segundos | FR-089, FR-090, BR-029 |

## Fuera del alcance de esta historia

- `authorization` no responde al leer la solicitud de dispositivo → [US-012](US-012-device-verification-page.md) (OQ-005)
- Fallo del correo de un código → [US-004](US-004-second-factor.md); de un aviso → [US-011](US-011-security-notifications.md)
- API de contraseñas filtradas sin respuesta → [US-009](US-009-password-recovery.md)

## Preguntas abiertas

- OQ-005: cómo especifica `authorization` el flujo de dispositivo. Bloquea solo la parte de FR-090 referida a la solicitud de dispositivo; los escenarios de `identity-and-accounts` y de la solicitud pendiente no dependen de ella.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — evita accesos sin verificación.
- [x] **Estimable** — comportamiento definido.
- [x] **Pequeña** — cabe en una iteración.
- [ ] **Comprobable** — la parte de dispositivo de FR-090 no se puede verificar hasta resolver OQ-005.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [ ] Ninguna pregunta abierta bloquea esta historia (OQ-005 bloquea la parte de dispositivo de FR-090).
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (división MVP aprobada el 2026-11-26).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
