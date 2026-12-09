# US-017 — Comprobar que quien llama es administrador

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-062, FR-063, FR-064, FR-090, FR-095, BR-021, BR-030 |
| Depende de | [US-012](US-012-second-factors-and-backup-codes.md), [US-013](US-013-account-data-for-authorization.md) |

## Historia

**Como** contexto con API de administración
**quiero** saber si un access token es de un administrador autenticado con `mfa`
**para** que solo administradores bien autenticados operen el Identity Provider.

## Contexto

`client-registry`, `key-management`, `authentication`, `authorization`, `audit-and-security` (FR-008 de ese contexto, añadido el 2026-12-07) y este contexto usan la misma comprobación. El rol se consulta en cada solicitud, así que retirarlo surte efecto con tokens vigentes. La falta de `mfa` tiene respuesta propia para que el cliente pida más autenticación (RFC 9470).

## Criterios de aceptación

```gherkin
# language: es
Característica: Comprobación de administrador

	@FR-062 @BR-021
	Escenario: Administrador con mfa
		Dado un access token válido con "acr=mfa" de una cuenta activa con el rol "admin"
		Cuando un contexto lo presenta
		Entonces recibe que es de un administrador

	@FR-062 @BR-021
	Esquema del escenario: No es administrador
		Dado un access token válido con "acr=mfa" de una cuenta <situación>
		Cuando un contexto lo presenta
		Entonces no recibe que es de un administrador

		Ejemplos:
			| situación                                              |
			| activa sin el rol "admin"                              |
			| con el rol "admin" y desactivada                       |
			| a la que se retiró el rol después de emitir el token   |

	@FR-095 @BR-021
	Escenario: La comprobación distingue la falta de mfa
		Dado un access token válido con "acr=pwd" de una cuenta activa con el rol "admin"
		Cuando un contexto lo presenta
		Entonces recibe que falta "mfa"

	@FR-090 @BR-021
	Escenario: La API pide mfa
		Dado un access token válido con "acr=pwd" de una cuenta activa con el rol "admin"
		Cuando llama a la API de administración de cuentas
		Entonces recibe 401 con "insufficient_user_authentication" y 'acr_values="mfa"' en "WWW-Authenticate"
		Y la operación no se ejecuta

	@FR-063 @FR-064 @BR-030
	Esquema del escenario: Solicitud sin permiso
		Cuando se llama a la API de administración <caso>
		Entonces recibe <código> con el error "<error>"
		Y la operación no se ejecuta

		Ejemplos:
			| caso                                        | código | error           |
			| sin access token                            | 401    | unauthenticated |
			| con un access token caducado                | 401    | unauthenticated |
			| con el token de un usuario sin rol "admin"  | 403    | forbidden       |
```

## Reglas de negocio aplicadas

- BR-021: las API de administración exigen el rol `admin` y un access token con `acr` `mfa`.
- BR-030: errores JSON `{error, error_description}` con los códigos comunes de las API de administración.

## Notas de UX/UI

N/A — API sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Comprobación | access token → administrador, no administrador, falta `mfa` o no válido | FR-062, FR-095 |
| `WWW-Authenticate` | `Bearer error="insufficient_user_authentication", acr_values="mfa"` | RFC 9470, sección 3 |

## Fuera del alcance de esta historia

- Otorgar y retirar el rol → [US-018](US-018-administrator-role-management.md)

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
