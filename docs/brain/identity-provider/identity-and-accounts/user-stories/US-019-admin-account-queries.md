# US-019 — Consultar cuentas como administrador

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-069, FR-091, BR-024, BR-030, BR-031 |
| Depende de | [US-017](US-017-administrator-check.md) |

## Historia

**Como** administrador
**quiero** buscar una cuenta y ver sus datos y estado
**para** atender soporte sin ver credenciales.

## Contexto

Cada consulta queda en la auditoría ([US-022](US-022-audit-trail-and-admin-query.md)), porque expone datos personales.

## Criterios de aceptación

```gherkin
# language: es
Característica: Consulta de cuentas

	Antecedentes:
		Dado un administrador autenticado con "mfa"
		Y la cuenta activa "u-42" con correo "ana@yimall.co", alias "ana.gomez" y un factor TOTP

	@FR-069 @BR-031
	Esquema del escenario: Filtro exacto
		Cuando consulta con <filtro>
		Entonces el resultado <resultado>

		Ejemplos:
			| filtro                       | resultado            |
			| el "sub" de "u-42"           | incluye a "u-42"     |
			| correo "ana@yimall.co"       | incluye a "u-42"     |
			| alias "ana.gomez"            | incluye a "u-42"     |
			| estado "activa"              | incluye a "u-42"     |
			| rol "admin"                  | no incluye a "u-42"  |
			| correo "ana"                 | no incluye a "u-42"  |

	@FR-069 @BR-024
	Escenario: Datos devueltos
		Cuando consulta "u-42"
		Entonces recibe sus datos, estado, rol y el tipo de factor "totp"
		Y no recibe contraseña, secreto TOTP ni códigos de respaldo

	@FR-069 @BR-031
	Escenario: Paginación
		Dado 150 cuentas activas
		Cuando consulta el estado "activa"
		Entonces la primera página tiene 100 cuentas y la segunda 50

	@FR-091 @BR-030
	Escenario: Filtro mal formado
		Cuando consulta el estado "dormida"
		Entonces recibe 400 con el error "invalid_request"
```

## Reglas de negocio aplicadas

- BR-024: el administrador gestiona las cuentas y el usuario recibe un aviso de cada cambio.
- BR-030: errores JSON `{error, error_description}` con los códigos comunes de las API de administración.
- BR-031: filtros por valor exacto y páginas de 100; auditoría por instante descendente.

## Notas de UX/UI

N/A — API sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Filtros | `sub`, correo, alias, estado, rol | Valor exacto; correo y alias sin distinguir mayúsculas |
| Página | 100 elementos | BR-031 |

## Fuera del alcance de esta historia

- Consultar sesiones → [PROP-001](../proposals/PROP-001-admin-query-user-sessions.md)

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
