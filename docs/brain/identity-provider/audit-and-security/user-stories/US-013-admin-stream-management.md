# US-013 — Consulta y deshabilitación de streams por el administrador

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-047, FR-048, BR-013 |
| Depende de | US-002 |

## Historia

**Como** administrador
**quiero** consultar el stream de cualquier cliente y deshabilitarlo
**para** cortar el envío de señales a un cliente que las usa mal o que está comprometido.

## Contexto

El administrador, con la autenticación de FR-008, consulta la configuración y el estado del stream de un `client_id` (FR-047) y puede pasarlo a `disabled` (FR-048). El cliente no puede volver a ponerlo en `enabled` (FR-071, [US-012](US-012-client-stream-management.md)).

## Criterios de aceptación

```gherkin
# language: es
Característica: Streams para el administrador

	Antecedentes:
		Dado un administrador activo con un access token obtenido con "acr" "mfa"

	@FR-047 @BR-013
	Escenario: Consultar el stream de un cliente
		Dado que "app-fletes" tiene un stream push en estado "enabled"
		Cuando el administrador consulta el stream de "app-fletes"
		Entonces recibe su configuración y el estado "enabled"

	@FR-047
	Escenario: Cliente sin stream
		Dado que "app-rutas" no tiene stream
		Cuando el administrador consulta el stream de "app-rutas"
		Entonces la respuesta tiene código 404 y el error "not_found"

	@FR-048 @BR-013
	Escenario: Deshabilitar un stream
		Dado que "app-fletes" tiene un stream en estado "enabled"
		Cuando el administrador pide deshabilitarlo
		Entonces la respuesta tiene código 204
		Y el estado del stream es "disabled"
		Y "app-fletes" no recibe nuevos SETs
```

## Reglas de negocio aplicadas

- BR-013: el administrador consulta y deshabilita cualquier stream.

## Notas de UX/UI

N/A — API sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Consulta | `client_id` | 200 con configuración y estado \| 404 `not_found` |
| Deshabilitación | `client_id` | 204 |

## Fuera del alcance de esta historia

- Intento del cliente de reactivar el stream → [US-012](US-012-client-stream-management.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — usa la autenticación de US-002.
- [x] **Negociable** — describe la operación, no la implementación.
- [x] **Valiosa** — contención de incidentes.
- [x] **Estimable** — dos operaciones definidas.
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
