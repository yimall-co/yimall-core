# US-022 — Auditoría propia del servicio de seguridad

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-068, FR-069, FR-085, FR-086, BR-019, BR-026 |
| Depende de | US-002, US-003, US-007, US-012, US-019 |

## Historia

**Como** administrador
**quiero** que quede registro inmutable de cada alerta, bloqueo, cambio de stream y entrega o descarte de SETs
**para** poder reconstruir qué hizo el servicio de seguridad y quién lo pidió.

## Contexto

Se guardan eventos de auditoría de: alerta creada; envío al webhook fallido o confirmado; IP bloqueada automáticamente, desbloqueada por el administrador o expirada; stream creado, actualizado, eliminado, pausado, reanudado o verificado; SET entregado (push confirmado o poll reconocido) y SET descartado por 24 horas o 7 días, por estar su stream en `paused` o `disabled` o por agotar los reintentos de emisión (FR-068). Cada evento lleva tipo, instante, actor cuando lo hay (cliente, administrador o contexto que avisa) e identificadores del objeto afectado, sin secretos ni valores de tokens (FR-069). La auditoría se conserva indefinidamente y es inmutable (NFR-007, US-023). El administrador consulta esta auditoría con filtros por tipo, `client_id`, IP y rango de fechas, de más reciente a más antigua en páginas de 100, y cada consulta se audita (FR-085, FR-086; BR-026).

## Criterios de aceptación

```gherkin
# language: es
Característica: Auditoría propia

	@FR-068 @FR-069 @BR-019
	Esquema del escenario: Cada hecho deja un evento de auditoría
		Cuando ocurre "<hecho>"
		Entonces se guarda un evento de auditoría de tipo "<hecho>" con su instante, el actor "<actor>" y el identificador "<objeto>"

		Ejemplos:
			| hecho                               | actor              | objeto        |
			| alerta creada                       | ninguno            | al-1          |
			| envío al webhook fallido            | ninguno            | al-1          |
			| envío al webhook confirmado         | ninguno            | al-1          |
			| IP bloqueada automáticamente        | ninguno            | 203.0.113.7   |
			| IP desbloqueada por el administrador| administrador      | 203.0.113.7   |
			| bloqueo expirado                    | ninguno            | 203.0.113.7   |
			| stream creado                       | cliente            | app-fletes    |
			| stream actualizado                  | cliente            | app-fletes    |
			| stream eliminado                    | cliente            | app-fletes    |
			| stream pausado                      | client-registry    | app-fletes    |
			| stream reanudado                    | client-registry    | app-fletes    |
			| stream verificado                   | cliente            | app-fletes    |
			| SET entregado                       | ninguno            | s-1           |
			| SET descartado                      | ninguno            | s-2           |

	@FR-069
	Escenario: Sin secretos en la auditoría
		Cuando se audita un envío al webhook y la creación de un stream push con cabecera de autorización
		Entonces los eventos no contienen el secreto HMAC, la cabecera de autorización ni valores de tokens

	@FR-085 @BR-026
	Escenario: El administrador consulta la auditoría propia
		Dado un administrador activo con un access token obtenido con "acr" "mfa"
		Y existen eventos de auditoría propios de "app-fletes" y de la IP "203.0.113.7"
		Cuando el administrador consulta con "client_id" "app-fletes" y tipo "stream creado"
		Entonces recibe solo los eventos que cumplen ambos filtros, de más reciente a más antiguo, en páginas de 100

	@FR-086 @BR-026
	Escenario: La consulta queda auditada
		Cuando el administrador consulta la auditoría propia
		Entonces se guarda un evento de auditoría de esa consulta con el administrador como actor
```

## Reglas de negocio aplicadas

- BR-019: hechos auditados, conservación indefinida e inmutable.
- BR-026: consulta de la auditoría propia, auditada.

## Notas de UX/UI

N/A — sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Evento de auditoría propio | tipo, instante, actor, identificador del objeto | FR-069 |

## Fuera del alcance de esta historia

- Vista del usuario final → [PROP-001](../proposals/PROP-001-end-user-security-activity-view.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — se prueba con los hechos de las historias de las que depende.
- [x] **Negociable** — describe qué se registra, no cómo.
- [x] **Valiosa** — trazabilidad de las acciones del servicio.
- [x] **Estimable** — lista cerrada de hechos.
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
