# US-014 — Avisar las bajas de cuentas

| Campo | Valor |
|---|---|
| Estado | `draft` (aprobada el 2026-12-06; FR-049 y BR-019 modificados el 2026-12-06 para incluir a `consent-and-grants`, pendiente de re-aprobación) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-049, FR-050, BR-019 |
| Depende de | [US-013](US-013-account-data-for-authorization.md) |

## Historia

**Como** `authorization`
**quiero** recibir cada baja de cuenta aunque yo estuviera caído
**para** revocar los tokens de esa cuenta sin depender de la siguiente consulta.

## Contexto

`authentication` recibe el mismo aviso y cierra las sesiones (FR-058 de ese contexto). `consent-and-grants` también lo recibe: con `borrada` elimina las concesiones de la cuenta y con `desactivada` o `en borrado` confirma sin cambiarlas ([SPEC de consent-and-grants](../../consent-and-grants/SPEC.md) v0.2.0, FR-038 y FR-039). El aviso se suma a la consulta síncrona de [US-013](US-013-account-data-for-authorization.md).

## Criterios de aceptación

```gherkin
# language: es
Característica: Avisos de baja

	@FR-049 @BR-019
	Esquema del escenario: Cada baja se avisa a los tres contextos
		Cuando "u-42" pasa a "<estado>"
		Entonces "authentication", "authorization" y "consent-and-grants" reciben el aviso con su "sub"

		Ejemplos:
			| estado      |
			| desactivada |
			| en borrado  |
			| borrada     |

	@FR-050 @BR-019
	Escenario: Reintentos con intervalo creciente
		Dado "authorization" no confirma el aviso de "u-42"
		Cuando pasa el tiempo
		Entonces se reintenta a 1, 2, 4 y 8 segundos, y así hasta un intervalo máximo de 5 minutos

	@FR-050 @BR-019
	Escenario: La confirmación detiene los reintentos
		Dado "authentication" confirmó el aviso y "authorization" no
		Cuando llega el siguiente reintento
		Entonces solo se avisa a "authorization"

	@FR-050 @BR-019
	Escenario: Reintentos a consent-and-grants
		Dado "authentication" y "authorization" confirmaron el aviso de "u-42" y "consent-and-grants" no
		Cuando pasa el tiempo
		Entonces solo se reintenta el aviso a "consent-and-grants", a 1, 2, 4 y 8 segundos, y así hasta un intervalo máximo de 5 minutos
```

## Reglas de negocio aplicadas

- BR-019: las bajas se avisan con reintentos hasta que se confirman, y `authorization` consulta el estado en cada emisión.

## Notas de UX/UI

N/A — interfaz interna sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Aviso de baja | `sub`, estado nuevo, instante | Se repite hasta confirmarse: quien lo recibe debe tolerar duplicados |

## Fuera del alcance de esta historia

- Cierre de sesiones → `authentication`, [US-008](../../authentication/user-stories/US-008-account-deactivation-closes-sessions.md)
- Eliminación o conservación de concesiones → `consent-and-grants`, [US-008](../../consent-and-grants/user-stories/US-008-account-lifecycle-notices.md)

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
- [ ] Aprobada por el usuario o responsable de producto (2026-12-06). Pendiente de re-aprobación por el cambio de FR-049 y BR-019 (2026-12-06).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
