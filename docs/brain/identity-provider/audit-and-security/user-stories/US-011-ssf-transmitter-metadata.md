# US-011 — Metadatos del transmisor SSF

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-036, BR-012 |
| Depende de | ninguna |

## Historia

**Como** cliente receptor
**quiero** descubrir en `/.well-known/ssf-configuration` cómo recibir señales de seguridad del Identity Provider
**para** configurar mi stream sin documentación privada.

## Contexto

El servicio de seguridad aporta a `key-management` los metadatos del transmisor SSF: `issuer`, `jwks_uri`, `delivery_methods_supported` (push de la RFC 8935 y poll de la RFC 8936), `configuration_endpoint`, `status_endpoint` y `verification_endpoint`. `key-management` los publica en `/.well-known/ssf-configuration` junto con el documento de descubrimiento (FR-029 y FR-041 de `key-management`). No se publican endpoints para añadir o quitar sujetos (BR-013).

## Criterios de aceptación

```gherkin
# language: es
Característica: Metadatos del transmisor SSF

	@FR-036 @BR-012
	Escenario: Los metadatos se publican
		Cuando un cliente pide "/.well-known/ssf-configuration"
		Entonces la respuesta incluye "issuer", "jwks_uri", "configuration_endpoint", "status_endpoint" y "verification_endpoint"
		Y "delivery_methods_supported" incluye el método push de la RFC 8935 y el método poll de la RFC 8936

	@FR-036
	Escenario: El jwks_uri permite verificar los SETs
		Cuando un cliente obtiene las claves de "jwks_uri"
		Entonces encuentra la clave RS256 con la que se firman los SETs

	@FR-036 @BR-013
	Escenario: No se anuncian endpoints de sujetos
		Cuando un cliente pide "/.well-known/ssf-configuration"
		Entonces la respuesta no incluye endpoints para añadir ni quitar sujetos
```

## Reglas de negocio aplicadas

- BR-012: SSF 1.0 con entrega push y poll.

## Notas de UX/UI

N/A — documento JSON público.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| `/.well-known/ssf-configuration` | metadatos del transmisor SSF | FR-036; OpenID Shared Signals Framework 1.0 |

## Fuera del alcance de esta historia

- Gestión del stream → [US-012](US-012-client-stream-management.md)
- Varios streams por cliente → [PROP-009](../proposals/PROP-009-multiple-streams-per-client.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — solo requiere el cambio en `key-management`.
- [x] **Negociable** — el mecanismo de entrega a `key-management` se acuerda con ese contexto.
- [x] **Valiosa** — los clientes descubren el transmisor.
- [x] **Estimable** — campos definidos.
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
