# US-015 — Firmar SETs, publicar los metadatos SSF y publicar los eventos de claves para `audit-and-security`

| Campo | Valor |
|---|---|
| Estado | `ready` (OQ-016 respondida el 2026-12-08; pendiente de aprobación del usuario) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-040, FR-041, FR-042, FR-043, BR-015, BR-016, BR-017 |
| Depende de | [US-001](US-001-key-inventory-and-bootstrap.md), [US-003](US-003-publish-discovery-document.md), [US-004](US-004-sign-for-authorization.md) |

## Historia

**Como** `audit-and-security`
**quiero** que el gestor de claves firme mis Security Event Tokens con RS256, publique mis metadatos de transmisor SSF y me haga llegar sus eventos de seguridad aunque el proceso se caiga
**para** que los clientes verifiquen mis señales con el JWKS del Identity Provider, descubran cómo configurar su stream y que el administrador reciba alertas de fallos operativos de claves.

## Contexto

`audit-and-security` emite señales CAEP y RISC como SETs firmados por `key-management` con RS256, con la cabecera `typ` `secevent+jwt` ([SPEC de audit-and-security](../../audit-and-security/SPEC.md) v0.2.0, FR-049 y BR-014). El gestor de claves firma con la clave activa de RS256 y devuelve un JWS con `alg` y `kid`, como con `authorization` (FR-040, BR-015). Sin clave activa de RS256 o sin clave maestra, la firma se rechaza (FR-013, FR-033).

`audit-and-security` aporta sus metadatos de transmisor SSF (`issuer`, `jwks_uri`, `delivery_methods_supported`, `configuration_endpoint`, `status_endpoint` y `verification_endpoint`; FR-036 de ese contexto) y el gestor de claves los publica en `/.well-known/ssf-configuration` con el mismo criterio de FR-029: cada contexto es dueño de sus campos (FR-041). Si `audit-and-security` no los entrega, se usan los últimos que entregó y, si nunca los entregó, se responde 503, como en FR-038 (respuesta a OQ-016, Usuario, 2026-12-08).

El gestor de claves publica en el `EventBus` con Transactional Outbox los eventos de auditoría de revocación de una clave, de fallo de rotación y de deshabilitación por límite, que `audit-and-security` usa para la detección «fallos operativos» (FR-042, BR-016; FR-013 de ese contexto; [ADR-004](../../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Propuesto). Todas las respuestas HTTP llevan las cabeceras comunes de FR-030 a FR-035 de `audit-and-security`; FR-027 no cambia (FR-043, BR-017).

## Criterios de aceptación

```gherkin
# language: es
Característica: Integración con audit-and-security

	Antecedentes:
		Dado que la clave activa de RS256 tiene el "kid" "rs-2026-12"

	@FR-040 @BR-015
	Escenario: Firma de un SET con RS256
		Cuando "audit-and-security" pide firmar un SET
		Entonces el gestor de claves devuelve un JWS cuya cabecera tiene "alg" igual a "RS256", "kid" igual a "rs-2026-12" y "typ" igual a "secevent+jwt"
		Y la firma se verifica con la clave pública de "rs-2026-12" publicada en el JWKS

	@FR-040 @BR-015
	Escenario: Sin clave activa de RS256 no se firma el SET
		Dado que RS256 no tiene clave activa por una deshabilitación por límite
		Cuando "audit-and-security" pide firmar un SET
		Entonces el gestor de claves rechaza la solicitud

	@FR-041 @BR-015
	Escenario: Publicación de los metadatos del transmisor SSF
		Dado que "audit-and-security" entregó sus metadatos del transmisor SSF
		Cuando un verificador pide "/.well-known/ssf-configuration"
		Entonces la respuesta contiene "issuer", "jwks_uri", "delivery_methods_supported", "configuration_endpoint", "status_endpoint" y "verification_endpoint" con los valores entregados

	@FR-041 @BR-015
	Escenario: Sin entrega nueva se publican los últimos metadatos entregados
		Dado que "audit-and-security" entregó sus metadatos con "issuer" igual a "https://id.yimall.example"
		Y después no entrega sus metadatos
		Cuando un verificador pide "/.well-known/ssf-configuration"
		Entonces la respuesta contiene los últimos metadatos entregados, con "issuer" igual a "https://id.yimall.example"

	@FR-041 @BR-015
	Escenario: Sin metadatos entregados nunca se responde 503
		Dado que "audit-and-security" nunca entregó sus metadatos del transmisor SSF
		Cuando un verificador pide "/.well-known/ssf-configuration"
		Entonces el gestor de claves responde con código 503

	@FR-042 @BR-016
	Esquema del escenario: Los eventos de seguridad de claves se publican con outbox
		Cuando el gestor de claves guarda el evento de auditoría de <evento>
		Entonces en la misma transacción queda en el outbox del esquema "idp_key_management" ese evento con un identificador del evento de origen único
		Y el evento se publica en el "EventBus"

		Ejemplos:
			| evento                         |
			| revocación de una clave        |
			| fallo de rotación              |
			| deshabilitación por límite     |

	@FR-042 @BR-016
	Escenario: Un evento confirmado no se pierde si el proceso termina antes de entregarlo
		Dado que falló la rotación de ES256 y la transacción se confirmó
		Y el proceso terminó antes de entregar el evento
		Cuando el proceso vuelve a arrancar
		Entonces el evento de fallo de rotación se entrega a "audit-and-security"

	@FR-043 @BR-017
	Escenario: Las respuestas llevan las cabeceras de seguridad comunes
		Cuando el gestor de claves responde el JWKS
		Entonces la respuesta incluye las cabeceras de FR-030 a FR-034 de "audit-and-security"
		Y conserva "Cache-Control" con "max-age=3600"
```

## Reglas de negocio aplicadas

- BR-015: firma RS256 de los SETs y metadatos SSF con el criterio de FR-029.
- BR-016: publicación con Transactional Outbox, al menos una vez, con identificador único.
- BR-017: cabeceras de seguridad comunes.

## Notas de UX/UI

N/A — interfaces entre contextos y documentos públicos.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Firma de SET | RS256; cabecera `alg`, `kid`, `typ` `secevent+jwt` | FR-040 |
| `/.well-known/ssf-configuration` | Metadatos de FR-036 de `audit-and-security` | FR-041; sin metadatos: últimos entregados o 503 (FR-038) |
| Evento publicado | Campos de FR-037 e identificador del evento de origen único | FR-042 |

## Fuera del alcance de esta historia

- Generar los SETs y entregarlos → `audit-and-security` (US-014, US-019 y US-020 de ese contexto)
- Documento de descubrimiento de OpenID Connect → [US-003](US-003-publish-discovery-document.md)

## Preguntas abiertas

- ninguna (OQ-016 respondida el 2026-12-08)

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — el contrato de firma y de metadatos se define en el diseño.
- [x] **Valiosa** — los clientes verifican las señales y el administrador recibe alertas de claves.
- [x] **Estimable** — OQ-016 respondida.
- [x] **Pequeña** — reutiliza la firma, el descubrimiento y la auditoría existentes.
- [x] **Comprobable** — cada criterio tiene valores concretos.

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
