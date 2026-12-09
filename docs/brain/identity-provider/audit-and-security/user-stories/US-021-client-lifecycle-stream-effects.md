# US-021 — Efectos del ciclo de vida del cliente en su stream

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-063, FR-064, FR-065, FR-066, FR-067, FR-072, FR-073, BR-018, BR-027 |
| Depende de | US-012 |

## Historia

**Como** administrador
**quiero** que el stream de un cliente se pause al suspenderlo, se reanude al reactivarlo y desaparezca al revocarlo
**para** que un cliente sin acceso no reciba información sobre los usuarios.

## Contexto

`client-registry` avisa a este contexto de la suspensión, la reactivación, la revocación y la eliminación de un cliente (FR-103 de `client-registry`). Suspendido → el stream se pausa (FR-063) y los SETs que se generarían mientras tanto se descartan, sin acumularse, y cada descarte se audita (FR-064); el stream guarda el estado que tenía antes (FR-072). Reactivado → el stream vuelve a ese estado, y uno `disabled` sigue `disabled` (FR-065). Eliminado en `client-registry` → se elimina su stream (FR-073). Revocado → se elimina el stream (FR-066). Un aviso repetido se confirma sin reaplicarlo (FR-067).

## Criterios de aceptación

```gherkin
# language: es
Característica: Ciclo de vida del cliente y su stream

	Antecedentes:
		Dado que "app-fletes" tiene un stream en estado "enabled"

	@FR-063 @FR-064 @BR-018
	Escenario: Suspensión pausa y descarta
		Cuando "client-registry" avisa que "app-fletes" se suspendió
		Entonces el stream de "app-fletes" queda en estado "paused"
		Y el aviso se confirma
		Y un SET que se generaría para "app-fletes" durante la suspensión se descarta sin acumularse
		Y se guarda un evento de auditoría de SET descartado

	@FR-065 @BR-018
	Escenario: Reactivación reanuda
		Dado que el stream de "app-fletes" se pausó por su suspensión
		Cuando "client-registry" avisa que "app-fletes" se reactivó
		Entonces el stream de "app-fletes" vuelve a estado "enabled"
		Y no recibe los SETs descartados durante la suspensión

	@FR-066 @BR-018
	Escenario: Revocación elimina el stream
		Cuando "client-registry" avisa que "app-fletes" se revocó
		Entonces "app-fletes" ya no tiene stream
		Y el aviso se confirma

	@FR-067
	Escenario: Aviso repetido
		Dado que el aviso de suspensión de "app-fletes" ya se aplicó
		Cuando llega otra vez el mismo aviso
		Entonces se confirma sin volver a aplicarlo

	@FR-065 @FR-072 @BR-027
	Esquema del escenario: La reactivación devuelve el estado previo
		Dado que el stream de "app-rutas" estaba en estado "<previo>" cuando "app-rutas" se suspendió
		Cuando "client-registry" avisa que "app-rutas" se reactivó
		Entonces el stream de "app-rutas" queda en estado "<previo>"

		Ejemplos:
			| previo   |
			| enabled  |
			| paused   |
			| disabled |

	@FR-073 @BR-027
	Escenario: Cliente eliminado
		Cuando "client-registry" avisa que "app-fletes" se eliminó
		Entonces "app-fletes" ya no tiene stream
		Y el aviso se confirma
```

## Reglas de negocio aplicadas

- BR-018: suspendido → pausado y descarte; reactivado → reanudado; revocado → eliminado.
- BR-027: estado previo recordado al suspender; cliente eliminado → stream eliminado.

## Notas de UX/UI

N/A — interfaz entre sistemas, sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Aviso de `client-registry` | `client_id`, suspendido \| reactivado \| revocado \| eliminado | Por el `EventBus` (sección 8 del SPEC) |

## Fuera del alcance de esta historia

- Cambios de estado pedidos por el cliente → [US-012](US-012-client-stream-management.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — necesita un stream (US-012) y los avisos de `client-registry`.
- [x] **Negociable** — describe el efecto, no la implementación.
- [x] **Valiosa** — un cliente sin acceso no recibe datos de usuarios.
- [x] **Estimable** — tres transiciones definidas.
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
