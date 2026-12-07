# US-010 — Auditoría de concesiones y consulta del administrador

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-048, FR-049, FR-050, BR-016 |
| Depende de | US-005 |

## Historia

**Como** administrador
**quiero** que cada otorgamiento, ampliación, rechazo, revocación, recorte y eliminación de concesiones quede registrado, y poder consultarlo
**para** reconstruir quién dio o retiró acceso a qué cliente, cuándo y por qué, ante una reclamación o un incidente.

## Contexto

La auditoría registra los eventos de FR-048 con los campos de FR-049 (formato de FR-085 de `authentication`), se conserva indefinidamente y es inmutable (BR-016, NFR-009 en US-011). Las consultas del propio administrador (de concesiones y de auditoría) también se registran. La consulta filtra por `sub`, por tipo de evento y por rango de fechas, en páginas de 100 (FR-050; mismo criterio que FR-087 de `authentication`). El acceso a la API de administración (cuenta administradora activa con `mfa`) se define en FR-034 y se prueba en US-007. Los valores de tokens, cookies de sesión e ids de solicitud pendiente no se registran (NFR-010, en US-011).

## Criterios de aceptación

```gherkin
# language: es
Característica: Auditoría de concesiones

	Antecedentes:
		Dado el cliente "app-fletes" de nivel "tercero"
		Y una cuenta administradora activa con un access token "at-admin" obtenido con "acr" "mfa"

	@FR-048 @FR-049 @BR-016
	Esquema del escenario: Cada cambio de una concesión genera un evento de auditoría
		Cuando <hecho>
		Entonces se guarda un evento de tipo "<tipo>" con "sub" "7f3c…", "client_id" "app-fletes", los scopes y claims afectados "<afectados>", la causa "<causa>", el actor, la IP, el user agent y el instante

		Ejemplos:
			| hecho                                                                                   | tipo         | afectados            | causa                            |
			| el usuario "7f3c…" acepta "openid profile" para "app-fletes" sin concesión previa       | otorgamiento | openid profile       | —                                |
			| el usuario "7f3c…" acepta "email" y amplía su concesión para "app-fletes"               | ampliación   | email                | —                                |
			| el usuario "7f3c…" rechaza el consentimiento para "app-fletes"                          | rechazo      | openid profile email | —                                |
			| el usuario "7f3c…" revoca su concesión para "app-fletes"                                | revocación   | openid profile email | usuario                          |
			| el administrador revoca la concesión de ("7f3c…", "app-fletes")                         | revocación   | openid profile email | administrador                    |
			| "client-registry" avisa que "app-fletes" pasó a revocado                                | revocación   | openid profile email | cliente revocado                 |
			| un cambio de nivel de confianza quita "email" de la concesión de ("7f3c…", "app-fletes") | recorte      | email                | recorte por cambio de confianza  |
			| la cuenta "7f3c…" pasa a "borrada"                                                      | eliminación  | openid profile email | cuenta borrada                   |

	@FR-048 @BR-016
	Esquema del escenario: Las consultas del administrador también se auditan
		Cuando el administrador <consulta> con "at-admin"
		Entonces se guarda un evento de auditoría de esa consulta con el actor, la IP, el user agent y el instante

		Ejemplos:
			| consulta                                              |
			| consulta concesiones con "sub" "7f3c…"                |
			| consulta la auditoría con "sub" "7f3c…"               |

	@FR-050
	Escenario: Consulta de auditoría con filtros
		Dado eventos de "7f3c…": "otorgamiento" el 2026-11-01, "ampliación" el 2026-12-01 y "revocación" el 2026-12-06
		Cuando el administrador consulta la auditoría con "sub" "7f3c…", tipo "revocación" y rango del 2026-12-01 al 2026-12-31
		Entonces recibe solo el evento "revocación" del 2026-12-06

	@FR-050
	Escenario: La consulta de auditoría se entrega en páginas de 100
		Dado 230 eventos de "7f3c…"
		Cuando el administrador consulta la auditoría con "sub" "7f3c…"
		Entonces los 230 eventos se obtienen en 3 páginas de 100, 100 y 30

	@BR-016
	Escenario: Los eventos de auditoría no se modifican ni se borran
		Dado un evento de "otorgamiento" de "7f3c…" para "app-fletes"
		Cuando la concesión se revoca y la cuenta "7f3c…" pasa a "borrada"
		Entonces el evento de "otorgamiento" sigue existiendo sin cambios
```

## Reglas de negocio aplicadas

- BR-016: la auditoría registra otorgamientos, ampliaciones, rechazos, revocaciones (con causa), recortes, eliminaciones por cuenta borrada y consultas del administrador; es indefinida e inmutable.

## Notas de UX/UI

N/A — API sin pantalla en este contexto.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Evento de auditoría | tipo, `sub`, `client_id`, scopes, claims, causa (si aplica), actor, IP, user agent, instante | FR-049; sección 12 del SPEC |
| Consulta de auditoría | filtros `sub`, tipo de evento, rango de fechas; páginas de 100 | FR-050; acceso según FR-034 |

## Fuera del alcance de esta historia

- Control de acceso de la API de administración → [US-007](US-007-admin-grant-query-and-revocation.md)
- Conservación indefinida (NFR-009) y ausencia de secretos (NFR-010) como requisitos medibles → [US-011](US-011-quality-and-non-functional.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — depende de US-005, listada; los eventos de revocación, recorte y eliminación se completan al entregar US-006 a US-009.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — permite reconstruir incidentes y reclamaciones.
- [x] **Estimable** — eventos y campos definidos.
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
