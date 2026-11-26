# US-020 — Consultar un cliente y verificar su secreto desde otros contextos

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-085, FR-086, FR-095, BR-007, BR-019 |
| Depende de | US-001 |

## Historia

**Como** contexto interno (`authorization` o `consent-and-grants`)
**quiero** consultar los datos de un cliente por su `client_id` y verificar el `client_secret` que presenta
**para** decidir si atiendo sus solicitudes y cómo, sin guardar una copia propia de sus datos ni de su secreto.

## Contexto

El registro es la única fuente de los datos de los clientes y el único que conoce el hash de cada `client_secret`. Los contextos `authorization` y `consent-and-grants` necesitan consultar un cliente por `client_id` (metadatos, estado y nivel de confianza, nunca el secreto) y comprobar si un `client_secret` coincide con el vigente (SPEC, sección 10.9).

El contrato es síncrono (respuesta a OQ-017): el registro responde en el momento de cada operación con los datos vigentes, sin copias diferidas. Por eso, si un cliente está revocado, no obtiene acceso desde ese momento (BR-019); quien niega el acceso es el contexto `authorization` con el estado que le devuelve el registro. La forma concreta del contrato (canal y formato) se define en el diseño con `authorization` (SPEC, sección 15). Ante un `client_id` inexistente, el registro responde con un resultado «no encontrado» (FR-095). La suspensión también quita el acceso de inmediato y `authorization` revoca para siempre los tokens del cliente (respuesta a OQ-029; BR-012 de `authorization`).

## Criterios de aceptación

```gherkin
# language: es
Característica: Consulta de clientes desde otros contextos

	# La forma y el canal del contrato síncrono se definen en el diseño con "authorization";
	# estos escenarios fijan los datos y resultados definidos en el SPEC.
	Antecedentes:
		Dado un cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" en estado activo, con nivel de confianza propio, método "client_secret_basic" y client_secret vigente "sec-actual"

	@FR-085
	Escenario: La consulta por client_id devuelve metadatos, estado y nivel de confianza sin el secreto
		Cuando el contexto "authorization" consulta el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Entonces el registro devuelve sus metadatos registrados, su estado activo y su nivel de confianza propio
		Y la respuesta no incluye "client_secret"

	@FR-085
	Escenario: La consulta refleja el estado actual del cliente
		Dado que el administrador suspendió el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Cuando el contexto "authorization" consulta el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Entonces el registro devuelve su estado suspendido

	@FR-085 @BR-019
	Escenario: Un cliente revocado figura como revocado desde el momento de la revocación
		Dado que el contexto "authorization" consultó el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" a las 12:00:00 UTC y obtuvo el estado activo
		Y que el administrador revocó el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" a las 12:00:05 UTC
		Cuando el contexto "authorization" consulta el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" a las 12:00:06 UTC
		Entonces el registro devuelve su estado revocado
		Y no devuelve el estado activo de la consulta anterior

	@FR-085 @BR-019
	Escenario: Un cliente que se eliminó a sí mismo figura como revocado desde ese momento
		Dado que el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" eliminó su registro por la RFC 7592
		Cuando el contexto "authorization" consulta el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" inmediatamente después
		Entonces el registro devuelve su estado revocado

	@FR-086
	Esquema del escenario: La verificación del secreto indica si coincide con el vigente
		Cuando el contexto "authorization" pide verificar el secreto "<secreto>" del cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Entonces el registro responde que <resultado> con el vigente

		Ejemplos:
			| secreto    | resultado   |
			| sec-actual | coincide    |
			| sec-otro   | no coincide |

	@FR-086 @BR-007
	Escenario: Tras una rotación, el secreto anterior deja de coincidir
		Dado que el client_secret del cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" se rotó y el nuevo es "sec-nuevo"
		Cuando el contexto "authorization" pide verificar el secreto "sec-actual" del cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Entonces el registro responde que no coincide con el vigente

	@FR-095
	Escenario: La consulta de un client_id inexistente devuelve «no encontrado»
		Cuando el contexto "authorization" consulta el cliente "zzzz0000000000000000000000000000zz"
		Entonces el registro responde con un resultado «no encontrado»
		Y ese resultado es distinto del de un cliente revocado
```

> **Nota (OQ-029, respondida el 2026-11-24):** la suspensión quita el acceso de inmediato, igual que la revocación, y además revoca para siempre los tokens ya emitidos (BR-012 de `authorization`). Para esta historia no cambia nada: el registro devuelve el estado vigente.

## Reglas de negocio aplicadas

- BR-007: el `client_secret` anterior deja de valer de inmediato tras una rotación.
- BR-019: la consulta de los contextos internos es síncrona; si un cliente está revocado, no obtiene acceso desde ese momento.

## Notas de UX/UI

N/A — interfaz interna entre contextos, sin interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Consulta por `client_id` | Síncrona; devuelve metadatos, estado y nivel de confianza vigentes; sin `client_secret` | FR-085, BR-019; `client_id` inexistente: resultado «no encontrado» (FR-095) |
| Verificación de `client_secret` | Síncrona; responde si coincide con el vigente | FR-086, BR-019 |

## Fuera del alcance de esta historia

- Emisión y validación de tokens, y negación del acceso con el estado devuelto (contexto `authorization`); revocación de los tokens de un cliente suspendido (BR-012 de `authorization`).
- Decisiones de consentimiento según el nivel de confianza (contexto `consent-and-grants`).
- Rotación del secreto → [US-013](US-013-client-secret-rotation-by-client.md), [US-019](US-019-admin-secret-rotation.md)

## Preguntas abiertas

- ninguna (OQ-029 respondida el 2026-11-24)

## Verificación INVEST

- [x] **Independiente** — solo necesita clientes de US-001.
- [x] **Negociable** — la forma del contrato se acuerda en el diseño con `authorization`.
- [x] **Valiosa** — sin ella, `authorization` no puede atender a ningún cliente.
- [x] **Estimable** — el contrato es síncrono y sus datos están definidos en el SPEC.
- [x] **Pequeña** — dos operaciones.
- [x] **Comprobable** — cada criterio de aceptación es verificable.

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
