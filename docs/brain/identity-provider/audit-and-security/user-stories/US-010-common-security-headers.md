# US-010 — Cabeceras HTTP de seguridad comunes

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-030, FR-031, FR-032, FR-033, FR-034, FR-035, BR-010, BR-011, BR-028 |
| Depende de | ninguna |

## Historia

**Como** administrador
**quiero** que todas las respuestas del Identity Provider lleven las mismas cabeceras de seguridad
**para** que ningún contexto quede expuesto a degradación a HTTP, clickjacking, detección de tipo MIME, fuga del referer o caché de tokens por olvido.

## Contexto

Política transversal que define este contexto y aplica cada contexto en sus respuestas (sección 16 del SPEC): `Strict-Transport-Security: max-age=31536000; includeSubDomains` (FR-030), `X-Content-Type-Options: nosniff` (FR-031), `Referrer-Policy: no-referrer` (FR-032), una `Content-Security-Policy` con `frame-ancestors 'none'` (FR-033) que una pantalla puede endurecer pero no relajar (FR-034), y `Cache-Control: no-store` en respuestas con tokens, códigos o datos personales (FR-035). En el MVP no hay límites globales de peticiones (BR-011). La CSP común es solo `frame-ancestors 'none'` (BR-028, responde OQ-002).

## Criterios de aceptación

```gherkin
# language: es
Característica: Cabeceras de seguridad comunes

	@FR-030 @FR-031 @FR-032 @FR-033 @BR-010
	Esquema del escenario: Toda respuesta lleva las cabeceras comunes
		Cuando se recibe una respuesta de <origen>
		Entonces incluye "Strict-Transport-Security: max-age=31536000; includeSubDomains"
		Y incluye "X-Content-Type-Options: nosniff"
		Y incluye "Referrer-Policy: no-referrer"
		Y incluye una "Content-Security-Policy" con "frame-ancestors 'none'"

		Ejemplos:
			| origen                                              |
			| el token endpoint de authorization                  |
			| la pantalla de inicio de sesión de authentication   |
			| el endpoint de registro de client-registry          |
			| el JWKS de key-management                           |
			| la API de administración de audit-and-security      |
			| una respuesta de error 404 de identity-and-accounts |

	@FR-034 @BR-010
	Escenario: Una pantalla endurece la CSP sin relajarla
		Dado que la pantalla de consentimiento define una CSP que no permite scripts en línea
		Cuando se recibe esa pantalla
		Entonces su CSP conserva "frame-ancestors 'none'"
		Y no permite nada que la política común no permita

	@FR-035 @BR-010
	Esquema del escenario: No se cachean respuestas sensibles
		Cuando se recibe <respuesta>
		Entonces incluye "Cache-Control: no-store"

		Ejemplos:
			| respuesta                                        |
			| una respuesta del token endpoint con tokens      |
			| una respuesta del endpoint de userinfo           |
			| la consulta de la copia central con un "sub"     |
```

## Reglas de negocio aplicadas

- BR-010: cabeceras comunes; la CSP se puede endurecer, nunca relajar.
- BR-011: sin límites globales de peticiones en el MVP.
- BR-028: la CSP común es solo `frame-ancestors 'none'`.

## Notas de UX/UI

Afecta a las pantallas de los demás contextos: no pueden mostrarse dentro de marcos de otros sitios.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Cabeceras de toda respuesta | HSTS, `nosniff`, `no-referrer`, CSP con `frame-ancestors 'none'` | FR-030 a FR-033 |
| `Cache-Control` | `no-store` con tokens, códigos o datos personales | FR-035; RFC 6749, sección 5.1 |

## Fuera del alcance de esta historia

- Límites globales de peticiones → [PROP-002](../proposals/PROP-002-global-rate-limits.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — no depende de otras historias.
- [x] **Negociable** — cada contexto decide cómo aplicarlas.
- [x] **Valiosa** — cierra vectores de ataque comunes en todo el Identity Provider.
- [x] **Estimable** — valores exactos definidos.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio es una prueba automatizable.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [ ] Aprobada por el usuario o responsable de producto.

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
