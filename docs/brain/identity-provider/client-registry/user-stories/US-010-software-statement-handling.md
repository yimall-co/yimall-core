# US-010 — Tratar un software statement recibido

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-014 |
| Depende de | US-001 |

## Historia

**Como** integrador
**quiero** que el registro rechace con un error estándar mi solicitud cuando incluye el metadato `software_statement`
**para** saber de inmediato que el MVP no procesa software statements y reenviar la solicitud sin él, en lugar de creer que se aplicaron.

## Contexto

Los software statements (RFC 7591, sección 2.3) están fuera del MVP ([PROP-001](../proposals/PROP-001-software-statements.md)). Aun así, un integrador puede enviar el metadato `software_statement`. Mientras PROP-001 no se promueva, el registro rechaza esa solicitud con código 400 y el error `invalid_software_statement`, sin crear el cliente (FR-014, respuesta a OQ-014). El rechazo aplica tanto al registro abierto como al registro con token.

## Criterios de aceptación

```gherkin
# language: es
Característica: Rechazo de un software statement recibido

	Antecedentes:
		Dado un integrador con la redirect URI "https://panel.ejemplo.co/callback" y el resto de metadatos válidos

	@FR-014
	Escenario: Un registro abierto con software_statement se rechaza sin crear el cliente
		Dado que la solicitud no incluye un initial access token
		Y que incluye el metadato "software_statement" con un JWT firmado por el integrador
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_software_statement"
		Y no se crea ningún cliente

	@FR-014
	Escenario: Un registro con token con software_statement se rechaza sin crear el cliente
		Dado un integrador con token que presenta un initial access token válido
		Y que la solicitud incluye el metadato "software_statement" con un JWT firmado por el integrador
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_software_statement"
		Y no se crea ningún cliente

	@FR-014
	Escenario: La misma solicitud sin software_statement se registra
		Dado que la solicitud no incluye un initial access token
		Y que no incluye el metadato "software_statement"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
```

> **Nota:** si en el registro con token el initial access token se consume al rechazar un `software_statement` depende de si ese rechazo cuenta como validación de metadatos (FR-011); el SPEC no lo precisa, así que ningún escenario lo afirma. Si un rechazo genera evento de auditoría es la pregunta OQ-028, que no bloquea esta historia.

## Reglas de negocio aplicadas

- Ninguna regla de negocio propia.

## Notas de UX/UI

N/A — API sin interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| `software_statement` | JWT (RFC 7591, sección 2.3) | Se rechaza mientras PROP-001 no se promueva (FR-014) |
| Error | 400 `invalid_software_statement` | Sin crear el cliente |

## Fuera del alcance de esta historia

- Validar y aplicar software statements → [PROP-001](../proposals/PROP-001-software-statements.md)
- Metadatos desconocidos en general → [US-001](US-001-open-registration.md) (FR-013)

## Preguntas abiertas

- ninguna (OQ-028, sobre la auditoría de rechazos, no bloquea esta historia)

## Verificación INVEST

- [x] **Independiente** — solo necesita el endpoint de registro de US-001.
- [x] **Negociable** — describe la regla, no su implementación.
- [x] **Valiosa** — da al integrador un comportamiento predecible.
- [x] **Estimable** — la regla está definida en el SPEC.
- [x] **Pequeña** — una sola regla.
- [x] **Comprobable** — cada criterio de aceptación es verificable.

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
