# US-009 — Revocación de claves por compromiso

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-017, FR-018, FR-019, FR-020, BR-008, BR-010, BR-014, FR-039 |
| Depende de | US-001, US-010 (autenticación de la API de administración) |

## Historia

**Como** administrador
**quiero** revocar de inmediato una clave sospechosa de estar comprometida
**para** contener una filtración: que ningún token nuevo se firme con ella y que los verificadores la dejen de aceptar.

## Contexto

Revocar una clave la saca del JWKS y destruye su material privado (BR-008, BR-010). Si era la activa, también se descarta la siguiente de su algoritmo y se genera una clave nueva que firma de inmediato (FR-017). Si era retirada, solo sale (FR-018). Si era siguiente, se publica otra siguiente de inmediato (FR-019). Revocar un `kid` inexistente da 404; revocar una clave expirada, revocada o descartada da 409 (FR-020). Los tokens firmados con la clave revocada dejan de verificarse cuando los verificadores refrescan el JWKS (como máximo 1 hora).

## Criterios de aceptación

```gherkin
# language: es
Característica: Revocación por compromiso

	Antecedentes:
		Dado un administrador autenticado
		Y que "rs-1" es la activa de RS256 y "rs-2" la siguiente

	@FR-017 @BR-008
	Escenario: Revocar la clave activa
		Cuando el administrador revoca "rs-1"
		Entonces "rs-1" está revocada, no aparece en el JWKS y su material privado no existe
		Y "rs-2" está descartada y no aparece en el JWKS
		Y existe una clave nueva "rs-3" activa de inmediato
		Y las firmas nuevas de RS256 llevan "kid" igual a "rs-3"

	@FR-018
	Escenario: Revocar una clave retirada
		Dado que "rs-0" es una clave retirada de RS256
		Cuando el administrador revoca "rs-0"
		Entonces "rs-0" está revocada y no aparece en el JWKS
		Y "rs-1" sigue siendo la activa

	@FR-019
	Escenario: Revocar una clave siguiente
		Cuando el administrador revoca "rs-2"
		Entonces "rs-2" está revocada y no aparece en el JWKS
		Y existe otra clave siguiente de RS256 publicada en el JWKS
		Y "rs-1" sigue siendo la activa

	@FR-020 @BR-014
	Esquema del escenario: Revocaciones no permitidas
		Cuando el administrador revoca "<kid>"
		Entonces la respuesta tiene código <código> y el error "<error>"
		Y no cambia ninguna clave

		Ejemplos:
			| kid         | código | error             |
			| desconocido | 404    | not_found         |
			| rs-expirada | 409    | key_not_revocable |
			| rs-revocada | 409    | key_not_revocable |

	@FR-039 @BR-014
	Escenario: Administrador autenticado sin mfa
		Dado un access token válido con "acr=pwd" de una cuenta administradora activa
		Cuando pide revocar "rs-1"
		Entonces se responde 401 con el error "insufficient_user_authentication"
		Y la cabecera "WWW-Authenticate" contiene "insufficient_user_authentication" y 'acr_values="mfa"'
		Y ninguna clave cambia
```

## Reglas de negocio aplicadas

- BR-008: efectos de la revocación por compromiso.
- BR-010: destrucción del material privado.
- BR-014: códigos de rechazo.
- BR-014 y FR-039: un administrador autenticado sin `mfa` recibe 401 `insufficient_user_authentication` (RFC 9470).

## Notas de UX/UI

N/A — el contexto no tiene interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Revocar una clave (API de administración) | `kid` | Respuestas de error: JSON `error` / `error_description` |

## Fuera del alcance de esta historia

- Revocar los tokens ya emitidos → contexto `authorization`

## Preguntas abiertas

- Ninguna.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — aporta valor por sí sola al actor.
- [x] **Estimable** — las reglas y los valores están definidos en el SPEC.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio tiene valores concretos.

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
