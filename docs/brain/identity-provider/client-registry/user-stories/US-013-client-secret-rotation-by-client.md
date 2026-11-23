# US-013 — Rotar el client_secret desde una actualización

| Campo | Valor |
|---|---|
| Estado | `draft` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-064, BR-007 |
| Depende de | US-012 |

## Historia

**Como** cliente registrado
**quiero** pedir la rotación de mi `client_secret` en una actualización de mi registro
**para** reemplazar un secreto comprometido o antiguo por mi cuenta, sin esperar al administrador.

## Contexto

El `client_secret` no expira (BR-007); para cambiarlo hay que rotarlo. Lo pueden rotar el administrador ([US-019](US-019-admin-secret-rotation.md)) y el propio cliente confidencial, en una actualización de la RFC 7592. Al rotarlo, el registro genera un secreto nuevo, lo incluye en la respuesta y el anterior deja de valer de inmediato.

El mecanismo con el que el cliente pide la rotación dentro de la actualización está sin definir (OQ-007). Los escenarios describen el resultado esperado, que sí está definido, y dejan el disparador como "la solicitud de rotación".

## Criterios de aceptación

```gherkin
# language: es
Característica: Rotación del client_secret por el propio cliente

	# El mecanismo con el que se pide la rotación en la actualización depende de OQ-007;
	# estos escenarios no se pueden automatizar hasta resolverla.
	Antecedentes:
		Dado un cliente activo "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" con método "client_secret_basic", client_secret vigente "sec-viejo" y registration access token "rat-a1"

	@FR-064 @BR-007
	Escenario: La rotación genera un client_secret nuevo y lo devuelve en la respuesta
		Cuando el cliente envía con "rat-a1" una actualización válida con la solicitud de rotación de su client_secret
		Entonces la respuesta incluye un "client_secret" nuevo distinto de "sec-viejo"
		Y la respuesta incluye "client_secret_expires_at" igual a 0

	@FR-064 @BR-007
	Escenario: El client_secret anterior deja de valer de inmediato
		Dado que el cliente completó la rotación de su client_secret
		Cuando se verifica el secreto "sec-viejo" para el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d"
		Entonces "sec-viejo" ya no coincide con el client_secret vigente
```

> **Nota (FR-064, bloqueado por OQ-007):** falta definir con qué mecanismo el cliente pide la rotación en la actualización RFC 7592. Qué ocurre si un cliente sin secreto (`none` o `private_key_jwt`) pide la rotación por esta vía es la pregunta OQ-027.

## Reglas de negocio aplicadas

- BR-007: el `client_secret` no expira; lo rotan el cliente o el administrador y el anterior deja de valer de inmediato.

## Notas de UX/UI

N/A — API sin interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Solicitud de rotación | Mecanismo pendiente de OQ-007 | Dentro de una actualización RFC 7592 |
| `client_secret` (respuesta) | Secreto nuevo, entregado una sola vez | Se guarda solo como hash (NFR-002) |
| `client_secret_expires_at` | Siempre 0 | BR-007 |

## Fuera del alcance de esta historia

- Actualización de metadatos en general → [US-012](US-012-update-client-registration.md)
- Rotación por el administrador → [US-019](US-019-admin-secret-rotation.md)
- Evento de auditoría de la rotación → [US-021](US-021-audit-trail.md)

## Preguntas abiertas

- OQ-007: ¿con qué mecanismo pide el cliente, en una actualización RFC 7592, la rotación de su `client_secret`? (bloquea FR-064).

## Verificación INVEST

- [ ] **Independiente** — se apoya en la actualización de US-012.
- [x] **Negociable** — el mecanismo está abierto.
- [x] **Valiosa** — el cliente responde por sí solo a un secreto comprometido.
- [ ] **Estimable** — no se puede estimar sin el mecanismo de OQ-007.
- [x] **Pequeña** — una capacidad acotada.
- [ ] **Comprobable** — el disparador no es automatizable hasta resolver OQ-007.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [ ] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [ ] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [ ] Aprobada por el usuario o responsable de producto.

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
