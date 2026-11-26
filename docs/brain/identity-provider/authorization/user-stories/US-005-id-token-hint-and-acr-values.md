# US-005 — Validar `id_token_hint` y filtrar `acr_values`

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-030, FR-031, BR-016 |
| Depende de | US-001 |

## Historia

**Como** cliente
**quiero** indicar qué usuario espero con `id_token_hint` y qué nivel de autenticación prefiero con `acr_values`
**para** que el inicio de sesión se adapte a mi contexto sin que una pista falsa o un nivel desconocido rompa el flujo.

## Contexto

`id_token_hint` debe ser un ID token firmado por el Identity Provider; puede estar expirado, porque solo sirve como pista del usuario esperado (FR-030). `acr_values` es voluntario: se descartan los valores distintos de `pwd` y `mfa` (BR-016), y si no queda ninguno la solicitud sigue como si no lo trajera (FR-031). El resultado de ambos se pasa a `authentication` en US-006.

## Criterios de aceptación

```gherkin
# language: es
Característica: id_token_hint y acr_values

	Antecedentes:
		Dado el cliente "app-web" activo con "redirect_uri" registrada "https://app.trucker.co/callback"

	@FR-030
	Esquema del escenario: id_token_hint firmado por el Identity Provider se acepta
		Dado un ID token del Identity Provider para "sub" igual a "u-1" que "<vigencia>"
		Cuando "app-web" pide la autorización con ese "id_token_hint"
		Entonces la solicitud continúa con la pista del usuario "u-1"

		Ejemplos:
			| vigencia                 |
			| sigue vigente            |
			| expiró hace 2 días       |

	@FR-030
	Esquema del escenario: id_token_hint no válido se rechaza
		Dado un "id_token_hint" que "<defecto>"
		Cuando "app-web" pide la autorización con ese "id_token_hint"
		Entonces el navegador se redirige con "error=invalid_request"

		Ejemplos:
			| defecto                                          |
			| está firmado por una clave ajena al Identity Provider |
			| tiene la firma alterada                          |
			| no tiene la estructura de un JWT                 |

	@FR-031 @BR-016
	Esquema del escenario: acr_values conserva solo pwd y mfa
		Cuando "app-web" pide la autorización con "acr_values" igual a "<acr_values>"
		Entonces la solicitud continúa con "<resultado>"

		Ejemplos:
			| acr_values   | resultado                          |
			| mfa gold     | acr_values igual a "mfa"           |
			| pwd mfa      | acr_values igual a "pwd mfa"       |
			| gold silver  | la solicitud sin acr_values        |
```

## Reglas de negocio aplicadas

- BR-016: los valores de ACR admitidos son `pwd` y `mfa`.

## Notas de UX/UI

N/A — no hay pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| `id_token_hint` | ID token firmado por el Identity Provider; puede estar expirado | FR-030 |
| `acr_values` | lista separada por espacios; se filtran los no admitidos | FR-031 |

## Fuera del alcance de esta historia

- Uso del `sub` de la pista y de los `acr_values` en el inicio de sesión → [US-006](US-006-login-and-consent-orchestration.md)
- `id_token_hint` en el cierre de sesión → [US-016](US-016-rp-initiated-logout.md)

## Preguntas abiertas

- Ninguna.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el cliente adapta el inicio de sesión sin riesgo de pistas falsas.
- [x] **Estimable** — las reglas y los valores están definidos en el SPEC.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio tiene valores concretos.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (2026-11-24).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
